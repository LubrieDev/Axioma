// SPDX-License-Identifier: GPL-3.0-only
//! Series whose term is a quotient of polynomials times a power rⁿ, alone or
//! over a factorial. What has no known closed form is added up in decimals.

use crate::EvaluationError;
use crate::algebra::*;
use crate::calculus::solve_linear;
use crate::eval;
use crate::expr::{Expr, abs, add, arc, factorial, int, ln, lower, mul, neg, pow, split_coefficient, trig};
use crate::num::Rational;
use crate::operate::Outcome;
use crate::poly::{Poly, to_f64};
use crate::real;
use crate::syntax::Node;
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

/// Terms that a closed form may add or leave out one by one.
const MAX_SHIFT: i64 = 500;

fn num(q: Rational) -> Expr {
    Expr::Num(q)
}

fn whole(value: &Expr) -> Option<i64> {
    value.as_num().filter(|q| q.is_integer())?.to_i64()
}

fn e_to(x: &Expr) -> Result<Expr> {
    exp(x.clone())
}

/// scale · ratioᵛ · top(v)/bottom(v)
struct Term {
    scale: Expr,
    ratio: Expr,
    top: Poly,
    bottom: Poly,
}

impl Term {
    fn of(f: &Expr, v: char) -> Option<Term> {
        let items = match f {
            Expr::Mul(items) => items.clone(),
            other => vec![other.clone()],
        };
        let (mut scale, mut ratio, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for item in items {
            match &item {
                _ if !item.has(v) => scale.push(item),
                Expr::Pow(base, exponent) if !base.has(v) => {
                    let (slope, start) = linear(exponent, v)?;
                    ratio.push(pow((**base).clone(), slope).ok()?);
                    scale.push(pow((**base).clone(), start).ok()?);
                }
                _ => rest.push(item),
            }
        }
        let (top, bottom) = fraction(&mul(rest).ok()?, v)?;
        Some(Term { scale: mul(scale).ok()?, ratio: mul(ratio).ok()?, top, bottom })
    }

    fn polynomial(&self) -> Option<Poly> {
        (self.bottom.degree() == 0).then(|| self.bottom.lead().recip().map(|q| self.top.scale(&q)))?
    }

    fn estimate(&self, x: f64) -> f64 {
        let value = |p: &Poly| p.coefficients().iter().rev().fold(0.0, |sum, c| sum * x + to_f64(c));
        value(&self.top) / value(&self.bottom)
    }
}

/// Q with r·Q(n + 1) − Q(n) = p(n), so that p(n)·rⁿ telescopes. Needs r ≠ 1.
fn telescoped(p: &Poly, r: &Expr) -> Result<Vec<Expr>> {
    let size = p.degree() + 1;
    let step = sub(r.clone(), int(1))?;
    let mut found = vec![int(0); size];
    for k in (0..size).rev() {
        let mut known = vec![num(p.coefficient(k))];
        let mut binomial = Rational::one();
        for (j, later) in found.iter().enumerate().skip(k + 1) {
            binomial = binomial.mul(&Rational::fraction(j as i64, (j - k) as u64));
            known.push(mul(vec![num(binomial.neg()), r.clone(), later.clone()])?);
        }
        found[k] = div(add(known)?, step.clone())?;
    }
    Ok(found)
}

fn at(coefficients: &[Expr], x: &Expr) -> Result<Expr> {
    coefficients.iter().rev().try_fold(int(0), |sum, c| add(vec![mul(vec![sum, x.clone()])?, c.clone()]))
}

/// Σ p(n)·rⁿ up to a last term with letters.
pub fn up_to(f: &Expr, v: char, from: &Expr, to: &Expr) -> Result<Outcome> {
    let term = Term::of(f, v).filter(|t| t.ratio != int(1)).ok_or(EvaluationError::NotSupported)?;
    let sum = telescoped(&term.polynomial().ok_or(EvaluationError::NotSupported)?, &term.ratio)?;
    let after = add(vec![to.clone(), int(1)])?;
    let end = mul(vec![at(&sum, &after)?, pow(term.ratio.clone(), after)?])?;
    let start = mul(vec![at(&sum, from)?, pow(term.ratio.clone(), from.clone())?])?;
    expand(&mul(vec![term.scale, sub(end, start)?])?).map(Outcome::Value)
}

/// ζ(k) for the even k that the closed forms use.
fn zeta(k: usize) -> Option<Expr> {
    let share = match k {
        2 => 6,
        4 => 90,
        6 => 945,
        8 => 9450,
        10 => 93555,
        _ => return None,
    };
    mul(vec![num(Rational::fraction(1, share)), pow(pi(), int(k as i64)).ok()?]).ok()
}

/// Σ rⁿ/(n − root)ʲ from `start`. With r = 1 and j = 1, which diverges, it leaves
/// out the part that is the same for every root and cancels between them.
fn tail(root: &Rational, j: usize, r: &Expr, start: i64) -> Result<Option<Expr>> {
    let twice = root.mul(&Rational::from_i64(2));
    let Some(twice) = twice.is_integer().then(|| twice.to_i64()).flatten() else { return Ok(None) };
    let halves = twice % 2 != 0;
    // n = k + shift, where k + ½ or k is the distance to the root.
    let shift = if halves { (twice + 1).div_euclid(2) } else { twice / 2 };
    let first = i64::from(!halves);
    let begin = start - shift;
    if (begin - first).abs() > MAX_SHIFT {
        return Ok(None);
    }
    let one = *r == int(1);
    let minus = *r == int(-1);
    let power = 2_i64.pow(j as u32);
    let full = match (halves, j) {
        (false, 1) if one => int(0),
        (true, 1) if one => mul(vec![int(2), ln(int(2))?])?,
        (false, 1) => neg(ln(sub(int(1), r.clone())?)?)?,
        (true, 1) if minus => mul(vec![half(), pi()])?,
        (true, 1) if split_coefficient(r).0.is_negative() => {
            let s = sqrt(neg(r.clone())?)?;
            div(mul(vec![int(2), arc(crate::expr::Arc::Tan, s.clone())?])?, s)?
        }
        (true, 1) => {
            let s = sqrt(r.clone())?;
            div(ln(div(add(vec![int(1), s.clone()])?, sub(int(1), s.clone())?)?)?, s)?
        }
        (false, _) if one => match zeta(j) {
            Some(full) => full,
            None => return Ok(None),
        },
        (true, _) if one => match zeta(j) {
            Some(full) => mul(vec![int(power - 1), full])?,
            None => return Ok(None),
        },
        (false, _) if minus => match zeta(j) {
            Some(full) => mul(vec![num(Rational::fraction(2 - power, power as u64)), full])?,
            None => return Ok(None),
        },
        (true, 3) if minus => mul(vec![num(Rational::fraction(1, 4)), pow(pi(), int(3))?])?,
        (true, 5) if minus => mul(vec![num(Rational::fraction(5, 48)), pow(pi(), int(5))?])?,
        _ => return Ok(None),
    };
    let mut total = vec![full];
    let offset = if halves { Rational::fraction(1, 2) } else { Rational::zero() };
    for k in begin.min(first)..begin.max(first) {
        let distance = Rational::from_i64(k).add(&offset);
        let part = distance.pow(-(j as i64)).ok_or(EvaluationError::Undefined)?;
        let part = if begin > first { part.neg() } else { part };
        total.push(mul(vec![num(part), pow(r.clone(), int(k))?])?);
    }
    mul(vec![pow(r.clone(), int(shift))?, add(total)?]).map(Some)
}

/// Σ rⁿ·top/bottom from `start` by partial fractions, with top below bottom.
fn by_roots(top: &Poly, bottom: &Poly, r: &Expr, start: i64) -> Result<Option<Expr>> {
    let (_, factors) = bottom.factor();
    if factors.iter().any(|(p, k)| p.degree() != 1 || *k > 10) {
        return Ok(None);
    }
    let size = bottom.degree();
    let pieces: Vec<(&Poly, usize)> = factors.iter().flat_map(|(p, k)| (1..=*k).map(move |j| (p, j))).collect();
    let mut rows = vec![vec![Rational::zero(); size + 1]; size];
    for (column, (p, j)) in pieces.iter().enumerate() {
        let Some(cofactor) = bottom.exact_div(&p.pow(*j)) else { return Ok(None) };
        for (row, line) in rows.iter_mut().enumerate() {
            line[column] = cofactor.coefficient(row);
        }
    }
    for (row, line) in rows.iter_mut().enumerate() {
        line[size] = top.coefficient(row);
    }
    let Some(shares) = solve_linear(rows) else { return Ok(None) };
    let mut total = Vec::new();
    for ((p, j), share) in pieces.into_iter().zip(shares).filter(|(_, share)| !share.is_zero()) {
        let root = p.coefficient(0).neg().div(&p.lead()).expect("nonzero");
        let share = p.lead().pow(-(j as i64)).expect("nonzero").mul(&share);
        match tail(&root, j, r, start)? {
            Some(found) => total.push(mul(vec![num(share), found])?),
            None => return Ok(None),
        }
    }
    gathered_logarithms(&expand(&add(total)?)?).map(Some)
}

/// Σ f from `start` to infinity, or `None` when the term has another shape.
pub fn endless(f: &Expr, v: char, start: i64) -> Result<Option<Outcome>> {
    let Some(term) = Term::of(f, v) else {
        // Each part of a sum on its own, as long as every one converges.
        let wide = expand(f)?;
        let Expr::Add(items) = &wide else { return Ok(None) };
        let mut total = Vec::new();
        for item in items {
            match endless(item, v, start) {
                Ok(Some(Outcome::Value(found))) => total.push(found),
                Ok(_) | Err(EvaluationError::Divergent) => return Ok(None),
                Err(error) => return Err(error),
            }
        }
        return add(total).map(|sum| Some(Outcome::Value(sum)));
    };
    if term.top.is_zero() {
        return Ok(Some(Outcome::Value(int(0))));
    }
    if term.ratio.has_unknowns() {
        return Ok(None);
    }
    let (_, factors) = term.bottom.factor();
    let undefined = factors.iter().filter(|(p, _)| p.degree() == 1).any(|(p, _)| {
        let root = p.coefficient(0).neg().div(&p.lead()).expect("nonzero");
        root.is_integer() && root >= Rational::from_i64(start)
    });
    if undefined {
        return Err(EvaluationError::Undefined);
    }
    let falls = term.bottom.degree() as i64 - term.top.degree() as i64;
    let converges = match eval::sign(&sub(int(1), abs(term.ratio.clone())?)?)? {
        Some(Ordering::Greater) => true,
        Some(Ordering::Less) => false,
        _ if term.ratio == int(1) => falls >= 2,
        _ if term.ratio == int(-1) => falls >= 1,
        _ => return Ok(None),
    };
    if !converges {
        return Err(EvaluationError::Divergent);
    }
    let (quotient, rest) = term.top.divmod(&term.bottom);
    let mut total = Vec::new();
    if !quotient.is_zero() {
        let sum = telescoped(&quotient, &term.ratio)?;
        total.push(neg(mul(vec![at(&sum, &int(start))?, pow(term.ratio.clone(), int(start))?])?)?);
    }
    if !rest.is_zero() {
        match by_roots(&rest, &term.bottom, &term.ratio, start)? {
            Some(found) => total.push(found),
            None => return Ok(added_up(&term, start).map(Outcome::Decimal)),
        }
    }
    expand(&mul(vec![term.scale, add(total)?])?).map(|sum| Some(Outcome::Value(sum)))
}

/// A convergent series in double precision: the first terms one by one and the
/// rest by the Euler–Maclaurin formula.
fn added_up(term: &Term, start: i64) -> Option<f64> {
    if term.scale.has_unknowns() || start.abs() > 100_000 {
        return None;
    }
    let (scale, r) = (real::estimate(&term.scale), real::estimate(&term.ratio));
    let g = |x: f64| term.estimate(x);
    let mut total = 0.0;
    if r.abs() == 1.0 {
        let end = start.max(0) + 10_000;
        for n in (start..end).rev() {
            total += if r < 0.0 && n % 2 != 0 { -g(n as f64) } else { g(n as f64) };
        }
        let x = end as f64;
        let slope = (g(x + 1.0) - g(x - 1.0)) / 2.0;
        total += if r > 0.0 {
            real::integrate(&g, x, f64::INFINITY)? + g(x) / 2.0 - slope / 12.0
        } else {
            let sign = if end % 2 == 0 { 1.0 } else { -1.0 };
            sign * (g(x) / 2.0 - slope / 4.0)
        };
    } else {
        let mut quiet = 0;
        for n in start..start + 1_000_000 {
            let next = g(n as f64) * r.powi(n as i32);
            total += next;
            quiet = if next.abs() <= 1e-18 * total.abs() * (1.0 - r.abs()) { quiet + 1 } else { 0 };
            if quiet > 20 {
                break;
            }
        }
        if quiet <= 20 {
            return None;
        }
    }
    Some(scale * total).filter(|sum| sum.is_finite())
}

/// A term with factorials of its letter, which no `Expr` can hold: the rest of
/// it, and the argument of each factorial with `true` below the line.
pub struct Factorials {
    rest: Expr,
    arguments: Vec<(Expr, bool)>,
    v: char,
}

impl Factorials {
    pub fn of(node: &Node, v: char, degrees: bool) -> Result<Option<Factorials>> {
        fn collect<'a>(node: &'a Node, v: char, below: bool, out: &mut Vec<(&'a Node, bool, bool)>) {
            match node {
                Node::Group(inner, _) => collect(inner, v, below, out),
                Node::Multiply(a, b, _) => {
                    collect(a, v, below, out);
                    collect(b, v, below, out);
                }
                Node::Divide(a, b, _) => {
                    collect(a, v, below, out);
                    collect(b, v, !below, out);
                }
                Node::Power(base, exponent) => {
                    let times = match exponent.ungrouped() {
                        Node::Number(number) => {
                            number.integer.parse().ok().filter(|n| !number.point && number.exponent.is_none() && *n < 5)
                        }
                        _ => None,
                    };
                    let mut inside = Vec::new();
                    collect(base, v, below, &mut inside);
                    match times.filter(|_| inside.iter().any(|(_, _, factorial)| *factorial)) {
                        Some(times) => (0..times).for_each(|_: usize| out.extend(inside.iter().copied())),
                        None => out.push((node, below, false)),
                    }
                }
                Node::Factorial(inner) if inner.free_variables().contains(&v) => out.push((inner, below, true)),
                _ => out.push((node, below, false)),
            }
        }
        let mut parts = Vec::new();
        collect(node, v, false, &mut parts);
        if !parts.iter().any(|(_, _, factorial)| *factorial) {
            return Ok(None);
        }
        let (mut rest, mut arguments) = (Vec::new(), Vec::new());
        for (part, below, factorial) in parts {
            let value = lower(part, degrees)?;
            if factorial {
                arguments.push((value, below));
            } else {
                rest.push(if below { div(int(1), value)? } else { value });
            }
        }
        Ok(Some(Factorials { rest: mul(rest)?, arguments, v }))
    }

    pub fn at(&self, n: i64) -> Result<Expr> {
        let place = int(n);
        let mut found = vec![substitute(&self.rest, self.v, &place)?];
        for (argument, below) in &self.arguments {
            let value = factorial(substitute(argument, self.v, &place)?, 1)?;
            found.push(if *below { div(int(1), value)? } else { value });
        }
        mul(found)
    }

    pub fn endless(&self, start: i64, degrees: bool) -> Result<Outcome> {
        if let Some(found) = self.closed(start, degrees)? {
            return expand(&found).map(Outcome::Value);
        }
        if self.rest.has_unknowns() && unknowns(&self.rest).iter().any(|n| *n != self.v) {
            return Err(EvaluationError::NotSupported);
        }
        let (mut total, mut last, mut quiet) = (0.0, f64::INFINITY, 0);
        for n in start..start + 400 {
            let next = real::estimate(&self.at(n)?);
            if !next.is_finite() {
                break;
            }
            total += next;
            // Terms that at least halve leave less behind than the last one.
            quiet = if next.abs() <= last / 2.0 && next.abs() <= 1e-17 * f64::abs(total) { quiet + 1 } else { 0 };
            last = next.abs();
            if quiet > 3 {
                return Ok(Outcome::Decimal(total));
            }
        }
        Err(EvaluationError::NotSupported)
    }

    /// Σ p(n)·rⁿ/(n + b)! from eʳ, and Σ rⁿ/(2n + b)! from the waves of √r.
    fn closed(&self, start: i64, degrees: bool) -> Result<Option<Expr>> {
        let [(argument, true)] = self.arguments.as_slice() else { return Ok(None) };
        let Some((slope, b)) = linear(argument, self.v) else { return Ok(None) };
        let (Some(slope), Some(b)) = (whole(&slope), whole(&b)) else { return Ok(None) };
        let Some(term) = Term::of(&self.rest, self.v) else { return Ok(None) };
        let Some(p) = term.polynomial() else { return Ok(None) };
        if !(1..=2).contains(&slope) || start.abs() > MAX_SHIFT || b.abs() > MAX_SHIFT {
            return Ok(None);
        }
        if slope * start + b < 0 {
            return Err(EvaluationError::Undefined);
        }
        let r = &term.ratio;
        let over = |i: i64, n: i64| div(pow(r.clone(), int(i))?, factorial(int(n), 1)?);
        if slope == 1 {
            // p(j − b) as c₀ + c₁·j + c₂·j(j − 1) + …, since Σ j(j − 1)…·rʲ/j! = rⁱ·eʳ.
            let back = Poly::new(vec![Rational::from_i64(-b), Rational::one()]);
            let mut rest = Poly::new(Vec::new());
            for c in p.coefficients().iter().rev() {
                rest = rest.mul(&back).add(&Poly::constant(c.clone()));
            }
            let shifted = rest.clone();
            let mut shares = Vec::new();
            let mut i = 0;
            while !rest.is_zero() {
                let (quotient, c) = rest.divmod(&Poly::new(vec![Rational::from_i64(-i), Rational::one()]));
                shares.push(mul(vec![num(c.coefficient(0)), pow(r.clone(), int(i))?])?);
                rest = quotient;
                i += 1;
            }
            let mut total = vec![mul(vec![add(shares)?, e_to(r)?])?];
            for j in 0..start + b {
                total.push(neg(mul(vec![num(shifted.eval(&Rational::from_i64(j))), over(j, j)?])?)?);
            }
            return mul(vec![term.scale, pow(r.clone(), int(-b))?, add(total)?]).map(Some);
        }
        if p.degree() > 0 || degrees && r.has_unknowns() {
            return Ok(None);
        }
        let odd = b.rem_euclid(2);
        let shift = b.div_euclid(2);
        let alternating = split_coefficient(r).0.is_negative();
        let s = root_of(&if alternating { neg(r.clone())? } else { r.clone() })?;
        let wave = if alternating {
            trig(if odd == 1 { crate::expr::Trig::Sin } else { crate::expr::Trig::Cos }, s.clone())?
        } else {
            let mirror = e_to(&neg(s.clone())?)?;
            let mirror = if odd == 1 { neg(mirror)? } else { mirror };
            mul(vec![half(), add(vec![e_to(&s)?, mirror])?])?
        };
        let mut total = vec![if odd == 1 { div(wave, s)? } else { wave }];
        for i in 0..start + shift {
            total.push(neg(over(i, 2 * i + odd)?)?);
        }
        mul(vec![term.scale, num(p.lead()), pow(r.clone(), int(-shift))?, add(total)?]).map(Some)
    }
}

/// Either square root: x for x², where √ would give |x|. The waves above are
/// the same for both.
fn root_of(value: &Expr) -> Result<Expr> {
    match value {
        Expr::Mul(items) => mul(items.iter().map(root_of).collect::<Result<_>>()?),
        Expr::Pow(base, e) if e.as_num().is_some_and(|q| q.to_i64().is_some_and(|n| n % 2 == 0)) => {
            pow((**base).clone(), mul(vec![half(), (**e).clone()])?)
        }
        other => sqrt(other.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Closed forms against the terms added one by one.
    #[test]
    fn closed_forms_agree_with_partial_sums() {
        let tops = ["1", "n", "n^2-3", "2n+5"];
        let bottoms = ["1", "n", "(n+2)", "(2n+1)", "(2n-1)^2", "n^2", "n(2n+3)", "(n+1)^2(2n+1)", "(n^2+1)"];
        let ratios = ["1", "(1/2)", "(-1/3)", "(-1)", "(3/4)", "(-2/3)", "(√2/2)"];
        let mut compared = 0;
        for case in 0..tops.len() * bottoms.len() * ratios.len() {
            let top = tops[case % tops.len()];
            let bottom = bottoms[case / tops.len() % bottoms.len()];
            let ratio = ratios[case / tops.len() / bottoms.len()];
            for start in [1, 4] {
                let source = format!("({top})/{bottom}*{ratio}^n");
                let f = lower(&crate::syntax::parse(&source).unwrap(), false).unwrap();
                let found = match endless(&f, 'n', start) {
                    Ok(Some(Outcome::Value(found))) => real::estimate(&found),
                    Ok(Some(Outcome::Decimal(found))) => found,
                    Err(EvaluationError::Divergent) => continue,
                    _ => panic!("{source} from {start}"),
                };
                let curve = real::Real::of_expr(&f, 'n').unwrap();
                let term = |n: i64| curve.at(n as f64);
                let end = 200_000;
                let mut sum: f64 = (start..end).rev().map(term).filter(|t| t.is_finite()).sum();
                // Half of the next term, or the size of the tail of 1/n².
                sum += if ratio == "(-1)" {
                    term(end) / 2.0
                } else if ratio == "1" {
                    term(end) * end as f64
                } else {
                    0.0
                };
                assert!((found - sum).abs() < 1e-8 * (1.0 + sum.abs()), "{source} from {start}: {found}, {sum}");
                compared += 1;
            }
        }
        assert!(compared > 300, "{compared}");
    }
}
