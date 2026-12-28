// SPDX-License-Identifier: GPL-3.0-only
//! Limits: the arithmetic of zero and infinity on each part, l'Hôpital's rule
//! where that leaves 0/0 or ∞/∞, and as a last resort values taken very near
//! the point, accepted only when they settle on a recognisable number.

use crate::EvaluationError;
use crate::algebra::*;
use crate::calculus::derivative;
use crate::eval;
use crate::expr::{self, Arc, Expr, Trig, add, int, ln, mul, neg, pow};
use crate::num::{Nat, Rational};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_DEPTH: usize = 12;
const MAX_SIZE: usize = 300;

#[derive(Clone, Debug, PartialEq)]
pub enum Point {
    At(Expr),
    /// `true` for −∞.
    Infinite(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Limit {
    Value(Expr),
    /// `true` for −∞.
    Infinite(bool),
    /// Stays bounded without settling, as sin x does at infinity.
    Bounded,
}

/// A point approached from one side.
struct Approach<'a> {
    v: char,
    point: &'a Point,
    below: bool,
}

/// The limit from both sides, or from the only side where the function exists.
pub fn limit(f: &Expr, v: char, point: &Point) -> Result<Limit> {
    let Point::At(_) = point else { return one_sided(f, v, point, false) };
    let (right, left) = (one_sided(f, v, point, false), one_sided(f, v, point, true));
    match (right, left) {
        (Err(EvaluationError::NotReal), other) | (other, Err(EvaluationError::NotReal)) => other,
        (Ok(a), Ok(b)) if same(&a, &b) => Ok(a),
        (Ok(_), Ok(_)) => Err(EvaluationError::Undefined),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

pub fn one_sided(f: &Expr, v: char, point: &Point, below: bool) -> Result<Limit> {
    let approach = Approach { v, point, below };
    if approach.sample(f, 20) == Err(EvaluationError::NotReal) {
        return Err(EvaluationError::NotReal);
    }
    let found = approach.of(f, 0).or_else(|| approach.settled(f)).ok_or(EvaluationError::NotSupported)?;
    match found {
        Limit::Bounded => Err(EvaluationError::Undefined),
        found => Ok(found),
    }
}

fn same(a: &Limit, b: &Limit) -> bool {
    match (a, b) {
        (Limit::Value(x), Limit::Value(y)) => {
            x == y || sub(x.clone(), y.clone()).is_ok_and(|d| d.is_zero() || eval::vanishes(&d) == Some(true))
        }
        _ => a == b,
    }
}

fn zero() -> Limit {
    Limit::Value(int(0))
}

impl Approach<'_> {
    /// The value at a distance of 10^-digits from the point, or at 10^digits.
    fn sample(&self, f: &Expr, digits: usize) -> Result<Rational> {
        let far = Rational::integer(false, Nat::pow10(digits));
        let place = match self.point {
            Point::Infinite(negative) => Expr::Num(if *negative { far.neg() } else { far }),
            Point::At(a) => {
                let gap = far.recip().expect("nonzero");
                add(vec![a.clone(), Expr::Num(if self.below { gap.neg() } else { gap })])?
            }
        };
        let value = substitute(f, self.v, &place)?;
        Ok(eval::approximate_briefly(&value)?.precise.to_rational())
    }

    fn negative_nearby(&self, f: &Expr) -> Option<bool> {
        [20, 40, 3].into_iter().find_map(|digits| self.sample(f, digits).ok()).map(|value| value.is_negative())
    }

    fn infinite(&self, f: &Expr) -> Option<Limit> {
        self.negative_nearby(f).map(Limit::Infinite)
    }

    fn of(&self, f: &Expr, depth: usize) -> Option<Limit> {
        if !f.has(self.v) {
            return Some(Limit::Value(f.clone()));
        }
        if depth > MAX_DEPTH || f.size() > MAX_SIZE {
            return None;
        }
        if let Some((top, bottom)) = fraction(f, self.v).filter(|(_, bottom)| bottom.degree() > 0) {
            if let Point::Infinite(_) = self.point {
                return match top.degree().cmp(&bottom.degree()) {
                    _ if top.is_zero() => Some(zero()),
                    Ordering::Less => Some(zero()),
                    Ordering::Equal => Some(Limit::Value(Expr::Num(top.lead().div(&bottom.lead())?))),
                    Ordering::Greater => self.infinite(f),
                };
            }
            let Point::At(a) = self.point else { return None };
            let unknown = Expr::Var(self.v);
            let below = substitute(&from_poly(&bottom, &unknown).ok()?, self.v, a).ok()?;
            if below.is_zero() {
                return self.infinite(f);
            }
            let above = substitute(&from_poly(&top, &unknown).ok()?, self.v, a).ok()?;
            return div(above, below).ok().map(Limit::Value);
        }
        let go = |part: &Expr| self.of(part, depth + 1);
        match f {
            Expr::Num(_) | Expr::Const(_) => Some(Limit::Value(f.clone())),
            Expr::Var(_) => Some(match self.point {
                Point::At(a) => Limit::Value(a.clone()),
                Point::Infinite(negative) => Limit::Infinite(*negative),
            }),
            Expr::Add(items) => {
                let limits = items.iter().map(go).collect::<Option<Vec<_>>>()?;
                let infinite: Vec<bool> =
                    limits.iter().filter_map(|l| if let Limit::Infinite(n) = l { Some(*n) } else { None }).collect();
                if let Some(first) = infinite.first() {
                    if infinite.iter().all(|n| n == first) {
                        return Some(Limit::Infinite(*first));
                    }
                    let (top, bottom) = together(f).ok()?;
                    if bottom.has(self.v) {
                        return self.quotient(top, bottom, depth);
                    }
                    return self.dominant(items, &limits, depth);
                }
                if limits.contains(&Limit::Bounded) {
                    return Some(Limit::Bounded);
                }
                let finite = limits.into_iter().map(|l| if let Limit::Value(x) = l { x } else { int(0) });
                add(finite.collect()).ok().map(Limit::Value)
            }
            Expr::Mul(items) => {
                let limits: Option<Vec<Limit>> = items.iter().map(go).collect();
                let Some(limits) = limits else { return self.split(f, depth) };
                let vanishes = limits.iter().any(|l| matches!(l, Limit::Value(x) if x.is_zero()));
                let infinite = limits.iter().any(|l| matches!(l, Limit::Infinite(_)));
                let bounded = limits.contains(&Limit::Bounded);
                match (vanishes, infinite, bounded) {
                    (true, true, _) => self.split(f, depth),
                    (true, false, _) => Some(zero()),
                    (false, true, true) => None,
                    (false, true, false) => self.infinite(f),
                    (false, false, true) => Some(Limit::Bounded),
                    _ => {
                        let finite = limits.into_iter().map(|l| if let Limit::Value(x) = l { x } else { int(0) });
                        mul(finite.collect()).ok().map(Limit::Value)
                    }
                }
            }
            Expr::Pow(base, exponent) if !exponent.has(self.v) => {
                let falls = expr::split_coefficient(exponent).0.is_negative();
                match go(base)? {
                    Limit::Value(c) if c.is_zero() && falls => self.infinite(f),
                    Limit::Value(c) if c.is_zero() => Some(zero()),
                    Limit::Value(c) => pow(c, (**exponent).clone()).ok().map(Limit::Value),
                    Limit::Infinite(_) if falls => Some(zero()),
                    Limit::Infinite(_) => self.infinite(f),
                    Limit::Bounded if falls => None,
                    Limit::Bounded => Some(Limit::Bounded),
                }
            }
            Expr::Pow(base, exponent) => {
                let power = if base.has(self.v) {
                    mul(vec![(**exponent).clone(), ln((**base).clone()).ok()?]).ok()?
                } else {
                    if base.as_num().is_some_and(Rational::is_negative) {
                        let size = crate::poly::compare(&base.as_num()?.abs(), &Rational::one());
                        return match (go(exponent)?, size) {
                            (Limit::Value(c), _) => pow((**base).clone(), c).ok().map(Limit::Value),
                            (_, Ordering::Equal) => Some(Limit::Bounded),
                            (Limit::Infinite(false), Ordering::Less) | (Limit::Infinite(true), Ordering::Greater) => {
                                Some(zero())
                            }
                            _ => None,
                        };
                    }
                    match go(exponent)? {
                        Limit::Value(c) => return pow((**base).clone(), c).ok().map(Limit::Value),
                        Limit::Bounded => return Some(Limit::Bounded),
                        Limit::Infinite(negative) => {
                            let rises = eval::sign(&ln((**base).clone()).ok()?).ok()?? == Ordering::Greater;
                            return Some(if rises == negative { zero() } else { Limit::Infinite(false) });
                        }
                    }
                };
                match self.of(&power, depth + 1)? {
                    Limit::Value(c) => exp(c).ok().map(Limit::Value),
                    Limit::Infinite(true) => Some(zero()),
                    other => Some(other),
                }
            }
            Expr::Trig(function, x) => match go(x)? {
                Limit::Value(c) => match expr::trig(*function, c) {
                    Ok(value) => Some(Limit::Value(value)),
                    Err(_) => self.infinite(f),
                },
                _ if *function == Trig::Tan => None,
                _ => Some(Limit::Bounded),
            },
            Expr::Arc(function, x) => match go(x)? {
                Limit::Value(c) => expr::arc(*function, c).ok().map(Limit::Value),
                Limit::Infinite(negative) if *function == Arc::Tan => {
                    let turn = Rational::fraction(if negative { -1 } else { 1 }, 2);
                    mul(vec![Expr::Num(turn), pi()]).ok().map(Limit::Value)
                }
                _ => None,
            },
            Expr::Ln(x) => match go(x)? {
                Limit::Value(c) if c.is_zero() => Some(Limit::Infinite(true)),
                Limit::Value(c) => ln(c).ok().map(Limit::Value),
                Limit::Infinite(false) => Some(Limit::Infinite(false)),
                _ => None,
            },
            Expr::Log(base, x) => go(&div(ln((**x).clone()).ok()?, ln((**base).clone()).ok()?).ok()?),
            Expr::Abs(x) => match go(x)? {
                Limit::Value(c) => expr::abs(c).ok().map(Limit::Value),
                Limit::Infinite(_) => Some(Limit::Infinite(false)),
                Limit::Bounded => Some(Limit::Bounded),
            },
        }
    }

    /// ∞ − ∞ as the fastest term times one plus the ratios of the others.
    fn dominant(&self, items: &[Expr], limits: &[Limit], depth: usize) -> Option<Limit> {
        for (index, lead) in items.iter().enumerate() {
            if !matches!(limits[index], Limit::Infinite(_)) {
                continue;
            }
            let ratios: Option<Vec<Expr>> = items
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, item)| match self.of(&div(item.clone(), lead.clone()).ok()?, depth + 2)? {
                    Limit::Value(c) => Some(c),
                    _ => None,
                })
                .collect();
            let Some(ratios) = ratios else { continue };
            let total = add([vec![int(1)], ratios].concat()).ok()?;
            let sum = Expr::Add(items.to_vec());
            return if eval::vanishes(&total) == Some(false) { self.infinite(&sum) } else { None };
        }
        None
    }

    /// 0·∞ rewritten as a quotient, with logarithms on top.
    fn split(&self, f: &Expr, depth: usize) -> Option<Limit> {
        let (top, bottom) = together_denominator(f).ok()?;
        if bottom.has(self.v) {
            return self.quotient(top, bottom, depth);
        }
        let Expr::Mul(items) = &top else { return None };
        let logarithmic = |item: &Expr| parts(item, self.v).iter().any(|p| matches!(p, Expr::Ln(_) | Expr::Log(..)));
        let index = items.iter().position(logarithmic).or_else(|| {
            items.iter().position(|item| matches!(self.of(item, depth + 1), Some(Limit::Value(c)) if c.is_zero()))
        })?;
        let mut rest = items.clone();
        let first = rest.remove(index);
        let below = mul(vec![pow(mul(rest).ok()?, int(-1)).ok()?, bottom]).ok()?;
        self.quotient(first, below, depth)
    }

    fn quotient(&self, top: Expr, bottom: Expr, depth: usize) -> Option<Limit> {
        let (above, below) = (self.of(&top, depth + 1)?, self.of(&bottom, depth + 1)?);
        let whole = || div(top.clone(), bottom.clone()).ok();
        match (&above, &below) {
            (Limit::Value(a), Limit::Value(b)) if !b.is_zero() => {
                return div(a.clone(), b.clone()).ok().map(Limit::Value);
            }
            (Limit::Value(a), Limit::Value(_)) if !a.is_zero() => return self.infinite(&whole()?),
            (Limit::Value(_) | Limit::Bounded, Limit::Infinite(_)) => return Some(zero()),
            (Limit::Infinite(_), Limit::Value(_)) => return self.infinite(&whole()?),
            (Limit::Value(_), Limit::Value(_)) | (Limit::Infinite(_), Limit::Infinite(_)) => {}
            _ => return None,
        }
        let (a, b) = (derivative(&top, self.v).ok()?, derivative(&bottom, self.v).ok()?);
        if b.is_zero() {
            return None;
        }
        // A quotient of slopes that keeps swinging says nothing of the original.
        self.of(&div(a, b).ok()?, depth + 1).filter(|found| *found != Limit::Bounded)
    }

    /// Whether some part goes round forever, so that two samples prove nothing.
    fn swings(&self, f: &Expr) -> bool {
        let here = match f {
            Expr::Trig(_, x) => x.has(self.v) && !matches!(self.of(x, MAX_DEPTH / 2), Some(Limit::Value(_))),
            Expr::Pow(base, n) => n.has(self.v) && base.as_num().is_some_and(Rational::is_negative),
            _ => false,
        };
        here || f.children().into_iter().any(|part| self.swings(part))
    }

    /// Whether a swinging part may reach a pole of its own between two samples.
    fn may_blow_up(&self, f: &Expr) -> bool {
        let here = match f {
            Expr::Trig(Trig::Tan, x) => self.swings(f) && x.has(self.v),
            Expr::Pow(base, n) if n.as_num().is_none_or(Rational::is_negative) => {
                self.swings(base) && self.spread(base).is_none_or(|(low, high)| low * high <= 0.0 || high > 50.0 * low)
            }
            Expr::Ln(x) | Expr::Log(_, x) => {
                self.swings(x) && self.spread(x).is_none_or(|(low, high)| low <= 0.0 || high > 50.0 * low)
            }
            _ => false,
        };
        here || f.children().into_iter().any(|part| self.may_blow_up(part))
    }

    /// The least and greatest of many samples at every phase, by size when all
    /// are negative.
    fn spread(&self, f: &Expr) -> Option<(f64, f64)> {
        let values = self.phases(f, 20)?;
        let sign = if values.iter().all(|v| *v < 0.0) { -1.0 } else { 1.0 };
        let sizes = values.iter().map(|v| v * sign);
        Some((sizes.clone().fold(f64::MAX, f64::min), sizes.fold(f64::MIN, f64::max)))
    }

    /// Values at 10^digits + 1, + 2… or as near the point: whole numbers, since
    /// (−1)ⁿ has no others.
    fn phases(&self, f: &Expr, digits: usize) -> Option<Vec<f64>> {
        let far = Rational::integer(false, Nat::pow10(digits));
        let mut values = Vec::new();
        for step in 0..40 {
            let far = far.add(&Rational::from_i64(step));
            let place = match self.point {
                Point::Infinite(negative) => Expr::Num(if *negative { far.neg() } else { far }),
                Point::At(a) => {
                    let gap = far.recip()?;
                    add(vec![a.clone(), Expr::Num(if self.below { gap.neg() } else { gap })]).ok()?
                }
            };
            let value = eval::approximate_briefly(&substitute(f, self.v, &place).ok()?).ok()?;
            values.push(crate::poly::to_f64(&value.precise.to_rational()));
        }
        Some(values)
    }

    /// The limit of something that swings, from many phases of the swing.
    fn around(&self, f: &Expr) -> Option<Limit> {
        if self.may_blow_up(f) {
            return None;
        }
        let values = self.phases(f, 20)?;
        let most = values.iter().fold(0.0f64, |most, v| most.max(v.abs()));
        let least = values.iter().fold(f64::MAX, |least, v| least.min(v.abs()));
        if most < 1e-9 {
            let later = self.phases(f, 40)?.iter().fold(0.0f64, |most, v| most.max(v.abs()));
            return (later < most * 1e-5).then(zero);
        }
        let negative = values[0] < 0.0;
        if values.iter().any(|v| (*v < 0.0) != negative) || least < 1e-3 && most > 1e3 {
            return Some(Limit::Bounded);
        }
        if most < 50.0 * least && least > 1e9 {
            return Some(Limit::Infinite(negative));
        }
        if most - least > 1e-6 * most {
            return (most < 1e9).then_some(Limit::Bounded);
        }
        (most - least < 1e-12 * most)
            .then(|| self.sample(f, 40).ok())
            .flatten()
            .and_then(|v| recognised(&v))
            .map(Limit::Value)
    }

    /// Two samples twenty decades apart that agree, matched to an exact number.
    fn settled(&self, f: &Expr) -> Option<Limit> {
        if self.swings(f) {
            return self.around(f);
        }
        let (near, nearer) = (self.sample(f, 20).ok()?, self.sample(f, 40).ok()?);
        let digits = |q: &Rational| crate::poly::to_f64(q).abs().log10();
        let gap = near.sub(&nearer);
        if !nearer.is_zero() && digits(&nearer) < -15.0 && digits(&nearer) < digits(&near) - 5.0 {
            return Some(zero());
        }
        if digits(&nearer) > 15.0 && digits(&nearer) > digits(&near) + 5.0 {
            return Some(Limit::Infinite(nearer.is_negative()));
        }
        if !gap.is_zero() && digits(&gap) > -9.0 {
            return None;
        }
        recognised(&nearer).map(Limit::Value)
    }
}

/// A short exact number equal to `value` to eighteen digits.
fn recognised(value: &Rational) -> Option<Expr> {
    let tolerance = Rational::new(false, Nat::one(), Nat::pow10(18));
    let short = |q: &Rational| -> Option<Rational> {
        // Continued fractions give the simplest rational this close.
        let mut rest = q.clone();
        let (mut p0, mut q0, mut p1, mut q1) = (Rational::zero(), Rational::one(), Rational::one(), Rational::zero());
        for _ in 0..12 {
            let (whole, fraction) = rest.floor_split();
            let (p2, q2) = (whole.mul(&p1).add(&p0), whole.mul(&q1).add(&q0));
            let found = p2.div(&q2)?;
            if found.sub(q).abs() <= tolerance {
                return (found.digits() <= 8).then_some(found);
            }
            if q2.digits() > 8 {
                return None;
            }
            (p0, q0, p1, q1) = (p1, q1, p2, q2);
            rest = fraction.recip()?;
        }
        None
    };
    if let Some(q) = short(value) {
        return Some(Expr::Num(q));
    }
    let units = [pi(), pow(pi(), int(-1)).ok()?, sqrt(pi()).ok()?, exp(int(1)).ok()?, exp(int(-1)).ok()?]
        .into_iter()
        .chain([2, 3, 5, 6, 7].into_iter().filter_map(|n| sqrt(int(n)).ok()))
        .chain([2, 3, 5, 7].into_iter().filter_map(|n| ln(int(n)).ok()));
    for unit in units {
        let size = eval::approximate(&unit).ok()?.precise.to_rational();
        if let Some(q) = short(&value.div(&size)?) {
            return mul(vec![Expr::Num(q), unit]).ok();
        }
    }
    if value.is_positive() {
        let power = eval::approximate(&ln(Expr::Num(value.clone())).ok()?).ok()?.precise.to_rational();
        if let Some(q) = short(&power) {
            return exp(Expr::Num(q)).ok();
        }
    }
    None
}

pub fn opposite(limit: Limit) -> Result<Limit> {
    Ok(match limit {
        Limit::Value(x) => Limit::Value(neg(x)?),
        Limit::Infinite(negative) => Limit::Infinite(!negative),
        other => other,
    })
}
