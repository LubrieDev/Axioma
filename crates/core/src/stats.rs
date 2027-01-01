// SPDX-License-Identifier: GPL-3.0-only
//! Averages, dispersion and regression. Polynomial fits are exact; the others
//! are straight lines on logarithms, in double precision.
//! Adapted from LMath's `regresion`.

use crate::algebra::{div, sqrt, sub};
use crate::answer::{Writer, again, decimal_of, lines, result};
use crate::calculus::solve_linear;
use crate::eval;
use crate::expr::{Expr, add, int, ln, lower, mul, pow};
use crate::nonlinear;
use crate::num::Rational;
use crate::operate::{Outcome, listed};
use crate::poly::to_f64;
use crate::syntax::{Constant, Model, Node, Operation};
use crate::{Calculation, EvaluationError, Notice, ResultFormat};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const FIT_DIGITS: usize = 8;
/// Longer fractions than this read better as decimals.
const MAX_FRACTION_DIGITS: usize = 7;

/// The numbers given one by one or as the entries of one matrix.
fn entries(arguments: &[Node]) -> Vec<&Node> {
    match arguments {
        [only] => match only.ungrouped() {
            Node::Matrix { cells, .. } => cells.iter().collect(),
            _ => vec![only],
        },
        _ => arguments.iter().collect(),
    }
}

pub fn numbers(arguments: &[Node], degrees: bool) -> Result<Vec<Expr>> {
    entries(arguments).into_iter().map(|node| lower(node, degrees)).collect()
}

fn known(values: &[Expr]) -> Result<()> {
    if values.iter().any(Expr::has_unknowns) { Err(EvaluationError::NotSupported) } else { Ok(()) }
}

fn mean(values: &[Expr]) -> Result<Expr> {
    div(add(values.to_vec())?, int(values.len() as i64))
}

fn variance(values: &[Expr], population: bool) -> Result<Expr> {
    let below = values.len() as i64 - i64::from(!population);
    if below == 0 {
        return Err(EvaluationError::Undefined);
    }
    let middle = mean(values)?;
    let squares = values.iter().map(|value| pow(sub(value.clone(), middle.clone())?, int(2)));
    div(add(squares.collect::<Result<_>>()?)?, int(below))
}

fn order(a: &Expr, b: &Expr) -> Result<Ordering> {
    match (a.as_num(), b.as_num()) {
        (Some(a), Some(b)) => Ok(a.cmp(b)),
        _ => eval::sign(&sub(a.clone(), b.clone())?)?.ok_or(EvaluationError::ResourceLimit),
    }
}

pub fn sorted(mut values: Vec<Expr>) -> Result<Vec<Expr>> {
    let mut failure = None;
    values.sort_by(|a, b| {
        order(a, b).unwrap_or_else(|error| {
            failure = Some(error);
            Ordering::Equal
        })
    });
    failure.map_or(Ok(values), Err)
}

pub fn outcome(operation: Operation, arguments: &[Node], degrees: bool) -> Result<Outcome> {
    if let Operation::Regression(model) = operation {
        return fit(model, arguments, degrees)?.value().map(Outcome::Value);
    }
    let values = numbers(arguments, degrees)?;
    match operation {
        Operation::Mean => mean(&values).map(Outcome::Value),
        Operation::Variance(population) => variance(&values, population).map(Outcome::Value),
        Operation::Deviation(population) => sqrt(variance(&values, population)?).map(Outcome::Value),
        Operation::Median => {
            known(&values)?;
            let values = sorted(values)?;
            let half = values.len() / 2;
            if values.len() % 2 == 1 {
                return Ok(Outcome::Value(values[half].clone()));
            }
            mean(&values[half - 1..=half]).map(Outcome::Value)
        }
        _ => {
            known(&values)?;
            let mut groups: Vec<(Expr, usize)> = Vec::new();
            for value in sorted(values)? {
                match groups.last_mut() {
                    Some((last, count)) if order(last, &value)? == Ordering::Equal => *count += 1,
                    _ => groups.push((value, 1)),
                }
            }
            let most = groups.iter().map(|(_, count)| *count).max().expect("some data");
            // Data that never repeat have no mode.
            if most == 1 && groups.len() > 1 {
                return Ok(Outcome::Written { latex: "\\varnothing".into(), text: "∅".into(), value: None });
            }
            let found: Vec<Expr> = groups.into_iter().filter(|(_, count)| *count == most).map(|(v, _)| v).collect();
            Ok(if let [one] = &found[..] { Outcome::Value(one.clone()) } else { listed(found) })
        }
    }
}

struct Fit {
    model: Model,
    /// From the constant term up, or a and b of a·e^(bx), a + b·ln x and a·x^b.
    coefficients: Vec<Rational>,
    exact: bool,
    /// The share of the variation that the curve explains, unless all the data are equal.
    determination: Option<Rational>,
}

pub type Points = Vec<(Rational, Rational)>;

pub fn points(arguments: &[Node], degrees: bool) -> Result<(Points, bool)> {
    let values = numbers(arguments, degrees)?;
    known(&values)?;
    let mut exact = true;
    let mut decimals = Vec::new();
    for value in &values {
        decimals.push(match value.as_num() {
            Some(q) => q.clone(),
            None => {
                exact = false;
                eval::approximate(value)?.precise.to_rational()
            }
        });
    }
    let across = match arguments {
        // Two rows with the x above the y, unless the rows are the points.
        [only] => matches!(only.ungrouped(), Node::Matrix { rows: 2, cells } if cells.len() != 4),
        _ => false,
    };
    if let [Node::Matrix { rows, cells }] = arguments {
        if !across && cells.len() != rows * 2 {
            return Err(EvaluationError::Undefined);
        }
    }
    if decimals.len() % 2 == 1 {
        return Err(EvaluationError::Undefined);
    }
    let half = decimals.len() / 2;
    let point = |i: usize| {
        let (x, y) = if across { (i, half + i) } else { (2 * i, 2 * i + 1) };
        (decimals[x].clone(), decimals[y].clone())
    };
    Ok(((0..half).map(point).collect(), exact))
}

/// The polynomial of least squares, by its normal equations.
fn polynomial(points: &Points, degree: usize) -> Result<Vec<Rational>> {
    let mut distinct: Vec<&Rational> = points.iter().map(|(x, _)| x).collect();
    distinct.sort();
    distinct.dedup();
    if distinct.len() <= degree {
        return Err(EvaluationError::Undefined);
    }
    solve_linear(normal_equations(points, degree)).ok_or(EvaluationError::Undefined)
}

/// The sums of least squares, with the independent terms in the last column.
pub fn normal_equations(points: &Points, degree: usize) -> Vec<Vec<Rational>> {
    let mut rows = vec![vec![Rational::zero(); degree + 2]; degree + 1];
    for (x, y) in points {
        let mut powers = vec![Rational::one()];
        for _ in 0..2 * degree {
            powers.push(powers.last().expect("a power").mul(x));
        }
        for (i, row) in rows.iter_mut().enumerate() {
            for (j, entry) in row.iter_mut().enumerate() {
                let term = if j <= degree { powers[i + j].clone() } else { powers[i].mul(y) };
                *entry = entry.add(&term);
            }
        }
    }
    rows
}

fn fit(model: Model, arguments: &[Node], degrees: bool) -> Result<Fit> {
    let (points, exact) = points(arguments, degrees)?;
    let degree = match model {
        Model::Quadratic => 2,
        Model::Cubic => 3,
        _ => 1,
    };
    let straight = matches!(model, Model::Linear | Model::Quadratic | Model::Cubic);
    // How well a line fits what it was fitted to: the logarithms, if they were taken.
    let mut measured = points.clone();
    let mut line = None;
    let coefficients = if straight {
        polynomial(&points, degree)?
    } else {
        let logarithm = |q: &Rational| {
            let q = to_f64(q);
            if q > 0.0 { Ok(decimal_of(q.ln())) } else { Err(EvaluationError::NotReal) }
        };
        let across = matches!(model, Model::Logarithmic | Model::Power);
        let above = matches!(model, Model::Exponential | Model::Power);
        let moved = points.iter().map(|(x, y)| {
            let x = if across { logarithm(x)? } else { x.clone() };
            Ok((x, if above { logarithm(y)? } else { y.clone() }))
        });
        let moved: Points = moved.collect::<Result<_>>()?;
        let mut found = polynomial(&moved, 1)?;
        // What the rounded logarithms leave of a zero.
        let largest = |sizes: &mut dyn Iterator<Item = f64>| sizes.fold(0.0, |a: f64, b| a.max(b.abs()));
        let width = largest(&mut moved.iter().map(|(x, _)| to_f64(x)));
        let height = largest(&mut moved.iter().map(|(_, y)| to_f64(y)));
        for (c, size) in found.iter_mut().zip([1.0, width]) {
            if to_f64(c).abs() * size < 1e-13 * height {
                *c = Rational::zero();
            }
        }
        measured = moved;
        line = Some(found.clone());
        if above {
            found[0] = decimal_of(to_f64(&found[0]).exp());
        }
        found
    };
    let mut found = Fit { model, coefficients, exact: exact && straight, determination: None };
    let count = Rational::from_i64(measured.len() as i64);
    let total = measured.iter().fold(Rational::zero(), |sum, (_, y)| sum.add(y));
    let middle = total.div(&count).ok_or(EvaluationError::Undefined)?;
    let squares = |values: Vec<Rational>| values.iter().fold(Rational::zero(), |sum, q| sum.add(&q.mul(q)));
    let spread = squares(measured.iter().map(|(_, y)| y.sub(&middle)).collect());
    let line = line.as_ref().unwrap_or(&found.coefficients);
    let at = |x: &Rational| line.iter().rev().fold(Rational::zero(), |sum, c| sum.mul(x).add(c));
    let missed = squares(measured.iter().map(|(x, y)| y.sub(&at(x))).collect());
    found.determination = missed.div(&spread).map(|share| Rational::one().sub(&share));
    Ok(found)
}

impl Fit {
    /// The fitted curve as a function of x.
    fn value(&self) -> Result<Expr> {
        let x = || Expr::Var('x');
        let c = |i: usize| Expr::Num(self.coefficients[i].clone());
        match self.model {
            Model::Exponential => mul(vec![c(0), pow(Expr::Const(Constant::E), mul(vec![c(1), x()])?)?]),
            Model::Logarithmic => add(vec![c(0), mul(vec![c(1), ln(x())?])?]),
            Model::Power => mul(vec![c(0), pow(x(), c(1))?]),
            _ => {
                let terms = (0..self.coefficients.len()).map(|i| match i {
                    0 => Ok(c(0)),
                    _ => mul(vec![c(i), pow(x(), int(i as i64))?]),
                });
                add(terms.collect::<Result<_>>()?)
            }
        }
    }
}

/// The parameters of a curve that no logarithm turns into a line, and the share it explains.
pub fn curved(model: Model, arguments: &[Node], degrees: bool) -> Result<(Vec<f64>, f64)> {
    let (points, _) = points(arguments, degrees)?;
    let points: Vec<(f64, f64)> = points.iter().map(|(x, y)| (to_f64(x), to_f64(y))).collect();
    let mut found = nonlinear::fit(model, &points)?;
    let middle = points.iter().map(|(_, y)| y).sum::<f64>() / points.len() as f64;
    let spread: f64 = points.iter().map(|(_, y)| (y - middle).powi(2)).sum();
    let share = 1.0 - nonlinear::missed(model, &found, &points) / spread;
    // The x inside sin(…) stands for degrees there.
    if degrees && model == Model::Sinusoidal {
        found[1] = found[1].to_degrees();
        found[2] = found[2].to_degrees();
    }
    Ok((found, share))
}

fn curve(writer: &Writer, model: Model, arguments: &[Node]) -> Result<Calculation> {
    let (found, share) = curved(model, arguments, writer.degrees())?;
    let largest = found.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
    let digits = FIT_DIGITS.min(writer.options.digits);
    let shown = |value: f64| {
        // What rounding leaves of a zero.
        let value = if value.abs() < 1e-11 * largest { 0.0 } else { value };
        crate::format::Decimal::of_rational(&decimal_of(value), digits)
    };
    let (mut latex, mut text) = (String::new(), String::new());
    let mut write = |a: &str, b: &str| {
        latex.push_str(a);
        text.push_str(b);
    };
    let scale = |value: f64| {
        let shown = shown(value);
        match shown.text().as_str() {
            "1" => (String::new(), String::new()),
            "-1" => ("-".into(), "-".into()),
            _ => (shown.latex(), shown.text()),
        }
    };
    let signed = |value: f64| {
        let shown = shown(value);
        let sign = if shown.text().starts_with('-') { "" } else { "+" };
        let nothing = shown.text() == "0";
        let line = |text: String| if nothing { String::new() } else { format!("{sign}{text}") };
        (line(shown.latex()), line(shown.text()))
    };
    if model == Model::Sinusoidal {
        let ([a, b], [c, d]) = ([scale(found[0]), scale(found[1])], [signed(found[2]), signed(found[3])]);
        write(&format!("{}\\sin({}x{}){}", a.0, b.0, c.0, d.0), &format!("{}sin({}x{}){}", a.1, b.1, c.1, d.1));
    } else {
        let (a, b, c) = (scale(found[0]), scale(-found[1]), shown(found[2]));
        write(
            &format!("\\frac{{{}}}{{1+{}\\,e^{{{}x}}}}", c.latex(), a.0, b.0),
            &format!("{}/(1+{}e^({}x))", c.text(), a.1, b.1),
        );
    }
    let size = crate::format::Decimal::of_rational(&decimal_of(share), 6);
    let mark = if (to_f64(&size.to_rational()) - share).abs() < 1e-13 { ("=", "=") } else { ("\\approx ", "≈") };
    let rows = [format!("y\\approx {latex}"), format!("R^{{2}}{}{}", mark.0, size.latex())];
    let words = format!("y≈{text}; R²{}{}", mark.1, size.text());
    Ok(result(lines(&rows, 'l'), words, again(&text), false, Notice::None))
}

/// y = 2x + 1 with how well it fits below.
pub fn regression(writer: &Writer, model: Model, arguments: &[Node]) -> Result<Calculation> {
    if matches!(model, Model::Sinusoidal | Model::Logistic) {
        return curve(writer, model, arguments);
    }
    let fit = fit(model, arguments, writer.degrees())?;
    let exact = fit.exact
        && writer.options.format == ResultFormat::Exact
        && fit.coefficients.iter().all(|c| c.digits() <= MAX_FRACTION_DIGITS);
    let mut whole = true;
    let mut number = |q: &Rational| -> Result<(String, String)> {
        let value = Expr::Num(q.clone());
        if exact {
            return Ok((crate::print::latex(&value), crate::print::text(&value)));
        }
        let shown = writer.decimal(&value, FIT_DIGITS)?;
        whole &= fit.exact && shown.to_rational() == *q;
        Ok((shown.latex(), shown.text()))
    };
    let (mut latex, mut text) = (String::new(), String::new());
    let mut term = |c: &Rational, suffix: (&str, &str), first: bool| -> Result<()> {
        if c.is_zero() && !first {
            return Ok(());
        }
        let (a, b) = number(c)?;
        let one = c.abs().is_one() && !suffix.0.is_empty();
        // 3/2x would read as 3/(2x).
        let b = match b.strip_prefix('-') {
            _ if suffix.1.is_empty() || !b.contains('/') => b,
            Some(size) => format!("-({size})"),
            None => format!("({b})"),
        };
        for (line, shown, suffix) in [(&mut latex, a, suffix.0), (&mut text, b, suffix.1)] {
            if !line.is_empty() && !shown.starts_with('-') {
                line.push('+');
            }
            line.push_str(if one { shown.trim_end_matches('1') } else { &shown });
            line.push_str(suffix);
        }
        Ok(())
    };
    let c = &fit.coefficients;
    match model {
        Model::Exponential | Model::Power if c[1].is_zero() => term(&c[0], ("", ""), true)?,
        Model::Exponential | Model::Power => {
            if !c[0].is_one() {
                term(&c[0], ("", ""), true)?;
            }
            let (a, b) = {
                let shown = writer.decimal(&Expr::Num(c[1].clone()), FIT_DIGITS)?;
                // The logarithms leave a rest behind an exact 2.
                let exponent = to_f64(&c[1]);
                whole &= (to_f64(&shown.to_rational()) - exponent).abs() < 1e-13 * exponent.abs();
                (shown.latex(), shown.text())
            };
            let (a, b) = if model == Model::Power {
                let plain = b.chars().all(|c| c.is_ascii_digit());
                (format!("\\,x^{{{a}}}"), if plain { format!("x^{b}") } else { format!("x^({b})") })
            } else {
                (format!("\\,e^{{{a}x}}"), format!("e^({b}x)"))
            };
            latex.push_str(&a);
            text.push_str(&b);
        }
        Model::Logarithmic => {
            term(&c[0], ("", ""), false)?;
            term(&c[1], ("\\ln(x)", "ln(x)"), false)?;
        }
        _ => {
            for power in (0..c.len()).rev() {
                let suffix = match power {
                    0 => (String::new(), String::new()),
                    1 => ("x".into(), "x".into()),
                    n => (format!("x^{{{n}}}"), format!("x^{n}")),
                };
                term(&c[power], (&suffix.0, &suffix.1), false)?;
            }
        }
    }
    if latex.is_empty() {
        (latex, text) = ("0".into(), "0".into());
    }
    let mut rows = vec![format!("y{}{latex}", if whole { "=" } else { "\\approx " })];
    let mut words = vec![format!("y{}{text}", if whole { "=" } else { "≈" })];
    let mut share = |name: (&str, &str), value: f64| {
        let shown = crate::format::Decimal::of_rational(&decimal_of(value), 6);
        // 0.9999999 must not read as a perfect fit.
        let same = (to_f64(&shown.to_rational()) - value).abs() < 1e-13;
        rows.push(format!("{}{}{}", name.0, if same { "=" } else { "\\approx " }, shown.latex()));
        words.push(format!("{}{}{}", name.1, if same { "=" } else { "≈" }, shown.text()));
    };
    if let Some(determination) = &fit.determination {
        let size = to_f64(determination);
        if model == Model::Linear {
            share(("r", "r"), size.max(0.0).sqrt() * if c[1].is_negative() { -1.0 } else { 1.0 });
        }
        share(("R^{2}", "R²"), size);
    }
    Ok(result(lines(&rows, 'l'), words.join("; "), again(&text), whole, Notice::None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::real::estimate;

    #[test]
    fn fits_pass_through_their_points() {
        let nodes = |source: &str| match *crate::syntax::parse(source).unwrap() {
            Node::Call { arguments, .. } => arguments,
            _ => unreachable!(),
        };
        let found = fit(Model::Cubic, &nodes("cubicreg(0;1;1;3;2;11;3;31)"), false).unwrap();
        assert_eq!(found.determination, Some(Rational::one()));
        assert_eq!(estimate(&crate::algebra::substitute(&found.value().unwrap(), 'x', &int(4)).unwrap()), 69.0);
    }
}
