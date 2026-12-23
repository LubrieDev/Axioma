// SPDX-License-Identifier: GPL-3.0-only
//! Equations, inequalities and systems. An equation is taken apart until an
//! unknown is alone; every root is then tried in the equation as written, so
//! squaring or cancelling never adds one.
//! Adapted from LMath's `despeje`, `raicesReales` and `inecuaciones`.

use crate::EvaluationError;
use crate::algebra::*;
use crate::eval;
use crate::expr::{self, Arc, Expr, Trig, abs, add, arc, int, ln, lower, mul, neg, pow, trig};
use crate::num::Rational;
use crate::poly::Poly;
use crate::real::{self, Real};
use crate::syntax::{Function, Node, Operation, Relation, main_variable};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_DEPTH: usize = 10;
const ROOT_DIGITS: usize = 45;
/// Repetitions worth listing within given bounds.
const MAX_MEMBERS: f64 = 200.0;
/// Where a search by sampling looks for roots.
pub const SEARCHED: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub value: Expr,
    /// The distance to the next root of the same family.
    pub period: Option<Expr>,
    /// False for the decimals of a root without a closed form.
    pub exact: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Zeros {
    Everywhere,
    At(Vec<Root>),
    /// Zero along whole stretches, which only begin or end at these points:
    /// |x| − x. The other zeros are among them too.
    Along(Vec<Root>),
}

impl Zeros {
    /// The points where the value can start or stop being zero.
    fn points(self) -> Vec<Root> {
        match self {
            Zeros::Everywhere => Vec::new(),
            Zeros::At(roots) | Zeros::Along(roots) => roots,
        }
    }
}

fn exact(value: Expr) -> Root {
    Root { value, period: None, exact: true }
}

fn nowhere() -> Option<Zeros> {
    Some(Zeros::At(Vec::new()))
}

fn both(parts: impl IntoIterator<Item = Option<Zeros>>) -> Option<Zeros> {
    let mut all: Vec<Root> = Vec::new();
    let mut along = false;
    for part in parts {
        let part = part?;
        if part == Zeros::Everywhere {
            return Some(part);
        }
        along |= matches!(part, Zeros::Along(_));
        for root in part.points() {
            if !all.contains(&root) {
                all.push(root);
            }
        }
    }
    Some(if along { Zeros::Along(all) } else { Zeros::At(all) })
}

/// Where `f` is zero, or `None` when no method applies. May include points
/// outside the domain of the original equation.
pub fn zeros(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    if !f.has(v) {
        let zero = f.is_zero() || !f.has_unknowns() && eval::vanishes(f)?;
        return if zero { Some(Zeros::Everywhere) } else { nowhere() };
    }
    if depth > MAX_DEPTH || f.size() > 400 {
        return None;
    }
    if let Some((top, _)) = fraction(f, v) {
        // (x² − 1)/(x − 1) − x − 1 only cancels once it is one fraction.
        return Some(if top.is_zero() { Zeros::Everywhere } else { Zeros::At(roots_of(&top)) });
    }
    match f {
        Expr::Mul(items) => {
            // A factor in the denominator is never zero where it exists.
            let above = items.iter().filter(|item| {
                item.has(v) && !matches!(item, Expr::Pow(_, e) if expr::split_coefficient(e).0.is_negative())
            });
            return both(above.map(|item| zeros(item, v, depth + 1)));
        }
        Expr::Pow(base, e) if !e.has(v) => {
            return if e.as_num().is_some_and(Rational::is_negative) { nowhere() } else { zeros(base, v, depth + 1) };
        }
        Expr::Pow(base, _) if expr::known_positive(base) => return nowhere(),
        _ => {}
    }
    if let Some(joined) = joined_logarithms(f, v) {
        return zeros(&joined, v, depth + 1);
    }
    if let Some(found) = by_coefficients(f, v) {
        return Some(found);
    }
    let (top, bottom) = together(f).ok()?;
    if bottom.has(v) && top != *f {
        return zeros(&top, v, depth + 1);
    }
    inverted(f, v, depth)
        .or_else(|| two_powers(f, v, depth))
        .or_else(|| by_kernel(f, v, depth))
        .or_else(|| sine_and_cosine(f, v, depth))
        .or_else(|| {
            let rest = shared(&uniform_powers(f, v)?, v)?;
            both(rest.iter().map(|part| zeros(part, v, depth + 1)))
        })
        .or_else(|| without_radical(f, v, depth))
        .or_else(|| without_bars(f, v, depth))
}

/// The factors of a sum with something in common: x·eˣ − eˣ.
fn shared(f: &Expr, v: char) -> Option<Vec<Expr>> {
    let Expr::Mul(items) = factored(f).ok()? else { return None };
    let parts: Vec<Expr> = items.into_iter().filter(|item| item.has(v)).collect();
    (parts.len() > 1).then_some(parts)
}

fn root_of_square(value: &Rational) -> Option<Expr> {
    sqrt(Expr::Num(value.clone())).ok()
}

/// −b ± √D over 2a, over ℚ.
fn quadratic(a: &Rational, b: &Rational, c: &Rational) -> Option<Vec<Expr>> {
    let discriminant = b.mul(b).sub(&a.mul(c).mul(&Rational::from_i64(4)));
    if discriminant.is_negative() {
        return Some(Vec::new());
    }
    let root = root_of_square(&discriminant)?;
    let scale = a.mul(&Rational::from_i64(2)).recip()?;
    let one = |root: Expr| mul(vec![Expr::Num(scale.clone()), add(vec![Expr::Num(b.neg()), root]).ok()?]).ok();
    let mut found = vec![one(neg(root.clone()).ok()?)?];
    if !discriminant.is_zero() {
        found.push(one(root)?);
    }
    Some(found)
}

fn roots_of(p: &Poly) -> Vec<Root> {
    let mut found: Vec<Root> = Vec::new();
    for (factor, _) in p.factor().1 {
        let c = |i: usize| factor.coefficient(i);
        // A polynomial in xⁿ: x⁴ − 5x² + 6.
        let n = (1..=factor.degree())
            .rev()
            .find(|n| factor.coefficients().iter().enumerate().all(|(i, c)| i % n == 0 || c.is_zero()))
            .unwrap_or(1);
        let inner = factor.degree() / n;
        let powers = match inner {
            1 => c(0).neg().div(&c(n)).map(|q| vec![Expr::Num(q)]),
            2 => quadratic(&c(2 * n), &c(n), &c(0)),
            _ => None,
        };
        let closed = powers.and_then(|powers| {
            let mut roots = Vec::new();
            for y in powers {
                if n == 1 {
                    roots.push(y);
                    continue;
                }
                let sign = eval::sign(&y).ok()??;
                if n % 2 == 0 && sign == Ordering::Less {
                    continue;
                }
                let index = Expr::Num(Rational::fraction(1, n as u64));
                if n % 2 == 0 {
                    let root = pow(y, index).ok()?;
                    roots.extend([neg(root.clone()).ok()?, root]);
                } else if sign == Ordering::Less {
                    roots.push(neg(pow(neg(y).ok()?, index).ok()?).ok()?);
                } else {
                    roots.push(pow(y, index).ok()?);
                }
            }
            Some(roots)
        });
        match closed {
            Some(roots) => found.extend(roots.into_iter().map(exact)),
            None => found.extend(factor.real_roots(ROOT_DIGITS).into_iter().map(|q| Root {
                value: Expr::Num(q),
                period: None,
                exact: false,
            })),
        }
    }
    found
}

/// ln A + ln B = c is A·B = eᶜ; the caller drops what makes A or B negative.
fn joined_logarithms(f: &Expr, v: char) -> Option<Expr> {
    let Expr::Add(items) = f else { return None };
    let (with, without): (Vec<Expr>, Vec<Expr>) = items.iter().cloned().partition(|item| item.has(v));
    if with.len() < 2 {
        return None;
    }
    let mut factors = Vec::new();
    for item in with {
        let (c, rest) = expr::split_coefficient(&item);
        let (inside, scale) = match rest {
            Expr::Ln(x) => (*x, None),
            Expr::Log(base, x) if !base.has(v) => (*x, Some(*base)),
            _ => return None,
        };
        factors.push((inside, c, scale));
    }
    let base = factors[0].2.clone();
    if factors.iter().any(|(_, c, scale)| *scale != base || !c.is_integer()) {
        return None;
    }
    let base = base.unwrap_or(Expr::Const(crate::syntax::Constant::E));
    let powers = factors.into_iter().map(|(x, c, _)| pow(x, Expr::Num(c))).collect::<Result<Vec<_>>>().ok()?;
    let level = pow(base, neg(add(without).ok()?).ok()?).ok()?;
    sub(mul(powers).ok()?, level).ok()
}

/// Linear and quadratic equations whose coefficients are exact values or
/// other letters.
fn by_coefficients(f: &Expr, v: char) -> Option<Zeros> {
    let c = coefficients(f, v)?;
    match &c[..] {
        [b, a] => {
            let value = div(neg(b.clone()).ok()?, a.clone()).ok()?;
            Some(Zeros::At(vec![exact(if value.has_unknowns() { simplified(&value) } else { value })]))
        }
        [c0, b, a] => {
            let four = mul(vec![int(-4), a.clone(), c0.clone()]).ok()?;
            let discriminant = add(vec![mul(vec![b.clone(), b.clone()]).ok()?, four]).ok()?;
            let discriminant = expand(&discriminant).ok()?;
            if !discriminant.has_unknowns() && eval::sign(&discriminant).ok()? == Some(Ordering::Less) {
                return nowhere();
            }
            let square = factored(&discriminant).ok().filter(|_| discriminant.has_unknowns());
            let root = match square {
                // √(a²b²) with letters: ± covers both signs, so the bars can go.
                Some(form) => map(&form, &mut |child| Ok(child.clone())).and_then(sqrt).map(|r| match r {
                    Expr::Abs(inside) => *inside,
                    other => other,
                }),
                None => sqrt(discriminant.clone()),
            }
            .ok()?;
            let one = |root: Expr| {
                let top = add(vec![neg(b.clone())?, root])?;
                div(top, mul(vec![int(2), a.clone()])?)
            };
            let mut found = vec![exact(one(neg(root.clone()).ok()?).ok()?)];
            if !discriminant.is_zero() {
                found.push(exact(one(root).ok()?));
            }
            Some(Zeros::At(found))
        }
        _ => None,
    }
}

/// `c·g(w) + d = 0` with the unknown inside one function.
fn inverted(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let terms = match f {
        Expr::Add(items) => items.clone(),
        other => vec![other.clone()],
    };
    let (with, without): (Vec<Expr>, Vec<Expr>) = terms.into_iter().partition(|t| t.has(v));
    let [term] = &with[..] else { return None };
    let (inside, outside): (Vec<Expr>, Vec<Expr>) = match term {
        Expr::Mul(items) => items.iter().cloned().partition(|t| t.has(v)),
        other => (vec![other.clone()], Vec::new()),
    };
    let [function] = &inside[..] else { return None };
    let value = div(neg(add(without).ok()?).ok()?, mul(outside).ok()?).ok()?;
    undone(function, &value, v, depth)
}

/// Solves `g(w) = c` for the unknown inside `w`.
fn undone(function: &Expr, c: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let same = |w: &Expr, value: Expr| zeros(&sub(w.clone(), value).ok()?, v, depth + 1);
    let sign = || if c.has_unknowns() { None } else { eval::sign(c).ok()? };
    match function {
        Expr::Pow(base, e) if !base.has(v) => {
            if sign()? != Ordering::Greater {
                return nowhere();
            }
            same(
                e,
                div(ln(c.clone()).ok()?, ln((**base).clone()).ok()?).ok().and_then(|q| {
                    // log₂ 8 is 3, which two natural logarithms may hide.
                    match (&**base, c) {
                        (Expr::Num(_), Expr::Num(_)) => {
                            expr::log((**base).clone(), c.clone()).ok().filter(|l| l.as_num().is_some()).or(Some(q))
                        }
                        _ => Some(q),
                    }
                })?,
            )
        }
        Expr::Pow(w, e) if !e.has(v) => {
            let q = e.as_num()?;
            if q.denominator().is_even() && sign()? == Ordering::Less {
                return nowhere();
            }
            let root = pow(c.clone(), Expr::Num(q.recip()?)).ok()?;
            if q.numerator().is_even() {
                if sign()? == Ordering::Less {
                    return nowhere();
                }
                return both([same(w, root.clone()), same(w, neg(root).ok()?)]);
            }
            same(w, root)
        }
        Expr::Ln(w) => same(w, exp(c.clone()).ok()?),
        Expr::Log(base, w) if !base.has(v) => same(w, pow((**base).clone(), c.clone()).ok()?),
        Expr::Log(base, w) if !w.has(v) => same(base, pow((**w).clone(), pow(c.clone(), int(-1)).ok()?).ok()?),
        Expr::Abs(w) => match sign()? {
            Ordering::Less => nowhere(),
            _ => both([same(w, c.clone()), same(w, neg(c.clone()).ok()?)]),
        },
        Expr::Arc(kind, w) => {
            let kind = match kind {
                Arc::Sin => Trig::Sin,
                Arc::Cos => Trig::Cos,
                Arc::Tan => Trig::Tan,
            };
            same(w, trig(kind, c.clone()).ok()?)
        }
        Expr::Trig(kind, w) => {
            let turn = |n: i64| mul(vec![int(n), pi()]).ok();
            let families: Vec<(Expr, Expr)> = match kind {
                Trig::Tan => vec![(arc(Arc::Tan, c.clone()).ok()?, turn(1)?)],
                Trig::Sin | Trig::Cos => {
                    let kind = if *kind == Trig::Sin { Arc::Sin } else { Arc::Cos };
                    let first = match arc(kind, c.clone()) {
                        Ok(angle) => angle,
                        Err(EvaluationError::NotReal) => return nowhere(),
                        Err(_) => return None,
                    };
                    let second = if kind == Arc::Sin { sub(pi(), first.clone()) } else { neg(first.clone()) };
                    vec![(first, turn(2)?), (second.ok()?, turn(2)?)]
                }
            };
            let (a, b) = linear(w, v)?;
            let mut found = Vec::new();
            for (angle, period) in families {
                found.push(Root {
                    value: div(sub(angle, b.clone()).ok()?, a.clone()).ok()?,
                    period: Some(abs(div(period, a.clone()).ok()?).ok()?),
                    exact: true,
                });
            }
            Some(Zeros::At(merged(found)))
        }
        _ => None,
    }
}

/// Brings every family to its first root from zero up, and joins two that
/// lie half a period apart: 0 + 2πn and π + 2πn are πn.
fn merged(roots: Vec<Root>) -> Vec<Root> {
    let mut found: Vec<Root> = Vec::new();
    for mut root in roots {
        if let Some(period) = &root.period {
            let turns = (real::estimate(&root.value) / real::estimate(period) + 1e-12).floor();
            if turns.is_finite() && turns.abs() < 1e9 && turns != 0.0 {
                if let Ok(back) = mul(vec![int(-(turns as i64)), period.clone()]) {
                    root.value = add(vec![root.value.clone(), back]).unwrap_or(root.value);
                }
            }
        }
        if !found.contains(&root) {
            found.push(root);
        }
    }
    'search: loop {
        for i in 0..found.len() {
            for j in 0..found.len() {
                let (Some(p), Some(q)) = (&found[i].period, &found[j].period) else { continue };
                let gap = real::estimate(&found[j].value) - real::estimate(&found[i].value);
                if i != j && p == q && (gap * 2.0 - real::estimate(p)).abs() < 1e-12 * real::estimate(p) {
                    if let Ok(shorter) = mul(vec![half(), p.clone()]) {
                        found[i].period = Some(shorter);
                        found.remove(j);
                        continue 'search;
                    }
                }
            }
        }
        return found;
    }
}

/// a·bᵘ = c·dʷ, by taking logarithms.
fn two_powers(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let Expr::Add(items) = f else { return None };
    let [x, y] = &items[..] else { return None };
    let split = |term: &Expr| -> Option<(Rational, Expr)> {
        let (c, rest) = expr::split_coefficient(term);
        let factors = match &rest {
            Expr::Mul(items) => items.clone(),
            other => vec![other.clone()],
        };
        let mut total = vec![ln(Expr::Num(c.abs())).ok()?];
        for factor in factors {
            match &factor {
                Expr::Pow(base, e) if !base.has(v) => {
                    total.push(mul(vec![(**e).clone(), ln((**base).clone()).ok()?]).ok()?);
                }
                other if !other.has(v) && expr::known_positive(other) => total.push(ln(other.clone()).ok()?),
                _ => return None,
            }
        }
        Some((c, add(total).ok()?))
    };
    let ((c, left), (d, right)) = (split(x)?, split(y)?);
    if c.is_negative() == d.is_negative() {
        return nowhere();
    }
    let equation = sub(left, right).ok()?;
    (equation.size() < f.size() * 3).then(|| zeros(&equation, v, depth + 1))?
}

/// A polynomial, or another solvable equation, in one function of the unknown.
fn by_kernel(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let w = hidden(20 + depth);
    let unknown = Expr::Var(w);
    let f = &uniform_powers(f, v).unwrap_or_else(|| f.clone());
    let candidates = parts(f, v);
    for kernel in
        candidates.iter().rev().filter(|k| !matches!(k, Expr::Var(_) | Expr::Add(_) | Expr::Mul(_)) && *k != f)
    {
        // e²ˣ is the square of eˣ, never the other way round.
        let Ok(mut changed) = replace_kernel(f, kernel, &unknown) else { continue };
        if changed.has(v) {
            if let Expr::Trig(kind @ (Trig::Sin | Trig::Cos), x) = kernel {
                let partner = Expr::Trig(if *kind == Trig::Sin { Trig::Cos } else { Trig::Sin }, x.clone());
                let square = pow(partner, int(2)).ok()?;
                let other = sub(int(1), pow(unknown.clone(), int(2)).ok()?).ok()?;
                changed = replace_kernel(&changed, &square, &other).ok()?;
            }
        }
        if changed.has(v) || changed == unknown {
            continue;
        }
        let Some(Zeros::At(levels)) = zeros(&changed, w, depth + 1) else { continue };
        if levels.iter().any(|level| level.period.is_some()) {
            continue;
        }
        let each = levels.iter().map(|level| {
            let mut found = undone(kernel, &level.value, v, depth + 1)?;
            if let Zeros::At(roots) | Zeros::Along(roots) = &mut found {
                for root in roots {
                    root.exact &= level.exact;
                }
            }
            Some(found)
        });
        match both(each) {
            Some(Zeros::At(found)) => return Some(Zeros::At(merged(found))),
            Some(Zeros::Along(found)) => return Some(Zeros::Along(found)),
            _ => {}
        }
    }
    None
}

/// Writes 4ˣ as (2ˣ)² and sin 2x as 2 sin x cos x when 2ˣ or sin x also appear.
fn uniform_powers(f: &Expr, v: char) -> Option<Expr> {
    let found = parts(f, v);
    let mut changed = f.clone();
    let powers: Vec<(&Rational, &Expr)> = found
        .iter()
        .filter_map(|p| match p {
            Expr::Pow(base, e) if !base.has(v) => base.as_num().map(|b| (b, &**e)),
            _ => None,
        })
        .collect();
    if let Some((least, _)) = powers.iter().min_by(|a, b| a.0.cmp(b.0)) {
        for (base, e) in &powers {
            let Ok(Expr::Num(k)) = expr::log(Expr::Num((*least).clone()), Expr::Num((*base).clone())) else { continue };
            if k.is_one() {
                continue;
            }
            let old = Expr::Pow(Box::new(Expr::Num((*base).clone())), Box::new((*e).clone()));
            let new = pow(Expr::Num((*least).clone()), mul(vec![Expr::Num(k), (*e).clone()]).ok()?).ok()?;
            changed = replace(&changed, &old, &new).ok()?;
        }
    }
    // 2^(x+1) = 2·2ˣ
    for part in parts(&changed, v) {
        let Expr::Pow(base, e) = &part else { continue };
        let Expr::Add(terms) = &**e else { continue };
        if base.has(v) {
            continue;
        }
        let (inside, outside): (Vec<Expr>, Vec<Expr>) = terms.iter().cloned().partition(|t| t.has(v));
        if !outside.is_empty() {
            let new = mul(vec![
                pow((**base).clone(), add(outside).ok()?).ok()?,
                pow((**base).clone(), add(inside).ok()?).ok()?,
            ]);
            changed = replace(&changed, &part, &new.ok()?).ok()?;
        }
    }
    let angles: Vec<&Expr> =
        found.iter().filter_map(|p| if let Expr::Trig(_, x) = p { Some(&**x) } else { None }).collect();
    for part in &found {
        let Expr::Trig(kind @ (Trig::Sin | Trig::Cos), x) = part else { continue };
        let single = mul(vec![half(), (**x).clone()]).ok()?;
        if !angles.contains(&&single) {
            continue;
        }
        let (s, c) = (trig(Trig::Sin, single.clone()).ok()?, trig(Trig::Cos, single).ok()?);
        let new = if *kind == Trig::Sin {
            mul(vec![int(2), s, c]).ok()?
        } else if f.contains(&s) {
            sub(int(1), mul(vec![int(2), pow(s, int(2)).ok()?]).ok()?).ok()?
        } else {
            sub(mul(vec![int(2), pow(c, int(2)).ok()?]).ok()?, int(1)).ok()?
        };
        changed = replace(&changed, part, &new).ok()?;
    }
    Some(changed)
}

/// a·sin w + b·cos w + c = 0 as √(a² + b²)·sin(w + φ) = −c.
fn sine_and_cosine(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let angle = parts(f, v).into_iter().find_map(|p| if let Expr::Trig(_, x) = p { Some(*x) } else { None })?;
    let (s, c) = (hidden(40), hidden(41));
    let sine = Expr::Trig(Trig::Sin, Box::new(angle.clone()));
    let cosine = Expr::Trig(Trig::Cos, Box::new(angle.clone()));
    let flat = replace(&replace(f, &sine, &Expr::Var(s)).ok()?, &cosine, &Expr::Var(c)).ok()?;
    if flat.has(v) {
        return None;
    }
    let (a, rest) = linear(&flat, s)?;
    let (b, d) = linear(&rest, c)?;
    if a.has_unknowns() || b.has_unknowns() || d.has_unknowns() {
        return None;
    }
    if d.is_zero() {
        // tan w = −b/a
        let slope = div(neg(b).ok()?, a).ok()?;
        return undone(&Expr::Trig(Trig::Tan, Box::new(angle)), &slope, v, depth + 1);
    }
    let size = sqrt(add(vec![pow(a.clone(), int(2)).ok()?, pow(b.clone(), int(2)).ok()?]).ok()?).ok()?;
    let mut shift = arc(Arc::Tan, div(b, a.clone()).ok()?).ok()?;
    if eval::sign(&a).ok()? == Some(Ordering::Less) {
        shift = add(vec![shift, pi()]).ok()?;
    }
    let level = div(neg(d).ok()?, size).ok()?;
    undone(&Expr::Trig(Trig::Sin, Box::new(add(vec![angle, shift]).ok()?)), &level, v, depth + 1)
}

/// A·√w + B = 0 implies A²w = B²; false roots are dropped by the caller.
fn without_radical(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let w = hidden(60 + depth);
    for kernel in parts(f, v).into_iter().rev() {
        let Expr::Pow(base, e) = &kernel else { continue };
        let Some(q) = e.as_num().filter(|q| !q.is_integer() && q.is_positive() && q.numerator().is_one()) else {
            continue;
        };
        let n = q.denominator().to_u64().filter(|n| *n <= 4)? as i64;
        let Ok(changed) = replace_kernel(f, &kernel, &Expr::Var(w)) else { continue };
        let Some((a, b)) = linear(&changed, w) else { continue };
        let build = || -> Result<Expr> {
            let left = mul(vec![pow(a.clone(), int(n))?, (**base).clone()])?;
            let right = pow(neg(b.clone())?, int(n))?;
            expand(&sub(left, right)?)
        };
        match build().ok().and_then(|equation| zeros(&equation, v, depth + 2)) {
            Some(Zeros::At(roots)) => return Some(Zeros::At(roots)),
            // √w is a square root of w, but the other side may be the opposite one.
            Some(found) => {
                let mut points = found.points();
                for part in [&a, &b, &**base] {
                    points.extend(zeros(part, v, depth + 1)?.points());
                }
                return Some(Zeros::Along(points));
            }
            None => {}
        }
    }
    None
}

/// |w| is w or −w; the caller drops what does not fit.
fn without_bars(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let kernel = parts(f, v).into_iter().rev().find(|p| matches!(p, Expr::Abs(_)))?;
    let Expr::Abs(inside) = &kernel else { return None };
    let side = |w: &Expr| zeros(&replace(f, &kernel, w).ok()?, v, depth + 1);
    let (plus, minus) = (side(inside)?, side(&neg((**inside).clone()).ok()?)?);
    if matches!((&plus, &minus), (Zeros::At(_), Zeros::At(_))) || plus == minus {
        return both([Some(plus), Some(minus)]);
    }
    // Each side holds only where w has its sign.
    let mut points = zeros(inside, v, depth + 1)?.points();
    points.extend(plus.points());
    points.extend(minus.points());
    Some(Zeros::Along(points))
}

/// Exact zeros of `f` strictly between two points, families included.
pub fn zeros_between(f: &Expr, v: char, a: f64, b: f64) -> Option<Vec<Expr>> {
    let Zeros::At(roots) = zeros(f, v, 0)? else { return None };
    let mut found = Vec::new();
    for root in roots {
        let first = real::estimate(&root.value);
        let inside = |x: f64| x > a + 1e-12 * a.abs().max(1.0) && x < b - 1e-12 * b.abs().max(1.0);
        match &root.period {
            None if inside(first) => found.push(root.value),
            None if first.is_nan() => return None,
            None => {}
            Some(period) => {
                let step = real::estimate(period);
                let (low, high) = (((a - first) / step).ceil(), ((b - first) / step).floor());
                if !(low.is_finite() && high.is_finite() && high - low < 100.0) {
                    return None;
                }
                for n in low as i64..=high as i64 {
                    if inside(first + n as f64 * step) {
                        found.push(add(vec![root.value.clone(), mul(vec![int(n), period.clone()]).ok()?]).ok()?);
                    }
                }
            }
        }
    }
    Some(found)
}

/// The conditions an expression sets on its unknown, as written.
#[derive(Clone, Debug)]
pub enum Condition {
    NotZero(Expr),
    NotNegative(Expr),
    Positive(Expr),
}

impl Condition {
    fn value(&self) -> &Expr {
        let (Condition::NotZero(f) | Condition::NotNegative(f) | Condition::Positive(f)) = self;
        f
    }
}

pub fn conditions(node: &Node, degrees: bool, found: &mut Vec<Condition>) {
    let mut keep = |part: &Node, make: fn(Expr) -> Condition| {
        if !part.variables().is_empty() {
            if let Ok(value) = lower(part, degrees) {
                found.push(make(value));
            }
        }
    };
    match node {
        Node::Divide(_, bottom, _) => keep(bottom, Condition::NotZero),
        Node::Apply(Function::Sqrt, inside) => keep(inside, Condition::NotNegative),
        Node::Apply(Function::Ln, inside) => keep(inside, Condition::Positive),
        Node::Log { argument, .. } => keep(argument, Condition::Positive),
        Node::Root { index, radicand } => {
            if lower(index, degrees)
                .is_ok_and(|i| i.as_num().is_some_and(|q| q.is_integer() && q.numerator().is_even()))
            {
                keep(radicand, Condition::NotNegative);
            }
        }
        Node::Power(base, exponent) => {
            if !exponent.variables().is_empty() {
                keep(base, Condition::Positive);
            } else if let Ok(Expr::Num(q)) = lower(exponent, degrees) {
                if q.is_negative() || q.is_zero() {
                    keep(base, Condition::NotZero);
                }
                if q.denominator().is_even() {
                    keep(base, Condition::NotNegative);
                }
            }
        }
        Node::Apply(function, inside) if !inside.variables().is_empty() => {
            let w = || lower(inside, degrees);
            let limit = match function {
                Function::Tan | Function::Sec => {
                    lower(&Node::Apply(Function::Cos, inside.clone()), degrees).map(Condition::NotZero)
                }
                Function::Cot | Function::Csc => {
                    lower(&Node::Apply(Function::Sin, inside.clone()), degrees).map(Condition::NotZero)
                }
                Function::Arcsin | Function::Arccos => {
                    w().and_then(|w| sub(int(1), pow(w, int(2))?)).map(Condition::NotNegative)
                }
                Function::Arcsec | Function::Arccsc => {
                    w().and_then(|w| sub(pow(w, int(2))?, int(1))).map(Condition::NotNegative)
                }
                Function::Arcosh => w().and_then(|w| sub(w, int(1))).map(Condition::NotNegative),
                Function::Artanh => w().and_then(|w| sub(int(1), pow(w, int(2))?)).map(Condition::Positive),
                _ => Err(EvaluationError::NotSupported),
            };
            found.extend(limit);
        }
        _ => {}
    }
    let outside = found.len();
    for child in node.children() {
        conditions(child, degrees, found);
    }
    // The n of a sum or the x of an area takes its own values and asks nothing of the outside.
    if let Node::Call { operation, variable, arguments, .. } = node {
        let bound = matches!(operation, Operation::Sum | Operation::Product | Operation::Limit)
            || (*operation == Operation::Integral && arguments.len() > 1);
        if bound {
            let own = variable.unwrap_or_else(|| main_variable(&arguments[0]));
            let inner = found.split_off(outside);
            found.extend(inner.into_iter().filter(|limit| !unknowns(limit.value()).contains(&own)));
        }
    }
}

/// Whether a value satisfies a condition; `None` when it cannot be told.
fn holds(condition: &Condition, v: char, value: &Expr) -> Option<bool> {
    let at = match substitute(condition.value(), v, value) {
        Ok(at) => at,
        // Another condition reports what makes this one undefined.
        Err(_) => return Some(false),
    };
    if at.has_unknowns() {
        return None;
    }
    let zero = eval::vanishes(&at)?;
    let positive = zero || eval::approximate(&at).ok().is_some_and(|a| !a.precise.negative);
    Some(match condition {
        Condition::NotZero(_) => !zero,
        Condition::NotNegative(_) => positive,
        Condition::Positive(_) => positive && !zero,
    })
}

pub struct Equation<'a> {
    pub left: &'a Node,
    pub right: Option<&'a Node>,
    pub v: char,
    pub degrees: bool,
}

pub struct Solution {
    pub zeros: Zeros,
    /// The intervals where the equation holds, when it holds along any.
    pub pieces: Option<Stretches>,
    /// What an identity asks of the unknown, when no interval can say it.
    pub limits: Vec<Condition>,
    /// Roots come from sampling a limited range, so some may be missing.
    pub searched: bool,
}

impl Equation<'_> {
    pub fn difference(&self) -> Result<Expr> {
        let left = lower(self.left, self.degrees)?;
        match self.right {
            Some(right) => sub(left, lower(right, self.degrees)?),
            None => Ok(left),
        }
    }

    fn conditions(&self) -> Vec<Condition> {
        let mut found = Vec::new();
        conditions(self.left, self.degrees, &mut found);
        if let Some(right) = self.right {
            conditions(right, self.degrees, &mut found);
        }
        found
    }

    pub fn curve(&self) -> Option<Real> {
        let left = Real::of_node(self.left, self.v, self.degrees)?;
        Some(match self.right {
            Some(right) => {
                let right = Real::of_node(right, self.v, self.degrees)?;
                Real::Sum(vec![left, Real::Product(vec![Real::Constant(-1.0), right])])
            }
            None => left,
        })
    }

    pub fn solve(&self) -> Result<Solution> {
        let f = self.difference()?;
        let limits = self.conditions();
        if let Some(found) = zeros(&f, self.v, 0) {
            let mut solution = Solution { zeros: found, pieces: None, limits: Vec::new(), searched: false };
            match &solution.zeros {
                Zeros::At(roots) => {
                    let mut kept = Vec::new();
                    for root in roots {
                        if self.accepts(&f, &limits, root)? {
                            kept.push(root.clone());
                        }
                    }
                    solution.zeros = Zeros::At(sorted(kept));
                }
                Zeros::Everywhere if limits.is_empty() => {}
                Zeros::Everywhere => match self.intervals(Relation::Equal) {
                    // x ≠ π/2 + πn says more than the intervals between those points.
                    Ok(found)
                        if found.period.is_none() || limits.iter().any(|l| !matches!(l, Condition::NotZero(_))) =>
                    {
                        solution.pieces = Some(found);
                    }
                    _ => solution.limits = limits,
                },
                Zeros::Along(_) => {
                    let found = self.intervals(Relation::Equal)?;
                    match found.points() {
                        Some(points) => solution.zeros = Zeros::At(points),
                        None => solution.pieces = Some(found),
                    }
                }
            }
            return Ok(solution);
        }
        if unknowns(&f).len() > 1 {
            return Err(EvaluationError::NotSupported);
        }
        let curve = self.curve().ok_or(EvaluationError::NotSupported)?;
        let known = |x: f64, reach: f64| self.recognized(&f, &limits, x, reach);
        let roots = sampled_roots(&curve, &known);
        Ok(Solution { zeros: Zeros::At(roots), pieces: None, limits: Vec::new(), searched: true })
    }

    /// The exact root a decimal stands for, if it is a short fraction or a
    /// fraction of π and the equation confirms it.
    fn recognized(&self, f: &Expr, limits: &[Condition], x: f64, reach: f64) -> Option<Expr> {
        let near = |x: f64, most: i64| -> Option<Rational> {
            let bottom = (1..=most).find(|n| ((x * *n as f64).round() / *n as f64 - x).abs() < reach)?;
            let top = (x * bottom as f64).round() as i64;
            Some(Rational::from_i64(top).mul(&Rational::fraction(1, bottom as u64)))
        };
        let whole = near(x, 60).map(Expr::Num);
        let turned = near(x / std::f64::consts::PI, 12).and_then(|q| mul(vec![Expr::Num(q), pi()]).ok());
        whole.into_iter().chain(turned).find(|value| {
            limits.iter().all(|limit| holds(limit, self.v, value) != Some(false))
                && substitute(f, self.v, value)
                    .is_ok_and(|rest| rest.is_zero() || !rest.has_unknowns() && eval::vanishes(&rest) == Some(true))
        })
    }

    /// Tries a root, or several of a family, in the equation as written.
    fn accepts(&self, f: &Expr, limits: &[Condition], root: &Root) -> Result<bool> {
        let members: Vec<Expr> = match &root.period {
            None => vec![root.value.clone()],
            Some(period) => (-2..=3)
                .map(|n| add(vec![root.value.clone(), mul(vec![int(n), period.clone()])?]))
                .collect::<Result<_>>()?,
        };
        let mut votes = Vec::new();
        for member in &members {
            let allowed = limits.iter().all(|limit| holds(limit, self.v, member) != Some(false));
            votes.push(allowed && self.fits(f, root, member));
        }
        if votes.iter().all(|vote| *vote) {
            Ok(true)
        } else if votes.iter().any(|vote| *vote) {
            // Part of a family fits: there is no short way to write which.
            Err(EvaluationError::NotSupported)
        } else {
            Ok(false)
        }
    }

    fn fits(&self, f: &Expr, root: &Root, value: &Expr) -> bool {
        if !root.exact {
            let Some(curve) = self.curve() else { return true };
            let x = real::estimate(value);
            let scale = (curve.at(x + 1e-4 * x.abs().max(1.0)) - curve.at(x)).abs();
            let here = curve.at(x).abs();
            return here.is_nan() || here < 1e-3 * scale.max(1e-6);
        }
        match substitute(f, self.v, value) {
            Ok(rest) if rest.is_zero() => true,
            Ok(rest) if rest.has_unknowns() => true,
            Ok(rest) => eval::vanishes(&rest) != Some(false),
            Err(_) => false,
        }
    }

    /// Where `left ⋄ right` holds, as intervals between the points where it can change.
    pub fn intervals(&self, relation: Relation) -> Result<Stretches> {
        let f = self.difference()?;
        if unknowns(&f).iter().any(|name| *name != self.v) {
            return Err(EvaluationError::NotSupported);
        }
        let curve = self.curve().ok_or(EvaluationError::NotSupported)?;
        let mut roots: Vec<Root> = Vec::new();
        let mut include = |f: &Expr| -> Result<bool> {
            match zeros(f, self.v, 0) {
                Some(Zeros::Everywhere) => Ok(true),
                Some(found) => {
                    let along = matches!(found, Zeros::Along(_));
                    roots.extend(found.points());
                    Ok(along)
                }
                None => Err(EvaluationError::NotSupported),
            }
        };
        let flat = include(&f)?;
        let limits = self.conditions();
        for limit in &limits {
            include(limit.value())?;
        }
        let period = match common_period(roots.iter().filter_map(|root| root.period.as_ref()))? {
            Some(step) => Some(self.period(&curve, &step, &roots)?),
            None => None,
        };
        let mut cuts: Vec<Expr> = Vec::new();
        for root in roots {
            let members = match (&root.period, &period) {
                (Some(step), Some(period)) => {
                    let reach = 1.5 * real::estimate(period);
                    members(&root.value, step, -reach, reach)?
                }
                (None, Some(_)) => return Err(EvaluationError::NotSupported),
                _ => vec![root.value],
            };
            for value in members {
                let x = real::estimate(&value);
                if !x.is_nan() && cuts.iter().all(|cut| (real::estimate(cut) - x).abs() > 1e-13) {
                    cuts.push(value);
                }
            }
        }
        cuts.sort_by(|a, b| real::estimate(a).total_cmp(&real::estimate(b)));
        let accepts = |order: Ordering| match relation {
            Relation::Equal => order == Ordering::Equal,
            Relation::Less => order == Ordering::Less,
            Relation::LessEqual => order != Ordering::Greater,
            Relation::Greater => order == Ordering::Greater,
            Relation::GreaterEqual => order != Ordering::Less,
            Relation::NotEqual => order != Ordering::Equal,
        };
        let bounds: Vec<(&Condition, Real)> =
            limits.iter().filter_map(|limit| Some((limit, Real::of_expr(limit.value(), self.v)?))).collect();
        let allowed = |x: f64| {
            bounds.iter().all(|(limit, bound)| match limit {
                Condition::NotZero(_) => true,
                Condition::NotNegative(_) | Condition::Positive(_) => bound.at(x) >= 0.0,
            })
        };
        let inside = |x: f64| {
            if !allowed(x) {
                return false;
            }
            let y = curve.at(x);
            // Where both sides are the same, rounding must not tell them apart.
            let same = flat && y.abs() <= 1e-11 * size(&curve, x);
            !y.is_nan() && accepts(if same { Ordering::Equal } else { y.total_cmp(&0.0) })
        };
        let at = |cut: &Expr| -> bool {
            if limits.iter().any(|limit| holds(limit, self.v, cut) == Some(false)) {
                return false;
            }
            let Ok(value) = substitute(&f, self.v, cut) else { return false };
            if value.is_zero() || eval::vanishes(&value) == Some(true) || value.has_unknowns() {
                return accepts(Ordering::Equal);
            }
            let root = Root { value: cut.clone(), period: None, exact: false };
            if cut.as_num().is_some_and(|q| q.digits() > 30) && self.fits(&f, &root, cut) {
                return accepts(Ordering::Equal);
            }
            matches!(eval::sign(&value), Ok(Some(order)) if accepts(order))
        };
        // Alternating open pieces and cut points, joined while they hold.
        let places: Vec<f64> = cuts.iter().map(real::estimate).collect();
        let sample = |index: usize| match (index.checked_sub(1).map(|i| places[i]), places.get(index)) {
            (None, None) => 0.731,
            (None, Some(b)) => b - 1.0 - b.abs() * 0.37,
            (Some(a), None) => a + 1.0 + a.abs() * 0.37,
            (Some(a), Some(b)) => a + (b - a) * 0.4637,
        };
        let mut found: Vec<Interval> = Vec::new();
        let mut open: Option<Interval> = None;
        for index in 0..=cuts.len() {
            if inside(sample(index)) {
                let low = index.checked_sub(1).map(|i| cuts[i].clone());
                open.get_or_insert(Interval { low, high: None, low_closed: false, high_closed: false });
            } else if let Some(done) = open.take() {
                found.push(done);
            }
            let Some(cut) = cuts.get(index) else { break };
            match (at(cut), open.is_some()) {
                (true, true) => {}
                (true, false) => {
                    let point = Some(cut.clone());
                    open = Some(Interval { low: point.clone(), high: point, low_closed: true, high_closed: true });
                }
                (false, true) => {
                    let mut done = open.take().expect("open");
                    done.high = Some(cut.clone());
                    done.high_closed = false;
                    found.push(done);
                }
                (false, false) => {}
            }
            // The next piece decides whether the interval goes on; if it does
            // not, it ends at this point.
            if let Some(current) = &mut open {
                let next = inside(sample(index + 1));
                if next {
                    current.high = None;
                    current.high_closed = false;
                } else {
                    current.high = Some(cut.clone());
                    current.high_closed = true;
                    found.push(open.take().expect("open"));
                }
            }
        }
        found.extend(open);
        match period {
            Some(period) => Ok(Stretches::of_one_turn(found, period)),
            None => Ok(Stretches { pieces: found, period: None }),
        }
    }

    /// The shortest multiple of `step` after which the function repeats: sin x
    /// is zero every π but repeats every 2π, and |sin x| the other way round.
    fn period(&self, curve: &Real, step: &Expr, roots: &[Root]) -> Result<Expr> {
        for (top, bottom) in [(1, 4), (1, 3), (1, 2), (1, 1), (2, 1), (3, 1), (4, 1), (6, 1), (12, 1)] {
            let candidate = mul(vec![Expr::Num(Rational::fraction(top, bottom)), step.clone()])?;
            let shift = real::estimate(&candidate);
            let repeats = (0..24).all(|i| {
                let x = shift * (f64::from(i) * 0.0873 - 1.0317);
                let (here, there) = (curve.at(x), curve.at(x + shift));
                here.is_nan() && there.is_nan() || (here - there).abs() <= 1e-7 * (1.0 + here.abs().powi(2))
            });
            // A shift must also take the points of change to one another: the
            // poles that tan x − tan x hides are not seen in its values.
            let lands = |root: &Root| {
                let moved = real::estimate(&root.value) + shift;
                roots.iter().any(|other| {
                    let turns =
                        (moved - real::estimate(&other.value)) / other.period.as_ref().map_or(1.0, real::estimate);
                    (turns - turns.round()).abs() < 1e-9
                })
            };
            if repeats && (bottom == 1 || roots.iter().all(lands)) {
                return Ok(candidate);
            }
        }
        Err(EvaluationError::NotSupported)
    }
}

/// The values `start + n·step` between two bounds.
fn members(start: &Expr, step: &Expr, low: f64, high: f64) -> Result<Vec<Expr>> {
    let (x, length) = (real::estimate(start), real::estimate(step));
    let (first, last) = (((low - x) / length - 1e-9).ceil(), ((high - x) / length + 1e-9).floor());
    if !(last - first).is_finite() || last - first > MAX_MEMBERS {
        return Err(EvaluationError::ResourceLimit);
    }
    (first as i64..=last as i64).map(|n| add(vec![start.clone(), mul(vec![int(n), step.clone()])?])).collect()
}

/// The shortest period all of these divide.
fn common_period<'a>(steps: impl Iterator<Item = &'a Expr>) -> Result<Option<Expr>> {
    let mut common: Option<Expr> = None;
    for step in steps {
        let step = if real::estimate(step) < 0.0 { neg(step.clone())? } else { step.clone() };
        common = Some(match common {
            None => step,
            Some(known) => {
                let ratio = mul(vec![known.clone(), pow(step, int(-1))?])?;
                let ratio = ratio.as_num().ok_or(EvaluationError::NotSupported)?;
                mul(vec![known, Expr::Num(Rational::integer(false, ratio.denominator().clone()))])?
            }
        });
    }
    Ok(common)
}

/// Where a relation holds: intervals that repeat, if there is a period.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretches {
    pub pieces: Vec<Interval>,
    pub period: Option<Expr>,
}

impl Stretches {
    pub fn everywhere() -> Stretches {
        let line = Interval { low: None, high: None, low_closed: false, high_closed: false };
        Stretches { pieces: vec![line], period: None }
    }

    /// Keeps the turn around zero of intervals found over three of them.
    fn of_one_turn(found: Vec<Interval>, period: Expr) -> Stretches {
        let turn = real::estimate(&period);
        let ends = |piece: &Interval| {
            let end = |value: &Option<Expr>, far: f64| value.as_ref().map_or(far, real::estimate);
            (end(&piece.low, f64::NEG_INFINITY), end(&piece.high, f64::INFINITY))
        };
        if found.iter().any(|piece| ends(piece).1.min(1.5 * turn) - ends(piece).0.max(-1.5 * turn) > 1.5 * turn) {
            return Stretches::everywhere();
        }
        let middle = |piece: &Interval| ends(piece).0 / turn + (ends(piece).1 - ends(piece).0) / turn / 2.0;
        let pieces: Vec<Interval> =
            found.into_iter().filter(|piece| (-0.5 + 1e-9..=0.5 + 1e-9).contains(&middle(piece))).collect();
        Stretches { period: (!pieces.is_empty()).then_some(period), pieces }
    }

    /// The roots, when every piece is a single point.
    pub fn points(&self) -> Option<Vec<Root>> {
        let point = |piece: &Interval| {
            let value = piece.low.clone().filter(|_| piece.low == piece.high)?;
            Some(Root { value, period: self.period.clone(), exact: true })
        };
        self.pieces.iter().map(point).collect()
    }

    /// Repeats the pieces that reach into the bounds.
    pub fn unrolled(&self, low: f64, high: f64) -> Result<Vec<Interval>> {
        let Some(period) = &self.period else { return Ok(self.pieces.clone()) };
        let mut found = Vec::new();
        for piece in &self.pieces {
            let (Some(start), Some(end)) = (&piece.low, &piece.high) else { return Err(EvaluationError::NotSupported) };
            let length = real::estimate(end) - real::estimate(start);
            for low in members(start, period, low - length, high)? {
                let shift = sub(low.clone(), start.clone())?;
                let high = if start == end { low.clone() } else { add(vec![end.clone(), shift])? };
                found.push(Interval { low: Some(low), high: Some(high), ..piece.clone() });
            }
        }
        found.sort_by(|a, b| place(&a.low, 0.0).total_cmp(&place(&b.low, 0.0)));
        Ok(found)
    }

    /// Where all of them hold.
    pub fn intersection(all: &[Stretches]) -> Result<Stretches> {
        let (turning, fixed): (Vec<&Stretches>, Vec<&Stretches>) = all.iter().partition(|s| s.period.is_some());
        let mut common = Stretches::everywhere().pieces;
        for stretches in &fixed {
            common = overlap(&common, &stretches.pieces);
        }
        if common.is_empty() || turning.is_empty() {
            return Ok(Stretches { pieces: common, period: None });
        }
        let low = place(&common[0].low, f64::NEG_INFINITY);
        let high = place(&common[common.len() - 1].high, f64::INFINITY);
        if low.is_finite() && high.is_finite() {
            for stretches in turning {
                common = overlap(&common, &stretches.unrolled(low, high)?);
            }
            return Ok(Stretches { pieces: common, period: None });
        }
        if common != Stretches::everywhere().pieces {
            return Err(EvaluationError::NotSupported);
        }
        let period = common_period(turning.iter().filter_map(|s| s.period.as_ref()))?.expect("a period");
        let reach = 1.5 * real::estimate(&period);
        for stretches in turning {
            common = overlap(&common, &stretches.unrolled(-reach, reach)?);
        }
        Ok(Stretches::of_one_turn(common, period))
    }
}

fn place(end: &Option<Expr>, far: f64) -> f64 {
    end.as_ref().map_or(far, real::estimate)
}

fn overlap(first: &[Interval], second: &[Interval]) -> Vec<Interval> {
    let close = |a: f64, b: f64| a == b || a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-12 * a.abs().max(1.0);
    let mut found = Vec::new();
    for a in first {
        for b in second {
            let (x, y) = (place(&a.low, f64::NEG_INFINITY), place(&b.low, f64::NEG_INFINITY));
            let (low, low_closed) = match (close(x, y), x > y) {
                (true, _) => (&a.low, a.low_closed && b.low_closed),
                (_, true) => (&a.low, a.low_closed),
                _ => (&b.low, b.low_closed),
            };
            let (z, w) = (place(&a.high, f64::INFINITY), place(&b.high, f64::INFINITY));
            let (high, high_closed) = match (close(z, w), z < w) {
                (true, _) => (&a.high, a.high_closed && b.high_closed),
                (_, true) => (&a.high, a.high_closed),
                _ => (&b.high, b.high_closed),
            };
            let (start, end) = (x.max(y), z.min(w));
            if close(start, end) {
                if low_closed && high_closed {
                    found.push(Interval { low: low.clone(), high: low.clone(), low_closed, high_closed });
                }
            } else if start < end {
                found.push(Interval { low: low.clone(), high: high.clone(), low_closed, high_closed });
            }
        }
    }
    found
}

/// An interval; `None` is an infinite end, and equal ends a single point.
#[derive(Clone, Debug, PartialEq)]
pub struct Interval {
    pub low: Option<Expr>,
    pub high: Option<Expr>,
    pub low_closed: bool,
    pub high_closed: bool,
}

fn sorted(mut roots: Vec<Root>) -> Vec<Root> {
    roots.sort_by(|a, b| real::estimate(&a.value).total_cmp(&real::estimate(&b.value)));
    roots.dedup_by(|a, b| {
        a.period == b.period
            && (real::estimate(&a.value) - real::estimate(&b.value)).abs() < 1e-14
            && !a.value.has_unknowns()
    });
    roots
}

/// How large the terms of a sum are before they cancel.
fn size(curve: &Real, x: f64) -> f64 {
    match curve {
        Real::Sum(items) => items.iter().map(|item| size(item, x)).sum(),
        Real::Product(items) => items.iter().map(|item| size(item, x)).product(),
        other => other.at(x).abs(),
    }
}

/// Sign changes on an even grid, narrowed by bisection, and the places where
/// the curve only touches zero, kept when their exact value is `known`.
fn sampled_roots(curve: &Real, known: &dyn Fn(f64, f64) -> Option<Expr>) -> Vec<Root> {
    const STEPS: i32 = 20_000;
    let place = |i: i32| -SEARCHED + 2.0 * SEARCHED * (f64::from(i) + 0.137) / f64::from(STEPS);
    let mut found: Vec<Root> = Vec::new();
    let mut before = (f64::NAN, f64::NAN);
    let mut last = (place(0), curve.at(place(0)));
    for i in 1..STEPS {
        let next = (place(i), curve.at(place(i)));
        if last.1.is_finite() && next.1.is_finite() && (last.1 < 0.0) != (next.1 < 0.0) {
            let (mut low, mut high) = (last.0, next.0);
            for _ in 0..80 {
                let middle = (low + high) / 2.0;
                if (curve.at(middle) < 0.0) == (last.1 < 0.0) { low = middle } else { high = middle }
            }
            // At a pole the values grow instead of vanishing.
            let size = curve.at(low).abs().max(curve.at(high).abs());
            if size <= last.1.abs().max(next.1.abs()) && size.is_finite() {
                let root = (low + high) / 2.0;
                if let Some(value) = known(root, 2e-5) {
                    found.push(exact(value));
                    (before, last) = (last, next);
                    continue;
                }
                let text = format!("{:.12}", if root.abs() < 1e-12 { 0.0 } else { root });
                let (whole, fraction) = text.trim_start_matches('-').split_once('.').expect("decimals");
                let q = Rational::parse_decimal(whole, fraction);
                let value = Expr::Num(if text.starts_with('-') { q.neg() } else { q });
                found.push(Root { value, period: None, exact: false });
            }
        }
        let dips = before.1.abs() >= last.1.abs() && last.1.abs() <= next.1.abs();
        if dips && (before.1 < 0.0) == (last.1 < 0.0) && (last.1 < 0.0) == (next.1 < 0.0) {
            let (mut low, mut high) = (before.0, next.0);
            for _ in 0..60 {
                let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
                if curve.at(a).abs() < curve.at(b).abs() { high = b } else { low = a }
            }
            let bottom = (low + high) / 2.0;
            if curve.at(bottom).abs() <= 1e-9 * (1.0 + next.1.abs()) {
                // The flatter the curve, the less the bottom tells where it is.
                let value = known(bottom, 2e-5).or_else(|| known(bottom, 2e-3));
                found.extend(value.map(exact).filter(|root| !found.contains(root)));
            }
        }
        (before, last) = (last, next);
    }
    found
}

/// The unknowns of a system and every combination of values that solves it.
pub struct Assignments {
    pub names: Vec<char>,
    pub found: Vec<Vec<(char, Expr)>>,
    pub everywhere: bool,
}

pub fn system(equations: &[Node], degrees: bool) -> Result<Assignments> {
    let mut functions = Vec::new();
    let mut limits = Vec::new();
    let mut names: Vec<char> = Vec::new();
    for equation in equations {
        let Node::Compare(left, Relation::Equal, right) = equation.ungrouped() else {
            return Err(EvaluationError::NotSupported);
        };
        functions.push(Equation { left, right: Some(right), v: 'x', degrees }.difference()?);
        conditions(left, degrees, &mut limits);
        conditions(right, degrees, &mut limits);
        for name in equation.variables() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let order = |name: &char| "xyztnkuvabcp".find(*name);
    names.sort_by_key(order);
    if names.len() > 6 {
        return Err(EvaluationError::ResourceLimit);
    }
    // With more letters than equations the last ones stay as parameters.
    let solved: Vec<char> = names.iter().copied().take(functions.len().max(1)).collect();
    let mut found = Vec::new();
    eliminate(functions.clone(), &solved, Vec::new(), &mut found, 0)?;
    found.retain(|assignment: &Vec<(char, Expr)>| {
        let settle = |f: &Expr| assignment.iter().try_fold(f.clone(), |f, (name, value)| substitute(&f, *name, value));
        // The decimals of a root leave a small rest of their own.
        let rounded = assignment.iter().any(|(_, value)| parts_beyond(value, 30));
        let small = |rest: &Expr| {
            rounded
                && eval::approximate_briefly(rest).is_ok_and(|a| a.precise.digits.is_empty() || a.precise.order < -20)
        };
        let zero = |f: &Expr| match settle(f).and_then(|rest| expand(&rest)) {
            Ok(rest) => rest.is_zero() || rest.has_unknowns() || eval::vanishes(&rest) != Some(false) || small(&rest),
            Err(_) => false,
        };
        let allowed = |limit: &Condition| {
            let (Condition::NotZero(f) | Condition::NotNegative(f) | Condition::Positive(f)) = limit;
            let Ok(at) = settle(f) else { return false };
            let moved = match limit {
                Condition::NotZero(_) => Condition::NotZero(at),
                Condition::NotNegative(_) => Condition::NotNegative(at),
                Condition::Positive(_) => Condition::Positive(at),
            };
            holds(&moved, '\0', &int(0)) != Some(false)
        };
        functions.iter().all(zero) && limits.iter().all(allowed)
    });
    for assignment in &mut found {
        assignment.sort_by_key(|(name, _)| order(name));
        for (_, value) in assignment.iter_mut() {
            if value.has_unknowns() {
                *value = simplified(value);
            }
        }
    }
    let mut distinct: Vec<Vec<(char, Expr)>> = Vec::new();
    for assignment in found {
        if !distinct.contains(&assignment) {
            distinct.push(assignment);
        }
    }
    let everywhere = distinct.iter().any(Vec::is_empty);
    Ok(Assignments { names, found: distinct, everywhere })
}

fn parts_beyond(value: &Expr, digits: usize) -> bool {
    value.as_num().is_some_and(|q| q.digits() > digits)
        || value.children().into_iter().any(|child| parts_beyond(child, digits))
}

/// Solves one equation for one unknown, the easiest pair first, and replaces
/// it in the others.
fn eliminate(
    equations: Vec<Expr>,
    names: &[char],
    known: Vec<(char, Expr)>,
    found: &mut Vec<Vec<(char, Expr)>>,
    depth: usize,
) -> Result<()> {
    if depth > 8 || found.len() > 32 {
        return Err(EvaluationError::ResourceLimit);
    }
    let mut left = Vec::new();
    for equation in equations {
        let equation = expand(&equation)?;
        let equation = if equation.has_unknowns() { expand(&together(&equation)?.0)? } else { equation };
        if !equation.has_unknowns() {
            if equation.is_zero() || eval::vanishes(&equation) == Some(true) {
                continue;
            }
            return Ok(());
        }
        left.push(equation);
    }
    if left.is_empty() {
        found.push(known);
        return Ok(());
    }
    let mut pairs: Vec<(usize, usize, char)> = Vec::new();
    for (index, equation) in left.iter().enumerate() {
        for (position, name) in names.iter().enumerate().filter(|(_, name)| equation.has(**name)) {
            let price = match linear(equation, *name) {
                Some((slope, _)) if !slope.has_unknowns() => 0,
                _ if unknowns(equation).len() == 1 => 10,
                Some(_) => 200,
                None => 100,
            };
            // Later letters go first, so that x is written with the free ones.
            pairs.push((price + position, index, *name));
        }
    }
    pairs.sort();
    if pairs.is_empty() {
        return Err(EvaluationError::NotSupported);
    }
    for (_, index, name) in pairs {
        let Some(Zeros::At(roots)) = zeros(&left[index], name, 0) else { continue };
        if roots.iter().any(|root| root.period.is_some()) {
            continue;
        }
        let mut branch = Vec::new();
        let tried = roots.iter().try_for_each(|root| -> Result<()> {
            let rest = left
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .map(|(_, equation)| substitute(equation, name, &root.value))
                .collect::<Result<Vec<_>>>()?;
            let mut known = known
                .iter()
                .map(|(other, value)| Ok((*other, substitute(value, name, &root.value)?)))
                .collect::<Result<Vec<_>>>()?;
            known.push((name, root.value.clone()));
            let names: Vec<char> = names.iter().copied().filter(|other| *other != name).collect();
            eliminate(rest, &names, known, &mut branch, depth + 1)
        });
        if tried.is_ok() {
            // Values found later replace the letters in the earlier ones.
            for mut assignment in branch {
                for i in 0..assignment.len() {
                    let (name, value) = assignment[i].clone();
                    for (other, target) in assignment.iter_mut() {
                        if *other != name {
                            *target = substitute(target, name, &value)?;
                        }
                    }
                }
                found.push(assignment);
            }
            return Ok(());
        }
    }
    Err(EvaluationError::NotSupported)
}
