// SPDX-License-Identifier: GPL-3.0-only
//! Student's t, and confidence intervals and hypothesis tests from the summary
//! of a sample.

use crate::answer::{Writer, decimal_of, lines, result};
use crate::chance::{between, inverse_normal, number};
use crate::format::Decimal;
use crate::syntax::{Node, Operation};
use crate::{Calculation, EvaluationError, Notice};
use std::f64::consts::PI;

type Result<T> = std::result::Result<T, EvaluationError>;

const DIGITS: usize = 6;
const MAX_SAMPLE: f64 = 1e7;

fn ln_gamma(x: f64) -> f64 {
    // Stirling's series, after moving the argument where it converges fast.
    let (mut x, mut shift) = (x, 0.0);
    while x < 10.0 {
        shift -= x.ln();
        x += 1.0;
    }
    let inverse = 1.0 / (x * x);
    let series = (1.0 / 12.0 - inverse * (1.0 / 360.0 - inverse * (1.0 / 1260.0 - inverse / 1680.0))) / x;
    shift + (x - 0.5) * x.ln() - x + 0.5 * (2.0 * PI).ln() + series
}

/// The continued fraction of the incomplete beta function, by Lentz's method.
fn beta_fraction(a: f64, b: f64, x: f64) -> f64 {
    let floor = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let (mut c, mut d) = (1.0, 1.0 / floor(1.0 - (a + b) * x / (a + 1.0)));
    let mut value = d;
    for m in 1..10_000 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        let mut change = 1.0;
        for step in [even, odd] {
            d = 1.0 / floor(1.0 + step * d);
            c = floor(1.0 + step / c);
            change = d * c;
            value *= change;
        }
        if (change - 1.0).abs() < 1e-15 {
            break;
        }
    }
    value
}

/// The regularised incomplete beta function.
fn beta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        front * beta_fraction(a, b, x) / a
    } else {
        1.0 - front * beta_fraction(b, a, 1.0 - x) / b
    }
}

/// The area above `t` under Student's curve.
fn above(t: f64, freedom: f64) -> f64 {
    if t.is_infinite() {
        return if t > 0.0 { 0.0 } else { 1.0 };
    }
    let tail = beta(freedom / 2.0, 0.5, freedom / (freedom + t * t)) / 2.0;
    if t >= 0.0 { tail } else { 1.0 - tail }
}

fn student_between(low: f64, high: f64, freedom: f64) -> f64 {
    // Mirrored into the upper tail, where the digits are.
    if high <= 0.0 { above(-high, freedom) - above(-low, freedom) } else { above(low, freedom) - above(high, freedom) }
}

/// The value with `area` to its left.
fn student_point(area: f64, freedom: f64) -> f64 {
    if area == 0.5 {
        return 0.0;
    }
    let tail = area.min(1.0 - area);
    let mut high = 1.0;
    while above(high, freedom) > tail && high < 1e300 {
        high *= 2.0;
    }
    let mut low = 0.0;
    for _ in 0..200 {
        let middle = (low + high) / 2.0;
        if above(middle, freedom) > tail { low = middle } else { high = middle }
    }
    let point = (low + high) / 2.0;
    if area < 0.5 { -point } else { point }
}

fn require(holds: bool) -> Result<()> {
    if holds { Ok(()) } else { Err(EvaluationError::Undefined) }
}

fn sample(n: f64, least: f64) -> Result<f64> {
    require(n >= least && n.fract() == 0.0)?;
    if n > MAX_SAMPLE { Err(EvaluationError::OutOfRange) } else { Ok(n) }
}

fn numbers<const N: usize>(arguments: &[Node], degrees: bool) -> Result<[f64; N]> {
    let values = arguments.iter().map(|node| number(node, degrees)).collect::<Result<Vec<_>>>()?;
    values.try_into().map_err(|_| EvaluationError::NotSupported)
}

/// `tcdf(a; b; freedom)` and `invt(p; freedom)`.
pub fn student(operation: Operation, arguments: &[Node], degrees: bool) -> Result<f64> {
    if operation == Operation::StudentArea {
        let [low, high, freedom] = numbers(arguments, degrees)?;
        require(freedom > 0.0 && freedom <= MAX_SAMPLE)?;
        return Ok(student_between(low, high, freedom));
    }
    let [area, freedom] = numbers(arguments, degrees)?;
    require(area > 0.0 && area < 1.0 && freedom > 0.0 && freedom <= MAX_SAMPLE)?;
    Ok(student_point(area, freedom))
}

pub struct Interval {
    pub parameter: (&'static str, &'static str),
    pub centre: f64,
    pub margin: f64,
    pub critical: (&'static str, f64),
}

pub fn interval(operation: Operation, arguments: &[Node], degrees: bool) -> Result<Interval> {
    let level_of = |level: f64| require(level > 0.0 && level < 1.0).map(|()| (1.0 + level) / 2.0);
    if operation == Operation::ProportionInterval {
        let [successes, n, level] = numbers(arguments, degrees)?;
        let n = sample(n, 1.0)?;
        require(successes >= 0.0 && successes <= n && successes.fract() == 0.0)?;
        let share = successes / n;
        let critical = inverse_normal(level_of(level)?);
        let margin = critical * (share * (1.0 - share) / n).sqrt();
        return Ok(Interval { parameter: ("p", "p"), centre: share, margin, critical: ("z", critical) });
    }
    let [mean, deviation, n, level] = numbers(arguments, degrees)?;
    let student = operation == Operation::TInterval;
    let n = sample(n, if student { 2.0 } else { 1.0 })?;
    require(deviation > 0.0 && deviation.is_finite() && mean.is_finite())?;
    let area = level_of(level)?;
    let critical = if student { ("t", student_point(area, n - 1.0)) } else { ("z", inverse_normal(area)) };
    let margin = critical.1 * deviation / n.sqrt();
    Ok(Interval { parameter: ("\\mu", "μ"), centre: mean, margin, critical })
}

/// The statistic and the chances of a value at least as far, above and below.
pub fn test(operation: Operation, arguments: &[Node], degrees: bool) -> Result<(&'static str, f64, [f64; 3])> {
    let normal =
        |z: f64| [2.0 * between(z.abs(), f64::INFINITY), between(z, f64::INFINITY), between(f64::NEG_INFINITY, z)];
    if operation == Operation::ProportionTest {
        let [successes, n, expected] = numbers(arguments, degrees)?;
        let n = sample(n, 1.0)?;
        require(successes >= 0.0 && successes <= n && successes.fract() == 0.0 && expected > 0.0 && expected < 1.0)?;
        let z = (successes / n - expected) / (expected * (1.0 - expected) / n).sqrt();
        return Ok(("z", z, normal(z)));
    }
    let [mean, expected, deviation, n] = numbers(arguments, degrees)?;
    let student = operation == Operation::TTest;
    let n = sample(n, if student { 2.0 } else { 1.0 })?;
    require(deviation > 0.0 && deviation.is_finite() && mean.is_finite() && expected.is_finite())?;
    let value = (mean - expected) / (deviation / n.sqrt());
    Ok(if student {
        let freedom = n - 1.0;
        ("t", value, [2.0 * above(value.abs(), freedom), above(value, freedom), above(-value, freedom)])
    } else {
        ("z", value, normal(value))
    })
}

pub fn build(writer: &Writer, operation: Operation, arguments: &[Node]) -> Result<Calculation> {
    let degrees = writer.degrees();
    let digits = DIGITS.min(writer.options.digits);
    let shown = |value: f64| Decimal::of_rational(&decimal_of(value), digits);
    if matches!(operation, Operation::StudentArea | Operation::StudentPoint) {
        let value = shown(student(operation, arguments, degrees)?);
        let text = value.text();
        return Ok(result(format!("\\approx {}", value.latex()), text.clone(), text, false, Notice::None));
    }
    let mut latex = Vec::new();
    let mut text = Vec::new();
    if matches!(operation, Operation::ZTest | Operation::TTest | Operation::ProportionTest) {
        let (name, statistic, [both, upper, lower]) = test(operation, arguments, degrees)?;
        let value = shown(statistic);
        latex.push(format!("{name}\\approx {}", value.latex()));
        text.push(format!("{name}≈{}", value.text()));
        for (side, plain, chance) in [("\\ne", "≠", both), (">", ">", upper), ("<", "<", lower)] {
            let value = shown(chance);
            latex.push(format!("P_{{{side}}}\\approx {}", value.latex()));
            text.push(format!("P({plain})≈{}", value.text()));
        }
    } else {
        let found = interval(operation, arguments, degrees)?;
        let (low, high) = (shown(found.centre - found.margin), shown(found.centre + found.margin));
        let (name, plain) = found.parameter;
        latex.push(format!("{name}\\in\\left({},\\;{}\\right)", low.latex(), high.latex()));
        text.push(format!("{plain}∈({}, {})", low.text(), high.text()));
        for (name, value) in [("E", found.margin), found.critical] {
            let value = shown(value);
            latex.push(format!("{name}\\approx {}", value.latex()));
            text.push(format!("{name}≈{}", value.text()));
        }
    }
    Ok(result(lines(&latex, 'l'), text.join(", "), String::new(), false, Notice::None))
}
