// SPDX-License-Identifier: GPL-3.0-only
//! Power series of an expression about a point, with exact coefficients.
//! Adapted from LMath's `serieLocal`.

use crate::EvaluationError;
use crate::algebra::{div, expand, sub};
use crate::eval;
use crate::expr::{self, Arc, Expr, Trig, add, int, mul, neg, pow};
use crate::num::Rational;
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

/// Terms kept beyond the wanted ones, which quotients use up.
const MARGIN: usize = 6;
const MAX_SIZE: usize = 600;

/// t^order · (c₀ + c₁t + c₂t² + …), where t is the distance to the point. The
/// first coefficient is not zero, unless there are none.
#[derive(Clone, Debug)]
struct Series {
    order: i64,
    terms: Vec<Expr>,
}

fn vanishes(value: &Expr) -> Result<bool> {
    if value.has_unknowns() {
        return Ok(expand(value)?.is_zero());
    }
    Ok(value.is_zero() || eval::vanishes(value).ok_or(EvaluationError::ResourceLimit)?)
}

fn tidy(value: Expr) -> Result<Expr> {
    let value = if matches!(value, Expr::Num(_)) { value } else { expand(&value).unwrap_or(value) };
    if value.size() > MAX_SIZE { Err(EvaluationError::ResourceLimit) } else { Ok(value) }
}

struct Expansion {
    v: char,
    at: Expr,
    length: usize,
}

impl Expansion {
    fn series(&self, order: i64, terms: Vec<Expr>) -> Result<Series> {
        for (skipped, term) in terms.iter().enumerate() {
            if !vanishes(term)? {
                let terms = terms[skipped..].iter().take(self.length).cloned().collect();
                return Ok(Series { order: order + skipped as i64, terms });
            }
        }
        Ok(Series { order: order + terms.len() as i64, terms: Vec::new() })
    }

    fn constant(&self, value: Expr) -> Result<Series> {
        let mut terms = vec![int(0); self.length];
        terms[0] = value;
        self.series(0, terms)
    }

    /// The coefficients from t⁰, or an error when the value is infinite there.
    fn plain(&self, s: &Series) -> Result<Vec<Expr>> {
        if s.order < 0 {
            return Err(EvaluationError::Undefined);
        }
        let mut all = vec![int(0); (s.order as usize).min(self.length)];
        all.extend(s.terms.iter().cloned());
        all.truncate(self.length);
        Ok(all)
    }

    fn sum(&self, a: &Series, b: &Series) -> Result<Series> {
        let start = a.order.min(b.order);
        let end = (a.order + a.terms.len() as i64).min(b.order + b.terms.len() as i64);
        let term = |s: &Series, k: i64| {
            usize::try_from(k - s.order).ok().and_then(|i| s.terms.get(i)).cloned().unwrap_or(int(0))
        };
        let terms = (start..end).map(|k| tidy(add(vec![term(a, k), term(b, k)])?)).collect::<Result<_>>()?;
        self.series(start, terms)
    }

    fn product(&self, a: &Series, b: &Series) -> Result<Series> {
        let count = a.terms.len().min(b.terms.len());
        let terms = (0..count)
            .map(|k| {
                let each = (0..=k).filter(|i| !a.terms[*i].is_zero() && !b.terms[k - i].is_zero());
                let each = each.map(|i| mul(vec![a.terms[i].clone(), b.terms[k - i].clone()]));
                tidy(add(each.collect::<Result<_>>()?)?)
            })
            .collect::<Result<_>>()?;
        self.series(a.order + b.order, terms)
    }

    fn scaled(&self, s: &Series, factor: &Expr) -> Result<Series> {
        let terms = s.terms.iter().map(|c| tidy(mul(vec![c.clone(), factor.clone()])?)).collect::<Result<_>>()?;
        self.series(s.order, terms)
    }

    /// The coefficients of y with y′ = Σ kernels[i]·y, one weighted sum per order.
    fn weighted(k: usize, inner: &[Expr], outer: &[Expr]) -> Result<Expr> {
        let each = (1..=k).filter(|j| inner.get(*j).is_some_and(|c| !c.is_zero()));
        let each = each.map(|j| mul(vec![int(j as i64), inner[j].clone(), outer[k - j].clone()]));
        mul(vec![Expr::Num(Rational::fraction(1, k as u64)), add(each.collect::<Result<_>>()?)?])
    }

    fn exponential(&self, u: &Series) -> Result<Series> {
        let u = self.plain(u)?;
        let mut found = vec![crate::algebra::exp(u.first().cloned().unwrap_or(int(0)))?];
        for k in 1..u.len() {
            found.push(tidy(Self::weighted(k, &u, &found)?)?);
        }
        self.series(0, found)
    }

    fn logarithm(&self, u: &Series) -> Result<Series> {
        let [first, ..] = &u.terms[..] else { return Err(EvaluationError::Undefined) };
        if u.order != 0 {
            return Err(EvaluationError::Undefined);
        }
        let mut found = vec![expr::ln(first.clone())?];
        for k in 1..u.terms.len() {
            // k·u₀·lₖ = k·uₖ − Σ j·lⱼ·uₖ₋ⱼ
            let each = (1..k).map(|j| mul(vec![int(-(j as i64)), found[j].clone(), u.terms[k - j].clone()]));
            let mut each = each.collect::<Result<Vec<_>>>()?;
            each.push(mul(vec![int(k as i64), u.terms[k].clone()])?);
            found.push(tidy(div(add(each)?, mul(vec![int(k as i64), first.clone()])?)?)?);
        }
        self.series(0, found)
    }

    fn raised(&self, u: &Series, exponent: &Expr) -> Result<Series> {
        let [first, ..] = &u.terms[..] else {
            let positive = exponent.as_num().is_some_and(Rational::is_positive);
            return if positive { Ok(u.clone()) } else { Err(EvaluationError::Undefined) };
        };
        let order = if u.order == 0 {
            0
        } else {
            // t^(k·r) is a power of t on both sides only for whole r: √t² is |t|.
            let r = exponent.as_num().filter(|r| r.is_integer() || !r.denominator().is_even());
            let r = r.ok_or(EvaluationError::NotSupported)?;
            r.mul(&Rational::from_i64(u.order)).to_i64().ok_or(EvaluationError::NotSupported)?
        };
        let mut found = vec![pow(first.clone(), exponent.clone())?];
        for k in 1..u.terms.len() {
            // J. C. P. Miller: k·u₀·pₖ = Σ (r·j − (k − j))·uⱼ·pₖ₋ⱼ
            let each = (1..=k).filter(|j| !u.terms[*j].is_zero()).map(|j| {
                let weight = sub(mul(vec![exponent.clone(), int(j as i64)])?, int((k - j) as i64))?;
                mul(vec![weight, u.terms[j].clone(), found[k - j].clone()])
            });
            let each = add(each.collect::<Result<_>>()?)?;
            found.push(tidy(div(each, mul(vec![int(k as i64), first.clone()])?)?)?);
        }
        self.series(order, found)
    }

    fn sine_and_cosine(&self, u: &Series) -> Result<(Series, Series)> {
        let u = self.plain(u)?;
        let first = u.first().cloned().unwrap_or(int(0));
        let (mut sine, mut cosine) = (vec![expr::trig(Trig::Sin, first.clone())?], vec![expr::trig(Trig::Cos, first)?]);
        for k in 1..u.len() {
            let next = tidy(Self::weighted(k, &u, &cosine)?)?;
            cosine.push(tidy(neg(Self::weighted(k, &u, &sine)?)?)?);
            sine.push(next);
        }
        Ok((self.series(0, sine)?, self.series(0, cosine)?))
    }

    /// From tan′ = 1 + tan², in powers of tan(u₀) instead of quotients of sines.
    fn tangent(&self, u: &Series) -> Result<Series> {
        let inner = self.plain(u)?;
        let first = inner.first().cloned().unwrap_or(int(0));
        let Ok(start) = expr::trig(Trig::Tan, first) else {
            let (sine, cosine) = self.sine_and_cosine(u)?;
            return self.product(&sine, &self.raised(&cosine, &int(-1))?);
        };
        let (mut found, mut slope) = (vec![start.clone()], vec![add(vec![int(1), pow(start, int(2))?])?]);
        for k in 1..inner.len() {
            found.push(tidy(Self::weighted(k, &inner, &slope)?)?);
            let square = (0..=k).map(|i| mul(vec![found[i].clone(), found[k - i].clone()])).collect::<Result<_>>()?;
            slope.push(tidy(add(square)?)?);
        }
        self.series(0, found)
    }

    /// From the derivative of u and of the function at u.
    fn integrated(&self, start: Expr, slope: &Series, u: &Series) -> Result<Series> {
        let u = self.plain(u)?;
        let inner = (1..u.len()).map(|k| mul(vec![int(k as i64), u[k].clone()])).collect::<Result<Vec<_>>>()?;
        let whole = self.product(&self.series(0, inner)?, slope)?;
        let mut found = vec![start];
        for (k, c) in self.plain(&whole)?.into_iter().enumerate() {
            found.push(tidy(div(c, int(k as i64 + 1))?)?);
        }
        self.series(0, found)
    }

    fn of(&self, value: &Expr) -> Result<Series> {
        if !value.has(self.v) {
            return self.constant(value.clone());
        }
        match value {
            Expr::Var(_) => {
                let mut terms = vec![int(0); self.length];
                terms[0] = self.at.clone();
                terms[1] = int(1);
                self.series(0, terms)
            }
            Expr::Add(items) => {
                let mut total = self.of(&items[0])?;
                for item in &items[1..] {
                    total = self.sum(&total, &self.of(item)?)?;
                }
                Ok(total)
            }
            Expr::Mul(items) => {
                let mut total = self.constant(int(1))?;
                for item in items {
                    total = if item.has(self.v) {
                        self.product(&total, &self.of(item)?)?
                    } else {
                        self.scaled(&total, item)?
                    };
                }
                Ok(total)
            }
            Expr::Pow(base, exponent) if !exponent.has(self.v) => self.raised(&self.of(base)?, exponent),
            Expr::Pow(base, exponent) => {
                let exponent = self.of(exponent)?;
                if !base.has(self.v) {
                    return self.exponential(&self.scaled(&exponent, &expr::ln((**base).clone())?)?);
                }
                self.exponential(&self.product(&exponent, &self.logarithm(&self.of(base)?)?)?)
            }
            Expr::Ln(inside) => self.logarithm(&self.of(inside)?),
            Expr::Log(base, inside) => {
                let below = self.raised(&self.logarithm(&self.of(base)?)?, &int(-1))?;
                self.product(&self.logarithm(&self.of(inside)?)?, &below)
            }
            Expr::Trig(Trig::Tan, inside) => self.tangent(&self.of(inside)?),
            Expr::Trig(function, inside) => {
                let (sine, cosine) = self.sine_and_cosine(&self.of(inside)?)?;
                Ok(if *function == Trig::Sin { sine } else { cosine })
            }
            Expr::Arc(function, inside) => {
                let u = self.of(inside)?;
                let start = expr::arc(*function, self.plain(&u)?.first().cloned().unwrap_or(int(0)))?;
                let square = self.product(&u, &u)?;
                let (sign, exponent) = match function {
                    Arc::Tan => (1, int(-1)),
                    _ => (-1, neg(crate::algebra::half())?),
                };
                let under = self.sum(&self.constant(int(1))?, &self.scaled(&square, &int(sign))?)?;
                if under.order != 0 {
                    return Err(EvaluationError::NotSupported);
                }
                let slope = self.raised(&under, &exponent)?;
                let slope = if *function == Arc::Cos { self.scaled(&slope, &int(-1))? } else { slope };
                self.integrated(start, &slope, &u)
            }
            Expr::Abs(inside) => {
                let u = self.of(inside)?;
                let first = u.terms.first().filter(|_| u.order == 0).ok_or(EvaluationError::NotSupported)?;
                match eval::sign(first)? {
                    Some(Ordering::Less) => self.scaled(&u, &int(-1)),
                    Some(_) => Ok(u),
                    None => Err(EvaluationError::NotSupported),
                }
            }
            _ => Err(EvaluationError::NotSupported),
        }
    }
}

/// c₀ … cₙ of f(v) = Σ cₖ(v − a)ᵏ. A point where f only lacks its value, as
/// sin(x)/x at 0, takes its limit.
pub fn coefficients(f: &Expr, v: char, at: &Expr, degree: usize) -> Result<Vec<Expr>> {
    let expansion = Expansion { v, at: at.clone(), length: degree + 1 + MARGIN };
    let found = expansion.plain(&expansion.of(f)?)?;
    if found.len() <= degree { Err(EvaluationError::ResourceLimit) } else { Ok(found[..=degree].to_vec()) }
}
