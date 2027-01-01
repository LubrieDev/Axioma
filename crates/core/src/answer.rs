// SPDX-License-Identifier: GPL-3.0-only
//! Results that are not a single number: expressions in an unknown,
//! solutions, intervals and infinities, written for the display.

use crate::algebra::{Cross, cross, div, simplified, substitute};
use crate::chance;
use crate::complex;
use crate::conic;
use crate::eval;
use crate::expr::{self, Expr, mul};
use crate::format::Decimal;
use crate::inference;
use crate::matrix::{self, Worked, is_matrix};
use crate::num::Rational;
use crate::ode;
use crate::operate::{self, Outcome};
use crate::piecewise;
use crate::real::{Real, estimate};
use crate::solve::{self, Condition, Equation, Interval, Root, Special, Stretches, Tried, Zeros};
use crate::stats;
use crate::syntax::{self, Node, Operation, Relation};
use crate::triangle;
use crate::{AngleUnit, Calculation, EvaluationError, Notice, Options, ResultFormat, presentable, print};

type Result<T> = std::result::Result<T, EvaluationError>;

/// Digits worth showing of a double-precision result.
const DOUBLE_DIGITS: usize = 10;
const SOLUTION_DIGITS: usize = 15;
const MAX_ROOTS: usize = 12;

/// Whether the result needs this module rather than a plain evaluation.
pub fn applies(node: &Node) -> bool {
    match node {
        Node::Variable(_)
        | Node::Imaginary
        | Node::Infinity
        | Node::Matrix { .. }
        | Node::Call { .. }
        | Node::Compare(..)
        | Node::Chain(..)
        | Node::System(_) => true,
        _ => node.children().into_iter().any(applies),
    }
}

pub struct Writer {
    pub options: Options,
}

impl Writer {
    pub fn degrees(&self) -> bool {
        self.options.angle == AngleUnit::Degrees
    }

    /// The same settings with decimals instead of exact forms.
    pub fn numerical(&self) -> Writer {
        Writer { options: Options { format: ResultFormat::Numerical, ..self.options } }
    }

    pub fn text(&self, value: &Expr) -> Result<String> {
        Ok(match self.options.angle {
            AngleUnit::Radians => print::text(value),
            AngleUnit::Degrees => print::text(&expr::in_degrees(value)?),
        })
    }

    pub fn latex(&self, value: &Expr) -> Result<String> {
        Ok(match self.options.angle {
            // Letters inside sin(…) stand for degrees, so they show as typed.
            AngleUnit::Degrees if value.has_unknowns() => print::latex(&expr::in_degrees(value)?),
            _ => print::latex(value),
        })
    }

    pub fn decimal(&self, value: &Expr, digits: usize) -> Result<Decimal> {
        Ok(eval::approximate(value)?.shown_with(digits.min(self.options.digits)).display)
    }

    /// LaTeX, text and whether what is shown is the exact value.
    pub fn value(&self, value: &Expr, exact: bool) -> Result<(String, String, bool)> {
        let wanted = self.options.format == ResultFormat::Exact;
        if value.has_unknowns() || exact && wanted && short(value) {
            return Ok((self.latex(value)?, self.text(value)?, true));
        }
        let shown = self.decimal(value, SOLUTION_DIGITS)?;
        let whole = exact && value.as_num().is_some_and(|q| shown.to_rational() == *q);
        Ok((shown.latex(), shown.text(), whole))
    }

    pub fn named(&self, name: char, value: &Expr, exact: bool) -> Result<(String, String)> {
        let (latex, text, whole) = self.value(value, exact)?;
        let sign = if whole { "=" } else { "\\approx " };
        Ok((format!("{name}{sign}{latex}"), format!("{name}{}{text}", if whole { "=" } else { "≈" })))
    }

    fn root(&self, name: char, root: &Root, letter: char) -> Result<(String, String)> {
        let Some(period) = &root.period else { return self.named(name, &root.value, root.exact) };
        let (latex, text, exact) = self.family(root, period, letter)?;
        let (sign, mark) = if exact { ("=", "=") } else { ("\\approx ", "≈") };
        Ok((format!("{name}{sign}{latex}"), format!("{name}{mark}{text}")))
    }

    /// The value in decimals unless its exact form is short.
    pub fn numerical_unless_short(&self, value: &Expr) -> Result<(String, String, bool)> {
        if value.as_num().is_some_and(|q| q.digits() < 8) {
            self.value(value, true)
        } else {
            self.numerical().value(value, true)
        }
    }

    /// `value + period·n`, and whether it is exact.
    fn family(&self, root: &Root, period: &Expr, letter: char) -> Result<(String, String, bool)> {
        if self.options.format == ResultFormat::Exact && root.exact && short(&root.value) {
            let step = mul(vec![period.clone(), Expr::Var(letter)])?;
            let family = if root.value.is_zero() { step } else { Expr::Add(vec![root.value.clone(), step]) };
            // The first root reads better before the turns: π/6 + 2πn.
            let (latex, text) = match &family {
                Expr::Add(items) => (
                    format!("{}+{}", print::latex(&items[0]), print::latex(&items[1])),
                    format!("{}+{}", print::text(&items[0]), print::text(&items[1])),
                ),
                other => (print::latex(other), print::text(other)),
            };
            return Ok((latex, text, true));
        }
        let (first, step) = (self.decimal(&root.value, 12)?, self.decimal(period, 12)?);
        let latex = format!("{}+{}\\,{letter}", first.latex(), step.latex());
        Ok((latex, format!("{}+{}{letter}", first.text(), step.text()), false))
    }
}

/// Exact forms short enough to read, logarithms and angles included.
pub fn short(value: &Expr) -> bool {
    presentable(value) || print::visible_width(&print::latex(value)) <= 24 && !matches!(value, Expr::Num(_))
}

pub fn lines(items: &[String], align: char) -> String {
    match items {
        [one] => one.clone(),
        _ => format!("\\begin{{array}}{{@{{}}{align}@{{}}}}{}\\end{{array}}", items.join("\\\\[4pt]")),
    }
}

pub fn result(latex: String, text: String, continuation: String, exact: bool, notice: Notice) -> Calculation {
    Calculation {
        exact: if exact { text.clone() } else { String::new() },
        precise: String::new(),
        display: text.clone(),
        continuation,
        text,
        latex,
        exact_display: exact,
        notice,
        kept: None,
        used: Vec::new(),
    }
}

/// A value in double precision.
pub fn decimal(value: f64, options: Options) -> Result<Calculation> {
    if value.is_nan() {
        return Err(EvaluationError::Undefined);
    }
    if value.is_infinite() {
        return Err(EvaluationError::OutOfRange);
    }
    let shown = Decimal::of_rational(&decimal_of(value), DOUBLE_DIGITS.min(options.digits));
    Ok(result(format!("\\approx {}", shown.latex()), shown.text(), shown.text(), false, Notice::None))
}

pub fn build(node: &Node, options: Options, source: &str) -> Result<Calculation> {
    let writer = Writer { options };
    let node = node.ungrouped();
    if let Node::Call { operation: Operation::Solve, variable, arguments, .. } = node {
        return equation(&writer, &arguments[0], *variable);
    }
    if ode::is_differential(node) {
        return ode::build(node, writer.degrees());
    }
    if complex::involved(node) {
        return complex::build(&writer, node, source);
    }
    match node {
        Node::Call { operation: Operation::Conic, arguments, .. } => conic::build(&writer, &arguments[0]),
        Node::Call { operation: Operation::Triangle, arguments, .. } => triangle::build(&writer, arguments),
        // A path has no value: it is shown as its two coordinates, to be drawn.
        Node::Call { operation: Operation::Path, arguments, .. } => {
            let coordinate = |name: char, node: &Node| format!("{name}={}", syntax::to_latex(node));
            let latex = lines(&[coordinate('x', &arguments[0]), coordinate('y', &arguments[1])], 'l');
            Ok(result(latex, source.to_owned(), String::new(), true, Notice::None))
        }
        Node::Call {
            operation:
                operation @ (Operation::BinomialChance(_)
                | Operation::NormalArea
                | Operation::NormalPoint
                | Operation::Quartiles),
            arguments,
            ..
        } => chance::build(&writer, *operation, arguments),
        Node::Call {
            operation:
                operation @ (Operation::StudentArea
                | Operation::StudentPoint
                | Operation::ZInterval
                | Operation::TInterval
                | Operation::ProportionInterval
                | Operation::ZTest
                | Operation::TTest
                | Operation::ProportionTest),
            arguments,
            ..
        } => inference::build(&writer, *operation, arguments),
        // Defined by pieces, it has no single value: it is shown, to be drawn.
        shown if piecewise::arguments(shown).is_some() => {
            piecewise::pieces(piecewise::arguments(shown).unwrap_or_default(), writer.degrees())?;
            Ok(result(syntax::to_latex(node.ungrouped()), source.to_owned(), String::new(), true, Notice::None))
        }
        Node::Call { operation: Operation::Regression(model), arguments, .. } => {
            stats::regression(&writer, *model, arguments)
        }
        Node::Compare(..) => equation(&writer, node, None),
        Node::Chain(..) => together(&writer, std::slice::from_ref(node)),
        Node::System(equations) => {
            let equal = |node: &Node| matches!(node.ungrouped(), Node::Compare(_, Relation::Equal, _));
            if equations.iter().all(equal) { system(&writer, equations) } else { together(&writer, equations) }
        }
        Node::Infinity => Err(EvaluationError::NotSupported),
        _ => shown(&writer, node, operate::outcome(node, writer.degrees())?, source),
    }
}

/// Writes what an operation gives.
pub fn shown(writer: &Writer, node: &Node, outcome: Outcome, source: &str) -> Result<Calculation> {
    let options = writer.options;
    match outcome {
        Outcome::Matrix(found) => matrix(writer, &found),
        Outcome::Verdict(holds) => Ok(verdict(holds)),
        Outcome::Written { latex, text, value } => {
            let again = if value.is_some() { again(text.trim_start_matches("y=")) } else { String::new() };
            Ok(result(latex, text, again, true, Notice::None))
        }
        Outcome::Infinite(negative) => {
            let sign = if negative { "-" } else { "" };
            Ok(result(format!("{sign}\\infty"), format!("{sign}∞"), String::new(), true, Notice::None))
        }
        Outcome::Decimal(value) => {
            let notice = if matches!(node, Node::Call { operation: Operation::Gamma, .. }) {
                Notice::None
            } else {
                Notice::Quadrature
            };
            Ok(Calculation { notice, ..decimal(value, options)? })
        }
        Outcome::Primitive(found) => {
            let shown = if matches!(found, Expr::Add(_)) { found } else { simplified(&found) };
            let shown = if writer.degrees() { expr::in_degrees(&shown)? } else { shown };
            let (latex, text) = print::separate_terms(&shown);
            let latex = format!("{latex}+C");
            let again = again(&text);
            Ok(result(latex, format!("{text}+C"), again, true, Notice::None))
        }
        Outcome::Shown(found) => {
            let text = writer.text(&canonical(&found)?).unwrap_or_default();
            let conditions = excluded(node, &found, writer.degrees());
            let apart = matches!(node, Node::Call { operation: Operation::Apart, .. });
            let latex = if apart { print::separate_terms(&found).0 } else { writer.latex(&found)? };
            let mut latex = with_conditions(latex, &conditions);
            if let (Node::Call { operation: Operation::Factor, .. }, [v], true) =
                (node, &crate::algebra::unknowns(&found)[..], conditions.is_empty())
            {
                if let Some(cross) = cross(&found, *v) {
                    latex = format!(
                        "\\begin{{array}}[t]{{@{{}}r@{{}}}}{latex}\\\\[4pt]{{\\scriptsize {}}}\\end{{array}}",
                        check(&cross)
                    );
                }
            }
            let shown = if apart { print::separate_terms(&found).1 } else { print::text(&found) };
            let shown = if writer.degrees() { text.clone() } else { shown };
            Ok(result(latex, shown, again(&text), true, Notice::None))
        }
        Outcome::Value(found) if found.has_unknowns() => {
            let shown = simplified(&found);
            let conditions = excluded(node, &shown, writer.degrees());
            let (latex, text, _) = writer.value(&shown, true)?;
            Ok(result(with_conditions(latex, &conditions), text.clone(), again(&text), true, Notice::None))
        }
        Outcome::Value(found) => {
            let conditions = excluded(node, &found, writer.degrees());
            let mut shown = crate::number(node, &found, source, options, true)?;
            shown.latex = with_conditions(shown.latex, &conditions);
            Ok(shown)
        }
    }
}

const MATRIX_DIGITS: usize = 8;

fn matrix(writer: &Writer, worked: &Worked) -> Result<Calculation> {
    let Worked { matrix, not_zero } = worked;
    let wanted = writer.options.format == ResultFormat::Exact;
    let exact = matrix.entries().all(|entry| entry.has_unknowns() || wanted && short(entry));
    let mut whole = true;
    let mut show = |entry: &Expr| -> Result<(String, String)> {
        if exact || entry.has_unknowns() {
            let shown = simplified(entry);
            return Ok((writer.latex(&shown)?, writer.text(&shown)?));
        }
        let shown = writer.decimal(entry, MATRIX_DIGITS)?;
        whole &= entry.as_num().is_some_and(|q| shown.to_rational() == *q);
        Ok((shown.latex(), shown.text()))
    };
    let (mut latex, mut text) = (Vec::new(), Vec::new());
    for row in &matrix.rows {
        let (a, b): (Vec<_>, Vec<_>) = row.iter().map(&mut show).collect::<Result<Vec<_>>>()?.into_iter().unzip();
        latex.push(a.join("&"));
        text.push(b.join(", "));
    }
    let tall = latex.iter().any(|row| row.contains("\\frac"));
    let rows = latex.join(if tall { "\\\\[4pt]" } else { "\\\\" });
    let shown =
        if matrix.width() == 1 { print::column(&rows) } else { format!("\\begin{{bmatrix}}{rows}\\end{{bmatrix}}") };
    let mut conditions = Vec::new();
    for value in not_zero {
        conditions.extend(not_zero_condition(writer, value)?);
    }
    let mark = if whole { "" } else { "\\approx " };
    // Text has no notation for a matrix that the input reads, so LaTeX continues it.
    let written = |x: &Expr| match x.as_num().filter(|q| !q.is_integer()) {
        // -1/2 would be read as (−1)/2.
        Some(q) => {
            let sign = if q.is_negative() { "-" } else { "" };
            Ok(format!("{sign}\\frac{{{}}}{{{}}}", q.numerator(), q.denominator()))
        }
        None => writer.text(x),
    };
    let source = |row: &Vec<Expr>| Ok(row.iter().map(written).collect::<Result<Vec<_>>>()?.join("&"));
    let source: Vec<String> = matrix.rows.iter().map(source).collect::<Result<_>>()?;
    let source = format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", source.join("\\\\"));
    let fits = source.chars().count() <= crate::MAX_SOURCE_CHARS / 2 && syntax::parse(&source).is_ok();
    let source = if fits { source } else { String::new() };
    let latex = with_conditions(format!("{mark}{shown}"), &conditions);
    let mut found = result(latex, format!("[{}]", text.join("; ")), source.clone(), whole, Notice::None);
    found.exact = source;
    Ok(found)
}

/// f ≠ 0 as x ≠ r when its roots are known, and nothing when it has none.
fn not_zero_condition(writer: &Writer, value: &Expr) -> Result<Option<String>> {
    if let [v] = crate::algebra::unknowns(value)[..] {
        if let Some(Zeros::At(roots)) = solve::zeros(value, v, 0) {
            if roots.iter().all(|root| root.period.is_none() && root.exact) {
                let roots: Vec<String> = roots.iter().map(|root| print::latex(&root.value)).collect();
                return Ok((!roots.is_empty()).then(|| format!("{v}\\ne {}", roots.join(",\\,"))));
            }
        }
    }
    Ok(Some(format!("{}\\ne 0", writer.latex(value)?)))
}

/// Equal matrices have equal entries, which is a system when there are letters.
fn equal_matrices(writer: &Writer, left: &Node, right: &Node) -> Result<Calculation> {
    if !(is_matrix(left) && is_matrix(right)) {
        return Err(EvaluationError::Undefined);
    }
    let degrees = writer.degrees();
    let (a, b) = (matrix::evaluate(left, degrees)?.matrix, matrix::evaluate(right, degrees)?.matrix);
    if a.rows.len() != b.rows.len() || a.width() != b.width() {
        return Err(EvaluationError::Undefined);
    }
    let mut equations = Vec::new();
    for (a, b) in a.entries().zip(b.entries()) {
        let apart = crate::algebra::expand(&crate::algebra::sub(a.clone(), b.clone())?)?;
        if apart.has_unknowns() {
            equations.push(format!("{}={}", writer.text(a)?, writer.text(b)?));
        } else if eval::vanishes(&apart).ok_or(EvaluationError::ResourceLimit)? {
            continue;
        } else {
            return Ok(match syntax::preferred(&[left.free_variables(), right.free_variables()].concat()) {
                _ if left.free_variables().is_empty() && right.free_variables().is_empty() => verdict(false),
                v => empty(v),
            });
        }
    }
    if equations.is_empty() {
        return Ok(verdict(true));
    }
    let source = equations.join(";");
    build(&*syntax::parse(&source)?, writer.options, &source)
}

/// The check by hand of a factored quadratic: the crossed sum and the product.
fn check(cross: &Cross) -> String {
    let factor = |value: &Expr| {
        let latex = print::latex(value);
        let bare = !latex.starts_with('-') && !matches!(value, Expr::Add(_));
        if bare { latex } else { format!("({latex})") }
    };
    let one = |value: &Expr| value.as_num().is_some_and(Rational::is_one);
    let pair = |(a, b): &(Expr, Expr)| match (one(a), one(b)) {
        (true, _) => factor(b),
        (_, true) => factor(a),
        _ => format!("{}\\cdot {}", factor(a), factor(b)),
    };
    format!(
        "{}+{}={},\\quad {}\\cdot {}={}",
        pair(&cross.sum[0]),
        pair(&cross.sum[1]),
        print::latex(&cross.middle),
        factor(&cross.product.0),
        factor(&cross.product.1),
        print::latex(&cross.last)
    )
}

fn canonical(value: &Expr) -> Result<Expr> {
    crate::algebra::map(value, &mut |child| Ok(child.clone()))
}

pub fn again(text: &str) -> String {
    let candidate = format!("({text})");
    let fits = candidate.chars().count() <= crate::MAX_SOURCE_CHARS / 2 && syntax::parse(&candidate).is_ok();
    if fits { candidate } else { String::new() }
}

pub fn decimal_of(value: f64) -> Rational {
    let text = format!("{:.16e}", value.abs());
    let (mantissa, exponent) = text.split_once('e').expect("scientific notation");
    let (whole, fraction) = mantissa.split_once('.').expect("decimals");
    let scale = Rational::from_i64(10).pow(exponent.parse().expect("exponent")).expect("nonzero");
    let q = Rational::parse_decimal(whole, fraction).mul(&scale);
    if value < 0.0 { q.neg() } else { q }
}

/// The denominators of an expression with several letters that no longer show.
fn cancelled(conditions: &[Condition], shown: &Expr) -> Vec<String> {
    let mut written = Vec::new();
    for condition in conditions.iter().filter(|condition| matches!(condition, Condition::NotZero(_))) {
        for (name, value) in solve::vanishing(condition.value()) {
            if substitute(shown, name, &value).is_ok_and(|there| !solve::undefined(&there)) {
                written.push(format!("{name}\\ne {}", print::latex(&value)));
            }
        }
    }
    written.dedup();
    written
}

/// Points and ranges that the input leaves out and the result no longer shows:
/// (x² − 1)/(x − 1) is x + 1 only for x ≠ 1.
fn excluded(node: &Node, shown: &Expr, degrees: bool) -> Vec<String> {
    excluded_within(node, shown, degrees, &|_| true)
}

/// The same for what holds only at some values of the letter.
pub fn excluded_within(node: &Node, shown: &Expr, degrees: bool, within: &dyn Fn(f64) -> bool) -> Vec<String> {
    let body = match node {
        Node::Call { operation: Operation::Limit, variable, arguments, .. } => {
            let v = variable.unwrap_or_else(|| syntax::main_variable(&arguments[0]));
            return cancelled(&divisors_at(&arguments[0], v, &arguments[1], degrees), shown);
        }
        Node::Call { operation, arguments, .. } if operation.rewrites() => &arguments[0],
        Node::Call { .. } => return Vec::new(),
        other => other,
    };
    let names = body.free_variables();
    let mut found = Vec::new();
    solve::conditions(body, degrees, &mut found);
    let [v] = names[..] else { return cancelled(&found, shown) };
    let (before, after) = (Real::of_node(body, v, degrees), Real::of_expr(shown, v));
    let mut written = Vec::new();
    for condition in found {
        let line = match &condition {
            Condition::NotZero(f) => {
                let Some(Zeros::At(roots)) = solve::zeros(f, v, 0) else { continue };
                let lost: Vec<String> = roots
                    .iter()
                    .filter(|root| root.period.is_none() && root.exact && within(estimate(&root.value)))
                    .filter(|root| {
                        let value = substitute(shown, v, &root.value);
                        value.is_ok_and(|value| eval::vanishes(&value).is_some())
                    })
                    .map(|root| print::latex(&root.value))
                    .collect();
                if lost.is_empty() {
                    continue;
                }
                format!("{v}\\ne {}", lost.join(",\\,"))
            }
            Condition::NotNegative(f) | Condition::Positive(f) => {
                let (Some(before), Some(after)) = (&before, &after) else { continue };
                let hidden = |i: i32| {
                    let x = f64::from(i) * 0.37 + 0.011;
                    within(x) && before.at(x).is_nan() && after.at(x).is_finite()
                };
                if !(-60..=60).any(hidden) {
                    continue;
                }
                let sign = if matches!(condition, Condition::Positive(_)) { ">" } else { "\\ge " };
                format!("{}{sign}0", print::latex(f))
            }
        };
        if !written.contains(&line) {
            written.push(line);
        }
    }
    written
}

/// What a limit divides by once its letter has reached the point, as y in
/// lim x/y; at infinity, the leading coefficient of each divisor.
fn divisors_at(body: &Node, v: char, point: &Node, degrees: bool) -> Vec<Condition> {
    let mut found = Vec::new();
    solve::conditions(body, degrees, &mut found);
    let point = expr::lower(point, degrees).ok();
    let mut kept = Vec::new();
    for condition in &found {
        let Condition::NotZero(divisor) = condition else { continue };
        let factors = match divisor {
            Expr::Mul(items) => items.clone(),
            other => vec![other.clone()],
        };
        for factor in factors {
            let left = match &point {
                _ if !factor.has(v) => Some(factor),
                Some(point) => substitute(&factor, v, point).ok(),
                None => crate::algebra::coefficients(&factor, v).and_then(|all| all.last().cloned()),
            };
            kept.extend(left.filter(Expr::has_unknowns).map(Condition::NotZero));
        }
    }
    kept
}

pub fn with_conditions(latex: String, conditions: &[String]) -> String {
    if conditions.is_empty() {
        return latex;
    }
    let small = format!("{{\\scriptsize {}}}", conditions.join(",\\;\\,"));
    format!("\\begin{{array}}[t]{{@{{}}r@{{}}}}{latex}\\\\[4pt]{small}\\end{{array}}")
}

fn everywhere(v: char) -> Calculation {
    result(format!("{v}\\in\\mathbb{{R}}"), format!("{v}∈ℝ"), String::new(), true, Notice::AllReals)
}

fn empty(v: char) -> Calculation {
    result(format!("{v}\\in\\varnothing"), format!("{v}∈∅"), String::new(), true, Notice::NoSolution)
}

fn equation(writer: &Writer, node: &Node, variable: Option<char>) -> Result<Calculation> {
    if let Node::Compare(left, Relation::Equal, right) = node.ungrouped() {
        if is_matrix(left) || is_matrix(right) {
            return equal_matrices(writer, left, right);
        }
    }
    let degrees = writer.degrees();
    let (left, relation, right) = match node.ungrouped() {
        Node::Compare(left, relation, right) => (&**left, *relation, Some(&**right)),
        other => (other, Relation::Equal, None),
    };
    let names = node.free_variables();
    let v = variable.unwrap_or_else(|| syntax::preferred(&names));
    if let Some(found) = piecewise::solved((left, relation, right), v, degrees)? {
        return match found {
            piecewise::Found::Along(pieces) => {
                stretches(writer, v, letter_beside(&names), &Stretches { pieces, period: None })
            }
            piecewise::Found::Roots(roots, searched) => {
                let asked = vec![Vec::new(); roots.len()];
                listed(writer, v, letter_beside(&names), roots, asked, Vec::new(), searched)
            }
        };
    }
    let equation = Equation { left, right, v, degrees };
    if names.is_empty() {
        return holds(&equation, relation).map(verdict);
    }
    if relation != Relation::Equal {
        return stretches(writer, v, letter_beside(&names), &equation.intervals(relation)?);
    }
    let (solution, specials) = equation.solve_with_letters()?;
    if let Some(pieces) = &solution.pieces {
        return stretches(writer, v, letter_beside(&names), pieces);
    }
    let Zeros::At(roots) = solution.zeros else {
        let mut all = everywhere(v);
        all.latex = with_conditions(all.latex, &required(writer, v, &solution.limits)?);
        return Ok(all);
    };
    let elsewhere: Vec<(char, Expr)> =
        specials.iter().filter(|one| one.at.len() == 1).map(|one| one.at[0].clone()).collect();
    let (mut kept, mut asked) = (Vec::new(), Vec::new());
    let mut specials = specials;
    let mut lonely = Vec::new();
    for root in roots {
        let asks = equation.asks(&root)?;
        if let Some(points) = only_at_points(&asks) {
            lonely.extend(points.into_iter().map(|at| (at, root.clone())));
            continue;
        }
        if let Some(conditions) = on_letters(writer, &[&root.value], asks, &elsewhere, names.len() > 2)? {
            asked.push(conditions);
            kept.push(root);
        }
    }
    solve::add_lonely(&mut specials, &kept, lonely);
    let letter = letter_beside(&names);
    let mut apart = Vec::new();
    for Special { at, solution, demands, further, .. } in specials.into_iter().filter(|one| one.known) {
        let (mut conditions, text) = given(writer, &at)?;
        let several = names.len() > at.len() + 2;
        let found = match (solution.pieces, solution.zeros) {
            (Some(pieces), _) => stretches(writer, v, letter, &pieces)?,
            (None, Zeros::At(roots)) => {
                let (mut own, mut asked) = (Vec::new(), Vec::new());
                for (root, asks) in roots.into_iter().zip(demands) {
                    if let Some(needed) = on_letters(writer, &[&root.value], asks, &further, several)? {
                        own.push(root);
                        asked.push(needed);
                    }
                }
                if own.is_empty() {
                    continue;
                }
                if asked.iter().all(|needed| *needed == asked[0]) {
                    conditions.append(&mut asked[0]);
                    asked.clear();
                }
                listed(writer, v, letter, own, asked, Vec::new(), false)?
            }
            _ => {
                let mut all = everywhere(v);
                all.latex = with_conditions(all.latex, &required(writer, v, &solution.limits)?);
                all
            }
        };
        apart.push((found.latex, format!("{} ({text})", found.text), conditions));
    }
    listed(writer, v, letter, kept, asked, apart, solution.searched)
}

/// The only values of a letter for which a root is one.
fn only_at_points((conditions, tried): &(Vec<Condition>, Tried)) -> Option<Vec<(char, Expr)>> {
    let Tried::Within(ranges) = tried else { return None };
    let [(about, pieces)] = &ranges[..] else { return None };
    let point = |piece: &Interval| {
        let value = piece.low.clone().filter(|_| piece.low == piece.high)?;
        match about {
            Expr::Var(name) => Some((*name, value)),
            // a + b = 0 as a = −b.
            _ => solve::vanishing(&expr::add(vec![about.clone(), expr::neg(value).ok()?]).ok()?).into_iter().next(),
        }
    };
    let mut points = pieces.iter().map(point).collect::<Option<Vec<_>>>()?;
    points.retain(|(name, value)| {
        let holds = |condition: &Condition| {
            let there = substitute(condition.value(), *name, value);
            there.is_ok_and(|there| {
                there.has_unknowns() || solve::holds_at(condition, &[(*name, value.clone())]) != Some(false)
            })
        };
        conditions.iter().all(holds)
    });
    Some(points)
}

/// The values that make a case, as conditions and as text.
fn given(writer: &Writer, at: &[(char, Expr)]) -> Result<(Vec<String>, String)> {
    let each: Vec<(String, String)> =
        at.iter().map(|(name, value)| writer.named(*name, value, true)).collect::<Result<_>>()?;
    let (latex, text): (Vec<String>, Vec<String>) = each.into_iter().unzip();
    Ok((latex, text.join(", ")))
}

/// How conditions on letters read, those on one letter joined into its range.
/// `None` where they cannot all hold.
fn on_letters(
    writer: &Writer,
    values: &[&Expr],
    (conditions, tried): (Vec<Condition>, Tried),
    excluded: &[(char, Expr)],
    several: bool,
) -> Result<Option<Vec<String>>> {
    let mut ranges: Vec<(Expr, Vec<Interval>)> = match tried {
        Tried::Holds => Vec::new(),
        Tried::Fails => return Ok(None),
        Tried::Within(ranges) => ranges,
    };
    let (mut written, mut not_these) = (Vec::new(), Vec::new());
    for condition in &conditions {
        let value = condition.value();
        if expr::known_positive(value) || expr::never_negative(value) && matches!(condition, Condition::NotNegative(_))
        {
            continue;
        }
        if let Some((name, pieces)) = solve::holding(condition) {
            match ranges.iter_mut().find(|(other, _)| *other == name) {
                Some((_, so_far)) => *so_far = solve::both_hold(so_far, &pieces),
                None => ranges.push((name, pieces)),
            }
            continue;
        }
        if let (Condition::NotZero(_), [name]) = (condition, &crate::algebra::unknowns(value)[..]) {
            if let Some(Zeros::At(roots)) = solve::zeros(value, *name, 0) {
                let roots = roots.into_iter().map(|root| root.value).filter(|value| !evident(values, *name, value));
                not_these.extend(roots.map(|value| (Expr::Var(*name), value)));
                continue;
            }
        }
        if matches!(condition, Condition::NotZero(_)) {
            written.extend(not_zero_factors(writer, value, values)?);
            continue;
        }
        // b/3 > 0 is b > 0, and -a ≥ 0 reads better as a ≤ 0.
        let (factor, rest) = expr::split_coefficient(value);
        let rest = whole(rest)?;
        let opposite = expr::neg(rest.clone()).and_then(|other| crate::algebra::expand(&other))?;
        let turned = crate::algebra::cost(&opposite) < crate::algebra::cost(&rest);
        let shown = writer.latex(if turned { &opposite } else { &rest })?;
        written.push(match (condition, factor.is_negative() != turned) {
            (Condition::NotZero(_), _) => continue,
            (Condition::NotNegative(_), false) => format!("{shown}\\ge 0"),
            (Condition::NotNegative(_), true) => format!("{shown}\\le 0"),
            (Condition::Positive(_), false) => format!("{shown}>0"),
            (Condition::Positive(_), true) => format!("{shown}<0"),
        });
    }
    for (about, value) in not_these {
        match ranges.iter_mut().find(|(other, _)| *other == about) {
            Some((_, so_far)) => *so_far = solve::both_hold(so_far, &solve::all_but(&value)),
            None => written.push(format!("{}\\ne {}", writer.latex(&about)?, writer.latex(&value)?)),
        }
    }
    for (name, value) in excluded {
        // Between curves only the ends can be told apart: a = b is where b = a.
        let mut at_an_end = false;
        for (about, pieces) in &mut ranges {
            let Expr::Var(other) = about else { continue };
            for piece in pieces {
                for (end, closed) in [(&piece.low, &mut piece.low_closed), (&piece.high, &mut piece.high_closed)] {
                    let Some(end) = end.as_ref().filter(|end| end.has_unknowns()) else { continue };
                    let there = substitute(end, *name, value).and_then(|end| crate::algebra::expand(&end));
                    if other == name && end == value || there.is_ok_and(|there| there == Expr::Var(*other)) {
                        *closed = false;
                        at_an_end = true;
                    }
                }
            }
        }
        let curved = ranges.iter().any(|(about, pieces)| {
            let lettered = |end: &Option<Expr>| end.as_ref().is_some_and(Expr::has_unknowns);
            *about == Expr::Var(*name) && pieces.iter().any(|piece| lettered(&piece.low) || lettered(&piece.high))
        });
        if at_an_end || curved {
            if !at_an_end && !evident(values, *name, value) {
                written.push(format!("{name}\\ne {}", writer.latex(value)?));
            }
            continue;
        }
        if several {
            let together = ranges.iter_mut().find_map(|(about, so_far)| {
                let there = substitute(about, *name, value).ok().filter(|there| !there.has_unknowns())?;
                Some((there, so_far))
            });
            if let Some((there, so_far)) = together {
                *so_far = solve::both_hold(so_far, &solve::all_but(&there));
                continue;
            }
            if !evident(values, *name, value) {
                written.push(format!("{name}\\ne {}", writer.latex(value)?));
            }
            continue;
        }
        let rest = solve::all_but(value);
        match ranges.iter_mut().find(|(about, _)| *about == Expr::Var(*name)) {
            Some((_, so_far)) => *so_far = solve::both_hold(so_far, &rest),
            None => ranges.push((Expr::Var(*name), rest)),
        }
    }
    for (name, pieces) in ranges {
        match &pieces[..] {
            [] => return Ok(None),
            [Interval { low: None, high: None, .. }] => {}
            _ => written.push(letter_range(writer, &writer.latex(&name)?, &pieces)?),
        }
    }
    let mut once: Vec<String> = Vec::new();
    for line in written {
        if !once.contains(&line) {
            once.push(line);
        }
    }
    Ok(Some(once))
}

/// Whether one of these has no value there: b/a already says that a is not zero.
fn evident(values: &[&Expr], name: char, value: &Expr) -> bool {
    values.iter().any(|one| substitute(&simplified(one), name, value).map_or(true, |x| solve::undefined(&x)))
}

/// ab/(a − b) ≠ 0 as a ≠ 0, b ≠ 0.
fn not_zero_factors(writer: &Writer, value: &Expr, values: &[&Expr]) -> Result<Vec<String>> {
    let (top, _) = crate::algebra::together(&simplified(value))?;
    let factors = match crate::algebra::factored(&top)? {
        Expr::Mul(items) => items,
        other => vec![other],
    };
    let mut written = Vec::new();
    for factor in factors {
        let base = match factor {
            Expr::Pow(base, _) => *base,
            other => other,
        };
        if !base.has_unknowns() || expr::known_positive(&base) {
            continue;
        }
        let zeros = solve::vanishing(&base);
        if !zeros.is_empty() && zeros.iter().all(|(name, value)| evident(values, *name, value)) {
            continue;
        }
        let shown = match &zeros[..] {
            // a − b vanishes where a = b as well as where b = a: one is enough.
            [(name, value)] if value.size() <= 3 => format!("{name}\\ne {}", writer.latex(value)?),
            _ => format!("{}\\ne 0", unsigned(writer, &base, writer.latex(&base)?)?),
        };
        written.push(shown);
    }
    Ok(written)
}

/// The terms of a sum without the denominator that all of them share.
fn whole(value: Expr) -> Result<Expr> {
    let Expr::Add(items) = &value else { return Ok(value) };
    let sizes: Vec<Rational> = items.iter().map(|item| expr::split_coefficient(item).0.abs()).collect();
    match sizes.iter().find(|size| !size.is_integer()) {
        Some(part) if sizes.iter().all(|size| size.div(part).is_some_and(|q| q.is_integer())) => {
            div(value, Expr::Num(part.clone()))
        }
        _ => Ok(value),
    }
}

/// -a-b-1 ≠ 0 is a+b+1 ≠ 0.
fn unsigned(writer: &Writer, value: &Expr, shown: String) -> Result<String> {
    if shown.starts_with('-') { writer.latex(&expr::neg(value.clone())?) } else { Ok(shown) }
}

fn letter_range(writer: &Writer, name: &str, pieces: &[Interval]) -> Result<String> {
    let end = |value: &Expr| writer.latex(value);
    let strict = |closed: bool, or_equal: &'static str, alone: &'static str| if closed { or_equal } else { alone };
    if let [piece] = pieces {
        let below = |closed| strict(closed, "\\le ", "<");
        return Ok(match (&piece.low, &piece.high) {
            (Some(low), Some(high)) if low == high => format!("{name}={}", end(low)?),
            (Some(low), Some(high)) => {
                format!("{}{}{name}{}{}", end(low)?, below(piece.low_closed), below(piece.high_closed), end(high)?)
            }
            (None, Some(high)) => format!("{name}{}{}", below(piece.high_closed), end(high)?),
            (Some(low), None) => format!("{name}{}{}", strict(piece.low_closed, "\\ge ", ">"), end(low)?),
            (None, None) => String::new(),
        });
    }
    let gaps: Vec<&Expr> =
        pieces.windows(2).filter(|pair| pair[0].high == pair[1].low).filter_map(|pair| pair[0].high.as_ref()).collect();
    if pieces[0].low.is_none() && pieces[pieces.len() - 1].high.is_none() && gaps.len() + 1 == pieces.len() {
        let each = gaps.into_iter().map(|gap| Ok(format!("{name}\\ne {}", end(gap)?)));
        return Ok(each.collect::<Result<Vec<_>>>()?.join(",\\;\\,"));
    }
    if gaps.len() + 1 == pieces.len() {
        // (0, 1) ∪ (1, ∞) is a > 0 without 1.
        let (first, last) = (&pieces[0], &pieces[pieces.len() - 1]);
        let around = Interval {
            low: first.low.clone(),
            low_closed: first.low_closed,
            high: last.high.clone(),
            high_closed: last.high_closed,
        };
        let mut written = vec![letter_range(writer, name, &[around])?];
        for gap in gaps {
            written.push(format!("{name}\\ne {}", end(gap)?));
        }
        return Ok(written.join(",\\;\\,"));
    }
    let mut parts = Vec::new();
    for piece in pieces {
        let low = piece.low.as_ref().map(end).transpose()?.unwrap_or_else(|| "-\\infty".into());
        let high = piece.high.as_ref().map(end).transpose()?.unwrap_or_else(|| "\\infty".into());
        let (open, close) = (if piece.low_closed { "[" } else { "(" }, if piece.high_closed { "]" } else { ")" });
        parts.push(format!("\\left{open}{low},\\,{high}\\right{close}"));
    }
    Ok(format!("{name}\\in {}", parts.join("\\cup ")))
}

/// The letter that counts turns, unless the source uses it.
fn letter_beside(names: &[char]) -> char {
    if names.contains(&'n') { 'k' } else { 'n' }
}

/// `asked` holds what each root needs of the letters, where it has any.
/// How much of a line fits a phone, in characters.
const MAX_WIDTH: f64 = 14.0;

/// About how many characters wide a formula is: a fraction is as wide as its longer side.
fn width(latex: &str) -> f64 {
    fn group(rest: &mut &str) -> f64 {
        *rest = rest.strip_prefix('{').unwrap_or(rest);
        let mut total = 0.0;
        while let Some(c) = rest.chars().next() {
            *rest = &rest[c.len_utf8()..];
            total += match c {
                '}' => break,
                '{' => group(rest),
                '^' | '_' if rest.starts_with('{') => 0.7 * group(rest),
                '\\' => {
                    let name = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
                    let (command, after) = rest.split_at(name);
                    *rest = after;
                    match command {
                        "frac" => group(rest).max(group(rest)),
                        "left" | "right" | "mathbb" => 0.0,
                        "ln" | "sin" | "cos" | "tan" => 2.0,
                        "arcsin" | "arccos" | "arctan" => 4.0,
                        "" => {
                            // A space such as \, ends with its own sign.
                            *rest = rest.get(1..).unwrap_or("");
                            0.0
                        }
                        _ => 1.0,
                    }
                }
                ' ' | ',' => 0.0,
                _ => 1.0,
            };
        }
        total
    }
    group(&mut &*latex)
}

/// The roots with what each one asks, and `apart` the solutions for one value
/// of a letter: their LaTeX, their text and that value.
/// Writes beside each line what it needs, or below when some do not fit.
fn annotate(shown: &mut [String], asked: &[Vec<String>]) -> bool {
    let asked: Vec<String> = asked.iter().map(|conditions| conditions.join(",\\;\\,")).collect();
    let beside = shown.iter().zip(&asked).all(|(line, asks)| width(line) + 0.7 * width(asks) < MAX_WIDTH);
    for (line, conditions) in shown.iter_mut().zip(&asked).filter(|(_, conditions)| !conditions.is_empty()) {
        *line = if beside {
            format!("{line}&{{\\scriptsize {conditions}}}")
        } else {
            format!("\\begin{{array}}{{@{{}}l@{{}}}}{line}\\\\[2pt]\\quad{{\\scriptsize {conditions}}}\\end{{array}}")
        };
    }
    beside
}

fn stacked(shown: &[String], beside: bool) -> String {
    if beside {
        return format!("\\begin{{array}}{{@{{}}l@{{\\enspace}}l@{{}}}}{}\\end{{array}}", shown.join("\\\\[4pt]"));
    }
    lines(shown, 'l')
}

fn listed(
    writer: &Writer,
    v: char,
    letter: char,
    mut roots: Vec<Root>,
    asked: Vec<Vec<String>>,
    apart: Vec<(String, String, Vec<String>)>,
    searched: bool,
) -> Result<Calculation> {
    // Said once below them all when every root needs the same.
    let shared = apart.is_empty() && asked.windows(2).all(|pair| pair[0] == pair[1]);
    if roots.len() > MAX_ROOTS {
        // The ones nearest to zero are the ones worth reading.
        let size = |root: &Root| estimate(&root.value).abs();
        roots.sort_by(|a, b| size(a).total_cmp(&size(b)));
    }
    let notice = if searched { Notice::Searched } else { Notice::None };
    if roots.is_empty() && apart.is_empty() {
        return if searched { Err(EvaluationError::NotSupported) } else { Ok(empty(v)) };
    }
    let mut written: Vec<(String, String)> =
        roots.iter().take(MAX_ROOTS).map(|root| writer.root(v, root, letter)).collect::<Result<_>>()?;
    let families = roots.iter().any(|root| root.period.is_some());
    let mut asked = asked;
    for (latex, text, conditions) in apart {
        written.push((latex, text));
        asked.push(conditions);
    }
    let mut shown: Vec<String> = written.iter().map(|(latex, _)| latex.clone()).collect();
    let mut beside = false;
    if !shared {
        // Then no root is moved by the sorting above, which is for searched ones.
        beside = annotate(&mut shown, &asked);
    }
    if shown.len() > 5 && !beside {
        shown = shown.chunks(2).map(|pair| pair.join(",\\quad ")).collect();
    }
    if roots.len() > MAX_ROOTS {
        shown.push("\\dots".into());
        written.push((String::new(), "…".into()));
    }
    if families {
        shown.push(format!("{{\\scriptsize {letter}\\in\\mathbb{{Z}}}}"));
        written.push((String::new(), format!("{letter}∈ℤ")));
    }
    let text = written.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("; ");
    let again = match &roots[..] {
        [one] if one.period.is_none() && one.exact => again(&writer.text(&one.value)?),
        [one] if one.period.is_none() => writer.decimal(&one.value, 30)?.text(),
        _ => String::new(),
    };
    let exact = roots.iter().all(|root| root.exact) && writer.options.format == ResultFormat::Exact;
    let mut latex = stacked(&shown, beside);
    if shared {
        latex = with_conditions(latex, asked.first().map_or(&[], Vec::as_slice));
    }
    Ok(result(latex, text, again, exact, notice))
}

/// Relations that hold at once: `1 < x < 3`, or an equation within bounds.
fn together(writer: &Writer, relations: &[Node]) -> Result<Calculation> {
    let mut pairs = Vec::new();
    for node in relations {
        match node.ungrouped() {
            Node::Compare(left, relation, right) => pairs.push((&**left, *relation, &**right)),
            Node::Chain(first, rest) => {
                let mut left = &**first;
                for (relation, right) in rest {
                    pairs.push((left, *relation, right));
                    left = right;
                }
            }
            _ => return Err(EvaluationError::NotSupported),
        }
    }
    let mut names: Vec<char> = relations.iter().flat_map(Node::free_variables).collect();
    names.sort_unstable();
    names.dedup();
    let v = syntax::preferred(&names);
    let mut found = Vec::new();
    for (left, relation, right) in pairs {
        let equation = Equation { left, right: Some(right), v, degrees: writer.degrees() };
        if left.free_variables().is_empty() && right.variables().is_empty() {
            if !holds(&equation, relation)? {
                return Ok(if names.is_empty() { verdict(false) } else { empty(v) });
            }
            continue;
        }
        found.push(equation.intervals(relation)?);
    }
    if names.is_empty() {
        return Ok(verdict(true));
    }
    let common = Stretches::intersection(&found)?;
    match common.points() {
        Some(points) if !points.is_empty() => {
            listed(writer, v, letter_beside(&names), points, Vec::new(), Vec::new(), false)
        }
        _ => stretches(writer, v, letter_beside(&names), &common),
    }
}

/// A relation between numbers is true or false.
pub fn holds(equation: &Equation, relation: Relation) -> Result<bool> {
    let order = match equation.difference()? {
        f if f.is_zero() => std::cmp::Ordering::Equal,
        f => match eval::vanishes(&f) {
            Some(true) => std::cmp::Ordering::Equal,
            _ => eval::sign(&f)?.ok_or(EvaluationError::ResourceLimit)?,
        },
    };
    Ok(match relation {
        Relation::Equal => order.is_eq(),
        Relation::Less => order.is_lt(),
        Relation::LessEqual => order.is_le(),
        Relation::Greater => order.is_gt(),
        Relation::GreaterEqual => order.is_ge(),
        Relation::NotEqual => order.is_ne(),
    })
}

pub fn verdict(holds: bool) -> Calculation {
    let (latex, text, notice) =
        if holds { ("\\checkmark", "✓", Notice::Holds) } else { ("\\times", "✗", Notice::Fails) };
    result(latex.into(), text.into(), String::new(), true, notice)
}

/// What an identity still asks of its letters: tan x = tan x needs x ≠ π/2 + πn.
fn required(writer: &Writer, v: char, limits: &[Condition]) -> Result<Vec<String>> {
    let mut written = Vec::new();
    for limit in limits {
        let lines = match limit {
            Condition::NotZero(f) => match solve::zeros(f, v, 0) {
                Some(Zeros::At(roots)) => {
                    let mut each = Vec::new();
                    for root in &roots {
                        let latex = writer.root(v, root, 'n')?.0;
                        each.push(latex.replacen('=', "\\ne ", 1).replacen("\\approx", "\\not\\approx", 1));
                    }
                    each
                }
                _ => vec![format!("{}\\ne 0", writer.latex(f)?)],
            },
            Condition::NotNegative(f) => vec![format!("{}\\ge 0", writer.latex(f)?)],
            Condition::Positive(f) => vec![format!("{}>0", writer.latex(f)?)],
        };
        written.extend(lines);
    }
    written.dedup();
    Ok(written)
}

pub fn stretches(writer: &Writer, v: char, letter: char, all: &Stretches) -> Result<Calculation> {
    let found = &all.pieces[..];
    if found.is_empty() {
        return Ok(empty(v));
    }
    if let [Interval { low: None, high: None, .. }] = found {
        return Ok(everywhere(v));
    }
    let end = |value: &Option<Expr>, sign: &str| -> Result<(String, String)> {
        match value {
            None => Ok((format!("{sign}\\infty"), format!("{sign}∞"))),
            Some(value) if all.period.is_some() => {
                let root = Root { value: value.clone(), period: None, exact: true };
                let period = all.period.as_ref().expect("a period");
                writer.family(&root, period, letter).map(|(latex, text, _)| (latex, text))
            }
            Some(value) => {
                let exact = !value.as_num().is_some_and(|q| q.digits() > 30);
                writer.value(value, exact).map(|(latex, text, _)| (latex, text))
            }
        }
    };
    let (mut latex, mut text) = (Vec::new(), Vec::new());
    for piece in found {
        let ((a, x), (b, y)) = (end(&piece.low, "-")?, end(&piece.high, "")?);
        if piece.low.is_some() && piece.low == piece.high {
            latex.push(format!("\\left\\{{{a}\\right\\}}"));
            text.push(format!("{{{x}}}"));
            continue;
        }
        let (open, close) = (if piece.low_closed { "[" } else { "(" }, if piece.high_closed { "]" } else { ")" });
        latex.push(format!("\\left{open}{a},\\,{b}\\right{close}"));
        text.push(format!("{open}{x}; {y}{close}"));
    }
    // Ends with their turns are long: one piece to a line.
    let row = if all.period.is_some() { 1 } else { 2 };
    let latex = if latex.len() > row {
        let rows: Vec<String> = latex
            .chunks(row)
            .enumerate()
            .map(|(row, pair)| {
                format!("{}{}", if row == 0 { format!("{v}\\in ") } else { "{}\\cup ".into() }, pair.join("\\cup "))
            })
            .collect();
        lines(&rows, 'l')
    } else {
        format!("{v}\\in {}", latex.join("\\cup "))
    };
    let mut text = format!("{v}∈{}", text.join("∪"));
    let mut latex = latex;
    if all.period.is_some() {
        latex = lines(&[latex, format!("{{\\scriptsize {letter}\\in\\mathbb{{Z}}}}")], 'l');
        text = format!("{text}; {letter}∈ℤ");
    }
    Ok(result(latex, text, String::new(), true, Notice::None))
}

fn no_solution(names: &[char]) -> Calculation {
    let mut none = empty(names.first().copied().unwrap_or('x'));
    let names: String = names.iter().map(char::to_string).collect::<Vec<_>>().join(",\\,");
    none.latex = format!("({names})\\in\\varnothing");
    none
}

fn system(writer: &Writer, equations: &[Node]) -> Result<Calculation> {
    let solved = solve::system_with_letters(equations, writer.degrees())?;
    let first = solved.names.first().copied().unwrap_or('x');
    if solved.everywhere {
        return Ok(everywhere(first));
    }
    if solved.found.is_empty() {
        return Ok(no_solution(&solved.names));
    }
    let named = |found: &[(char, Expr)]| -> Result<(Vec<String>, String)> {
        let (mut latex, mut text) = (Vec::new(), Vec::new());
        for (name, value) in found {
            let exact = !value.as_num().is_some_and(|q| q.digits() > 30);
            let shown = if value.has_unknowns() { simplified(value) } else { value.clone() };
            let (one, words) = writer.named(*name, &shown, exact)?;
            latex.push(one);
            text.push(words);
        }
        Ok((latex, text.join(", ")))
    };
    let asks = |equations: &[Node], found: &[(char, Expr)]| -> Result<Option<Vec<String>>> {
        let mut all: Vec<String> = Vec::new();
        let values: Vec<&Expr> = found.iter().map(|(_, value)| value).collect();
        for asks in solve::system_asks(equations, found, writer.degrees())? {
            let Some(needed) = on_letters(writer, &values, asks, &[], true)? else { return Ok(None) };
            for condition in needed {
                if !all.contains(&condition) {
                    all.push(condition);
                }
            }
        }
        Ok(Some(all))
    };
    let excluded: Vec<String> = solved
        .special
        .iter()
        .map(|(name, value)| Ok(format!("{name}\\ne {}", writer.latex(value)?)))
        .collect::<Result<_>>()?;
    let (mut latex, mut text, mut asked) = (Vec::new(), Vec::new(), Vec::new());
    for assignment in &solved.found {
        let Some(mut needed) = asks(equations, assignment)? else { continue };
        needed.extend(excluded.iter().filter(|one| !needed.contains(one)).cloned().collect::<Vec<_>>());
        let (each, words) = named(assignment)?;
        latex.push(each);
        text.push(words);
        asked.push(needed);
    }
    for case in &solved.cases {
        let Some(needed) = asks(&case.equations, &case.found)? else { continue };
        let (mut conditions, at) = given(writer, &case.at)?;
        let (mut each, mut words) = named(&case.found)?;
        if each.is_empty() {
            let any = everywhere(first);
            (each, words) = (vec![any.latex], any.text);
        }
        conditions.extend(needed);
        latex.push(each);
        text.push(format!("{words} ({at})"));
        asked.push(conditions);
    }
    if latex.is_empty() {
        return Ok(no_solution(&solved.names));
    }
    let mut shown: Vec<String> = match &latex[..] {
        [one] => one.clone(),
        several => several.iter().map(|each| each.join(",\\;\\,")).collect(),
    };
    let latex = if asked.windows(2).all(|pair| pair[0] == pair[1]) {
        with_conditions(lines(&shown, 'l'), &asked[0])
    } else {
        let beside = annotate(&mut shown, &asked);
        stacked(&shown, beside)
    };
    Ok(result(latex, text.join("; "), String::new(), true, Notice::None))
}
