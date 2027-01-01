// SPDX-License-Identifier: GPL-3.0-only
//! Derivatives and primitives. Every primitive is checked against the
//! integrand by differences before it is accepted, as LMath does.
//! Adapted from LMath's `derivar`, `integrar` and `integracionEstructural`.

use crate::EvaluationError;
use crate::algebra::*;
use crate::expr::{self, Arc, Expr, Trig, abs, add, arc, int, ln, mul, neg, pow, trig};
use crate::num::Rational;
use crate::poly::Poly;
use crate::real::Real;
use crate::syntax::Constant;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_DEPTH: usize = 7;
const MAX_SIZE: usize = 160;

fn cos(x: &Expr) -> Result<Expr> {
    trig(Trig::Cos, x.clone())
}

fn sin(x: &Expr) -> Result<Expr> {
    trig(Trig::Sin, x.clone())
}

fn square(x: &Expr) -> Result<Expr> {
    pow(x.clone(), int(2))
}

pub fn derivative(value: &Expr, v: char) -> Result<Expr> {
    if !value.has(v) {
        return Ok(int(0));
    }
    let slope = |x: &Expr| derivative(x, v);
    match value {
        Expr::Num(_) | Expr::Const(_) => Ok(int(0)),
        Expr::Var(_) => Ok(int(1)),
        Expr::Add(items) => add(items.iter().map(slope).collect::<Result<_>>()?),
        Expr::Mul(items) => {
            let mut terms = Vec::new();
            for (index, item) in items.iter().enumerate().filter(|(_, item)| item.has(v)) {
                let mut factors = items.clone();
                factors[index] = slope(item)?;
                terms.push(mul(factors)?);
            }
            add(terms)
        }
        Expr::Pow(base, exponent) => {
            if !exponent.has(v) {
                let lower = add(vec![(**exponent).clone(), int(-1)])?;
                return mul(vec![(**exponent).clone(), pow((**base).clone(), lower)?, slope(base)?]);
            }
            let mut inside = vec![mul(vec![slope(exponent)?, ln((**base).clone())?])?];
            if base.has(v) {
                inside.push(mul(vec![(**exponent).clone(), slope(base)?, pow((**base).clone(), int(-1))?])?);
            }
            mul(vec![value.clone(), add(inside)?])
        }
        Expr::Trig(function, x) => {
            let outer = match function {
                Trig::Sin => cos(x)?,
                Trig::Cos => neg(sin(x)?)?,
                Trig::Tan => pow(cos(x)?, int(-2))?,
            };
            mul(vec![outer, slope(x)?])
        }
        Expr::Ln(x) => match &**x {
            Expr::Abs(inside) => div(slope(inside)?, (**inside).clone()),
            _ => div(slope(x)?, (**x).clone()),
        },
        Expr::Log(base, x) => slope(&div(ln((**x).clone())?, ln((**base).clone())?)?),
        Expr::Abs(x) => mul(vec![(**x).clone(), slope(x)?, pow(value.clone(), int(-1))?]),
        Expr::Arc(function, x) => {
            let outer = match function {
                Arc::Tan => pow(add(vec![int(1), square(x)?])?, int(-1))?,
                _ => {
                    let outer = pow(sub(int(1), square(x)?)?, Expr::Num(Rational::fraction(-1, 2)))?;
                    if *function == Arc::Cos { neg(outer)? } else { outer }
                }
            };
            mul(vec![outer, slope(x)?])
        }
    }
}

/// A primitive of `f`, or `None` when none was found among the elementary
/// functions within the work allowed.
pub fn primitive(f: &Expr, v: char) -> Option<Expr> {
    let found = integral(f, v, 0)?;
    agrees(&found, f, v).then_some(found)
}

/// Compares the slope of the primitive with the integrand at sample points.
fn agrees(primitive: &Expr, f: &Expr, v: char) -> bool {
    // Other letters take fixed values: the identity must hold for all of them.
    let fixed = |value: &Expr| {
        let mut value = value.clone();
        for (index, name) in unknowns(&value).into_iter().filter(|n| *n != v).enumerate() {
            value = substitute(&value, name, &Expr::Num(Rational::fraction(13 + 4 * index as i64, 10))).ok()?;
        }
        Real::of_expr(&value, v)
    };
    let (Some(big), Some(small)) = (fixed(primitive), fixed(f)) else { return false };
    let (mut tested, mut wrong) = (0, 0);
    for x in [0.137, 0.41, 0.73, 1.19, 1.87, 2.63, 4.1, 7.3, -0.21, -0.68, -1.37, -2.9] {
        let expected = small.at(x);
        let h = 1e-4;
        let slope = (8.0 * (big.at(x + h) - big.at(x - h)) - (big.at(x + 2.0 * h) - big.at(x - 2.0 * h))) / (12.0 * h);
        if !expected.is_finite() || !slope.is_finite() || expected.abs() > 1e6 {
            continue;
        }
        tested += 1;
        if (slope - expected).abs() > 1e-5 * (1.0 + expected.abs()) * (1.0 + big.at(x).abs() * 1e-3) {
            wrong += 1;
        }
    }
    tested >= 2 && wrong == 0
}

fn integral(f: &Expr, v: char, depth: usize) -> Option<Expr> {
    if !f.has(v) {
        return mul(vec![f.clone(), Expr::Var(v)]).ok();
    }
    if depth > MAX_DEPTH || f.size() > MAX_SIZE {
        return None;
    }
    let (constant, core) = split_constant(f, v).ok()?;
    if constant != int(1) {
        return mul(vec![constant, integral(&core, v, depth)?]).ok();
    }
    if let Some(found) = over_a_wave(f, v) {
        return Some(found);
    }
    if let Some((top, bottom)) = fraction(f, v) {
        if let Some(found) = rational(&top, &bottom, v).or_else(|| biquadratic(&top, &bottom, v)) {
            return Some(found);
        }
    }
    if let Some(found) = table(f, v).ok().flatten() {
        return Some(found);
    }
    if let Expr::Add(items) = f {
        let each: Option<Vec<Expr>> = items.iter().map(|item| integral(item, v, depth + 1)).collect();
        if let Some(found) = each {
            return add(found).ok();
        }
    }
    roots_of_quadratics(f, v)
        .or_else(|| by_substitution(f, v, depth))
        .or_else(|| harmonics(f, v))
        .or_else(|| by_parts(f, v, depth))
        .or_else(|| {
            let wide = expand(f).ok().filter(|wide| wide != f)?;
            integral(&wide, v, depth + 1)
        })
}

/// 1/(a + b sin kx) and 1/(a + b cos kx) with a² > b², through t = tan(kx/2).
fn over_a_wave(f: &Expr, v: char) -> Option<Expr> {
    let Expr::Pow(base, exponent) = f else { return None };
    let Expr::Add(items) = &**base else { return None };
    if **exponent != int(-1) || items.len() != 2 {
        return None;
    }
    let level = items.iter().find_map(Expr::as_num)?.clone();
    let (height, wave) = expr::split_coefficient(items.iter().find(|item| item.has(v))?);
    let Expr::Trig(wave @ (Trig::Sin | Trig::Cos), angle) = wave else { return None };
    let (rate, shift) = linear(&angle, v)?;
    let rate = rate.as_num()?.clone();
    let spread = level.mul(&level).sub(&height.mul(&height));
    if !shift.is_zero() || spread.is_negative() || spread.is_zero() {
        return None;
    }
    let root = pow(Expr::Num(spread), Expr::Num(Rational::fraction(1, 2))).ok()?;
    let half = mul(vec![Expr::Num(Rational::fraction(1, 2)), *angle]).ok()?;
    let turn = trig(Trig::Tan, half).ok()?;
    let inside = match wave {
        Trig::Sin => add(vec![mul(vec![Expr::Num(level), turn]).ok()?, Expr::Num(height)]).ok()?,
        _ => mul(vec![Expr::Num(level.sub(&height)), turn]).ok()?,
    };
    let inside = div(inside, root.clone()).ok()?;
    let scale = div(Expr::Num(Rational::from_i64(2).div(&rate)?), root).ok()?;
    mul(vec![scale, arc(Arc::Tan, inside).ok()?]).ok()
}

/// `(c, g)` with `f = c·g` and every factor of `g` depending on `v`.
fn split_constant(f: &Expr, v: char) -> Result<(Expr, Expr)> {
    let Expr::Mul(items) = f else { return Ok((int(1), f.clone())) };
    let (inside, outside): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|item| item.has(v));
    Ok((mul(outside)?, mul(inside)?))
}

/// Functions of a linear argument.
fn table(f: &Expr, v: char) -> Result<Option<Expr>> {
    let over = |value: Expr, a: Expr| div(value, a).map(Some);
    let log_abs = |x: Expr| ln(abs(x)?);
    match f {
        Expr::Pow(base, exponent) if !base.has(v) => {
            let Some((a, _)) = linear(exponent, v) else { return Ok(None) };
            over(f.clone(), mul(vec![a, ln((**base).clone())?])?)
        }
        Expr::Pow(base, exponent) if !exponent.has(v) => {
            if let Some((a, _)) = linear(base, v) {
                let next = add(vec![(**exponent).clone(), int(1)])?;
                return if next.is_zero() {
                    over(log_abs((**base).clone())?, a)
                } else {
                    over(pow((**base).clone(), next.clone())?, mul(vec![a, next])?)
                };
            }
            let Expr::Trig(function, x) = &**base else { return Ok(None) };
            let Some((a, _)) = linear(x, v) else { return Ok(None) };
            let n = exponent.as_num().and_then(Rational::to_i64);
            match (function, n) {
                (Trig::Cos, Some(-2)) => over(trig(Trig::Tan, (**x).clone())?, a),
                (Trig::Sin, Some(-2)) => over(neg(div(cos(x)?, sin(x)?)?)?, a),
                (Trig::Cos, Some(-1)) => over(log_abs(div(add(vec![int(1), sin(x)?])?, cos(x)?)?)?, a),
                (Trig::Sin, Some(-1)) => over(log_abs(div(sub(int(1), cos(x)?)?, sin(x)?)?)?, a),
                (Trig::Tan, Some(2)) => {
                    over(trig(Trig::Tan, (**x).clone())?, a).and_then(|t| sub(t.expect("some"), Expr::Var(v)).map(Some))
                }
                _ => Ok(None),
            }
        }
        Expr::Trig(function, x) => {
            let Some((a, _)) = linear(x, v) else { return Ok(None) };
            match function {
                Trig::Sin => over(neg(cos(x)?)?, a),
                Trig::Cos => over(sin(x)?, a),
                Trig::Tan => over(neg(log_abs(cos(x)?)?)?, a),
            }
        }
        Expr::Ln(x) => {
            let (x, a) = match (&**x, linear(x, v)) {
                (_, Some((a, _))) => ((**x).clone(), a),
                (Expr::Abs(inside), None) => match linear(inside, v) {
                    Some((a, _)) => ((**inside).clone(), a),
                    None => return Ok(None),
                },
                _ => return Ok(None),
            };
            over(sub(mul(vec![x.clone(), f.clone()])?, x)?, a)
        }
        Expr::Log(base, x) if !base.has(v) => {
            let natural = ln((**x).clone())?;
            Ok(table(&natural, v)?.map(|found| div(found, ln((**base).clone())?)).transpose()?)
        }
        Expr::Abs(x) => {
            let Some((a, _)) = linear(x, v) else { return Ok(None) };
            over(mul(vec![(**x).clone(), f.clone()])?, mul(vec![int(2), a])?)
        }
        Expr::Arc(function, x) => {
            let Some((a, _)) = linear(x, v) else { return Ok(None) };
            let first = mul(vec![(**x).clone(), f.clone()])?;
            let second = match function {
                Arc::Tan => mul(vec![Expr::Num(Rational::fraction(-1, 2)), ln(add(vec![int(1), square(x)?])?)?])?,
                _ => {
                    let root = sqrt(sub(int(1), square(x)?)?)?;
                    if *function == Arc::Sin { root } else { neg(root)? }
                }
            };
            over(add(vec![first, second])?, a)
        }
        _ => Ok(None),
    }
}

/// Solves a square system over ℚ by elimination.
pub fn solve_linear(mut rows: Vec<Vec<Rational>>) -> Option<Vec<Rational>> {
    let n = rows.len();
    for column in 0..n {
        let pivot = (column..n).find(|r| !rows[*r][column].is_zero())?;
        rows.swap(column, pivot);
        let inverse = rows[column][column].recip()?;
        for value in rows[column].iter_mut() {
            *value = value.mul(&inverse);
        }
        let lead = rows[column].clone();
        for (index, row) in rows.iter_mut().enumerate() {
            if index != column && !row[column].is_zero() {
                let factor = row[column].clone();
                for (value, above) in row.iter_mut().zip(&lead) {
                    *value = value.sub(&above.mul(&factor));
                }
            }
        }
    }
    Some(rows.into_iter().map(|row| row[n].clone()).collect())
}

/// Partial fractions over ℚ with linear and quadratic denominators.
fn rational(top: &Poly, bottom: &Poly, v: char) -> Option<Expr> {
    let x = Expr::Var(v);
    let whole = |p: &Poly| {
        let raised: Vec<Rational> = std::iter::once(Rational::zero())
            .chain(p.coefficients().iter().enumerate().map(|(i, c)| c.mul(&Rational::fraction(1, i as u64 + 1))))
            .collect();
        from_poly(&Poly::new(raised), &x).ok()
    };
    if bottom.degree() == 0 {
        return whole(&top.scale(&bottom.lead().recip()?));
    }
    let (quotient, rest) = top.divmod(bottom);
    let mut total = vec![whole(&quotient)?];
    // xᵐ⁻¹/(axᵐ + b) and its like have a factor of the derivative on top.
    let slope = bottom.derivative();
    if let Some(factor) = rest.exact_div(&slope).filter(|q| q.degree() == 0) {
        let inside = from_poly(bottom, &x).ok()?;
        total.push(mul(vec![Expr::Num(factor.lead()), ln(abs(inside).ok()?).ok()?]).ok()?);
        return add(total).ok();
    }
    let (_, factors) = bottom.factor();
    if factors.iter().any(|(p, _)| p.degree() > 2) {
        return None;
    }
    // One unknown per coefficient: (Bx + C)/pʲ for every power j of every factor p.
    let size = bottom.degree();
    let mut pieces: Vec<(&Poly, usize, usize)> = Vec::new();
    for (p, k) in &factors {
        for j in 1..=*k {
            for power in 0..p.degree() {
                pieces.push((p, j, power));
            }
        }
    }
    let mut rows = vec![vec![Rational::zero(); size + 1]; size];
    for (column, (p, j, power)) in pieces.iter().enumerate() {
        let mut shift = vec![Rational::zero(); *power];
        shift.push(Rational::one());
        let cofactor = bottom.exact_div(&p.pow(*j))?.mul(&Poly::new(shift));
        for (row, line) in rows.iter_mut().enumerate() {
            line[column] = cofactor.coefficient(row);
        }
    }
    for (row, line) in rows.iter_mut().enumerate() {
        line[size] = rest.coefficient(row);
    }
    let values = solve_linear(rows)?;
    let mut index = 0;
    for (p, k) in &factors {
        for j in 1..=*k {
            let c = values[index].clone();
            let b = if p.degree() == 2 { values[index + 1].clone() } else { Rational::zero() };
            index += p.degree();
            if !(b.is_zero() && c.is_zero()) {
                total.push(simple_fraction(&b, &c, p, j, &x).ok()?);
            }
        }
    }
    add(total).ok()
}

/// ∫ (bx + c)/pʲ for a linear or irreducible quadratic p.
fn simple_fraction(b: &Rational, c: &Rational, p: &Poly, j: usize, x: &Expr) -> Result<Expr> {
    let num = |q: Rational| Expr::Num(q);
    let inside = from_poly(p, x)?;
    let k = j as i64;
    if p.degree() == 1 {
        let scale = c.div(&p.lead()).expect("nonzero");
        return if j == 1 {
            mul(vec![num(scale), ln(abs(inside)?)?])
        } else {
            mul(vec![num(scale.mul(&Rational::from_i64(1 - k).recip().expect("j > 1"))), pow(inside, int(1 - k))?])
        };
    }
    let (p0, p1, p2) = (p.coefficient(0), p.coefficient(1), p.coefficient(2));
    let two = Rational::from_i64(2);
    let share = b.div(&p2.mul(&two)).expect("nonzero");
    let mut terms = Vec::new();
    if !share.is_zero() {
        terms.push(if j == 1 {
            let positive = p1.mul(&p1) < p0.mul(&p2).mul(&Rational::from_i64(4)) && p2.is_positive();
            mul(vec![num(share.clone()), ln(if positive { inside.clone() } else { abs(inside.clone())? })?])?
        } else {
            mul(vec![
                num(share.mul(&Rational::from_i64(1 - k).recip().expect("j > 1"))),
                pow(inside.clone(), int(1 - k))?,
            ])?
        });
    }
    let left = c.sub(&share.mul(&p1));
    if !left.is_zero() {
        // −D = 4ac − b²
        let gap = p0.mul(&p2).mul(&Rational::from_i64(4)).sub(&p1.mul(&p1));
        let line = from_poly(&p.derivative(), x)?;
        let mut factor = left;
        let mut power = k;
        while power > 1 {
            let below = gap.mul(&Rational::from_i64(power - 1)).recip().expect("no repeated root");
            terms.push(mul(vec![num(factor.mul(&below)), line.clone(), pow(inside.clone(), int(1 - power))?])?);
            factor = factor.mul(&below).mul(&p2).mul(&Rational::from_i64(2 * (2 * power - 3)));
            power -= 1;
        }
        terms.push(if gap.is_positive() {
            let root = sqrt(num(gap))?;
            mul(vec![num(factor.mul(&two)), pow(root.clone(), int(-1))?, arc(Arc::Tan, div(line, root)?)?])?
        } else {
            let root = sqrt(num(gap.neg()))?;
            let inner = div(sub(line.clone(), root.clone())?, add(vec![line, root.clone()])?)?;
            mul(vec![num(factor), pow(root, int(-1))?, ln(abs(inner)?)?])?
        });
    }
    add(terms)
}

/// P·√q and P/√q for a quadratic q: Q√q + λ∫1/√q with P = Q′q + Qq′/2 + λ.
fn roots_of_quadratics(f: &Expr, v: char) -> Option<Expr> {
    let items = match f {
        Expr::Mul(items) => items.clone(),
        other => vec![other.clone()],
    };
    let root = |item: &Expr| match item {
        Expr::Pow(base, e) if e.as_num().is_some_and(|e| e.denominator().to_u64() == Some(2)) => {
            let q = polynomial(base, v).filter(|p| p.degree() == 2)?;
            Some((q, e.as_num().unwrap().clone()))
        }
        _ => None,
    };
    let index = items.iter().position(|item| root(item).is_some())?;
    let (q, e) = root(&items[index])?;
    let mut others = items;
    others.remove(index);
    let p = polynomial(&mul(others).ok()?, v)?;
    // Everything over one √q.
    let raise = e.add(&Rational::fraction(1, 2)).to_i64().filter(|n| (0..=4).contains(n))?;
    let p = p.mul(&q.pow(raise as usize));
    let n = p.degree().max(1);
    let half = Rational::fraction(1, 2);
    let slope = q.derivative().scale(&half);
    let mut rows = vec![vec![Rational::zero(); n + 2]; n + 1];
    for power in 0..n {
        let mut unit = vec![Rational::zero(); power];
        unit.push(Rational::one());
        let unit = Poly::new(unit);
        let made = unit.derivative().mul(&q).add(&unit.mul(&slope));
        for (row, line) in rows.iter_mut().enumerate() {
            line[power] = made.coefficient(row);
        }
    }
    rows[0][n] = Rational::one();
    for (row, line) in rows.iter_mut().enumerate() {
        line[n + 1] = p.coefficient(row);
    }
    let mut values = solve_linear(rows)?;
    let last = values.pop()?;
    let build = || -> Result<Expr> {
        let x = Expr::Var(v);
        let root = sqrt(from_poly(&q, &x)?)?;
        let first = mul(vec![from_poly(&Poly::new(values), &x)?, root.clone()])?;
        let a = q.lead();
        let line = from_poly(&q.derivative(), &x)?;
        let second = if a.is_negative() {
            let (b, c) = (q.coefficient(1), q.coefficient(0));
            let discriminant = b.mul(&b).sub(&a.mul(&c).mul(&Rational::from_i64(4)));
            let angle = arc(Arc::Sin, div(line, sqrt(Expr::Num(discriminant))?)?)?;
            neg(div(angle, sqrt(Expr::Num(a.neg()))?)?)?
        } else {
            let lead = sqrt(Expr::Num(a))?;
            let inside = add(vec![mul(vec![int(2), lead.clone(), root])?, line])?;
            // A constant factor inside only shifts the primitive.
            let inside =
                if q.coefficient(1).is_zero() && q.lead().is_one() { mul(vec![half_of(), inside])? } else { inside };
            div(ln(abs(inside)?)?, lead)?
        };
        add(vec![first, mul(vec![Expr::Num(last), second])?])
    };
    build().ok()
}

fn half_of() -> Expr {
    Expr::Num(Rational::fraction(1, 2))
}

/// f(u)·u′ for some part u of the integrand.
/// Whether the integral of `f` is one to know by heart.
pub fn listed(f: &Expr, v: char) -> bool {
    table(f, v).is_ok_and(|found| found.is_some())
}

/// A change of variable that makes the integral easier: u, the integrand
/// in u, and the letter that stands for u in it.
pub fn change(f: &Expr, v: char) -> Option<(Expr, Expr, char)> {
    let w = hidden(0);
    let found = parts(f, v);
    let mut options = found.iter().filter_map(|u| Some((u.clone(), in_terms_of(f, u, v, 0)?, w)));
    options.find(|(_, inner, _)| integral(inner, w, 1).is_some())
}

/// `f dv` as `g du`, where u is part of `f`.
fn in_terms_of(f: &Expr, u: &Expr, v: char, depth: usize) -> Option<Expr> {
    if matches!(u, Expr::Var(_)) || u == f {
        return None;
    }
    let unknown = Expr::Var(hidden(depth));
    let rest = cancelled(f, &derivative(u, v).ok()?, v).ok()?;
    let mut inner = replace_kernel(&rest, u, &unknown).ok()?;
    if inner.has(v) {
        // sin²w = 1 − cos²w when the substitution is cos w, and the other way round.
        if let Expr::Trig(function @ (Trig::Sin | Trig::Cos), x) = u {
            let partner = Expr::Trig(if *function == Trig::Sin { Trig::Cos } else { Trig::Sin }, x.clone());
            inner = even_powers(&inner, &partner, &unknown).unwrap_or(inner);
        }
    }
    if inner.has(v) {
        if let Some((a, b)) = linear(u, v) {
            let old = div(sub(unknown, b).ok()?, a).ok()?;
            inner = substitute(&inner, v, &old).ok()?;
        }
    }
    let longer = inner.size() > f.size() * 2 + 8 || depth > 0 && linear(u, v).is_some() && inner.size() >= f.size();
    (!inner.has(v) && !longer).then_some(inner)
}

fn by_substitution(f: &Expr, v: char, depth: usize) -> Option<Expr> {
    let w = hidden(depth);
    let unknown = Expr::Var(w);
    let found = parts(f, v);
    let back = |found: Expr, u: &Expr| substitute(&found, w, u).ok();
    for u in &found {
        let Some(inner) = in_terms_of(f, u, v, depth) else { continue };
        if let Some(found) = integral(&inner, w, depth + 1) {
            return back(found, u);
        }
    }
    // Roots of one linear expression: x = (uⁿ − b)/a.
    for part in &found {
        let Expr::Pow(base, e) = part else { continue };
        let (Some((a, b)), Some(q)) = (linear(base, v), e.as_num()) else { continue };
        let Some(n) = q.denominator().to_u64().filter(|n| (2..=6).contains(n)) else { continue };
        let build = || -> Result<Expr> {
            let kernel = pow((**base).clone(), Expr::Num(Rational::fraction(1, n)))?;
            let inner = replace_kernel(f, &kernel, &unknown)?;
            let old = div(sub(pow(unknown.clone(), int(n as i64))?, b)?, a.clone())?;
            let inner = substitute(&inner, v, &old)?;
            mul(vec![inner, int(n as i64), pow(unknown.clone(), int(n as i64 - 1))?, pow(a, int(-1))?])
        };
        let Ok(inner) = build() else { continue };
        if inner.has(v) || fraction(&inner, w).is_none() {
            continue;
        }
        if let Some(found) = integral(&inner, w, depth + 1) {
            return back(found, &pow((**base).clone(), Expr::Num(Rational::fraction(1, n))).ok()?);
        }
    }
    None
}

/// `f/slope` with whatever the two share cancelled.
fn cancelled(f: &Expr, slope: &Expr, v: char) -> Result<Expr> {
    if slope.is_zero() {
        return Err(EvaluationError::Undefined);
    }
    let split = |value: &Expr| -> Result<(Expr, Expr)> {
        let items = match value {
            Expr::Mul(items) => items.clone(),
            other => vec![other.clone()],
        };
        let (rational, others): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| fraction(i, v).is_some());
        Ok((mul(rational)?, mul(others)?))
    };
    let ((f1, f2), (s1, s2)) = (split(f)?, split(slope)?);
    let first = div(f1.clone(), s1.clone())?;
    let first = match fraction(&first, v) {
        Some((top, bottom)) => div(from_poly(&top, &Expr::Var(v))?, from_poly(&bottom, &Expr::Var(v))?)?,
        None => first,
    };
    mul(vec![first, div(f2, s2)?])
}

/// Even powers of `partner` in terms of `unknown`, through sin² + cos² = 1.
fn even_powers(value: &Expr, partner: &Expr, unknown: &Expr) -> Result<Expr> {
    if let Expr::Pow(base, e) = value {
        if **base == *partner {
            if let Some(n) = e.as_num().and_then(Rational::to_i64).filter(|n| n % 2 == 0) {
                return pow(sub(int(1), square(unknown)?)?, int(n / 2));
            }
        }
    }
    map(value, &mut |child| even_powers(child, partner, unknown))
}

/// Products of whole powers of sines and cosines as a sum of single waves.
pub fn harmonics(f: &Expr, v: char) -> Option<Expr> {
    let items = match f {
        Expr::Mul(items) => items.clone(),
        other => vec![other.clone()],
    };
    let mut waves: Vec<(Expr, Trig, Expr)> = vec![(int(1), Trig::Cos, int(0))];
    for item in items {
        let (base, n) = match &item {
            Expr::Pow(base, e) => ((**base).clone(), e.as_num()?.to_i64().filter(|n| (1..=8).contains(n))?),
            other => (other.clone(), 1),
        };
        let Expr::Trig(function @ (Trig::Sin | Trig::Cos), x) = base else { return None };
        linear(&x, v)?;
        for _ in 0..n {
            let mut next: Vec<(Expr, Trig, Expr)> = Vec::new();
            for (c, g, y) in waves {
                let both = add(vec![y.clone(), (*x).clone()]).ok()?;
                let apart = sub(y, (*x).clone()).ok()?;
                let (kind, sign) = match (g, function) {
                    (Trig::Cos, Trig::Cos) => (Trig::Cos, [1, 1]),
                    (Trig::Sin, Trig::Sin) => (Trig::Cos, [-1, 1]),
                    (Trig::Sin, _) => (Trig::Sin, [1, 1]),
                    _ => (Trig::Sin, [1, -1]),
                };
                for (sign, angle) in sign.into_iter().zip([both, apart]) {
                    let c = mul(vec![c.clone(), Expr::Num(Rational::fraction(sign, 2))]).ok()?;
                    match next.iter_mut().find(|(_, k, a)| *k == kind && *a == angle) {
                        Some((total, _, _)) => *total = add(vec![total.clone(), c]).ok()?,
                        None => next.push((c, kind, angle)),
                    }
                }
            }
            waves = next;
        }
    }
    let mut terms = Vec::new();
    for (c, kind, angle) in waves {
        let wave = trig(kind, angle).ok()?;
        let found = if wave.has(v) { table(&split_constant(&wave, v).ok()?.1, v).ok()?? } else { Expr::Var(v) };
        let outer = split_constant(&wave, v).ok()?.0;
        let outer = if wave.has(v) { outer } else { wave };
        terms.push(mul(vec![c, outer, found]).ok()?);
    }
    add(terms).ok()
}

/// Whether an integral by parts should derive this factor.
fn grows(item: &Expr) -> bool {
    let core = match item {
        Expr::Pow(base, e) if e.as_num().is_some_and(|q| q.is_integer() && q.is_positive()) => base,
        other => other,
    };
    matches!(core, Expr::Ln(_) | Expr::Log(..) | Expr::Arc(..))
}

/// ∫u dg = u·g − ∫g du: u, g and what is left to integrate.
pub fn split_by_parts(f: &Expr, v: char) -> Option<(Expr, Expr, Expr)> {
    let items = if let Expr::Mul(items) = f { items.clone() } else { vec![f.clone()] };
    if items.iter().any(grows) {
        return parts_with_logarithms(&items, v, 0);
    }
    let (p, t): (Vec<Expr>, Vec<Expr>) = items.into_iter().partition(|item| polynomial(item, v).is_some());
    if p.is_empty() || t.is_empty() {
        return None;
    }
    let (u, dv) = (mul(p).ok()?, mul(t).ok()?);
    let g = integral(&dv, v, 1)?;
    let next = mul(vec![g.clone(), derivative(&u, v).ok()?]).ok()?;
    Some((u, g, next))
}

fn parts_with_logarithms(items: &[Expr], v: char, depth: usize) -> Option<(Expr, Expr, Expr)> {
    let (u, dv): (Vec<Expr>, Vec<Expr>) = items.iter().cloned().partition(grows);
    let (u, dv) = (mul(u).ok()?, mul(dv).ok()?);
    let g = integral(&dv, v, depth + 1)?;
    let next = mul(vec![g.clone(), derivative(&u, v).ok()?]).ok()?;
    let next = match fraction(&next, v) {
        Some((top, bottom)) => {
            div(from_poly(&top, &Expr::Var(v)).ok()?, from_poly(&bottom, &Expr::Var(v)).ok()?).ok()?
        }
        None => expand(&next).ok()?,
    };
    Some((u, g, next))
}

fn by_parts(f: &Expr, v: char, depth: usize) -> Option<Expr> {
    let items = match f {
        Expr::Mul(items) => items.clone(),
        other => vec![other.clone()],
    };
    // Logarithms and inverse functions become simpler when derived.
    if items.iter().any(grows) {
        let (u, g, next) = parts_with_logarithms(&items, v, depth)?;
        return sub(mul(vec![u, g]).ok()?, integral(&next, v, depth + 1)?).ok();
    }
    if let Some(found) = damped_wave(&items, v) {
        return Some(found);
    }
    // A polynomial loses one degree each time.
    let (p, t): (Vec<Expr>, Vec<Expr>) = items.into_iter().partition(|item| polynomial(item, v).is_some());
    if p.is_empty() || t.is_empty() {
        return None;
    }
    let wave = |item: &Expr| match item {
        Expr::Trig(Trig::Sin | Trig::Cos, x) => linear(x, v).is_some(),
        Expr::Pow(base, e) if base.has(v) => {
            e.as_num().is_some_and(|q| q.is_integer()) && matches!(**base, Expr::Trig(..))
        }
        Expr::Pow(_, e) => linear(e, v).is_some(),
        _ => false,
    };
    if !t.iter().all(wave) {
        return None;
    }
    let mut p = polynomial(&mul(p).ok()?, v)?;
    let mut t = mul(t).ok()?;
    let (mut terms, mut sign) = (Vec::new(), 1);
    while !p.is_zero() {
        t = if matches!(&t, Expr::Add(_) | Expr::Mul(_)) || p.degree() > 0 || !terms.is_empty() {
            expand(&integral(&t, v, depth + 1)?).ok()?
        } else {
            integral(&t, v, depth + 1)?
        };
        terms.push(mul(vec![int(sign), from_poly(&p, &Expr::Var(v)).ok()?, t.clone()]).ok()?);
        p = p.derivative();
        sign = -sign;
    }
    add(terms).ok()
}

/// e^(ax+b)·sin(cx+d) and its cosine, which come back after two rounds of parts.
fn damped_wave(items: &[Expr], v: char) -> Option<Expr> {
    let [p, q] = items else { return None };
    let ((Expr::Pow(base, e), Expr::Trig(function @ (Trig::Sin | Trig::Cos), x))
    | (Expr::Trig(function @ (Trig::Sin | Trig::Cos), x), Expr::Pow(base, e))) = (p, q)
    else {
        return None;
    };
    if base.has(v) {
        return None;
    }
    let build = || -> Result<Expr> {
        let missing = EvaluationError::NotSupported;
        let a = mul(vec![linear(e, v).ok_or(missing.clone())?.0, ln((**base).clone())?])?;
        let c = linear(x, v).ok_or(missing)?.0;
        let (same, other) = if *function == Trig::Sin { (sin(x)?, neg(cos(x)?)?) } else { (cos(x)?, sin(x)?) };
        let wave = add(vec![mul(vec![a.clone(), same])?, mul(vec![c.clone(), other])?])?;
        let growth = expr::pow((**base).clone(), (**e).clone())?;
        mul(vec![growth, wave, pow(add(vec![square(&a)?, square(&c)?])?, int(-1))?])
    };
    build().ok()
}

/// ∫ e^(−ax²) over the whole line is √(π/a), though it has no elementary primitive.
pub fn gaussian(f: &Expr, v: char) -> Option<Expr> {
    let (constant, core) = split_constant(f, v).ok()?;
    let Expr::Pow(base, e) = &core else { return None };
    if **base != Expr::Const(Constant::E) {
        return None;
    }
    let found = coefficients(e, v).filter(|c| c.len() == 3 && c[1].is_zero())?;
    let rate = neg(found[2].clone()).ok().filter(expr::known_positive)?;
    mul(vec![constant, exp(found[0].clone()).ok()?, sqrt(div(pi(), rate).ok()?).ok()?]).ok()
}

/// ∫ (αx² + β)/(ax⁴ + px² + q) when no factor of the quartic is rational.
fn biquadratic(top: &Poly, bottom: &Poly, v: char) -> Option<Expr> {
    let zero = |p: &Poly, power| p.coefficient(power).is_zero();
    if bottom.degree() != 4 || top.degree() > 2 || !zero(bottom, 3) || !zero(bottom, 1) || !zero(top, 1) {
        return None;
    }
    let lead = bottom.lead();
    let over = |c: Rational| c.div(&lead);
    let (p, q) = (over(bottom.coefficient(2))?, over(bottom.coefficient(0))?);
    let (alpha, beta) = (over(top.coefficient(2))?, over(top.coefficient(0))?);
    if !p.mul(&p).sub(&q.mul(&Rational::from_i64(4))).is_negative() {
        return None;
    }
    // x⁴ + px² + q = (x² + mx + a)(x² − mx + a), with a = √q and m = √(2a − p).
    let build = || -> Result<Expr> {
        let x = Expr::Var(v);
        let num = |q: &Rational| Expr::Num(q.clone());
        let two = |e: &Expr| mul(vec![int(2), e.clone()]);
        let a = sqrt(num(&q))?;
        let m = sqrt(sub(two(&a)?, num(&p))?)?;
        let width = sqrt(add(vec![two(&a)?, num(&p)])?)?;
        let b = div(num(&beta), two(&a)?)?;
        let slope = div(sub(two(&b)?, num(&alpha))?, two(&m)?)?;
        let factor = |sign: i64| add(vec![square(&x)?, mul(vec![int(sign), m.clone(), x.clone()])?, a.clone()]);
        let angle = |sign: i64| {
            arc(Arc::Tan, expand(&div(add(vec![two(&x)?, mul(vec![int(sign), m.clone()])?])?, width.clone())?)?)
        };
        let waves = sub(b.clone(), mul(vec![half(), slope.clone(), m.clone()])?)?;
        add(vec![
            mul(vec![half(), slope, sub(ln(factor(1)?)?, ln(factor(-1)?)?)?])?,
            mul(vec![div(two(&waves)?, width.clone())?, add(vec![angle(1)?, angle(-1)?])?])?,
        ])
    };
    build().ok()
}
