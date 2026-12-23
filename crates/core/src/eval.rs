// SPDX-License-Identifier: GPL-3.0-only
//! Numerical values with a proven error bound. Each value is a ball, a
//! midpoint and a radius that contains the exact value. A domain decision is
//! taken only when the whole ball is on one side; otherwise the evaluation
//! starts again with more digits. This is what keeps rounding from turning a
//! tiny value into zero, or zero into a tiny value of the wrong sign.

use crate::EvaluationError;
use crate::expr::{Arc, Expr, Trig};
use crate::format::Decimal;
use crate::num::functions;
use crate::num::{Float, Rational, Rounding};
use crate::syntax::Constant;
use std::cmp::Ordering;

const PRECISIONS: [usize; 7] = [50, 100, 200, 400, 800, 1600, 3200];
const RADIUS_DIGITS: usize = 4;
/// Results must fit 10^±MAX_ORDER.
pub const MAX_ORDER: i64 = 9999;
const VANISHING: i64 = -400_000;
pub const PRECISE_DIGITS: usize = 40;
pub const DISPLAY_DIGITS: usize = 30;

enum Fail {
    /// The ball is too wide to decide; more digits may settle it.
    Uncertain,
    Error(EvaluationError),
}

impl From<EvaluationError> for Fail {
    fn from(error: EvaluationError) -> Self {
        Fail::Error(error)
    }
}

type Step = Result<Ball, Fail>;

#[derive(Clone, Debug)]
struct Ball {
    mid: Float,
    rad: Float,
}

fn up_add(a: &Float, b: &Float) -> Float {
    a.add(b, RADIUS_DIGITS, Rounding::Up).0
}

fn up_mul(a: &Float, b: &Float) -> Float {
    a.mul(b, RADIUS_DIGITS, Rounding::Up).0
}

/// One unit in the last of `precision` digits of `value`.
fn ulp(value: &Float, precision: usize) -> Float {
    if value.is_zero() { Float::zero() } else { Float::power_of_ten(value.order() - precision as i64 + 1) }
}

impl Ball {
    fn exact(mid: Float) -> Ball {
        Ball { mid, rad: Float::zero() }
    }

    fn rounded((mid, inexact): (Float, bool), precision: usize, extra: &Float) -> Ball {
        let rad = if inexact { up_add(&ulp(&mid, precision), extra) } else { extra.clone() };
        Ball { mid, rad }
    }

    fn contains_zero(&self) -> bool {
        self.mid.cmp_abs(&self.rad) != Ordering::Greater
    }

    fn is_exact_zero(&self) -> bool {
        self.mid.is_zero() && self.rad.is_zero()
    }

    fn sign(&self) -> Option<bool> {
        (!self.contains_zero()).then_some(self.mid.negative)
    }

    /// |mid| − rad, rounded down; positive when the ball excludes zero.
    fn lower_abs(&self) -> Float {
        self.mid.abs().sub(&self.rad, RADIUS_DIGITS, Rounding::Down).0
    }

    fn neg(&self) -> Ball {
        Ball { mid: self.mid.neg(), rad: self.rad.clone() }
    }

    fn abs(&self) -> Ball {
        Ball { mid: self.mid.abs(), rad: self.rad.clone() }
    }
}

fn add(a: &Ball, b: &Ball, p: usize) -> Ball {
    Ball::rounded(a.mid.add(&b.mid, p, Rounding::Nearest), p, &up_add(&a.rad, &b.rad))
}

fn mul(a: &Ball, b: &Ball, p: usize) -> Ball {
    let spread = up_add(&up_add(&up_mul(&a.mid.abs(), &b.rad), &up_mul(&b.mid.abs(), &a.rad)), &up_mul(&a.rad, &b.rad));
    Ball::rounded(a.mid.mul(&b.mid, p, Rounding::Nearest), p, &spread)
}

fn recip(b: &Ball, p: usize) -> Step {
    if b.is_exact_zero() {
        return Err(EvaluationError::Undefined.into());
    }
    if b.contains_zero() {
        return Err(Fail::Uncertain);
    }
    let one = Float::from_i64(1);
    // |1/x − 1/m| ≤ r / (|m| (|m| − r))
    let denominator = b.mid.abs().mul(&b.lower_abs(), RADIUS_DIGITS, Rounding::Down).0;
    let spread = b.rad.div(&denominator, RADIUS_DIGITS, Rounding::Up).0;
    Ok(Ball::rounded(one.div(&b.mid, p, Rounding::Nearest), p, &spread))
}

/// Error bound of a function result computed with absolute accuracy.
fn absolute_error(value: &Float, p: usize) -> Float {
    up_add(&ulp(value, p), &Float::power_of_ten(-(p as i64) - 10))
}

fn exp(x: &Ball, p: usize) -> Step {
    if !x.rad.is_zero() && x.rad.order() >= -3 {
        return Err(Fail::Uncertain);
    }
    let Some(value) = functions::exp(&x.mid, p) else {
        if !x.mid.negative {
            return Err(EvaluationError::OutOfRange.into());
        }
        // Below −10⁶ the power is positive and under 10^VANISHING: too small
        // to show, but harmless next to anything else.
        let tiny = Float::power_of_ten(VANISHING);
        return Ok(Ball { mid: tiny.clone(), rad: tiny });
    };
    // |e^y − e^m| ≤ e^m (e^r − 1) ≤ 1.001·r·e^m for r < 10⁻³.
    let growth = up_add(
        &up_mul(&x.rad, &Float::new(false, crate::num::Nat::from_u64(1001), -3)),
        &Float::power_of_ten(1 - p as i64),
    );
    let spread = up_mul(&value.abs(), &growth);
    Ok(Ball { mid: value, rad: spread })
}

fn ln(x: &Ball, p: usize) -> Step {
    if x.is_exact_zero() {
        return Err(EvaluationError::Undefined.into());
    }
    match x.sign() {
        None => Err(Fail::Uncertain),
        Some(true) => Err(EvaluationError::NotReal.into()),
        Some(false) => {
            let value = functions::ln(&x.mid, p);
            let spread = up_add(&x.rad.div(&x.lower_abs(), RADIUS_DIGITS, Rounding::Up).0, &absolute_error(&value, p));
            Ok(Ball { mid: value, rad: spread })
        }
    }
}

fn sin_cos(x: &Ball, p: usize) -> Result<(Ball, Ball), Fail> {
    if !x.rad.is_zero() && x.rad.order() >= -1 {
        return Err(Fail::Uncertain);
    }
    let (sin, cos) = functions::sin_cos(&x.mid, p).ok_or(Fail::Error(EvaluationError::ResourceLimit))?;
    let sin_error = if x.mid.order() <= -3 { ulp(&sin, p) } else { absolute_error(&sin, p) };
    let spread_sin = up_add(&x.rad, &sin_error);
    let spread_cos = up_add(&x.rad, &absolute_error(&cos, p));
    Ok((Ball { mid: sin, rad: spread_sin }, Ball { mid: cos, rad: spread_cos }))
}

fn atan(x: &Ball, p: usize) -> Ball {
    let value = functions::atan(&x.mid, p);
    let error = if x.mid.order() <= -3 { ulp(&value, p) } else { absolute_error(&value, p) };
    let spread = up_add(&x.rad, &error);
    Ball { mid: value, rad: spread }
}

/// arcsin x = arctan(x / √(1 − x²)). The caller has excluded x = ±1.
fn asin(x: &Ball, p: usize) -> Step {
    let one = Ball::exact(Float::from_i64(1));
    let inside = mul(&add(&one, &x.neg(), p), &add(&one, x, p), p);
    Ok(atan(&mul(x, &recip(&sqrt(&inside, p)?, p)?, p), p))
}

fn sqrt(x: &Ball, p: usize) -> Step {
    if x.is_exact_zero() {
        return Ok(x.clone());
    }
    match x.sign() {
        None => Err(Fail::Uncertain),
        Some(true) => Err(EvaluationError::NotReal.into()),
        Some(false) => {
            // |√y − √m| ≤ r / √(m − r)
            let root_lower = x.lower_abs().sqrt(RADIUS_DIGITS, Rounding::Down).0;
            let spread = x.rad.div(&root_lower, RADIUS_DIGITS, Rounding::Up).0;
            Ok(Ball::rounded(x.mid.sqrt(p, Rounding::Nearest), p, &spread))
        }
    }
}

fn integer_power(base: &Ball, n: u64, p: usize) -> Ball {
    let mut result = Ball::exact(Float::from_i64(1));
    let mut square = base.clone();
    let mut n = n;
    while n > 0 {
        if n & 1 == 1 {
            result = mul(&result, &square, p);
        }
        n >>= 1;
        if n > 0 {
            square = mul(&square, &square, p);
        }
    }
    result
}

/// `|b|^y` for a ball `b` known to be nonzero.
fn magnitude_power(base: &Ball, exponent: &Ball, p: usize) -> Step {
    let logarithm = ln(&base.abs(), p)?;
    exp(&mul(exponent, &logarithm, p), p)
}

fn power(base: &Expr, exponent: &Expr, p: usize) -> Step {
    if *base == Expr::Const(Constant::E) {
        return exp(&eval(exponent, p)?, p);
    }
    let b = eval(base, p)?;
    if let Some(q) = exponent.as_num() {
        return rational_power(&b, q, p);
    }
    let y = eval(exponent, p)?;
    if b.is_exact_zero() {
        return match y.sign() {
            Some(false) => Ok(b),
            Some(true) => Err(EvaluationError::Undefined.into()),
            None => Err(Fail::Uncertain),
        };
    }
    match b.sign() {
        None => Err(Fail::Uncertain),
        // A non-rational exponent of a negative base has no real value.
        Some(true) => Err(EvaluationError::NotReal.into()),
        Some(false) => magnitude_power(&b, &y, p),
    }
}

fn rational_power(b: &Ball, q: &Rational, p: usize) -> Step {
    if b.is_exact_zero() {
        return if q.is_positive() { Ok(b.clone()) } else { Err(EvaluationError::Undefined.into()) };
    }
    if let Some(n) = q.to_i64().filter(|n| n.unsigned_abs() <= 1 << 20) {
        let value = integer_power(b, n.unsigned_abs(), p);
        return if n < 0 { recip(&value, p) } else { Ok(value) };
    }
    let negative = match b.sign() {
        None => return Err(Fail::Uncertain),
        Some(negative) => negative,
    };
    if negative && q.denominator().is_even() {
        return Err(EvaluationError::NotReal.into());
    }
    let magnitude = if q.numerator().is_one() && q.denominator().to_u64() == Some(2) {
        let root = sqrt(&b.abs(), p)?;
        if q.is_negative() { recip(&root, p)? } else { root }
    } else {
        let exponent = Ball::rounded(
            Float::from_rational(q.is_negative(), q.numerator(), q.denominator(), p + 10, Rounding::Nearest),
            p + 10,
            &Float::zero(),
        );
        magnitude_power(b, &exponent, p)?
    };
    let odd = !q.numerator().is_even();
    Ok(if negative && odd { magnitude.neg() } else { magnitude })
}

fn eval(expr: &Expr, p: usize) -> Step {
    match expr {
        Expr::Num(q) => Ok(Ball::rounded(
            Float::from_rational(q.is_negative(), q.numerator(), q.denominator(), p, Rounding::Nearest),
            p,
            &Float::zero(),
        )),
        Expr::Const(Constant::Pi) => {
            let value = functions::pi(p);
            let spread = ulp(&value, p);
            Ok(Ball { mid: value, rad: spread })
        }
        Expr::Var(_) => Err(EvaluationError::NotSupported.into()),
        Expr::Const(Constant::E) => exp(&Ball::exact(Float::from_i64(1)), p),
        Expr::Add(terms) => {
            let mut total = Ball::exact(Float::zero());
            for term in terms {
                total = add(&total, &eval(term, p)?, p);
            }
            Ok(total)
        }
        Expr::Mul(factors) => {
            let mut total = Ball::exact(Float::from_i64(1));
            for factor in factors {
                total = mul(&total, &eval(factor, p)?, p);
            }
            Ok(total)
        }
        Expr::Pow(base, exponent) => power(base, exponent, p),
        Expr::Trig(function, argument) => {
            let (sin, cos) = sin_cos(&eval(argument, p)?, p)?;
            match function {
                Trig::Sin => Ok(sin),
                Trig::Cos => Ok(cos),
                Trig::Tan => Ok(mul(&sin, &recip(&cos, p)?, p)),
            }
        }
        Expr::Arc(function, argument) => {
            let x = eval(argument, p)?;
            match function {
                Arc::Sin => asin(&x, p),
                Arc::Cos => {
                    let half = Ball::exact(Float::new(false, crate::num::Nat::from_u64(5), -1));
                    let quarter_turn = mul(&eval(&Expr::Const(Constant::Pi), p)?, &half, p);
                    Ok(add(&quarter_turn, &asin(&x, p)?.neg(), p))
                }
                Arc::Tan => Ok(atan(&x, p)),
            }
        }
        Expr::Ln(argument) => ln(&eval(argument, p)?, p),
        Expr::Abs(argument) => Ok(eval(argument, p)?.abs()),
        Expr::Log(base, argument) => {
            let numerator = ln(&eval(argument, p)?, p)?;
            let denominator = ln(&eval(base, p)?, p)?;
            Ok(mul(&numerator, &recip(&denominator, p)?, p))
        }
    }
}

/// The sign of a value, raising precision until it is certain; `None` when
/// the value cannot be told apart from zero.
pub fn sign(expr: &Expr) -> Result<Option<Ordering>, EvaluationError> {
    if expr.has_unknowns() {
        return Ok(None);
    }
    for p in PRECISIONS {
        match eval(expr, p) {
            Ok(ball) if ball.is_exact_zero() => return Ok(Some(Ordering::Equal)),
            Ok(ball) => {
                if let Some(negative) = ball.sign() {
                    return Ok(Some(if negative { Ordering::Less } else { Ordering::Greater }));
                }
            }
            Err(Fail::Uncertain) => {}
            Err(Fail::Error(error)) => return Err(error),
        }
    }
    Ok(None)
}

/// Whether a value is zero as far as 60 digits can tell, without the long
/// search of [`sign`]. `None` when it has no value.
pub fn vanishes(expr: &Expr) -> Option<bool> {
    for p in [50, 100, 200] {
        match eval(expr, p) {
            Ok(ball) if !ball.contains_zero() => return Some(ball.mid.order() < -60),
            Ok(ball) if ball.rad.is_zero() || ball.rad.order() < -60 => return Some(true),
            Ok(_) | Err(Fail::Uncertain) => {}
            Err(Fail::Error(_)) => return None,
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Approximation {
    pub precise: Decimal,
    pub display: Decimal,
    /// The displayed digits are the whole value, not a rounding of it.
    pub exact: bool,
}

impl Approximation {
    /// Shortens the display, but never inside the whole part of a number in
    /// plain notation: 123 456 789 must not become 123 457 000.
    pub fn shown_with(mut self, digits: usize) -> Self {
        let whole = if self.display.is_plain() { self.display.order + 1 } else { 0 };
        let digits = digits.max(whole.max(1) as usize);
        if digits < self.display.digits.len() {
            self.display = Decimal::of_rational(&self.precise.to_rational(), digits);
            self.exact = false;
        }
        self
    }
}

/// Accepts a ball when both ends round to the same digits, so the digits
/// shown are the digits of the exact value.
fn settle(ball: &Ball) -> Option<Approximation> {
    if ball.is_exact_zero() {
        return Some(Approximation { precise: Decimal::zero(), display: Decimal::zero(), exact: true });
    }
    if ball.contains_zero() {
        return None;
    }
    let wide = ball.mid.magnitude.digits()
        + ball.rad.magnitude.digits()
        + (ball.mid.order() - ball.rad.order()).unsigned_abs() as usize
        + 8;
    let low = ball.mid.sub(&ball.rad, wide, Rounding::Nearest).0;
    let high = ball.mid.add(&ball.rad, wide, Rounding::Nearest).0;
    let precise = Decimal::of_float(&low, PRECISE_DIGITS);
    let display = Decimal::of_float(&low, DISPLAY_DIGITS);
    (precise == Decimal::of_float(&high, PRECISE_DIGITS) && display == Decimal::of_float(&high, DISPLAY_DIGITS))
        .then_some(Approximation {
            precise,
            display,
            exact: ball.rad.is_zero() && ball.mid.magnitude.digits() <= DISPLAY_DIGITS,
        })
}

pub fn approximate(expr: &Expr) -> Result<Approximation, EvaluationError> {
    approximate_within(expr, &PRECISIONS)
}

/// Gives up early, for searches that can do without one value.
pub fn approximate_briefly(expr: &Expr) -> Result<Approximation, EvaluationError> {
    approximate_within(expr, &PRECISIONS[..3])
}

fn approximate_within(expr: &Expr, precisions: &[usize]) -> Result<Approximation, EvaluationError> {
    if let Expr::Num(q) = expr {
        let display = Decimal::of_rational(q, DISPLAY_DIGITS);
        return check_range(Approximation {
            precise: Decimal::of_rational(q, PRECISE_DIGITS),
            exact: display.to_rational() == *q,
            display,
        });
    }
    let mut last = None;
    for &p in precisions {
        match eval(expr, p) {
            Ok(ball) => {
                if let Some(result) = settle(&ball) {
                    return check_range(result);
                }
                last = Some(ball);
            }
            Err(Fail::Uncertain) => {}
            Err(Fail::Error(error)) => return Err(error),
        }
    }
    // Indistinguishable from zero at every precision: within 10^-3000 of it.
    match last {
        Some(ball) if !ball.mid.is_zero() && ball.mid.order() < -MAX_ORDER => Err(EvaluationError::OutOfRange),
        Some(ball) if ball.contains_zero() && precisions.len() == PRECISIONS.len() => {
            Ok(Approximation { precise: Decimal::zero(), display: Decimal::zero(), exact: false })
        }
        _ => Err(EvaluationError::ResourceLimit),
    }
}

fn check_range(result: Approximation) -> Result<Approximation, EvaluationError> {
    if !result.precise.digits.is_empty() && result.precise.order.abs() > MAX_ORDER {
        return Err(EvaluationError::OutOfRange);
    }
    Ok(result)
}
