// SPDX-License-Identifier: GPL-3.0-only
//! The operations written as calls: whole-number arithmetic, derivatives,
//! integrals, limits, sums and products, factorisation and expansion.
//! Adapted from LMath's `sumaDiscreta`, `limiteRacional` and `integrar`.

use crate::EvaluationError;
use crate::algebra::*;
use crate::answer::Writer;
use crate::calculus::{derivative, gaussian, primitive, solve_linear};
use crate::complex;
use crate::eval;
use crate::expr::{Expr, add, int, lower, mul, neg, trig};
use crate::format::Decimal;
use crate::limit::{self, Limit, Point};
use crate::matrix::{self, Eigenvalues, Worked, is_matrix};
use crate::num::{Nat, Rational};
use crate::numbers::{self, Continued};
use crate::poly::Poly;
use crate::print;
use crate::real::{self, Real};
use crate::rewrite;
use crate::series::{self, Factorials};
use crate::solve;
use crate::stats;
use crate::syntax::{Bracket, Function, Node, Operation, Side, main_variable};
use crate::taylor;
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_TERMS: i64 = 2000;
/// Terms times their size, so that a sum inside another stays answerable.
const MAX_WORK: usize = 60_000;
const MAX_ORDER: i64 = 20;
const MAX_DEGREE: usize = 12;
const CONVERGENTS: usize = 8;

/// What an operation gives. Only a value can take part in a longer expression.
#[derive(Clone, Debug)]
pub enum Outcome {
    Value(Expr),
    /// A form to show as it stands, such as 2³·3².
    Shown(Expr),
    /// One primitive, to which a constant can be added.
    Primitive(Expr),
    /// `true` for −∞.
    Infinite(bool),
    Matrix(Worked),
    /// A relation that holds or not.
    Verdict(bool),
    /// Written its own way, and what it is worth in a longer expression.
    Written {
        latex: String,
        text: String,
        value: Option<Expr>,
    },
    /// Quadrature in double precision, without a proven error.
    Decimal(f64),
}

/// The value of an operation inside an expression.
pub fn value(node: &Node, degrees: bool) -> Result<Expr> {
    match outcome(node, degrees)? {
        Outcome::Value(found) | Outcome::Primitive(found) => Ok(found),
        // Multiplies the factors out again.
        Outcome::Shown(found) => map(&found, &mut |child| Ok(child.clone())),
        Outcome::Written { value: Some(found), .. } => Ok(found),
        Outcome::Written { value: None, .. }
        | Outcome::Matrix(_)
        | Outcome::Verdict(_)
        | Outcome::Infinite(_)
        | Outcome::Decimal(_) => Err(EvaluationError::NotSupported),
    }
}

fn whole(value: &Expr) -> Result<&Rational> {
    value.as_num().filter(|q| q.is_integer()).ok_or(EvaluationError::NotSupported)
}

pub fn point(node: &Node, degrees: bool) -> Result<Point> {
    match node.ungrouped() {
        Node::Infinity => Ok(Point::Infinite(false)),
        Node::Plus(inner) => point(inner, degrees),
        Node::Negate(inner) => Ok(match point(inner, degrees)? {
            Point::Infinite(negative) => Point::Infinite(!negative),
            Point::At(value) => Point::At(neg(value)?),
        }),
        other => Ok(Point::At(lower(other, degrees)?)),
    }
}

pub fn outcome(node: &Node, degrees: bool) -> Result<Outcome> {
    if is_matrix(node) {
        return matrix::evaluate(node, degrees).map(Outcome::Matrix);
    }
    let Node::Call { operation, variable, side, arguments } = node else {
        return lower(node, degrees).map(Outcome::Value);
    };
    let body = &arguments[0];
    let v = variable.unwrap_or_else(|| main_variable(body));
    let go = |node: &Node| lower(node, degrees);
    let all = || arguments.iter().map(go).collect::<Result<Vec<_>>>();
    match operation {
        Operation::Gcd | Operation::Lcm => {
            let values = all()?;
            let mut total: Option<Nat> = None;
            for value in &values {
                let next = whole(value)?.numerator().clone();
                total = Some(match total {
                    None => next,
                    Some(total) => {
                        let common = total.gcd(&next);
                        if *operation == Operation::Gcd {
                            common
                        } else if common.is_zero() || total.digits() + next.digits() > 2000 {
                            if common.is_zero() { common } else { return Err(EvaluationError::OutOfRange) }
                        } else {
                            total.mul(&next.divmod(&common).0)
                        }
                    }
                });
            }
            Ok(Outcome::Value(Expr::Num(Rational::integer(false, total.expect("two arguments")))))
        }
        Operation::Mod => {
            let values = all()?;
            let (Some(a), Some(b)) = (values[0].as_num(), values[1].as_num()) else {
                return Err(EvaluationError::NotSupported);
            };
            let quotient = a.div(b).ok_or(EvaluationError::Undefined)?.floor_split().0;
            Ok(Outcome::Value(Expr::Num(a.sub(&b.mul(&quotient)))))
        }
        Operation::Binomial | Operation::Permutations => {
            let values = all()?;
            counted(whole(&values[0])?, whole(&values[1])?, *operation == Operation::Binomial).map(Outcome::Value)
        }
        Operation::Min | Operation::Max => {
            let wanted = if *operation == Operation::Min { Ordering::Less } else { Ordering::Greater };
            let mut values = all()?.into_iter();
            let mut best = values.next().expect("two arguments");
            for value in values {
                if value.has_unknowns() || best.has_unknowns() {
                    // max(a, b) = (a + b + |a − b|)/2
                    let apart = crate::expr::abs(sub(best.clone(), value.clone())?)?;
                    let apart = if wanted == Ordering::Greater { apart } else { crate::expr::neg(apart)? };
                    best = crate::expr::mul(vec![
                        crate::expr::add(vec![best, value, apart])?,
                        Expr::Num(Rational::fraction(1, 2)),
                    ])?;
                    continue;
                }
                if eval::sign(&sub(value.clone(), best.clone())?)? == Some(wanted) {
                    best = value;
                }
            }
            Ok(Outcome::Value(best))
        }
        Operation::Factor => factored(&go(body)?).map(Outcome::Shown),
        Operation::Expand => expand(&go(body)?).map(Outcome::Value),
        Operation::Apart => {
            let value = go(body)?;
            let v = main_variable(body);
            match rewrite::apart(&value, v, &rewrite::written_below(body, degrees))? {
                Some(found) => found.sum().map(Outcome::Shown),
                None => Ok(Outcome::Shown(value)),
            }
        }
        Operation::Together => rewrite::one_fraction(&go(body)?).map(Outcome::Shown),
        Operation::Complete => rewrite::squares(&go(body)?)?.sum().map(Outcome::Shown),
        Operation::SplitLogarithms => rewrite::split_logarithms(&go(body)?).map(Outcome::Shown),
        Operation::JoinLogarithms => rewrite::join_logarithms(&go(body)?).map(Outcome::Shown),
        Operation::OpenAngles => rewrite::open_angles(&go(body)?).map(Outcome::Shown),
        Operation::JoinWaves => rewrite::waves(&go(body)?, false).map(Outcome::Shown),
        Operation::ProductOfWaves => {
            let value = go(body)?;
            let found = rewrite::product_of_waves(&value)?;
            Ok(Outcome::Shown(found.unwrap_or(value)))
        }
        Operation::Derivative => {
            let order = match arguments.get(1) {
                Some(order) => whole(&go(order)?)?
                    .to_i64()
                    .filter(|n| (0..=MAX_ORDER).contains(n))
                    .ok_or(EvaluationError::NotSupported)?,
                None => 1,
            };
            let mut found = go(body)?;
            for _ in 0..order {
                found = derivative(&found, v)?;
                if let Some((top, bottom)) = fraction(&found, v) {
                    let unknown = Expr::Var(v);
                    found = div(from_poly(&top, &unknown)?, from_poly(&bottom, &unknown)?)?;
                }
                if found.size() > 2000 {
                    return Err(EvaluationError::ResourceLimit);
                }
            }
            Ok(Outcome::Value(found))
        }
        Operation::Integral if arguments.len() < 3 => {
            primitive(&go(body)?, v).map(Outcome::Primitive).ok_or(EvaluationError::NotSupported)
        }
        Operation::Integral => {
            let (from, to) = (point(&arguments[1], degrees)?, point(&arguments[2], degrees)?);
            // √(u)² is simplified to u, which forgets where there is no value.
            if let (Point::At(from), Point::At(to)) = (&from, &to)
                && leaves_reals(body, v, real::estimate(from), real::estimate(to), degrees)
            {
                return Err(EvaluationError::NotReal);
            }
            definite(&go(body)?, v, from, to)
        }
        Operation::Limit => {
            let (f, at) = (go(body)?, point(&arguments[1], degrees)?);
            let found = match side {
                Side::Both => limit::limit(&f, v, &at)?,
                Side::Left | Side::Right => limit::one_sided(&f, v, &at, *side == Side::Left)?,
            };
            of_limit(found)
        }
        Operation::Sum => {
            let (from, to) = (point(&arguments[1], degrees)?, point(&arguments[2], degrees)?);
            if let Some(term) = Factorials::of(body, v, degrees)? {
                return factorial_sum(&term, &from, &to, degrees);
            }
            sum_of(&go(body)?, v, from, to)
        }
        Operation::Product => {
            let (Point::At(from), Point::At(to)) = (point(&arguments[1], degrees)?, point(&arguments[2], degrees)?)
            else {
                return Err(EvaluationError::NotSupported);
            };
            let f = go(body)?;
            each(&f, v, &from, &to)?.into_iter().try_fold(int(1), |acc, term| mul(vec![acc, term])).map(Outcome::Value)
        }
        Operation::Solve => Err(EvaluationError::NotSupported),
        Operation::IsPrime => numbers::is_prime(whole(&go(body)?)?).map(Outcome::Verdict),
        Operation::NextPrime | Operation::PreviousPrime => {
            let below = *operation == Operation::PreviousPrime;
            Ok(number(numbers::neighbour(whole(&go(body)?)?, below)?))
        }
        Operation::Totient => numbers::totient(whole(&go(body)?)?).map(number),
        Operation::Divisors => {
            let found = numbers::divisors(whole(&go(body)?)?)?;
            Ok(listed(found.into_iter().map(Expr::Num).collect()))
        }
        Operation::Inverse => {
            let values = all()?;
            numbers::inverse(whole(&values[0])?, whole(&values[1])?).map(number)
        }
        Operation::PowerModulo => {
            let values = all()?;
            numbers::power_modulo(whole(&values[0])?, whole(&values[1])?, whole(&values[2])?).map(number)
        }
        Operation::Congruences => {
            let values = all()?;
            let pairs = values.iter().map(|value| whole(value).cloned()).collect::<Result<Vec<_>>>()?;
            if pairs.len() % 2 == 1 {
                return Err(EvaluationError::NotSupported);
            }
            let (x, m) = numbers::congruences(&pairs)?;
            let (x, m) = (Expr::Num(x), Expr::Num(m));
            Ok(Outcome::Written {
                latex: format!("x\\equiv {}\\;(\\mathrm{{mod}}\\;{})", print::latex(&x), print::latex(&m)),
                text: format!("x≡{} (mod {})", print::text(&x), print::text(&m)),
                value: Some(x),
            })
        }
        Operation::Continued | Operation::Convergents => {
            let count = match arguments.get(1) {
                Some(count) => {
                    let count = whole(&go(count)?)?.to_i64().and_then(|n| usize::try_from(n).ok());
                    Some(count.filter(|n| (1..=numbers::MAX_FRACTION_TERMS).contains(n)))
                }
                None => None,
            };
            let count = count.map(|n| n.ok_or(EvaluationError::NotSupported)).transpose()?;
            let value = go(body)?;
            if value.has_unknowns() {
                return Err(EvaluationError::NotSupported);
            }
            if *operation == Operation::Continued {
                return numbers::continued(&value, count).map(|found| fraction_terms(&found));
            }
            // Without a count a periodic fraction would stop at its period.
            let count = count.or((!matches!(value, Expr::Num(_))).then_some(CONVERGENTS));
            let found = numbers::continued(&value, count)?;
            Ok(listed(numbers::convergents(&found.terms).into_iter().map(Expr::Num).collect()))
        }
        Operation::Taylor => {
            let degree = whole(&go(&arguments[2])?)?.to_i64().and_then(|n| usize::try_from(n).ok());
            let degree = degree.filter(|n| *n <= MAX_DEGREE).ok_or(EvaluationError::NotSupported)?;
            let at = go(&arguments[1])?;
            if at.has(v) {
                return Err(EvaluationError::NotSupported);
            }
            let found = taylor::coefficients(&go(body)?, v, &at, degree)?;
            polynomial_about(&found, &sub(Expr::Var(v), at)?, degrees)
        }
        Operation::Tangent => {
            let at = go(&arguments[1])?;
            if at.has(v) {
                return Err(EvaluationError::NotSupported);
            }
            let found = taylor::coefficients(&go(body)?, v, &at, 1)?;
            let start = expand(&sub(found[0].clone(), mul(vec![found[1].clone(), at])?)?)?;
            line(&found[1], &start, v, degrees)
        }
        Operation::Determinant | Operation::Trace | Operation::Rank | Operation::Eigenvalues => {
            if !is_matrix(body) {
                return Err(EvaluationError::NotSupported);
            }
            let found = matrix::evaluate(body, degrees)?.matrix;
            match operation {
                Operation::Determinant => found.determinant().map(Outcome::Value),
                Operation::Trace => found.trace().map(Outcome::Value),
                Operation::Rank => found.rank().map(|rank| Outcome::Value(int(rank as i64))),
                _ => eigenvalues(&found.eigenvalues()?),
            }
        }
        Operation::Reduced => unreachable!("a matrix"),
        Operation::Conjugate
        | Operation::RealPart
        | Operation::ImaginaryPart
        | Operation::Argument
        | Operation::Polar => {
            let found = complex::evaluate(node, degrees)?;
            if found.is_real() { Ok(Outcome::Value(found.re)) } else { Err(EvaluationError::NotReal) }
        }
        Operation::ComplexSolve | Operation::Conic | Operation::DifferentialSolve => Err(EvaluationError::NotSupported),
        _ => stats::outcome(*operation, arguments, degrees),
    }
}

fn number(value: Rational) -> Outcome {
    Outcome::Value(Expr::Num(value))
}

pub fn listed(values: Vec<Expr>) -> Outcome {
    let latex = values.iter().map(print::latex).collect();
    let text: Vec<String> = values.iter().map(print::text).collect();
    Outcome::Written { latex: print::wrapped(latex, ",\\;"), text: text.join(", "), value: None }
}

fn fraction_terms(found: &Continued) -> Outcome {
    let shown: Vec<String> = found.terms.iter().map(Rational::to_string).collect();
    let (first, rest) = shown.split_first().expect("a whole part");
    let (plain, repeated) = rest.split_at(rest.len() - found.period);
    let mut latex = plain.to_vec();
    let mut text = plain.to_vec();
    if !repeated.is_empty() {
        latex.push(format!("\\overline{{{}}}", repeated.join(",")));
        text.push(format!("({})", repeated.join(", ")));
    }
    if found.goes_on {
        latex.push("\\dots".into());
        text.push("…".into());
    }
    if latex.is_empty() {
        return Outcome::Written { latex: format!("[{first}]"), text: format!("[{first}]"), value: None };
    }
    // The bar over a long period cannot break: it shrinks instead.
    latex[0] = format!("[{first};\\,{}", latex[0]);
    latex.last_mut().expect("some terms").push(']');
    Outcome::Written {
        latex: print::wrapped(latex, ",\\,"),
        text: format!("[{first}; {}]", text.join(", ")),
        value: None,
    }
}

/// c·tᵏ as it is written, with c in factors when it has letters and that is not much longer.
fn term(c: &Expr, distance: &Expr, k: usize) -> Expr {
    let width = |form: &Expr| print::visible_width(&print::latex(form));
    let shorter = |form: &Expr| c.has_unknowns() && width(form) <= width(c) + 3;
    let c = factored(c).ok().filter(shorter).unwrap_or_else(|| c.clone());
    let power = match k {
        0 => return c,
        1 => distance.clone(),
        _ => Expr::Pow(Box::new(distance.clone()), Box::new(int(k as i64))),
    };
    match c {
        Expr::Num(q) if q.is_one() => power,
        Expr::Mul(items) => Expr::Mul(items.into_iter().chain([power]).collect()),
        c => Expr::Mul(vec![c, power]),
    }
}

/// Σ cₖ·tᵏ in the order of its powers, with t in brackets when it is x − a.
fn polynomial_about(coefficients: &[Expr], distance: &Expr, degrees: bool) -> Result<Outcome> {
    let powers = coefficients.iter().enumerate().map(|(k, c)| match k {
        0 => Ok(c.clone()),
        _ => mul(vec![c.clone(), Expr::Pow(Box::new(distance.clone()), Box::new(int(k as i64)))]),
    });
    let value = add(powers.collect::<Result<_>>()?)?;
    let mark = hidden(91);
    let apart = !matches!(distance, Expr::Var(_));
    let place = if apart { Expr::Var(mark) } else { distance.clone() };
    let terms = coefficients.iter().enumerate().filter(|(_, c)| !c.is_zero());
    let mut terms: Vec<Expr> = terms.map(|(k, c)| term(c, &place, k)).collect();
    if terms.is_empty() {
        terms.push(int(0));
    }
    let shown = |value: &Expr| if degrees { crate::expr::in_degrees(value) } else { Ok(value.clone()) };
    let (latex, text) = print::in_order(&terms.iter().map(shown).collect::<Result<Vec<_>>>()?);
    let (inside, plain) = print::separate_terms(&shown(distance)?);
    let bracketed = crate::syntax::bracketed(&inside, Bracket::Round);
    // Alone in a numerator it needs no brackets.
    let alone = format!("{{{inside}}}");
    let written = |piece: String| piece.replace(&format!("{{{mark}}}"), &alone).replace(mark, &bracketed);
    let latex = latex.into_iter().map(written).collect();
    Ok(Outcome::Written {
        latex: print::wrapped(latex, ""),
        text: text.replace(mark, &format!("({plain})")),
        value: Some(value),
    })
}

/// y = mx + b.
fn line(slope: &Expr, start: &Expr, v: char, degrees: bool) -> Result<Outcome> {
    let value = add(vec![mul(vec![slope.clone(), Expr::Var(v)])?, start.clone()])?;
    let terms = [(slope, 1), (start, 0)].into_iter().filter(|(c, _)| !c.is_zero());
    let mut terms: Vec<Expr> = terms.map(|(c, k)| term(c, &Expr::Var(v), k)).collect();
    if terms.is_empty() {
        terms.push(int(0));
    }
    let shown = terms.iter().map(|term| if degrees { crate::expr::in_degrees(term) } else { Ok(term.clone()) });
    let (latex, text) = print::in_order(&shown.collect::<Result<Vec<_>>>()?);
    Ok(Outcome::Written {
        latex: format!("y={}", print::wrapped(latex, "")),
        text: format!("y={text}"),
        value: Some(value),
    })
}

fn eigenvalues(all: &Eigenvalues) -> Result<Outcome> {
    let (mut latex, mut text) = (Vec::new(), Vec::new());
    for one in &all.found {
        let (mut line, mut words) = if one.exact {
            (format!("\\lambda ={}", print::latex(&one.value)), format!("λ={}", print::text(&one.value)))
        } else {
            let shown = Decimal::of_rational(one.value.as_num().expect("decimals"), 12);
            (format!("\\lambda \\approx {}", shown.latex()), format!("λ≈{}", shown.text()))
        };
        for (index, vector) in one.vectors.iter().enumerate() {
            let entries: Vec<String> = vector.iter().map(print::latex).collect();
            let mark = if index == 0 { ":\\;" } else { ",\\;" };
            line.push_str(&format!("{mark}{}", print::column(&entries.join("\\\\"))));
            let entries: Vec<String> = vector.iter().map(print::text).collect();
            words.push_str(&format!("{}({})", if index == 0 { ": " } else { ", " }, entries.join(", ")));
        }
        latex.push(line);
        text.push(words);
    }
    for one in &all.others {
        let shown = complex::written(&Writer { options: crate::Options::default() }, &one.value, one.exact)?;
        latex.push(format!("\\lambda {}{}", if shown.exact { "=" } else { "\\approx " }, shown.latex));
        text.push(format!("λ{}{}", if shown.exact { "=" } else { "≈" }, shown.text));
    }
    let latex = match &latex[..] {
        [one] => one.clone(),
        lines => format!("\\begin{{array}}{{@{{}}l@{{}}}}{}\\end{{array}}", lines.join("\\\\[4pt]")),
    };
    Ok(Outcome::Written { latex, text: text.join("; "), value: None })
}

fn of_limit(found: Limit) -> Result<Outcome> {
    match found {
        Limit::Value(value) => Ok(Outcome::Value(value)),
        Limit::Infinite(negative) => Ok(Outcome::Infinite(negative)),
        Limit::Bounded => Err(EvaluationError::Undefined),
    }
}

/// n!/(n − k)!, divided by k! for combinations.
fn counted(n: &Rational, k: &Rational, unordered: bool) -> Result<Expr> {
    if n.is_negative() || k.is_negative() {
        return Err(EvaluationError::Undefined);
    }
    if k > n {
        return Ok(int(0));
    }
    let limit = |q: Rational| q.numerator().to_u64().filter(|q| *q <= 5000);
    let steps = limit(k.clone()).into_iter().chain(limit(n.sub(k)).filter(|_| unordered)).min();
    let steps = steps.ok_or(EvaluationError::OutOfRange)?;
    let mut total = Nat::one();
    for i in 0..steps {
        total = total.mul(n.sub(&Rational::from_i64(i as i64)).numerator());
        if unordered {
            total = total.divmod_small(i as u32 + 1).0;
        }
        if total.digits() > 10_000 {
            return Err(EvaluationError::OutOfRange);
        }
    }
    Ok(Expr::Num(Rational::integer(false, total)))
}

/// The terms of a finite sum or product.
fn each(f: &Expr, v: char, from: &Expr, to: &Expr) -> Result<Vec<Expr>> {
    let (from, to) = (whole(from)?, whole(to)?);
    let count = to.sub(from).to_i64().ok_or(EvaluationError::ResourceLimit)? + 1;
    if count > MAX_TERMS || (count.max(0) as usize).saturating_mul(f.size()) > MAX_WORK {
        return Err(EvaluationError::ResourceLimit);
    }
    (0..count.max(0)).map(|i| substitute(f, v, &Expr::Num(from.add(&Rational::from_i64(i))))).collect()
}

/// The polynomial P with P(x) − P(x − 1) = p(x) and P(0) = 0.
fn antidifference(p: &Poly) -> Option<Poly> {
    let n = p.degree() + 1;
    let mut rows = vec![vec![Rational::zero(); n + 1]; n];
    let before = Poly::new(vec![Rational::from_i64(-1), Rational::one()]);
    for power in 1..=n {
        let mut unit = vec![Rational::zero(); power];
        unit.push(Rational::one());
        let step = Poly::new(unit).sub(&before.pow(power));
        for (row, line) in rows.iter_mut().enumerate() {
            line[power - 1] = step.coefficient(row);
        }
    }
    for (row, line) in rows.iter_mut().enumerate() {
        line[n] = p.coefficient(row);
    }
    let mut found = vec![Rational::zero()];
    found.extend(solve_linear(rows)?);
    Some(Poly::new(found))
}

fn factorial_sum(term: &Factorials, from: &Point, to: &Point, degrees: bool) -> Result<Outcome> {
    let bound = |p: &Expr| whole(p)?.to_i64().ok_or(EvaluationError::ResourceLimit);
    match (from, to) {
        (Point::At(from), Point::Infinite(false)) => term.endless(bound(from)?, degrees),
        (Point::At(from), Point::At(to)) => {
            let (from, to) = (bound(from)?, bound(to)?);
            if to.saturating_sub(from) >= MAX_TERMS {
                return Err(EvaluationError::ResourceLimit);
            }
            add((from..=to).map(|n| term.at(n)).collect::<Result<_>>()?).map(Outcome::Value)
        }
        _ => Err(EvaluationError::NotSupported),
    }
}

fn sum_of(f: &Expr, v: char, from: Point, to: Point) -> Result<Outcome> {
    let Point::At(from) = from else { return Err(EvaluationError::NotSupported) };
    let term = |n: &Expr| substitute(f, v, n);
    if !from.has_unknowns() {
        whole(&from)?;
    }
    if let Point::At(to) = &to {
        if !to.has_unknowns() && *whole(to)? < *whole(&from)? {
            return Ok(Outcome::Value(int(0)));
        }
        if let Some(sum) = polynomial(f, v).filter(|p| p.degree() < 30).and_then(|p| antidifference(&p)) {
            let unknown = Expr::Var(v);
            let sum = from_poly(&sum, &unknown)?;
            let (high, low) = (substitute(&sum, v, to)?, substitute(&sum, v, &sub(from, int(1))?)?);
            let total = sub(high, low)?;
            return Ok(if total.has_unknowns() { Outcome::Shown(factored(&total)?) } else { Outcome::Value(total) });
        }
    }
    // A geometric series has the same ratio between any two neighbours.
    let next = add(vec![Expr::Var(v), int(1)])?;
    // Dividing and expanding a sum of hundreds of terms takes minutes.
    let ratio = (f.size() <= 100).then(|| div(term(&next)?, f.clone()).and_then(|r| expand(&r))).and_then(|r| r.ok());
    let ratio = ratio.filter(|r| !r.has(v));
    let geometric = |ratio: &Expr| -> Result<Expr> { div(int(1), sub(int(1), ratio.clone())?) };
    match to {
        Point::At(to) => {
            if to.has_unknowns() {
                let Some(ratio) = ratio.filter(|r| *r != int(1)) else { return series::up_to(f, v, &from, &to) };
                let after = add(vec![to, int(1)])?;
                let total = mul(vec![sub(term(&from)?, term(&after)?)?, geometric(&ratio)?])?;
                return Ok(Outcome::Value(expand(&total)?));
            }
            add(each(f, v, &from, &to)?).map(Outcome::Value)
        }
        Point::Infinite(true) => Err(EvaluationError::NotSupported),
        Point::Infinite(false) => {
            if f.is_zero() {
                return Ok(Outcome::Value(int(0)));
            }
            if let Some(ratio) = ratio {
                let margin = sub(int(1), crate::expr::abs(ratio.clone())?)?;
                return match eval::sign(&margin)? {
                    Some(Ordering::Greater) => mul(vec![term(&from)?, geometric(&ratio)?]).map(Outcome::Value),
                    // Whether it converges depends on the letters.
                    None => Err(EvaluationError::NotSupported),
                    _ => Err(EvaluationError::Divergent),
                };
            }
            let start = whole(&from)?.to_i64().ok_or(EvaluationError::NotSupported)?;
            if let Some(found) = series::endless(f, v, start)? {
                return Ok(found);
            }
            match limit::one_sided(f, v, &Point::Infinite(false), false) {
                Ok(Limit::Value(c)) if c.is_zero() => Err(EvaluationError::NotSupported),
                Ok(_) | Err(EvaluationError::Undefined) => Err(EvaluationError::Divergent),
                Err(error) => Err(error),
            }
        }
    }
}

/// Whether a root or a logarithm takes a negative number somewhere in between.
fn leaves_reals(node: &Node, v: char, from: f64, to: f64, degrees: bool) -> bool {
    let inside = match node {
        Node::Apply(Function::Sqrt | Function::Ln, inside) => Some(inside),
        Node::Log { argument, .. } => Some(argument),
        _ => None,
    };
    let negative = inside.and_then(|inside| Real::of_node(inside, v, degrees)).is_some_and(|inside| {
        (0..400).any(|i| inside.at(from + (to - from) * (f64::from(i) + 0.5123) / 400.0) < -1e-9)
    });
    negative || node.children().into_iter().any(|child| leaves_reals(child, v, from, to, degrees))
}

fn definite(f: &Expr, v: char, from: Point, to: Point) -> Result<Outcome> {
    let position = |p: &Point| match p {
        Point::Infinite(negative) => {
            if *negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        }
        Point::At(value) => real::estimate(value),
    };
    if [&from, &to].into_iter().any(|p| matches!(p, Point::At(x) if x.has_unknowns()))
        || unknowns(f).iter().any(|n| *n != v)
    {
        let (Point::At(a), Point::At(b)) = (&from, &to) else { return Err(EvaluationError::NotSupported) };
        let found = primitive(f, v).ok_or(EvaluationError::NotSupported)?;
        return sub(substitute(&found, v, b)?, substitute(&found, v, a)?).map(Outcome::Value);
    }
    if from == to {
        return Ok(Outcome::Value(int(0)));
    }
    let (a, b) = (position(&from), position(&to));
    if a.is_nan() || b.is_nan() {
        return Err(EvaluationError::NotReal);
    }
    if a > b {
        return Ok(match definite(f, v, to, from)? {
            Outcome::Value(value) => Outcome::Value(neg(value)?),
            Outcome::Decimal(value) => Outcome::Decimal(-value),
            other => other,
        });
    }
    let curve = Real::of_expr(f, v).ok_or(EvaluationError::NotSupported)?;
    let place = |t: f64| match (a.is_finite(), b.is_finite()) {
        (true, true) => a + (b - a) * t,
        (true, false) => a + t / (1.0 - t),
        (false, true) => b - (1.0 - t) / t,
        _ => (t - 0.5) / (t * (1.0 - t)),
    };
    let missing = (1..200).filter(|i| curve.at(place(f64::from(*i) / 200.0 + 0.0007)).is_nan()).count();
    if missing > 1 {
        return Err(EvaluationError::NotReal);
    }
    // Points where the integrand may blow up split the interval.
    let mut cuts = Vec::new();
    for part in parts(f, v) {
        let suspect = match &part {
            Expr::Pow(base, e) if base.has(v) && crate::expr::split_coefficient(e).0.is_negative() => (**base).clone(),
            Expr::Trig(crate::expr::Trig::Tan, x) => trig(crate::expr::Trig::Cos, (**x).clone())?,
            Expr::Ln(x) => (**x).clone(),
            _ => continue,
        };
        match solve::zeros_between(&suspect, v, a, b) {
            Some(found) => {
                for cut in found {
                    if !cuts.contains(&cut) {
                        cuts.push(cut);
                    }
                }
            }
            None if blows_up(&curve, a, b) => return Err(EvaluationError::NotSupported),
            None => {}
        }
    }
    cuts.sort_by(|x, y| real::estimate(x).total_cmp(&real::estimate(y)));
    let mut stops = vec![from];
    stops.extend(cuts.into_iter().map(Point::At));
    stops.push(to);
    let numeric = || {
        let mut total = 0.0;
        for pair in stops.windows(2) {
            total += real::integrate(&|x| curve.at(x), position(&pair[0]), position(&pair[1]))?;
        }
        Some(total)
    };
    let Some(found) = primitive(f, v) else {
        if let Some(full) = gaussian(f, v) {
            match (a, b) {
                (f64::NEG_INFINITY, f64::INFINITY) => return Ok(Outcome::Value(full)),
                (0.0, f64::INFINITY) | (f64::NEG_INFINITY, 0.0) => {
                    return mul(vec![half(), full]).map(Outcome::Value);
                }
                _ => {}
            }
        }
        for stop in &stops {
            let grows = |below: bool| match limit::one_sided(f, v, stop, below) {
                Ok(Limit::Infinite(_)) => true,
                Ok(Limit::Value(c)) => matches!(stop, Point::Infinite(_)) && eval::vanishes(&c) == Some(false),
                _ => false,
            };
            // An integrand that does not vanish at infinity has no area there.
            if matches!(stop, Point::Infinite(_)) && grows(false) {
                return Err(EvaluationError::Divergent);
            }
        }
        return numeric().map(Outcome::Decimal).ok_or(EvaluationError::NotSupported);
    };
    // ln a − ln b has a limit at infinity where each part has none.
    let found = if a.is_finite() && b.is_finite() { found } else { paired_logarithms(&found)? };
    let mut total = Vec::new();
    for pair in stops.windows(2) {
        let edge = |point: &Point, below: bool| match limit::one_sided(&found, v, point, below) {
            Err(EvaluationError::Undefined) => Err(EvaluationError::Divergent),
            other => other,
        };
        let end = edge(&pair[1], true)?;
        let start = limit::opposite(edge(&pair[0], false)?)?;
        for side in [end, start] {
            match side {
                Limit::Value(value) => total.push(value),
                _ => return Err(EvaluationError::Divergent),
            }
        }
    }
    let total = add(total)?;
    match numeric() {
        Some(area) if (area - real::estimate(&total)).abs() > 1e-6 * (1.0 + area.abs()) => Ok(Outcome::Decimal(area)),
        _ => gathered_logarithms(&total).map(Outcome::Value),
    }
}

fn paired_logarithms(value: &Expr) -> Result<Expr> {
    let Expr::Add(terms) = value else { return Ok(value.clone()) };
    let mut logs: Vec<(Expr, Expr)> = Vec::new();
    let mut rest = Vec::new();
    for term in terms {
        let items = if let Expr::Mul(items) = term { items.clone() } else { vec![term.clone()] };
        let (inside, outside): (Vec<Expr>, Vec<Expr>) = items.into_iter().partition(|item| matches!(item, Expr::Ln(_)));
        let [Expr::Ln(inside)] = inside.as_slice() else {
            rest.push(term.clone());
            continue;
        };
        let (share, opposite) = (mul(outside.clone())?, neg(mul(outside)?)?);
        match logs.iter().position(|(other, _)| *other == opposite) {
            Some(place) => {
                let (other, above) = logs.swap_remove(place);
                rest.push(mul(vec![other, Expr::Ln(Box::new(div(above, (**inside).clone())?))])?);
            }
            None => logs.push((share, (**inside).clone())),
        }
    }
    for (share, inside) in logs {
        rest.push(mul(vec![share, crate::expr::ln(inside)?])?);
    }
    add(rest)
}

fn blows_up(curve: &Real, a: f64, b: f64) -> bool {
    let (a, b) = (a.max(-1e3), b.min(1e3));
    let steep = |y: f64| y.is_nan() || y.abs() >= 1e6;
    (0..=2000).any(|i| steep(curve.at(a + (b - a) * f64::from(i) / 2000.0)))
}
