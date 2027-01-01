// SPDX-License-Identifier: GPL-3.0-only
//! Ordinary differential equations of first to third order in y.
//! Adapted from LMath's `diferenciales`. Every solution is put back in its
//! equation before it is shown.

use crate::algebra::{
    cleared, coefficients, div, exp, expand, half, hidden, linear, map, ratio, simplified, sqrt, sub, substitute,
    together, unknowns,
};
use crate::answer::{lines, result};
use crate::calculus::{derivative, harmonics, primitive};
use crate::eval;
use crate::expr::{Expr, Trig, abs, add, int, known_positive, ln, lower, mul, neg, pow, split_coefficient, trig};
use crate::limit::{Limit, Point, limit};
use crate::num::Rational;
use crate::real::estimate;
use crate::solve::{Zeros, zeros};
use crate::steps::{Rule, Step};
use crate::syntax::{ACROSS, Constant, FIRST, Node, ONE, Operation, Relation, SECOND, THIRD, THREE, TWO};
use crate::{Calculation, EvaluationError, Notice, print};
use std::cmp::Ordering;

mod couple;

type Result<T> = std::result::Result<T, EvaluationError>;

const FAILED: EvaluationError = EvaluationError::NotSupported;
/// Longer than this, F(x, y) = C reads better than y.
const MAX_EXPLICIT: usize = 90;
const MAX_ANSATZ: usize = 14;

const CONSTANT: char = 'C';

fn y() -> Expr {
    Expr::Var('y')
}

fn constant() -> Expr {
    Expr::Var(CONSTANT)
}

/// An equation in x, y and its derivatives whose left side equals zero.
struct Problem {
    x: char,
    whole: Expr,
    order: usize,
    /// x₀, the order of the derivative and its value there.
    conditions: Vec<(Expr, usize, Expr)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Solution {
    Explicit(Expr),
    /// The value and what can be added to it any number of times.
    Periodic(Expr, Expr),
    /// This equals the constant.
    Implicit(Expr),
}

pub fn is_differential(node: &Node) -> bool {
    matches!(node, Node::Variable(FIRST | SECOND | THIRD | ACROSS))
        || matches!(node, Node::Call { operation: Operation::DifferentialSolve, .. })
        || node.children().into_iter().any(is_differential)
}

/// `y(0) = 1`, which reads as a product.
fn condition(node: &Node, degrees: bool) -> Option<(Expr, usize, Expr)> {
    let Node::Compare(left, Relation::Equal, right) = node.ungrouped() else { return None };
    let Node::Multiply(name, place, _) = left.ungrouped() else { return None };
    let Node::Variable(name) = **name else { return None };
    let order = ['y', FIRST, SECOND].iter().position(|other| *other == name)?;
    if !matches!(**place, Node::Group(..)) || !place.variables().is_empty() || !right.variables().is_empty() {
        return None;
    }
    Some((lower(place, degrees).ok()?, order, lower(right, degrees).ok()?))
}

/// The equations and their conditions, one by one.
fn parts(node: &Node) -> Vec<&Node> {
    match node.ungrouped() {
        Node::Call { operation: Operation::DifferentialSolve, arguments, .. } => {
            arguments.iter().flat_map(parts).collect()
        }
        Node::System(items) => items.iter().collect(),
        other => vec![other],
    }
}

impl Problem {
    fn read(node: &Node, degrees: bool) -> Result<Problem> {
        let mut equation = None;
        let mut conditions = Vec::new();
        for part in parts(node) {
            if let Some(found) = condition(part, degrees) {
                conditions.push(found);
            } else if equation.replace(part).is_some() {
                return Err(FAILED);
            }
        }
        let Some(Node::Compare(left, Relation::Equal, right)) = equation.map(Node::ungrouped) else {
            return Err(FAILED);
        };
        let whole = sub(lower(left, degrees)?, lower(right, degrees)?)?;
        let order = [FIRST, SECOND, THIRD].iter().rposition(|name| whole.has(*name)).ok_or(FAILED)? + 1;
        let x = if whole.has('t') && !whole.has('x') { 't' } else { 'x' };
        // Either no condition, or as many as the order asks for.
        if whole.has(CONSTANT) || !conditions.is_empty() && conditions.len() != order {
            return Err(FAILED);
        }
        if conditions.iter().any(|(_, derived, _)| *derived >= order) {
            return Err(FAILED);
        }
        Ok(Problem { x, whole, order, conditions })
    }
}

/// |u| becomes u, in every place.
fn without_bars(value: &Expr) -> Result<Expr> {
    match value {
        Expr::Abs(inner) => without_bars(inner),
        _ => map(value, &mut without_bars),
    }
}

/// u for a |u| that multiplies: the sign goes into the constant.
fn unsigned(value: &Expr) -> Result<Expr> {
    match value {
        Expr::Abs(inner) => unsigned(inner),
        Expr::Mul(items) => mul(items.iter().map(unsigned).collect::<Result<_>>()?),
        Expr::Pow(base, n) if n.as_num().is_some_and(Rational::is_integer) => pow(unsigned(base)?, (**n).clone()),
        other => Ok(other.clone()),
    }
}

fn integral(value: &Expr, v: char) -> Result<Expr> {
    let value = expand(value).unwrap_or_else(|_| value.clone());
    let found = primitive(&value, v).or_else(|| primitive(&simplified(&value), v));
    found.or_else(|| primitive(&in_cosines(&value).ok()?, v)).ok_or(FAILED)
}

/// sin²/cos as 1/cos − cos, with no tangent left.
fn in_cosines(value: &Expr) -> Result<Expr> {
    fn turned(value: &Expr) -> Result<Expr> {
        match map(value, &mut turned)? {
            Expr::Trig(Trig::Tan, a) => div(trig(Trig::Sin, (*a).clone())?, trig(Trig::Cos, *a)?),
            Expr::Pow(base, n) if matches!(*base, Expr::Trig(Trig::Sin, _)) && *n == int(2) => {
                let Expr::Trig(_, a) = *base else { unreachable!() };
                sub(int(1), pow(trig(Trig::Cos, *a)?, int(2))?)
            }
            other => Ok(other),
        }
    }
    expand(&turned(&expand(&turned(value)?)?)?)
}

/// e^u with the logarithms of u as powers.
fn exponential(value: &Expr) -> Result<Expr> {
    let terms = match expand(value)? {
        Expr::Add(items) => items,
        other => vec![other],
    };
    let factors = terms.into_iter().map(|term| match split_coefficient(&term) {
        // √|x| needs its bars, but C·|x| is C·x.
        (c, Expr::Ln(inner)) if !c.denominator().is_even() => pow(unsigned(&inner)?, Expr::Num(c)),
        (c, Expr::Ln(inner)) => pow(*inner, Expr::Num(c)),
        _ => exp(term),
    });
    mul(factors.collect::<Result<_>>()?)
}

/// U with H = k·ln U, when H is nothing but logarithms.
fn as_logarithm(value: &Expr) -> Result<Option<(Expr, Expr)>> {
    let terms = match value {
        Expr::Add(items) => items.clone(),
        other => vec![other.clone()],
    };
    let mut parts = Vec::new();
    for term in terms {
        let items = match term {
            Expr::Mul(items) => items,
            other => vec![other],
        };
        let (logs, rest): (Vec<Expr>, Vec<Expr>) = items.into_iter().partition(|item| matches!(item, Expr::Ln(_)));
        let [Expr::Ln(inner)] = &logs[..] else { return Ok(None) };
        let scale = mul(rest)?;
        if scale.has('y') || scale.has(hidden(90)) {
            return Ok(None);
        }
        parts.push((scale, (**inner).clone()));
    }
    let scale = parts[0].0.clone();
    let mut shares = Vec::new();
    let mut whole = Rational::one();
    for (k, _) in &parts {
        let Some(share) = simplified(&div(k.clone(), scale.clone())?).as_num().cloned() else { return Ok(None) };
        let left = share.mul(&whole).denominator().clone();
        whole = whole.mul(&Rational::integer(false, left));
        shares.push(share);
    }
    // With whole powers the constant can take in every sign.
    let product =
        parts.iter().zip(&shares).map(|((_, inner), share)| pow(unsigned(inner)?, Expr::Num(share.mul(&whole))));
    let product = mul(product.collect::<Result<_>>()?)?;
    Ok(Some((div(scale, Expr::Num(whole))?, product)))
}

/// A solution and its period, when it has one.
type Branch = (Expr, Option<Expr>);

/// The members of a family, and what the constant is equal to.
struct Family {
    /// With the constant as it is in `implicit`.
    explicit: Vec<Branch>,
    /// Without the constant.
    implicit: Expr,
    /// Solutions that no constant gives.
    fixed: Vec<Branch>,
    /// Whether `explicit` is already as short as it gets.
    written: bool,
    /// Whether `implicit` says it better.
    folded: bool,
}

impl Family {
    fn new(explicit: Vec<Branch>, implicit: Expr) -> Family {
        Family { explicit, implicit, fixed: Vec::new(), written: false, folded: false }
    }

    /// The same family in other letters.
    fn turned(self, go: impl Fn(&Expr) -> Result<Expr>, implicit: Expr) -> Result<Family> {
        let each = |all: Vec<Branch>| all.into_iter().map(|(value, _)| Ok((go(&value)?, None))).collect::<Result<_>>();
        Ok(Family { explicit: each(self.explicit)?, fixed: each(self.fixed)?, implicit, ..Family::new(vec![], int(0)) })
    }
}

fn exact_roots(value: &Expr, v: char) -> Option<Vec<Branch>> {
    match zeros(value, v, 0)? {
        Zeros::At(roots) if roots.iter().all(|root| root.exact) => {
            Some(roots.into_iter().map(|root| (root.value, root.period)).collect())
        }
        _ => None,
    }
}

/// v from ∫ dv/h(v) = G, with C added.
fn integrated(under: &Expr, across: &Expr, v: char) -> Result<Family> {
    let whole = hidden(91);
    let (left, right, implicit) = match as_logarithm(under)? {
        Some((scale, inside)) => {
            let across = exponential(&div(across.clone(), scale)?)?;
            let implicit = mul(vec![inside.clone(), pow(across.clone(), int(-1))?])?;
            (inside, mul(vec![constant(), across])?, implicit)
        }
        None => (under.clone(), add(vec![across.clone(), constant()])?, sub(under.clone(), across.clone())?),
    };
    let mut explicit = Vec::new();
    for (value, period) in exact_roots(&sub(left, Expr::Var(whole))?, v).unwrap_or_default() {
        explicit.push((substitute(&value, whole, &right)?, period));
    }
    if let (true, Some(value)) = (explicit.is_empty(), logarithm_of(under, &right, v)) {
        explicit.push((value, None));
    }
    Ok(Family::new(explicit, implicit))
}

/// v from k·e^(m·v) = right.
fn logarithm_of(under: &Expr, right: &Expr, v: char) -> Option<Expr> {
    let (k, rest) = split_coefficient(under);
    let Expr::Pow(base, power) = rest else { return None };
    let (m, free) = linear(&power, v)?;
    if base.has(v) || !free.is_zero() || *base != Expr::Const(Constant::E) {
        return None;
    }
    let inside = expand(&mul(vec![right.clone(), Expr::Num(k.recip()?)]).ok()?).ok()?;
    div(ln(inside).ok()?, m).ok()
}

/// Which factors depend on x and which on y.
fn separated(value: &Expr, x: char, v: char) -> Option<(Expr, Expr)> {
    for form in [value.clone(), crate::algebra::factored(value).ok()?] {
        let items = match form {
            Expr::Mul(items) => items,
            other => vec![other],
        };
        // e^(x+y) is a product too.
        let mut parts = Vec::new();
        for item in items {
            match &item {
                Expr::Pow(base, power) if !base.has(x) && !base.has(v) && item.has(x) && item.has(v) => {
                    let terms = match expand(power).ok()? {
                        Expr::Add(terms) => terms,
                        other => vec![other],
                    };
                    for term in terms {
                        parts.push(pow((**base).clone(), term).ok()?);
                    }
                }
                _ => parts.push(item),
            }
        }
        if parts.iter().any(|part| part.has(x) && part.has(v)) {
            continue;
        }
        let (below, across): (Vec<Expr>, Vec<Expr>) = parts.into_iter().partition(|part| part.has(v));
        return Some((mul(across).ok()?, mul(below).ok()?));
    }
    None
}

/// k√S as √(k²S), and 1/(S/k) as k/S.
fn folded(value: &Expr) -> Result<Expr> {
    let items = match value {
        Expr::Mul(items) => items.clone(),
        other => vec![other.clone()],
    };
    let (known, rest): (Vec<Expr>, Vec<Expr>) = items.into_iter().partition(|item| !item.has_unknowns());
    let known = mul(known)?;
    if estimate(&known) < 0.0 {
        return neg(folded(&neg(value.clone())?)?);
    }
    if let [Expr::Pow(a, p), Expr::Pow(b, q)] = &rest[..] {
        // √(C − x)/(x − C) is −1/√(C − x).
        let ((root, base), n) = if **p == half() { ((a, b), q) } else { ((b, a), p) };
        let (root, base) = (expand(root)?, expand(base)?);
        let share = ratio(&root, &base).filter(|_| **n == int(-1)).ok_or(FAILED)?;
        return folded(&mul(vec![known, Expr::Num(share), pow(root, neg(half())?)?])?);
    }
    let [Expr::Pow(base, power)] = &rest[..] else { return Err(FAILED) };
    let base = expand(base)?;
    if let Some(q) = power.as_num().filter(|q| q.denominator().to_u64().is_some_and(|q| q > 1)) {
        let inside = expand(&mul(vec![pow(known.clone(), Expr::Num(q.recip().ok_or(FAILED)?))?, base])?)?;
        return pow(inside, *power.clone());
    }
    if **power == int(-1) {
        let (top, below) = cleared(&base)?;
        return mul(vec![known, Expr::Num(Rational::integer(false, below)), pow(top, int(-1))?]);
    }
    Err(FAILED)
}

fn cost_of(value: &Expr) -> usize {
    let (latex, _) = print::separate_terms(value);
    print::visible_width(&latex) + 3 * latex.matches("\\frac").count() + usize::from(latex.starts_with('-'))
}

fn neat(value: &Expr) -> Expr {
    let mut forms = vec![value.clone(), simplified(value)];
    forms.extend(expand(value));
    let more: Vec<Expr> = forms.iter().filter_map(|form| folded(form).ok()).collect();
    forms.extend(more);
    // Not where it takes bars that were not there: √(25/x² - 4) stays.
    let barred = |form: &Expr| print::latex(form).contains("\\lvert");
    let joined: Vec<Expr> = forms
        .iter()
        .filter_map(|form| joined_fractions(form).ok())
        .filter(|form| barred(value) || !barred(form))
        .collect();
    forms.extend(joined);
    forms.into_iter().min_by_key(cost_of).expect("the value itself")
}

/// One fraction wherever there are several stacked: √(-1/(-u/3 - 1)) is √3/√(u + 3).
fn joined_fractions(value: &Expr) -> Result<Expr> {
    fn single(value: &Expr) -> Result<(Expr, Expr)> {
        let (top, bottom) = together(value)?;
        let (mut top, mut bottom) = (expand(&top)?, expand(&bottom)?);
        let numbers = |value: &Expr| -> Vec<Rational> {
            match value {
                Expr::Add(items) => items.iter().map(|term| split_coefficient(term).0).collect(),
                other => vec![split_coefficient(other).0],
            }
        };
        let (above, below) = (numbers(&top), numbers(&bottom));
        // -1/(4x² - 1) is 1/(1 - 4x²), and 2u/(2u + 4) is u/(u + 2).
        if below.iter().all(Rational::is_negative) || above.iter().all(Rational::is_negative) {
            top = expand(&neg(top)?)?;
            bottom = expand(&neg(bottom)?)?;
        }
        let shared = (2..=12).rev().find(|k| {
            let k = Rational::from_i64(*k);
            above.iter().chain(&below).all(|q| q.div(&k).is_some_and(|q| q.is_integer()))
        });
        if let Some(k) = shared {
            let part = Expr::Num(Rational::fraction(1, k as u64));
            top = expand(&mul(vec![part.clone(), top])?)?;
            bottom = expand(&mul(vec![part, bottom])?)?;
        }
        Ok((top, bottom))
    }
    fn inside(value: &Expr) -> Result<Expr> {
        match value {
            Expr::Pow(base, e) if e.as_num().is_some_and(|q| !q.is_integer()) => {
                let (top, bottom) = single(&inside(base)?)?;
                // √(1/u) is 1/√u.
                if top.as_num().is_some_and(|q| !q.is_negative()) {
                    mul(vec![pow(top, (**e).clone())?, pow(bottom, neg((**e).clone())?)?])
                } else {
                    pow(div(top, bottom)?, (**e).clone())
                }
            }
            other => map(other, &mut inside),
        }
    }
    let (top, bottom) = single(&inside(value)?)?;
    div(top, bottom)
}

/// The constant stands for any number, so 2C or −C are C as well.
fn tidy(value: &Expr) -> Expr {
    if !value.has(CONSTANT) {
        return neat(value);
    }
    let scales = [(1, 1), (-1, 1), (2, 1), (-2, 1), (3, 1), (-3, 1), (1, 2), (-1, 2), (1, 3), (-1, 3), (1, 4), (4, 1)];
    let forms = scales.into_iter().filter_map(|(top, bottom)| {
        let other = mul(vec![Expr::Num(Rational::fraction(top, bottom)), constant()]).ok()?;
        Some(neat(&substitute(value, CONSTANT, &other).ok()?))
    });
    forms.min_by_key(cost_of).unwrap_or_else(|| value.clone())
}

/// F or a multiple of it, since F = C says the same.
fn cleaned(value: &Expr) -> Expr {
    let value = neat(value);
    let whole = expand(&value).and_then(|open| cleared(&open)).map(|(open, _)| open);
    let mut forms = vec![value.clone()];
    forms.extend(whole);
    let turned: Vec<Expr> = forms.iter().filter_map(|form| neg(form.clone()).ok()).collect();
    forms.extend(turned);
    forms.into_iter().min_by_key(cost_of).unwrap_or(value)
}

/// `(a, b)` with value = a·v + b, where a may be zero.
fn split_linear(value: &Expr, v: char) -> Result<(Expr, Expr)> {
    if value.has(v) { linear(value, v).ok_or(FAILED) } else { Ok((int(0), value.clone())) }
}

struct Solver {
    x: char,
    trail: Vec<Step>,
}

impl Solver {
    fn note(&mut self, rule: Rule, latex: String) {
        self.trail.push(Step { rule, latex });
    }

    fn x(&self) -> Expr {
        Expr::Var(self.x)
    }

    /// y′ = f(x, y).
    fn first(&mut self, f: &Expr, whole: &Expr) -> Result<Family> {
        let x = self.x;
        let show = |value: &Expr| print::latex(&simplified(value));
        if !f.has('y') {
            let found = integral(f, x)?;
            self.note(Rule::DirectIntegration, format!("y=\\int {}\\,d{x}", in_product(f)));
            let implicit = sub(y(), found.clone())?;
            let family = Family::new(vec![(add(vec![neat(&found), constant()])?, None)], implicit);
            return Ok(Family { written: true, ..family });
        }
        if let Some((a, b)) = linear(&expand(f).unwrap_or_else(|_| f.clone()), 'y') {
            if !a.has('y') && !b.has('y') && (b.is_zero() || b.has(x) || a.has(x)) || !a.has(x) && !b.has(x) {
                let done = self.linear_first(&simplified(&a), &simplified(&b));
                if done.is_ok() {
                    return done;
                }
            }
        }
        if let Some((across, below)) = separated(f, x, 'y') {
            let mark = self.trail.len();
            let done = (|| -> Result<_> {
                let inverse = pow(below.clone(), int(-1))?;
                self.note(
                    Rule::Separate,
                    format!("\\int {}\\,dy=\\int {}\\,d{x}", in_product(&inverse), in_product(&across)),
                );
                let (under, over) = (integral(&inverse, 'y')?, integral(&across, x)?);
                self.note(Rule::DirectIntegration, format!("{}={}+C", show(&under), show(&over)));
                integrated(&under, &over, 'y')
            })();
            if done.is_ok() {
                return done;
            }
            self.trail.truncate(mark);
        }
        type Way = fn(&mut Solver, &Expr, &Expr) -> Result<Family>;
        let ways: [Way; 5] =
            [Solver::bernoulli, Solver::exact, Solver::homogeneous, Solver::shifted, Solver::multiplied];
        for way in ways {
            let mark = self.trail.len();
            if let Ok(family) = way(self, f, whole) {
                return Ok(family);
            }
            self.trail.truncate(mark);
        }
        Err(FAILED)
    }

    /// y′ = a·y + b, by an integrating factor.
    fn linear_first(&mut self, a: &Expr, b: &Expr) -> Result<Family> {
        let x = self.x;
        let growth = exponential(&integral(a, x)?)?;
        let factor = pow(growth.clone(), int(-1))?;
        let inside =
            if b.is_zero() { int(0) } else { integral(&simplified(&mul(vec![b.clone(), factor.clone()])?), x)? };
        let show = |value: &Expr| print::latex(&simplified(value));
        let left = add(vec![Expr::Var(FIRST), neg(mul(vec![a.clone(), y()])?)?])?;
        self.note(Rule::LinearEquation, format!("{}={}", ordered(&left), show(b)));
        self.note(
            Rule::IntegratingFactor,
            format!("\\mu =e^{{\\int {}\\,d{x}}}={}", in_product(&neg(a.clone())?), show(&factor)),
        );
        self.note(
            Rule::DirectIntegration,
            format!("{}={}", show(&mul(vec![factor.clone(), y()])?), show(&add(vec![inside.clone(), constant()])?)),
        );
        let particular = mul(vec![inside.clone(), growth.clone()])?;
        let particular = neat(&expand(&particular).unwrap_or(particular));
        let particular = expand(&particular).unwrap_or(particular);
        let family = add(vec![particular, mul(vec![constant(), simplified(&growth)])?])?;
        let implicit = sub(mul(vec![factor, y()])?, inside)?;
        Ok(Family { written: true, ..Family::new(vec![(family, None)], implicit) })
    }

    /// y′ = a·y + b·yⁿ becomes linear with v = y^(1−n).
    fn bernoulli(&mut self, f: &Expr, _: &Expr) -> Result<Family> {
        let mut terms: Vec<(Rational, Vec<Expr>)> = Vec::new();
        let items = match expand(f)? {
            Expr::Add(items) => items,
            other => vec![other],
        };
        for item in items {
            let factors = match item {
                Expr::Mul(items) => items,
                other => vec![other],
            };
            let (mut power, mut rest) = (Rational::zero(), Vec::new());
            for factor in factors {
                match &factor {
                    Expr::Var('y') => power = power.add(&Rational::one()),
                    Expr::Pow(base, n) if **base == y() => power = power.add(n.as_num().ok_or(FAILED)?),
                    _ if factor.has('y') => return Err(FAILED),
                    _ => rest.push(factor),
                }
            }
            let rest = mul(rest)?;
            match terms.iter_mut().find(|(n, _)| *n == power) {
                Some((_, list)) => list.push(rest),
                None => terms.push((power, vec![rest])),
            }
        }
        let [_, _] = &terms[..] else { return Err(FAILED) };
        let first = terms.iter().position(|(n, _)| n.is_one()).ok_or(FAILED)?;
        let a = add(terms[first].1.clone())?;
        let (n, b) = (terms[1 - first].0.clone(), add(terms[1 - first].1.clone())?);
        let left = Rational::one().sub(&n);
        let scale = |value: Expr| mul(vec![Expr::Num(left.clone()), value]);
        let v = || format!("y^{{{}}}", print::latex(&Expr::Num(left.clone())));
        self.note(Rule::Bernoulli, format!("v={}", v()));
        let found = self.linear_first(&simplified(&scale(a)?), &simplified(&scale(b)?))?;
        for step in self.trail.iter_mut().rev().take(3) {
            step.latex = step.latex.replace('y', "v");
        }
        let (value, _) = &found.explicit[0];
        let power = left.recip().ok_or(FAILED)?;
        let value = pow(value.clone(), Expr::Num(power.clone()))?;
        let even = power.denominator().to_u64().is_some_and(|q| q % 2 == 0);
        let explicit = if even { vec![(value.clone(), None), (neg(value)?, None)] } else { vec![(value, None)] };
        Ok(Family::new(explicit, substitute(&found.implicit, 'y', &pow(y(), Expr::Num(left))?)?))
    }

    /// M + N·y′ = 0 with M and N the slopes of one function.
    fn potential(&mut self, m: &Expr, n: &Expr) -> Result<Family> {
        let x = self.x;
        let apart = sub(derivative(m, 'y')?, derivative(n, x)?)?;
        if !expand(&apart)?.is_zero() && !simplified(&apart).is_zero() {
            return Err(FAILED);
        }
        let start = integral(m, x)?;
        let rest = simplified(&sub(n.clone(), derivative(&start, 'y')?)?);
        let rest = if rest.has(x) { expand(&rest)? } else { rest };
        if rest.has(x) {
            return Err(FAILED);
        }
        let whole = add(vec![start, integral(&rest, 'y')?])?;
        let show = |value: &Expr| print::latex(&simplified(value));
        self.note(
            Rule::ExactEquation,
            format!(
                "\\frac{{\\partial M}}{{\\partial y}}=\\frac{{\\partial N}}{{\\partial {x}}}={}",
                show(&derivative(m, 'y')?)
            ),
        );
        self.note(
            Rule::DirectIntegration,
            format!(
                "F=\\int M\\,d{x}+\\int \\left(N-\\frac{{\\partial}}{{\\partial y}}\\int M\\,d{x}\\right)dy={}",
                show(&whole)
            ),
        );
        let explicit = exact_roots(&sub(whole.clone(), constant())?, 'y').unwrap_or_default();
        // Two branches with a root inside say less than F itself.
        let folded = explicit.len() != 1 || explicit[0].1.is_some();
        Ok(Family { folded, ..Family::new(explicit, whole) })
    }

    fn exact(&mut self, f: &Expr, whole: &Expr) -> Result<Family> {
        let (n, m) = linear(whole, FIRST).ok_or(FAILED)?;
        self.potential(&m, &n).or_else(|_| {
            let (top, bottom) = together(f)?;
            self.potential(&expand(&neg(top)?)?, &expand(&bottom)?)
        })
    }

    /// Exact after multiplying by a function of only one letter.
    fn multiplied(&mut self, _: &Expr, whole: &Expr) -> Result<Family> {
        let x = self.x;
        let (n, m) = linear(whole, FIRST).ok_or(FAILED)?;
        let apart = sub(derivative(&m, 'y')?, derivative(&n, x)?)?;
        for (over, v, other) in [(n.clone(), x, 'y'), (neg(m.clone())?, 'y', x)] {
            let rate = simplified(&div(apart.clone(), over)?);
            if rate.has(other) {
                continue;
            }
            let factor = simplified(&exponential(&integral(&rate, v)?)?);
            self.note(Rule::IntegratingFactor, format!("\\mu ={}", print::latex(&factor)));
            let times = |value: &Expr| mul(vec![value.clone(), factor.clone()]).and_then(|value| expand(&value));
            return self.potential(&times(&m)?, &times(&n)?);
        }
        Err(FAILED)
    }

    /// y′ = φ(y/x), with y = v·x.
    fn homogeneous(&mut self, f: &Expr, _: &Expr) -> Result<Family> {
        let x = self.x;
        let v = hidden(90);
        // v is free of x when the value at two places is the same.
        let inside = substitute(f, 'y', &mul(vec![Expr::Var(v), self.x()])?)?;
        let inside = simplified(&without_scale(&inside, x)?);
        if inside.has(x) {
            return Err(FAILED);
        }
        let rate = simplified(&sub(inside.clone(), Expr::Var(v))?);
        if rate.is_zero() {
            return Err(FAILED);
        }
        let inverse = pow(rate.clone(), int(-1))?;
        let written = |value: &Expr| in_product(value).replace(v, "v");
        self.note(
            Rule::Homogeneous,
            format!("y=vx,\\quad \\int {}\\,dv=\\int \\frac{{1}}{{{x}}}\\,d{x}", written(&inverse)),
        );
        let under = integral(&inverse, v)?;
        let mut family = integrated(&under, &ln(abs(self.x())?)?, v)?;
        family.fixed = exact_roots(&rate, v).unwrap_or_default();
        family.fixed.retain(|(_, period)| period.is_none());
        let implicit = substitute(&family.implicit, v, &div(y(), self.x())?)?;
        family.turned(|value| mul(vec![value.clone(), self.x()]), implicit)
    }

    /// y′ = φ(y + r·x), with u = y + r·x.
    fn shifted(&mut self, f: &Expr, _: &Expr) -> Result<Family> {
        let x = self.x;
        let u = hidden(90);
        let rate = div(derivative(f, x)?, derivative(f, 'y')?)?;
        let level = |place| Expr::Num(Rational::fraction(place, 7));
        let there = simplified(&substitute(&substitute(&rate, x, &level(5))?, 'y', &level(3))?);
        let rate = if vanishes_somewhere(&[rate.clone(), neg(there.clone())?]) { there } else { simplified(&rate) };
        if rate.has(x) || rate.has('y') || rate.is_zero() {
            return Err(FAILED);
        }
        let line = mul(vec![rate.clone(), self.x()])?;
        let inside = expand(&substitute(f, 'y', &sub(Expr::Var(u), line.clone())?)?)?;
        let inside = simplified(&inside);
        if inside.has(x) {
            return Err(FAILED);
        }
        let slope = simplified(&add(vec![inside, rate])?);
        let inverse = pow(slope.clone(), int(-1))?;
        let shown = print::latex(&add(vec![y(), line.clone()])?);
        self.note(
            Rule::Substitution,
            format!("u={shown},\\quad \\int {}\\,du=\\int d{x}", in_product(&inverse).replace(u, "u")),
        );
        let mut family = integrated(&integral(&inverse, u)?, &self.x(), u)?;
        family.fixed = exact_roots(&slope, u).unwrap_or_default();
        let implicit = substitute(&family.implicit, u, &add(vec![y(), line.clone()])?)?;
        family.turned(|value| sub(value.clone(), line.clone()), implicit)
    }

    /// A·y″ + B·y′ + D·y = g with constant coefficients, or of Euler.
    fn second(&mut self, whole: &Expr) -> Result<Expr> {
        let x = self.x;
        let (lead, rest) = linear(whole, SECOND).ok_or(FAILED)?;
        let (slope, rest) = split_linear(&rest, FIRST)?;
        let (level, free) = split_linear(&rest, 'y')?;
        if [&lead, &slope, &level, &free]
            .into_iter()
            .any(|part| [FIRST, SECOND, 'y'].iter().any(|name| part.has(*name)))
        {
            return Err(FAILED);
        }
        let over = |part: &Expr| div(part.clone(), lead.clone()).map(|value| simplified(&value));
        let (p, q, g) = (over(&slope)?, over(&level)?, over(&neg(free)?)?);
        let show = |value: &Expr| print::latex(&simplified(value));
        let one = Expr::Var(ONE);
        let two = Expr::Var(TWO);
        let euler = if p.has(x) || q.has(x) {
            let times = |part: &Expr, n: i64| {
                Ok::<_, EvaluationError>(simplified(&mul(vec![part.clone(), pow(self.x(), int(n))?])?))
            };
            let (p, q) = (times(&p, 1)?, times(&q, 2)?);
            if p.has(x) || q.has(x) {
                return if level.is_zero() { self.reduced(&slope, &lead, &g) } else { Err(FAILED) };
            }
            Some((sub(p, int(1))?, q))
        } else {
            None
        };
        let (b, c) = euler.clone().unwrap_or_else(|| (p.clone(), q.clone()));
        let r = Expr::Var('r');
        let characteristic = add(vec![pow(r.clone(), int(2))?, mul(vec![b.clone(), r])?, c.clone()])?;
        let inside = expand(&sub(pow(b.clone(), int(2))?, mul(vec![int(4), c.clone()])?)?)?;
        let middle = mul(vec![Expr::Num(Rational::fraction(-1, 2)), b.clone()])?;
        let grow = |rate: &Expr| -> Result<Expr> {
            match rate.as_num() {
                _ if euler.is_none() => exp(mul(vec![rate.clone(), self.x()])?),
                Some(q) if !q.denominator().is_even() => pow(self.x(), rate.clone()),
                _ => pow(abs(self.x())?, rate.clone()),
            }
        };
        let along = if euler.is_some() { ln(abs(self.x())?)? } else { self.x() };
        let below = match eval_sign(&inside) {
            Some(order) => order,
            None if known_positive(&inside) || is_minus_square(&neg(inside.clone())?) => Ordering::Greater,
            None if known_positive(&neg(inside.clone())?) || is_minus_square(&inside) => Ordering::Less,
            None => return Err(FAILED),
        };
        let (first, other, roots) = match below {
            Ordering::Equal => {
                let base = grow(&middle)?;
                (base.clone(), mul(vec![along, base])?, format!("r={}", show(&middle)))
            }
            Ordering::Greater => {
                let apart = without_bars(&simplified(&mul(vec![half(), sqrt(inside)?])?))?;
                let (up, down) = (add(vec![middle.clone(), apart.clone()])?, sub(middle, apart)?);
                (grow(&up)?, grow(&down)?, format!("r_{{1}}={},\\quad r_{{2}}={}", show(&up), show(&down)))
            }
            Ordering::Less => {
                let turn = simplified(&mul(vec![half(), sqrt(neg(inside)?)?])?);
                let turn = without_bars(&turn)?;
                let base = grow(&middle)?;
                let wave = |function| mul(vec![base.clone(), trig(function, mul(vec![turn.clone(), along.clone()])?)?]);
                let pair = if middle.is_zero() { String::new() } else { show(&middle) };
                let turned = if turn == int(1) { "i".to_owned() } else { format!("{}\\,i", show(&turn)) };
                (wave(Trig::Cos)?, wave(Trig::Sin)?, format!("r={pair}\\pm {turned}"))
            }
        };
        self.note(Rule::CharacteristicEquation, format!("{}=0,\\quad {roots}", print::latex(&characteristic)));
        let family = add(vec![mul(vec![one, first.clone()])?, mul(vec![two, other.clone()])?])?;
        self.note(Rule::HomogeneousSolution, format!("y_{{h}}={}", print::latex(&family)));
        if g.is_zero() {
            return Ok(family);
        }
        let particular = match euler {
            None => {
                self.undetermined(&[q.clone(), p.clone(), int(1)], &g).or_else(|_| self.varied(&first, &other, &g))?
            }
            Some(_) => self.varied(&first, &other, &g)?,
        };
        let particular = tidy(&particular);
        self.note(Rule::ParticularSolution, format!("y_{{p}}={}", print::latex(&particular)));
        add(vec![family, particular])
    }

    /// Linear with constant coefficients, when the characteristic cubic has a
    /// rational root to divide out.
    fn third(&mut self, whole: &Expr) -> Result<Expr> {
        let (lead, rest) = linear(whole, THIRD).ok_or(FAILED)?;
        let (second, rest) = split_linear(&rest, SECOND)?;
        let (slope, rest) = split_linear(&rest, FIRST)?;
        let (level, free) = split_linear(&rest, 'y')?;
        let lead = lead.as_num().ok_or(FAILED)?.clone();
        let over = |part: &Expr| -> Result<Rational> { part.as_num().ok_or(FAILED)?.div(&lead).ok_or(FAILED) };
        let (a, b, c) = (over(&second)?, over(&slope)?, over(&level)?);
        let g = simplified(&div(neg(free)?, Expr::Num(lead.clone()))?);
        if [FIRST, SECOND, THIRD, 'y'].iter().any(|name| g.has(*name)) {
            return Err(FAILED);
        }
        let number = |q: &Rational| Expr::Num(q.clone());
        let r = Expr::Var('r');
        let characteristic = add(vec![
            pow(r.clone(), int(3))?,
            mul(vec![number(&a), pow(r.clone(), int(2))?])?,
            mul(vec![number(&b), r])?,
            number(&c),
        ])?;
        let Some(Zeros::At(found)) = zeros(&characteristic, 'r', 0) else { return Err(FAILED) };
        let root = found.iter().find_map(|root| root.value.as_num().filter(|_| root.exact)).ok_or(FAILED)?.clone();
        // Divided by (r − root) the cubic leaves r² + m r + n.
        let m = a.add(&root);
        let n = b.add(&root.mul(&m));
        let inside = m.mul(&m).sub(&Rational::from_i64(4).mul(&n));
        let middle = Rational::fraction(-1, 2).mul(&m);
        let apart = simplified(&mul(vec![
            half(),
            sqrt(Expr::Num(if inside.is_negative() { inside.neg() } else { inside.clone() }))?,
        ])?);
        let grow = |rate: &Expr| exp(mul(vec![rate.clone(), self.x()])?);
        let show = |value: &Expr| print::latex(&simplified(value));
        let first = number(&root);
        let mut basis = vec![grow(&first)?];
        let mut roots = vec![show(&first)];
        // A root met again brings one more power of x.
        let again = |basis: &[Expr], rate: &Expr| -> Result<Expr> {
            let base = grow(rate)?;
            let mut power = 0;
            let mut next = base.clone();
            while basis.contains(&next) {
                power += 1;
                next = mul(vec![pow(self.x(), int(power))?, base.clone()])?;
            }
            Ok(next)
        };
        if inside.is_negative() {
            let base = grow(&number(&middle))?;
            for wave in [Trig::Cos, Trig::Sin] {
                basis.push(mul(vec![base.clone(), trig(wave, mul(vec![apart.clone(), self.x()])?)?])?);
            }
            let pair = if middle.is_zero() { String::new() } else { show(&number(&middle)) };
            let turned = if apart == int(1) { "i".to_owned() } else { format!("{}\\,i", show(&apart)) };
            roots.push(format!("{pair}\\pm {turned}"));
        } else {
            for rate in [add(vec![number(&middle), apart.clone()])?, sub(number(&middle), apart.clone())?] {
                let next = again(&basis, &rate)?;
                basis.push(next);
                roots.push(show(&rate));
            }
        }
        self.note(
            Rule::CharacteristicEquation,
            format!("{}=0,\\quad r={}", print::latex(&characteristic), roots.join(",\\;")),
        );
        let terms = [ONE, TWO, THREE].into_iter().zip(&basis);
        let family = add(terms.map(|(name, one)| mul(vec![Expr::Var(name), one.clone()])).collect::<Result<_>>()?)?;
        self.note(Rule::HomogeneousSolution, format!("y_{{h}}={}", print::latex(&family)));
        if g.is_zero() {
            return Ok(family);
        }
        let particular = tidy(&self.undetermined(&[number(&c), number(&b), number(&a), int(1)], &g)?);
        self.note(Rule::ParticularSolution, format!("y_{{p}}={}", print::latex(&particular)));
        add(vec![family, particular])
    }

    /// Without y, y″ + p·y′ = g is of first order in y′.
    fn reduced(&mut self, slope: &Expr, lead: &Expr, g: &Expr) -> Result<Expr> {
        let x = self.x;
        let a = simplified(&neg(div(slope.clone(), lead.clone())?)?);
        self.note(Rule::Substitution, "u=y',\\quad u'=y''".into());
        let mark = self.trail.len();
        let found = self.linear_first(&a, g)?;
        for step in &mut self.trail[mark..] {
            step.latex = step.latex.replace('y', "u");
        }
        let found = substitute(&found.explicit[0].0, CONSTANT, &Expr::Var(ONE))?;
        add(vec![integral(&expand(&found)?, x)?, Expr::Var(TWO)])
    }

    /// A combination of g, its derivatives and their products by x.
    /// The coefficients go from that of y to that of the highest derivative.
    fn undetermined(&self, coefficients: &[Expr], g: &Expr) -> Result<Expr> {
        let x = self.x;
        if coefficients.iter().any(|one| one.as_num().is_none()) {
            return Err(FAILED);
        }
        let split = |value: &Expr| -> Result<Vec<(Rational, Expr)>> {
            Ok(match expand(value)? {
                value if value.is_zero() => Vec::new(),
                Expr::Add(items) => items.iter().map(split_coefficient).collect(),
                other => vec![split_coefficient(&other)],
            })
        };
        // sin²x as (1 − cos 2x)/2, whose derivatives stay few.
        let terms = split(g)?.into_iter().map(|(c, shape)| {
            let plain = harmonics(&shape, x).map_or(Ok(shape), |found| derivative(&found, x))?;
            mul(vec![Expr::Num(c), plain])
        });
        let target = split(&add(terms.collect::<Result<_>>()?)?)?;
        let mut shapes: Vec<Expr> = target.iter().map(|(_, shape)| shape.clone()).collect();
        let mut next = 0;
        while next < shapes.len() {
            for (_, shape) in split(&derivative(&shapes[next], x)?)? {
                if !shapes.contains(&shape) {
                    shapes.push(shape);
                }
            }
            next += 1;
            if shapes.len() > MAX_ANSATZ {
                return Err(FAILED);
            }
        }
        let mut all = shapes.clone();
        for power in 1..coefficients.len() as i64 {
            for shape in &shapes {
                let raised = split_coefficient(&expand(&mul(vec![shape.clone(), pow(self.x(), int(power))?])?)?).1;
                if !all.contains(&raised) {
                    all.push(raised);
                }
            }
        }
        // The smallest number of shapes that works comes first.
        for count in [shapes.len(), all.len()] {
            let used = &all[..count];
            let images = used.iter().map(|shape| {
                let mut derived = shape.clone();
                let mut sum = Vec::new();
                for (order, coefficient) in coefficients.iter().enumerate() {
                    if order > 0 {
                        derived = derivative(&derived, x)?;
                    }
                    sum.push(mul(vec![coefficient.clone(), derived.clone()])?);
                }
                split(&add(sum)?)
            });
            let images: Vec<Vec<(Rational, Expr)>> = images.collect::<Result<_>>()?;
            let mut rows: Vec<Expr> = target.iter().map(|(_, shape)| shape.clone()).collect();
            for (_, shape) in images.iter().flatten() {
                if !rows.contains(shape) {
                    rows.push(shape.clone());
                }
            }
            let at = |terms: &[(Rational, Expr)], shape: &Expr| {
                terms.iter().filter(|(_, other)| other == shape).fold(Rational::zero(), |sum, (c, _)| sum.add(c))
            };
            let table = rows.iter().map(|shape| {
                images.iter().map(|terms| at(terms, shape)).chain([at(&target, shape)]).collect::<Vec<_>>()
            });
            if let Some(found) = any_solution(table.collect(), count) {
                let terms = found.into_iter().zip(used).map(|(c, shape)| mul(vec![Expr::Num(c), shape.clone()]));
                return add(terms.collect::<Result<_>>()?);
            }
        }
        Err(FAILED)
    }

    /// Variation of parameters.
    fn varied(&self, first: &Expr, other: &Expr, g: &Expr) -> Result<Expr> {
        let x = self.x;
        let crossed =
            sub(mul(vec![first.clone(), derivative(other, x)?])?, mul(vec![other.clone(), derivative(first, x)?])?)?;
        let crossed = simplified(&expand(&crossed)?);
        let share = |basis: &Expr| -> Result<Expr> {
            let inside = simplified(&div(mul(vec![basis.clone(), g.clone()])?, crossed.clone())?);
            integral(&inside, x)
        };
        let found = sub(mul(vec![other.clone(), share(first)?])?, mul(vec![first.clone(), share(other)?])?)?;
        Ok(expand(&found).unwrap_or(found))
    }
}

/// One solution of a system that may have many or more equations than unknowns.
fn any_solution(mut rows: Vec<Vec<Rational>>, count: usize) -> Option<Vec<Rational>> {
    let mut pivots = Vec::new();
    for column in 0..count {
        let done = pivots.len();
        let Some(pivot) = (done..rows.len()).find(|r| !rows[*r][column].is_zero()) else { continue };
        rows.swap(done, pivot);
        let inverse = rows[done][column].recip()?;
        rows[done].iter_mut().for_each(|value| *value = value.mul(&inverse));
        let lead = rows[done].clone();
        for (index, row) in rows.iter_mut().enumerate() {
            if index != done && !row[column].is_zero() {
                let factor = row[column].clone();
                row.iter_mut().zip(&lead).for_each(|(value, above)| *value = value.sub(&above.mul(&factor)));
            }
        }
        pivots.push(column);
    }
    if rows[pivots.len()..].iter().any(|row| !row[count].is_zero()) {
        return None;
    }
    let mut found = vec![Rational::zero(); count];
    for (row, column) in pivots.into_iter().enumerate() {
        found[column] = rows[row][count].clone();
    }
    Some(found)
}

fn eval_sign(value: &Expr) -> Option<Ordering> {
    if value.has_unknowns() { None } else { eval::sign(value).ok()? }
}

/// −4w², whose letters are taken as different from zero.
fn is_minus_square(value: &Expr) -> bool {
    let (c, rest) = split_coefficient(value);
    let items = match rest {
        Expr::Mul(items) => items,
        other => vec![other],
    };
    let even = |item: &Expr| matches!(item, Expr::Pow(_, n) if n.as_num().is_some_and(|n| n.is_integer() && n.numerator().is_even()));
    c.is_negative() && items.iter().all(|item| even(item) || known_positive(item))
}

/// A factor of an integral, with brackets when it is a sum.
fn in_product(value: &Expr) -> String {
    let value = simplified(value);
    let shown = print::latex(&value);
    if matches!(value, Expr::Add(_)) { crate::syntax::bracketed(&shown, crate::syntax::Bracket::Round) } else { shown }
}

/// y″ + 2y′ + y, with the highest derivative first.
fn ordered(value: &Expr) -> String {
    let Expr::Add(items) = value else { return print::latex(value) };
    let order = |item: &Expr| [THIRD, SECOND, FIRST, 'y'].iter().position(|name| item.has(*name)).unwrap_or(4);
    let mut items = items.clone();
    items.sort_by_key(order);
    let mut out = String::new();
    for item in items {
        let shown = print::latex(&item);
        if !out.is_empty() && !shown.starts_with('-') {
            out.push('+');
        }
        out.push_str(&shown);
    }
    out
}

/// f with x = 1, when f does not depend on x.
fn without_scale(f: &Expr, x: char) -> Result<Expr> {
    let v = hidden(90);
    let at = |place: f64, value: f64| {
        let put = |f: Expr, name, number: f64| substitute(&f, name, &Expr::Num(crate::answer::decimal_of(number)));
        put(f.clone(), x, place).and_then(|f| put(f, v, value)).map(|f| estimate(&f)).unwrap_or(f64::NAN)
    };
    let mut seen = 0;
    for value in [0.37, 1.21, -0.83, 2.6, -1.9] {
        let (a, b) = (at(1.0, value), at(2.3, value));
        if a.is_nan() && b.is_nan() {
            continue;
        }
        if (a - b).abs() > 1e-9 * a.abs().max(1.0) || a.is_nan() != b.is_nan() {
            return Err(FAILED);
        }
        seen += 1;
    }
    if seen == 0 { Err(FAILED) } else { substitute(f, x, &int(1)) }
}

const SAMPLES: [f64; 9] = [0.31, 0.74, 1.13, 1.9, 2.7, -0.41, -1.3, 3.6, 0.09];

/// Puts numbers for every letter that is left.
fn at_numbers(value: &Expr, names: &[char], shift: usize) -> f64 {
    let mut value = value.clone();
    for (i, name) in names.iter().copied().enumerate() {
        // A constant may need to be large for its branch to hold.
        let scale = if shift < SAMPLES.len() { 1.0 } else { 7.0 };
        let number = Expr::Num(crate::answer::decimal_of(scale * SAMPLES[(shift + i * 4 + i) % SAMPLES.len()]));
        value = match substitute(&value, name, &number) {
            Ok(value) => value,
            Err(_) => return f64::NAN,
        };
    }
    estimate(&value)
}

fn letters(parts: &[Expr]) -> Vec<char> {
    let mut names: Vec<char> = parts.iter().flat_map(unknowns).collect();
    names.sort();
    names.dedup();
    names
}

/// Whether the sum is zero there, or nothing when it has no value.
fn vanishes_at(parts: &[Expr], names: &[char], shift: usize) -> Option<bool> {
    let values: Vec<f64> = parts.iter().map(|part| at_numbers(part, names, shift)).collect();
    let size = values.iter().fold(1.0f64, |size, v| size.max(v.abs()));
    let total: f64 = values.iter().sum();
    total.is_finite().then(|| total.abs() < 1e-9 * size)
}

fn vanishes_somewhere(parts: &[Expr]) -> bool {
    let names = letters(parts);
    (0..SAMPLES.len()).filter(|shift| vanishes_at(parts, &names, *shift) == Some(true)).count() >= 2
}

fn put(value: &Expr, name: char, number: f64) -> Expr {
    let number = Expr::Num(crate::answer::decimal_of(number));
    substitute(value, name, &number).unwrap_or(Expr::Var(name))
}

/// At every x some constant must do. A branch may hold for some of them only,
/// as (x + C)²/4 for y′ = √y.
fn vanishes_along(parts: &[Expr], x: char) -> bool {
    let mut seen = 0;
    for place in SAMPLES {
        let there: Vec<Expr> = parts.iter().map(|part| put(part, x, place)).collect();
        let names = letters(&there);
        if names.contains(&x) {
            continue;
        }
        let mut tried = (0..2 * SAMPLES.len()).filter_map(|shift| vanishes_at(&there, &names, shift)).peekable();
        if tried.peek().is_none() {
            continue;
        }
        if !tried.any(|holds| holds) {
            return false;
        }
        seen += 1;
    }
    seen >= 2
}

/// What is left of the equation with y in it, term by term.
fn remains(whole: &Expr, x: char, value: &Expr) -> Result<Vec<Expr>> {
    let slope = derivative(value, x)?;
    let mut put = substitute(whole, 'y', value)?;
    if whole.has(SECOND) || whole.has(THIRD) {
        let bend = derivative(&slope, x)?;
        if whole.has(THIRD) {
            put = substitute(&put, THIRD, &derivative(&bend, x)?)?;
        }
        put = substitute(&put, SECOND, &bend)?;
    }
    put = substitute(&put, FIRST, &slope)?;
    Ok(if let Expr::Add(items) = put { items } else { vec![put] })
}

fn checks(whole: &Expr, x: char, value: &Expr) -> bool {
    remains(whole, x, value).is_ok_and(|parts| vanishes_along(&parts, x))
}

fn checks_implicit(whole: &Expr, x: char, value: &Expr) -> Result<bool> {
    let (n, m) = linear(whole, FIRST).ok_or(FAILED)?;
    let across = mul(vec![derivative(value, x)?, n])?;
    let up = mul(vec![neg(derivative(value, 'y')?)?, m])?;
    Ok(vanishes_somewhere(&[across, up]))
}

/// Whether two values are the same at every sample.
fn same(a: &Expr, b: &Expr) -> bool {
    let Ok(turned) = neg(b.clone()) else { return false };
    let parts = [a.clone(), turned];
    let names = letters(&parts);
    let tried: Vec<bool> = (0..SAMPLES.len()).filter_map(|shift| vanishes_at(&parts, &names, shift)).collect();
    a == b || tried.len() >= 2 && tried.iter().all(|holds| *holds)
}

/// The constants y = c that solve the equation.
fn constants(whole: &Expr, x: char) -> Vec<Branch> {
    let flat = substitute(whole, FIRST, &int(0)).map(|flat| simplified(&flat));
    let Ok(flat) = flat.and_then(|flat| together(&flat)).map(|(top, _)| top) else { return Vec::new() };
    let below = match separated(&flat, x, 'y') {
        Some((_, below)) => below,
        None => flat,
    };
    let solves = |value: &Expr| {
        let there = substitute(whole, FIRST, &int(0)).and_then(|flat| substitute(&flat, 'y', value));
        there.is_ok_and(|there| there.is_zero() || simplified(&there).is_zero())
    };
    let mut found = exact_roots(&below, 'y').unwrap_or_default();
    found.retain(|(value, _)| !value.has(x) && solves(value));
    if found.is_empty() && solves(&int(0)) {
        found.push((int(0), None));
    }
    found
}

/// Whether a constant of the family gives that solution.
fn covered(family: &[Branch], (value, _): &Branch) -> bool {
    family.iter().any(|(member, _)| substitute(member, CONSTANT, &int(0)).is_ok_and(|member| same(&member, value)))
}

/// One equation y′ = f and what solves it.
struct Piece {
    whole: Expr,
    slope: Expr,
    family: Family,
}

impl Piece {
    fn general(&self, x: char) -> Result<Vec<Solution>> {
        let family = &self.family;
        let short = |(value, _): &&Branch| value.size() < MAX_EXPLICIT;
        let mut found = Vec::new();
        if !family.folded && family.explicit.iter().all(|branch| short(&branch)) {
            for (value, period) in family.explicit.iter().filter(|(value, _)| checks(&self.whole, x, value)) {
                let value = if family.written { value.clone() } else { tidy(value) };
                found.push(match period {
                    Some(period) => Solution::Periodic(value, period.clone()),
                    None => Solution::Explicit(value),
                });
            }
        }
        if found.is_empty() {
            let other = cleaned(&family.implicit);
            if !checks_implicit(&sub(Expr::Var(FIRST), self.slope.clone())?, x, &other)? {
                return Err(FAILED);
            }
            found.push(Solution::Implicit(other));
        }
        Ok(found)
    }

    fn fixed(&self, x: char) -> Vec<Branch> {
        let mut found = constants(&self.whole, x);
        found.extend(self.family.fixed.iter().filter(|(value, _)| checks(&self.whole, x, value)).cloned());
        let mut kept: Vec<Branch> = Vec::new();
        for branch in found {
            if !covered(&self.family.explicit, &branch) && !kept.iter().any(|(value, _)| same(value, &branch.0)) {
                kept.push(branch);
            }
        }
        kept
    }

    /// The solutions that pass through a point.
    fn through(&self, x: char, place: &Expr, level: &Expr) -> Vec<Solution> {
        let at = |value: &Expr| -> Option<Expr> {
            substitute(value, x, place)
                .ok()
                .filter(|there| there.has_unknowns() || estimate(there).is_finite())
                .or_else(|| match limit(value, x, &Point::At(place.clone())) {
                    Ok(Limit::Value(there)) => Some(there),
                    _ => None,
                })
        };
        let start = substitute(&self.family.implicit, 'y', level).ok().and_then(|value| at(&value));
        let start = start.map(|value| simplified(&value));
        let mut members = Vec::new();
        if let Some(start) = &start {
            for (value, period) in &self.family.explicit {
                members.extend(substitute(value, CONSTANT, start).ok().map(|value| (value, period.clone())));
            }
        }
        members.extend(self.fixed(x));
        members.push((level.clone(), None));
        let mut found: Vec<Expr> = Vec::new();
        for (value, period) in members {
            let Some(there) = at(&value) else { continue };
            let Ok(apart) = sub(level.clone(), there) else { continue };
            let turns = period.as_ref().map_or(0.0, |period| (estimate(&apart) / estimate(period)).round());
            let moved = match period {
                Some(period) if turns != 0.0 => mul(vec![int(turns as i64), period])
                    .and_then(|turns| Ok((add(vec![value, turns.clone()])?, sub(apart, turns)?))),
                _ => Ok((value, apart)),
            };
            let Ok((value, apart)) = moved else { continue };
            let meets = simplified(&apart).is_zero() || estimate(&apart).abs() < 1e-9;
            if meets && self.holds_beside(x, place, &value) && !found.iter().any(|other| same(other, &value)) {
                found.push(tidy(&value));
            }
        }
        if !found.is_empty() {
            return found.into_iter().map(Solution::Explicit).collect();
        }
        // F(x, y) = F(x₀, y₀) gives y near the point when F changes with y there.
        let rises = derivative(&self.family.implicit, 'y')
            .and_then(|slope| substitute(&substitute(&slope, x, place)?, 'y', level))
            .is_ok_and(|slope| estimate(&slope).is_finite() && estimate(&slope).abs() > 1e-9);
        match (start, linear(&sub(Expr::Var(FIRST), self.slope.clone()).unwrap_or(int(0)), FIRST)) {
            (Some(start), Some(_)) if rises => {
                sub(self.family.implicit.clone(), start).map(|value| Solution::Implicit(cleaned(&value))).ok()
            }
            _ => None,
        }
        .into_iter()
        .collect()
    }

    /// Whether the equation holds just before or just after a point.
    fn holds_beside(&self, x: char, place: &Expr, value: &Expr) -> bool {
        let Ok(parts) = remains(&self.whole, x, value) else { return false };
        let near = estimate(place);
        let mut names = letters(&parts);
        names.retain(|name| *name != x);
        [1.0, -1.0].iter().any(|side| {
            [1e-3, 4e-3].iter().all(|gap| {
                let there: Vec<Expr> = parts.iter().map(|part| put(part, x, near + side * gap)).collect();
                vanishes_at(&there, &names, 0) == Some(true)
            })
        })
    }

    /// Whether the slope has a value around a point, so that some solution passes.
    fn is_tame(&self, x: char, place: &Expr, level: &Expr) -> bool {
        let Ok(slope) = substitute(&self.slope, 'y', level) else { return false };
        let near = estimate(place);
        let names: Vec<char> = letters(std::slice::from_ref(&slope)).into_iter().filter(|name| *name != x).collect();
        [1e-6, -1e-6].iter().any(|gap| at_numbers(&put(&slope, x, near + gap), &names, 0).abs() < 1e4)
    }
}

/// C₁ and C₂ from two conditions, or what they leave of the family.
fn both_constants(family: &Expr, x: char, conditions: &[(Expr, usize, Expr)]) -> Result<Option<Expr>> {
    let mut rows = Vec::new();
    for (place, order, value) in conditions {
        let there = if *order == 1 { derivative(family, x)? } else { family.clone() };
        let there = expand(&substitute(&there, x, place)?)?;
        let (a, rest) = split_linear(&there, ONE)?;
        let (b, rest) = split_linear(&rest, TWO)?;
        rows.push((a, b, sub(value.clone(), rest)?));
    }
    let [(a, b, p), (c, d, q)] = &rows[..] else { return Err(FAILED) };
    let cross = |a: &Expr, d: &Expr, b: &Expr, c: &Expr| {
        sub(mul(vec![a.clone(), d.clone()])?, mul(vec![b.clone(), c.clone()])?).map(|value| simplified(&value))
    };
    let zero = |value: &Expr| value.is_zero() || !value.has_unknowns() && eval::vanishes(value) == Some(true);
    let whole = cross(a, d, b, c)?;
    let put = |one: &Expr, two: &Expr| substitute(&substitute(family, ONE, one)?, TWO, two);
    if !zero(&whole) {
        let one = simplified(&div(cross(p, d, b, q)?, whole.clone())?);
        let two = simplified(&div(cross(a, q, p, c)?, whole)?);
        return Ok(Some(tidy(&put(&one, &two)?)));
    }
    let empty = |(a, b, p): &(Expr, Expr, Expr)| zero(a) && zero(b) && !zero(p);
    if rows.iter().any(empty) || !zero(&cross(p, d, b, q)?) || !zero(&cross(a, q, p, c)?) {
        return Ok(None);
    }
    // Both ask for the same, so one constant stays.
    let Some((a, b, p)) = rows.iter().find(|(a, b, _)| !(zero(a) && zero(b))) else {
        return Ok(Some(family.clone()));
    };
    let left = |by: &Expr, other: &Expr| div(sub(p.clone(), mul(vec![other.clone(), constant()])?)?, by.clone());
    let found = if zero(a) { put(&constant(), &left(b, a)?) } else { put(&left(a, b)?, &constant()) }?;
    Ok(Some(tidy(&expand(&found).unwrap_or(found))))
}

/// C₁, C₂ and C₃ from three conditions, by Cramer's rule.
fn three_constants(family: &Expr, x: char, conditions: &[(Expr, usize, Expr)]) -> Result<Vec<Expr>> {
    let mut rows = Vec::new();
    for (place, order, value) in conditions {
        let mut there = family.clone();
        for _ in 0..*order {
            there = derivative(&there, x)?;
        }
        let there = expand(&substitute(&there, x, place)?)?;
        let (a, rest) = split_linear(&there, ONE)?;
        let (b, rest) = split_linear(&rest, TWO)?;
        let (c, rest) = split_linear(&rest, THREE)?;
        rows.push([a, b, c, sub(value.clone(), rest)?]);
    }
    let determinant = |columns: [usize; 3]| -> Result<Expr> {
        let mut terms = Vec::new();
        for (order, sign) in
            [([0, 1, 2], 1), ([1, 2, 0], 1), ([2, 0, 1], 1), ([0, 2, 1], -1), ([2, 1, 0], -1), ([1, 0, 2], -1)]
        {
            let factors = (0..3).map(|row| rows[row][columns[order[row]]].clone());
            terms.push(mul([int(sign)].into_iter().chain(factors).collect())?);
        }
        Ok(simplified(&expand(&add(terms)?)?))
    };
    let whole = determinant([0, 1, 2])?;
    if whole.is_zero() {
        return Err(FAILED);
    }
    let mut found = family.clone();
    for (name, columns) in [(ONE, [3, 1, 2]), (TWO, [0, 3, 2]), (THREE, [0, 1, 3])] {
        let constant = simplified(&div(determinant(columns)?, whole.clone())?);
        found = substitute(&found, name, &constant)?;
    }
    Ok(vec![tidy(&expand(&found).unwrap_or(found))])
}

pub struct Solved {
    pub solutions: Vec<Solution>,
    pub trail: Vec<Step>,
    /// Whether the conditions left no constant.
    settled: bool,
}

pub fn solve(node: &Node, degrees: bool) -> Result<Solved> {
    let problem = Problem::read(node, degrees)?;
    let x = problem.x;
    let mut solver = Solver { x, trail: Vec::new() };
    if problem.order > 1 {
        let family = match problem.order {
            2 => solver.second(&problem.whole)?,
            _ => solver.third(&problem.whole)?,
        };
        let family = Solution::Explicit(family);
        let Solution::Explicit(value) = &family else { return Err(FAILED) };
        if !checks(&problem.whole, x, value) {
            return Err(FAILED);
        }
        solver.note(Rule::GeneralSolution, format!("y={}", print::separate_terms(value).0));
        if problem.conditions.is_empty() {
            return Ok(Solved { solutions: vec![family], trail: solver.trail, settled: false });
        }
        let solutions = match problem.order {
            2 => both_constants(value, x, &problem.conditions)?.into_iter().collect(),
            _ => three_constants(value, x, &problem.conditions)?,
        };
        let solutions: Vec<Solution> = solutions.into_iter().map(Solution::Explicit).collect();
        solver.note(Rule::InitialConditions, written(&solutions, true).0.join(",\\;"));
        let settled = !solutions.iter().any(|one| matches!(one, Solution::Explicit(value) if has_constant(value)));
        return Ok(Solved { solutions, trail: solver.trail, settled });
    }
    let slopes = match slope_of(&problem.whole) {
        Ok((n, m)) => vec![simplified(&neg(div(m, n)?)?)],
        // (y′)² = y has two slopes at each point.
        Err(_) => match zeros(&problem.whole, FIRST, 0) {
            Some(Zeros::At(roots)) if roots.iter().all(|root| root.exact && root.period.is_none()) => {
                roots.into_iter().map(|root| root.value).collect()
            }
            _ => return Err(FAILED),
        },
    };
    let mut pieces = Vec::new();
    for slope in slopes {
        let whole = if pieces.is_empty() && slope_of(&problem.whole).is_ok() {
            problem.whole.clone()
        } else {
            sub(Expr::Var(FIRST), slope.clone())?
        };
        let family = solver.first(&slope, &whole)?;
        pieces.push(Piece { whole, slope, family });
    }
    let mut solutions: Vec<Solution> = Vec::new();
    let mut fixed: Vec<Solution> = Vec::new();
    for piece in &pieces {
        for solution in piece.general(x)? {
            // C and −C give the same family.
            let known = solutions.iter().any(|other| match (other, &solution) {
                (Solution::Explicit(a), Solution::Explicit(b)) => {
                    let turned = neg(constant()).and_then(|turned| substitute(b, CONSTANT, &turned));
                    same(a, b) || turned.is_ok_and(|b| same(a, &b))
                }
                (a, b) => a == b,
            });
            if !known {
                solutions.push(solution);
            }
        }
        for (value, period) in piece.fixed(x) {
            let value = neat(&value);
            let solution = match period {
                Some(period) => Solution::Periodic(value, period),
                None => Solution::Explicit(value),
            };
            if !fixed.contains(&solution) {
                fixed.push(solution);
            }
        }
    }
    if !fixed.is_empty() {
        solver.note(Rule::ConstantSolutions, written(&fixed, false).0.join(",\\;"));
    }
    solutions.extend(fixed);
    solver.note(Rule::GeneralSolution, written(&solutions, false).0.join(",\\;"));
    let [(place, _, level)] = &problem.conditions[..] else {
        return Ok(Solved { solutions, trail: solver.trail, settled: false });
    };
    let mut solutions: Vec<Solution> = Vec::new();
    for solution in pieces.iter().flat_map(|piece| piece.through(x, place, level)) {
        let known = solutions.iter().any(|other| match (other, &solution) {
            (Solution::Explicit(a), Solution::Explicit(b)) => same(a, b),
            (a, b) => a == b,
        });
        if !known {
            solutions.push(solution);
        }
    }
    if solutions.is_empty() && pieces.iter().any(|piece| piece.is_tame(x, place, level)) {
        return Err(FAILED);
    }
    solver.note(Rule::InitialConditions, written(&solutions, true).0.join(",\\;"));
    Ok(Solved { solutions, trail: solver.trail, settled: true })
}

fn has_constant(value: &Expr) -> bool {
    [CONSTANT, ONE, TWO, THREE].iter().any(|name| value.has(*name))
}

fn slope_of(whole: &Expr) -> Result<(Expr, Expr)> {
    if let Some(found) = linear(whole, FIRST) {
        return Ok(found);
    }
    let (top, _) = together(whole)?;
    let parts = coefficients(&top, FIRST).ok_or(FAILED)?;
    let [m, n] = &parts[..] else { return Err(FAILED) };
    Ok((n.clone(), m.clone()))
}

fn written(solutions: &[Solution], settled: bool) -> (Vec<String>, Vec<String>) {
    if solutions.is_empty() {
        return (vec!["y\\in\\varnothing".into()], vec!["y∈∅".into()]);
    }
    let each = |solution: &Solution| match solution {
        Solution::Explicit(value) => {
            let (latex, text) = print::separate_terms(value);
            (format!("y={latex}"), format!("y={text}"))
        }
        Solution::Periodic(value, period) => {
            let step = mul(vec![period.clone(), Expr::Var('n')]).unwrap_or_else(|_| period.clone());
            let ((latex, text), step) = (print::separate_terms(value), (print::latex(&step), print::text(&step)));
            let line = |value: &str, step: &str| if value == "0" { step.to_owned() } else { format!("{value}+{step}") };
            (format!("y={}", line(&latex, &step.0)), format!("y={}", line(&text, &step.1)))
        }
        Solution::Implicit(value) => {
            let right = if settled { "0" } else { "C" };
            (format!("{}={right}", print::latex(value)), format!("{}={right}", print::text(value)))
        }
    };
    solutions.iter().map(each).unzip()
}

/// The working, step by step.
pub fn trail(node: &Node, degrees: bool) -> Result<Vec<Step>> {
    Ok(if couple::is_couple(node) { couple::solve(node, degrees)?.trail } else { solve(node, degrees)?.trail })
}

pub fn build(node: &Node, degrees: bool) -> Result<Calculation> {
    if couple::is_couple(node) {
        return couple::build(node, degrees);
    }
    let solved = solve(node, degrees)?;
    if solved.solutions.is_empty() {
        return Ok(result("y\\in\\varnothing".into(), "y∈∅".into(), String::new(), true, Notice::NoSolution));
    }
    let (mut latex, mut text) = written(&solved.solutions, solved.settled);
    if solved.solutions.iter().any(|solution| matches!(solution, Solution::Periodic(..))) {
        latex.push("{\\scriptsize n\\in\\mathbb{Z}}".into());
        text.push("n∈ℤ".into());
    }
    let again = match &solved.solutions[..] {
        [Solution::Explicit(value)] if solved.settled => print::text(value),
        _ => String::new(),
    };
    Ok(result(lines(&latex, 'l'), text.join("; "), again, true, Notice::None))
}
