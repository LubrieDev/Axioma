// SPDX-License-Identifier: GPL-3.0-only
//! Results that are not a single number: expressions in an unknown,
//! solutions, intervals and infinities, written for the display.

use crate::algebra::{Cross, cross, simplified, substitute};
use crate::eval;
use crate::expr::{self, Expr, mul};
use crate::format::Decimal;
use crate::num::Rational;
use crate::operate::{self, Outcome};
use crate::real::{Real, estimate};
use crate::solve::{self, Condition, Equation, Interval, Root, Stretches, Zeros};
use crate::syntax::{self, Node, Operation, Relation};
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
        | Node::Infinity
        | Node::Call { .. }
        | Node::Compare(..)
        | Node::Chain(..)
        | Node::System(_) => true,
        _ => node.children().into_iter().any(applies),
    }
}

struct Writer {
    options: Options,
}

impl Writer {
    fn degrees(&self) -> bool {
        self.options.angle == AngleUnit::Degrees
    }

    fn text(&self, value: &Expr) -> Result<String> {
        Ok(match self.options.angle {
            AngleUnit::Radians => print::text(value),
            AngleUnit::Degrees => print::text(&expr::in_degrees(value)?),
        })
    }

    fn latex(&self, value: &Expr) -> Result<String> {
        Ok(match self.options.angle {
            // Letters inside sin(…) stand for degrees, so they show as typed.
            AngleUnit::Degrees if value.has_unknowns() => print::latex(&expr::in_degrees(value)?),
            _ => print::latex(value),
        })
    }

    fn decimal(&self, value: &Expr, digits: usize) -> Result<Decimal> {
        Ok(eval::approximate(value)?.shown_with(digits.min(self.options.digits)).display)
    }

    /// LaTeX, text and whether what is shown is the exact value.
    fn value(&self, value: &Expr, exact: bool) -> Result<(String, String, bool)> {
        let wanted = self.options.format == ResultFormat::Exact;
        if value.has_unknowns() || exact && wanted && short(value) {
            return Ok((self.latex(value)?, self.text(value)?, true));
        }
        let shown = self.decimal(value, SOLUTION_DIGITS)?;
        let whole = exact && value.as_num().is_some_and(|q| shown.to_rational() == *q);
        Ok((shown.latex(), shown.text(), whole))
    }

    fn named(&self, name: char, value: &Expr, exact: bool) -> Result<(String, String)> {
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
fn short(value: &Expr) -> bool {
    presentable(value) || print::visible_width(&print::latex(value)) <= 24 && !matches!(value, Expr::Num(_))
}

fn lines(items: &[String], align: char) -> String {
    match items {
        [one] => one.clone(),
        _ => format!("\\begin{{array}}{{@{{}}{align}@{{}}}}{}\\end{{array}}", items.join("\\\\[4pt]")),
    }
}

fn result(latex: String, text: String, continuation: String, exact: bool, notice: Notice) -> Calculation {
    Calculation {
        exact: if exact { text.clone() } else { String::new() },
        precise: String::new(),
        display: text.clone(),
        continuation,
        text,
        latex,
        exact_display: exact,
        notice,
    }
}

pub fn build(node: &Node, options: Options, source: &str) -> Result<Calculation> {
    let writer = Writer { options };
    let node = node.ungrouped();
    if let Node::Call { operation: Operation::Solve, variable, arguments, .. } = node {
        return equation(&writer, &arguments[0], *variable);
    }
    match node {
        Node::Compare(..) => equation(&writer, node, None),
        Node::Chain(..) => together(&writer, std::slice::from_ref(node)),
        Node::System(equations) => {
            let equal = |node: &Node| matches!(node.ungrouped(), Node::Compare(_, Relation::Equal, _));
            if equations.iter().all(equal) { system(&writer, equations) } else { together(&writer, equations) }
        }
        Node::Infinity => Err(EvaluationError::NotSupported),
        _ => match operate::outcome(node, writer.degrees())? {
            Outcome::Infinite(negative) => {
                let sign = if negative { "-" } else { "" };
                Ok(result(format!("{sign}\\infty"), format!("{sign}∞"), String::new(), true, Notice::None))
            }
            Outcome::Decimal(value) => {
                let shown = Decimal::of_rational(&decimal_of(value), DOUBLE_DIGITS.min(options.digits));
                let latex = format!("\\approx {}", shown.latex());
                Ok(result(latex, shown.text(), shown.text(), false, Notice::Quadrature))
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
                let mut latex = with_conditions(writer.latex(&found)?, &conditions);
                if let (Node::Call { operation: Operation::Factor, .. }, [v], true) =
                    (node, &crate::algebra::unknowns(&found)[..], conditions.is_empty())
                {
                    if let Some(cross) = cross(&found, *v) {
                        latex = format!(
                            "\\begin{{array}}[t]{{@{{}}r@{{}}}}{latex}\\\\[4pt]{{\\scriptstyle {}}}\\end{{array}}",
                            check(&cross)
                        );
                    }
                }
                let shown = print::text(&found);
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
        },
    }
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

fn again(text: &str) -> String {
    let candidate = format!("({text})");
    let fits = candidate.chars().count() <= crate::MAX_SOURCE_CHARS / 2 && syntax::parse(&candidate).is_ok();
    if fits { candidate } else { String::new() }
}

fn decimal_of(value: f64) -> Rational {
    let text = format!("{:.16e}", value.abs());
    let (mantissa, exponent) = text.split_once('e').expect("scientific notation");
    let (whole, fraction) = mantissa.split_once('.').expect("decimals");
    let scale = Rational::from_i64(10).pow(exponent.parse().expect("exponent")).expect("nonzero");
    let q = Rational::parse_decimal(whole, fraction).mul(&scale);
    if value < 0.0 { q.neg() } else { q }
}

/// Points and ranges that the input leaves out and the result no longer shows:
/// (x² − 1)/(x − 1) is x + 1 only for x ≠ 1.
fn excluded(node: &Node, shown: &Expr, degrees: bool) -> Vec<String> {
    let body = match node {
        Node::Call { operation: Operation::Factor | Operation::Expand, arguments, .. } => &arguments[0],
        Node::Call { .. } => return Vec::new(),
        other => other,
    };
    let [v] = body.free_variables()[..] else { return Vec::new() };
    let mut found = Vec::new();
    solve::conditions(body, degrees, &mut found);
    let (before, after) = (Real::of_node(body, v, degrees), Real::of_expr(shown, v));
    let mut written = Vec::new();
    for condition in found {
        let line = match &condition {
            Condition::NotZero(f) => {
                let Some(Zeros::At(roots)) = solve::zeros(f, v, 0) else { continue };
                let lost: Vec<String> = roots
                    .iter()
                    .filter(|root| root.period.is_none() && root.exact)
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
                    before.at(x).is_nan() && after.at(x).is_finite()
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

fn with_conditions(latex: String, conditions: &[String]) -> String {
    if conditions.is_empty() {
        return latex;
    }
    let small = format!("{{\\scriptstyle {}}}", conditions.join(",\\;\\,"));
    format!("\\begin{{array}}[t]{{@{{}}r@{{}}}}{latex}\\\\[4pt]{small}\\end{{array}}")
}

fn everywhere(v: char) -> Calculation {
    result(format!("{v}\\in\\mathbb{{R}}"), format!("{v}∈ℝ"), String::new(), true, Notice::AllReals)
}

fn empty(v: char) -> Calculation {
    result(format!("{v}\\in\\varnothing"), format!("{v}∈∅"), String::new(), true, Notice::NoSolution)
}

fn equation(writer: &Writer, node: &Node, variable: Option<char>) -> Result<Calculation> {
    let degrees = writer.degrees();
    let (left, relation, right) = match node.ungrouped() {
        Node::Compare(left, relation, right) => (&**left, *relation, Some(&**right)),
        other => (other, Relation::Equal, None),
    };
    let names = node.free_variables();
    let v = variable.unwrap_or_else(|| syntax::preferred(&names));
    let equation = Equation { left, right, v, degrees };
    if names.is_empty() {
        return holds(&equation, relation).map(verdict);
    }
    if relation != Relation::Equal {
        return stretches(writer, v, letter_beside(&names), &equation.intervals(relation)?);
    }
    let solution = equation.solve()?;
    if let Some(pieces) = &solution.pieces {
        return stretches(writer, v, letter_beside(&names), pieces);
    }
    let Zeros::At(roots) = solution.zeros else {
        let mut all = everywhere(v);
        all.latex = with_conditions(all.latex, &required(writer, v, &solution.limits)?);
        return Ok(all);
    };
    listed(writer, v, letter_beside(&names), roots, solution.searched)
}

/// The letter that counts turns, unless the source uses it.
fn letter_beside(names: &[char]) -> char {
    if names.contains(&'n') { 'k' } else { 'n' }
}

fn listed(writer: &Writer, v: char, letter: char, mut roots: Vec<Root>, searched: bool) -> Result<Calculation> {
    if roots.len() > MAX_ROOTS {
        // The ones nearest to zero are the ones worth reading.
        let size = |root: &Root| estimate(&root.value).abs();
        roots.sort_by(|a, b| size(a).total_cmp(&size(b)));
    }
    let notice = if searched { Notice::Searched } else { Notice::None };
    if roots.is_empty() {
        return if searched { Err(EvaluationError::NotSupported) } else { Ok(empty(v)) };
    }
    let mut written: Vec<(String, String)> =
        roots.iter().take(MAX_ROOTS).map(|root| writer.root(v, root, letter)).collect::<Result<_>>()?;
    let families = roots.iter().any(|root| root.period.is_some());
    let mut shown: Vec<String> = written.iter().map(|(latex, _)| latex.clone()).collect();
    if shown.len() > 5 {
        shown = shown.chunks(2).map(|pair| pair.join(",\\quad ")).collect();
    }
    if roots.len() > MAX_ROOTS {
        shown.push("\\dots".into());
        written.push((String::new(), "…".into()));
    }
    if families {
        shown.push(format!("{{\\scriptstyle {letter}\\in\\mathbb{{Z}}}}"));
        written.push((String::new(), format!("{letter}∈ℤ")));
    }
    let text = written.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("; ");
    let again = match &roots[..] {
        [one] if one.period.is_none() && one.exact => again(&writer.text(&one.value)?),
        [one] if one.period.is_none() => writer.decimal(&one.value, 30)?.text(),
        _ => String::new(),
    };
    let exact = roots.iter().all(|root| root.exact) && writer.options.format == ResultFormat::Exact;
    Ok(result(lines(&shown, 'l'), text, again, exact, notice))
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
        Some(points) if !points.is_empty() => listed(writer, v, letter_beside(&names), points, false),
        _ => stretches(writer, v, letter_beside(&names), &common),
    }
}

/// A relation between numbers is true or false.
fn holds(equation: &Equation, relation: Relation) -> Result<bool> {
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

fn verdict(holds: bool) -> Calculation {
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

fn stretches(writer: &Writer, v: char, letter: char, all: &Stretches) -> Result<Calculation> {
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
        latex = lines(&[latex, format!("{{\\scriptstyle {letter}\\in\\mathbb{{Z}}}}")], 'l');
        text = format!("{text}; {letter}∈ℤ");
    }
    Ok(result(latex, text, String::new(), true, Notice::None))
}

fn system(writer: &Writer, equations: &[Node]) -> Result<Calculation> {
    let solved = solve::system(equations, writer.degrees())?;
    let first = solved.names.first().copied().unwrap_or('x');
    if solved.everywhere {
        return Ok(everywhere(first));
    }
    if solved.found.is_empty() {
        let names: String = solved.names.iter().map(char::to_string).collect::<Vec<_>>().join(",\\,");
        let mut none = empty(first);
        none.latex = format!("({names})\\in\\varnothing");
        return Ok(none);
    }
    let (mut latex, mut text) = (Vec::new(), Vec::new());
    for assignment in &solved.found {
        let each = assignment
            .iter()
            .map(|(name, value)| {
                let exact = !value.as_num().is_some_and(|q| q.digits() > 30);
                let shown = if value.has_unknowns() { simplified(value) } else { value.clone() };
                writer.named(*name, &shown, exact)
            })
            .collect::<Result<Vec<_>>>()?;
        if solved.found.len() == 1 {
            latex = each.iter().map(|(latex, _)| latex.clone()).collect();
        } else {
            latex.push(each.iter().map(|(latex, _)| latex.as_str()).collect::<Vec<_>>().join(",\\;\\,"));
        }
        text.push(each.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join(", "));
    }
    Ok(result(lines(&latex, 'l'), text.join("; "), String::new(), true, Notice::None))
}
