// SPDX-License-Identifier: GPL-3.0-only
//! Binomial and normal probabilities, and the quartiles of a list.

use crate::algebra::{div, sub};
use crate::answer::{Writer, decimal_of, lines, result};
use crate::expr::{Expr, add, int, mul, pow};
use crate::format::Decimal;
use crate::num::Rational;
use crate::operate::{self, counted};
use crate::poly::to_f64;
use crate::stats::{self, numbers};
use crate::syntax::{Node, Operation};
use crate::{Calculation, EvaluationError, Notice, eval, limit};
use std::f64::consts::{PI, SQRT_2};

type Result<T> = std::result::Result<T, EvaluationError>;

const DIGITS: usize = 6;
const MAX_TRIALS: i64 = 1000;

/// The chance of `k` successes, or of at most `k` when `cumulative`.
pub fn binomial(arguments: &[Node], cumulative: bool, degrees: bool) -> Result<Expr> {
    successes(&numbers(arguments, degrees)?, cumulative)
}

/// The same from the values of n, p and k.
pub fn successes(values: &[Expr], cumulative: bool) -> Result<Expr> {
    let [n, p, k] = values else { return Err(EvaluationError::NotSupported) };
    let whole = |value: &Expr| {
        let q = value.as_num().filter(|q| q.is_integer()).ok_or(EvaluationError::NotSupported)?;
        q.to_i64().ok_or(EvaluationError::OutOfRange)
    };
    let (trials, successes) = (whole(n)?, whole(k)?);
    let p = p.as_num().ok_or(EvaluationError::NotSupported)?;
    let fails = Rational::from_i64(1).sub(p);
    if trials < 0 || p.is_negative() || fails.is_negative() {
        return Err(EvaluationError::Undefined);
    }
    if trials > MAX_TRIALS {
        return Err(EvaluationError::OutOfRange);
    }
    let term = |k: i64| -> Result<Expr> {
        let ways = counted(&Rational::from_i64(trials), &Rational::from_i64(k), true)?;
        // 0⁰ is 1 here: a sure event never fails.
        let power = |base: &Rational, times: i64| match times {
            0 => Ok(int(1)),
            _ => pow(Expr::Num(base.clone()), int(times)),
        };
        mul(vec![ways, power(p, k)?, power(&fails, trials - k)?])
    };
    if successes < 0 {
        return Ok(int(0));
    }
    if !cumulative {
        return if successes > trials { Ok(int(0)) } else { term(successes) };
    }
    add((0..=successes.min(trials)).map(term).collect::<Result<_>>()?)
}

/// erfc by its series near zero and by a continued fraction in the tails.
fn erfc(x: f64) -> f64 {
    if x < 0.0 {
        return 2.0 - erfc(-x);
    }
    if x < 2.0 {
        let (mut term, mut sum) = (x, x);
        for n in 1..80 {
            term *= -x * x / f64::from(n);
            sum += term / f64::from(2 * n + 1);
        }
        return 1.0 - 2.0 / PI.sqrt() * sum;
    }
    let tail = (1..=120).rev().fold(x, |below, n| x + f64::from(n) / 2.0 / below);
    (-x * x).exp() / PI.sqrt() / tail
}

/// The area under the standard curve from `low` to `high`, in standard deviations.
pub fn between(low: f64, high: f64) -> f64 {
    let (a, b) = (low / SQRT_2, high / SQRT_2);
    // Both ends in one tail are subtracted there, where the digits are.
    if a >= 0.0 { (erfc(a) - erfc(b)) / 2.0 } else { (erfc(-b) - erfc(-a)) / 2.0 }
}

pub fn number(node: &Node, degrees: bool) -> Result<f64> {
    Ok(match operate::point(node, degrees)? {
        limit::Point::Infinite(negative) => {
            if negative {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        }
        limit::Point::At(value) => to_f64(&eval::approximate(&value)?.precise.to_rational()),
    })
}

/// The mean and deviation that follow the first `taken` arguments.
pub fn scale(arguments: &[Node], taken: usize, degrees: bool) -> Result<(f64, f64)> {
    match &arguments[taken..] {
        [] => Ok((0.0, 1.0)),
        [mean, deviation] => {
            let (mean, deviation) = (number(mean, degrees)?, number(deviation, degrees)?);
            if deviation > 0.0 && deviation.is_finite() && mean.is_finite() {
                Ok((mean, deviation))
            } else {
                Err(EvaluationError::Undefined)
            }
        }
        _ => Err(EvaluationError::NotSupported),
    }
}

/// `normalcdf(a; b)` and `invnorm(p)`, each with an optional mean and deviation.
pub fn normal(operation: Operation, arguments: &[Node], degrees: bool) -> Result<f64> {
    if operation == Operation::NormalArea {
        let (mean, deviation) = scale(arguments, 2, degrees)?;
        let end = |node| Ok::<_, EvaluationError>((number(node, degrees)? - mean) / deviation);
        return Ok(between(end(&arguments[0])?, end(&arguments[1])?));
    }
    let (mean, deviation) = scale(arguments, 1, degrees)?;
    let area = number(&arguments[0], degrees)?;
    if !(area > 0.0 && area < 1.0) {
        return Err(EvaluationError::Undefined);
    }
    Ok(mean + deviation * inverse_normal(area))
}

pub fn inverse_normal(area: f64) -> f64 {
    if area == 0.5 {
        return 0.0;
    }
    let (mut low, mut high) = (-40.0, 40.0);
    for _ in 0..100 {
        let middle = (low + high) / 2.0;
        if between(f64::NEG_INFINITY, middle) < area { low = middle } else { high = middle }
    }
    (low + high) / 2.0
}

/// Q1, Q2 and Q3 as the medians of the lower half, the whole and the upper
/// half, leaving the middle value out of both halves.
pub fn quartiles(arguments: &[Node], degrees: bool) -> Result<[Expr; 3]> {
    let values = stats::sorted(numbers(arguments, degrees)?)?;
    if values.len() < 2 {
        return Err(EvaluationError::Undefined);
    }
    let median = |values: &[Expr]| {
        let half = values.len() / 2;
        match values.len() % 2 {
            1 => Ok(values[half].clone()),
            _ => div(add(values[half - 1..=half].to_vec())?, int(2)),
        }
    };
    let half = values.len() / 2;
    Ok([median(&values[..half])?, median(&values)?, median(&values[values.len() - half..])?])
}

pub fn build(writer: &Writer, operation: Operation, arguments: &[Node]) -> Result<Calculation> {
    let degrees = writer.degrees();
    let digits = DIGITS.min(writer.options.digits);
    if operation == Operation::Quartiles {
        let [first, second, third] = quartiles(arguments, degrees)?;
        let spread = sub(third.clone(), first.clone())?;
        let rows = [("Q_1", "Q1", first), ("Q_2", "Q2", second), ("Q_3", "Q3", third), ("Q_3-Q_1", "Q3−Q1", spread)];
        let mut latex = Vec::new();
        let mut text = Vec::new();
        for (name, plain, value) in rows {
            let (shown, written, whole) = writer.value(&value, true)?;
            latex.push(format!("{name}{}{shown}", if whole { "=" } else { "\\approx " }));
            text.push(format!("{plain}{}{written}", if whole { "=" } else { "≈" }));
        }
        return Ok(result(lines(&latex, 'l'), text.join(", "), String::new(), false, Notice::None));
    }
    let (shown, exact) = match operation {
        Operation::BinomialChance(cumulative) => {
            let value = binomial(arguments, cumulative, degrees)?;
            let shown = writer.decimal(&value, DIGITS)?;
            let whole = value.as_num().is_some_and(|q| shown.to_rational() == *q);
            (shown, whole)
        }
        _ => (Decimal::of_rational(&decimal_of(normal(operation, arguments, degrees)?), digits), false),
    };
    let mark = if exact { "" } else { "\\approx " };
    let text = shown.text();
    Ok(result(format!("{mark}{}", shown.latex()), text.clone(), text, exact, Notice::None))
}
