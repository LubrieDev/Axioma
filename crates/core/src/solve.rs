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
use crate::print;
use crate::real::{self, Real};
use crate::rewrite;
use crate::syntax::{self, Function, Node, Operation, Relation, main_variable};
use std::cell::RefCell;
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_DEPTH: usize = 10;
const ROOT_DIGITS: usize = 45;
/// Values of the letters worth a line of their own.
const MAX_SPECIAL: usize = 6;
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

thread_local! {
    /// What `zeros` took for other than zero along the way, while someone asks.
    static SUPPOSED: RefCell<Option<Vec<Expr>>> = const { RefCell::new(None) };
}

/// The result of `work`, and the values without the unknown it divided by.
fn supposing<T>(work: impl FnOnce() -> T) -> (T, Vec<Expr>) {
    let outer = SUPPOSED.replace(Some(Vec::new()));
    let done = work();
    (done, SUPPOSED.replace(outer).unwrap_or_default())
}

fn suppose(value: &Expr) {
    if value.has_unknowns() {
        SUPPOSED.with_borrow_mut(|noted| {
            if let Some(noted) = noted.as_mut().filter(|noted| !noted.contains(value)) {
                noted.push(value.clone());
            }
        });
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
        suppose(f);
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
            let (above, others): (Vec<&Expr>, Vec<&Expr>) = items
                .iter()
                .filter(|item| !matches!(item, Expr::Pow(_, e) if expr::split_coefficient(e).0.is_negative()))
                .partition(|item| item.has(v));
            others.into_iter().for_each(suppose);
            return both(above.into_iter().map(|item| zeros(item, v, depth + 1)));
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
    different_waves(f, v, depth)
        .or_else(|| inverted(f, v, depth))
        .or_else(|| two_powers(f, v, depth))
        .or_else(|| by_kernel(f, v, depth))
        .or_else(|| sine_and_cosine(f, v, depth))
        .or_else(|| {
            let rest = shared(&uniform_powers(f, v)?, v)?;
            both(rest.iter().map(|part| zeros(part, v, depth + 1)))
        })
        .or_else(|| without_radical(f, v, depth))
        .or_else(|| without_bars(f, v, depth))
        .or_else(|| by_waves(f, v, depth))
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
    if let [_, _] | [_, _, _] = &c[..] {
        suppose(&c[c.len() - 1]);
    }
    match &c[..] {
        [b, a] => {
            let value = div(neg(b.clone()).ok()?, a.clone()).ok()?;
            Some(Zeros::At(vec![exact(if value.has_unknowns() { simplified(&value) } else { value })]))
        }
        [c0, b, a] if b.is_zero() && (c0.has_unknowns() || a.has_unknowns()) => {
            let value = simplified(&expand(&div(neg(c0.clone()).ok()?, a.clone()).ok()?).ok()?);
            let root = match crate::multi::signless_root(&value) {
                Some(root) => root,
                None => match sqrt(factored(&value).unwrap_or(value)).ok()? {
                    Expr::Abs(inside) => *inside,
                    root => root,
                },
            };
            Some(Zeros::At(vec![exact(neg(root.clone()).ok()?), exact(root)]))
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
                Some(_) if let Some(root) = crate::multi::signless_root(&discriminant) => Ok(root),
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
    let (function, value) = isolated(f, v)?;
    undone(&function, &value, v, depth)
}

/// `c·g(x) + d = 0` as `g(x) = -d/c`, with the unknown only inside g.
fn isolated(f: &Expr, v: char) -> Option<(Expr, Expr)> {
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
    let outside = mul(outside).ok()?;
    suppose(&outside);
    let value = div(neg(add(without).ok()?).ok()?, outside).ok()?;
    Some((function.clone(), value))
}

/// Solves `g(w) = c` for the unknown inside `w`.
fn undone(function: &Expr, c: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let same = |w: &Expr, value: Expr| zeros(&sub(w.clone(), value).ok()?, v, depth + 1);
    let sign = || if c.has_unknowns() { None } else { eval::sign(c).ok()? };
    match function {
        Expr::Pow(base, e) if !base.has(v) => {
            // At the top, `range` says what the letters must satisfy.
            let open = depth == 0 && c.has_unknowns() && (expr::known_positive(base) || base.has_unknowns());
            if !open && sign()? != Ordering::Greater {
                return nowhere();
            }
            suppose(&ln((**base).clone()).ok()?);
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
                // With letters, the root itself says they cannot be negative.
                if !(depth == 0 && c.has_unknowns()) && sign()? == Ordering::Less {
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
                Trig::Sin if c.is_zero() => vec![(int(0), turn(1)?)],
                Trig::Cos if c.is_zero() => vec![(mul(vec![half(), pi()]).ok()?, turn(1)?)],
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
            suppose(&a);
            // (a − b)x/2 = u is x = 2u/(a − b).
            let (a, scale) = cleared(&a).ok()?;
            let scale = Expr::Num(Rational::integer(false, scale));
            let mut found = Vec::new();
            for (angle, period) in families {
                found.push(Root {
                    value: div(mul(vec![scale.clone(), sub(angle, b.clone()).ok()?]).ok()?, a.clone()).ok()?,
                    period: Some(abs(div(mul(vec![scale.clone(), period]).ok()?, a.clone()).ok()?).ok()?),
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
        return without_repeats(found);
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

/// Sines and cosines of several angles, once no two of them multiply each
/// other: nothing is left of an identity, and what is left of an equation is a
/// polynomial in the cosine of the angle that the others are multiples of.
fn by_waves(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    if !parts(f, v).iter().any(|part| matches!(part, Expr::Trig(..))) {
        return None;
    }
    let flat = rewrite::waves(&together(&rewrite::without_tangents(f).ok()?).ok()?.0, true).ok()?;
    if let Some(found) = different_waves(&flat, v, depth).or_else(|| by_multiples(&flat, v, depth)) {
        return Some(found);
    }
    (flat != *f).then(|| zeros(&flat, v, depth + 1))?
}

/// sin u = sin w, by the product that their difference is.
fn different_waves(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    let product = rewrite::product_of_waves(f).ok()??;
    let Expr::Mul(items) = &product else { return None };
    let turning = |item: &&Expr| matches!(item, Expr::Trig(..)) && item.has(v);
    (items.iter().filter(turning).count() == 2).then(|| zeros(&product, v, depth + 1))?
}

fn by_multiples(f: &Expr, v: char, depth: usize) -> Option<Zeros> {
    const MOST: u64 = 12;
    let Expr::Add(terms) = f else { return None };
    let mut level = Rational::zero();
    let mut waves = Vec::new();
    for term in terms {
        let (c, wave) = expr::split_coefficient(term);
        match wave {
            Expr::Num(_) => level = level.add(&c),
            Expr::Trig(kind @ (Trig::Sin | Trig::Cos), angle) if angle.has(v) => waves.push((c, kind, *angle)),
            _ => return None,
        }
    }
    // The angle that divides all of them.
    let first = waves.first()?.2.clone();
    let ratios = waves.iter().map(|(_, _, angle)| ratio(angle, &first)).collect::<Option<Vec<_>>>()?;
    let shared = ratios.iter().skip(1).fold(ratios[0].abs(), |a, b| {
        let top = a.numerator().mul(b.denominator()).gcd(&b.numerator().mul(a.denominator()));
        Rational::new(false, top, a.denominator().mul(b.denominator()))
    });
    let angle = mul(vec![Expr::Num(shared.clone()), first]).ok()?;
    let x = Poly::unknown();
    let twice = x.scale(&Rational::from_i64(2));
    // cos nw = P(cos w) and sin nw = sin w·Q(cos w)
    let (mut of_cosines, mut of_sines) = (Poly::constant(level), Poly::constant(Rational::zero()));
    for ((c, kind, _), ratio) in waves.iter().zip(&ratios) {
        let n = ratio.div(&shared)?;
        let size = n.numerator().to_u64().filter(|n| *n <= MOST)?;
        let c = if *kind == Trig::Sin && n.is_negative() { c.neg() } else { c.clone() };
        let one = Poly::constant(Rational::one());
        let (mut last, mut next) = match kind {
            Trig::Cos => (one, x.clone()),
            _ => (Poly::constant(Rational::zero()), one),
        };
        for _ in 0..size {
            (last, next) = (next.clone(), twice.mul(&next).sub(&last));
        }
        let sum = if *kind == Trig::Cos { &mut of_cosines } else { &mut of_sines };
        *sum = sum.add(&last.scale(&c));
    }
    let cosine = Expr::Trig(Trig::Cos, Box::new(angle.clone()));
    let sine = Expr::Trig(Trig::Sin, Box::new(angle.clone()));
    let at = |function: &Expr, roots: Vec<Root>| {
        both(roots.into_iter().map(|root| {
            let mut found = undone(function, &root.value, v, depth + 1)?;
            if let Zeros::At(families) = &mut found {
                families.iter_mut().for_each(|family| family.exact &= root.exact);
            }
            Some(found)
        }))
    };
    let common = of_cosines.gcd(&of_sines);
    let mut found = vec![at(&cosine, roots_of(&common))];
    let (p, q) = (of_cosines.divmod(&common).0, of_sines.divmod(&common).0);
    if p.is_zero() {
        found.push(undone(&sine, &int(0), v, depth + 1));
    } else if p.degree() <= 1 && q.degree() == 0 && !q.is_zero() {
        let line = add(vec![from_poly(&p, &cosine).ok()?, mul(vec![Expr::Num(q.lead()), sine]).ok()?]).ok()?;
        found.push(sine_and_cosine(&line, v, depth));
    } else if !q.is_zero() {
        // With t = tan(w/2), cos w = (1 − t²)/(1 + t²) and sin w = 2t/(1 + t²).
        let number = |c: i64| Rational::from_i64(c);
        let (above, below) =
            (Poly::new(vec![number(1), number(0), number(-1)]), Poly::new(vec![number(1), number(0), number(1)]));
        let size = p.degree().max(q.degree() + 1);
        let homogeneous = |p: &Poly, size: usize| {
            p.coefficients().iter().enumerate().fold(Poly::constant(Rational::zero()), |sum, (i, c)| {
                sum.add(&above.pow(i).mul(&below.pow(size - i)).scale(c))
            })
        };
        let whole = homogeneous(&p, size).add(&homogeneous(&q, size - 1).mul(&twice));
        if whole.degree() < 2 * size {
            found.push(undone(&cosine, &int(-1), v, depth + 1));
        }
        let halved = Expr::Trig(Trig::Tan, Box::new(mul(vec![half(), angle]).ok()?));
        found.push(at(&halved, roots_of(&whole)));
    }
    match both(found)? {
        Zeros::At(found) => Some(Zeros::At(merged(found))),
        other => Some(other),
    }
}

/// Without the roots that a family already has: 2πn when πn is there.
fn without_repeats(roots: Vec<Root>) -> Vec<Root> {
    let whole = |x: f64| (x - x.round()).abs() < 1e-9 * x.abs().max(1.0);
    let inside = |one: &Root, other: &Root| {
        let Some(period) = other.period.as_ref().map(real::estimate) else { return false };
        whole((real::estimate(&one.value) - real::estimate(&other.value)) / period)
            && one.period.as_ref().is_none_or(|p| whole(real::estimate(p) / period))
    };
    let mut kept: Vec<Root> = Vec::new();
    for root in roots {
        if !kept.iter().any(|other| inside(&root, other)) {
            kept.retain(|other| !inside(other, &root));
            kept.push(root);
        }
    }
    kept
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
    pub fn value(&self) -> &Expr {
        let (Condition::NotZero(f) | Condition::NotNegative(f) | Condition::Positive(f)) = self;
        f
    }
}

pub enum Tried {
    Holds,
    Fails,
    /// Only for these values of a letter, or of letters together.
    Within(Vec<(Expr, Vec<Interval>)>),
}

fn has_inverse(value: &Expr) -> bool {
    matches!(value, Expr::Arc(..)) || value.children().into_iter().any(has_inverse)
}

/// What has to keep its sign for the functions around it to act the same.
fn guarded(value: &Expr, found: &mut Vec<Expr>) {
    match value {
        Expr::Abs(inside) | Expr::Ln(inside) | Expr::Log(_, inside) => found.push((**inside).clone()),
        // A sign also changes across a division by zero.
        Expr::Pow(base, exponent) if exponent.as_num().is_none_or(|q| !q.is_integer() || q.is_negative()) => {
            found.push((**base).clone());
        }
        _ => {}
    }
    for child in value.children() {
        guarded(child, found);
    }
}

fn has_letters_above(value: &Expr) -> bool {
    matches!(value, Expr::Pow(_, e) if e.has_unknowns()) || value.children().into_iter().any(has_letters_above)
}

/// √(a² + 4eᵇ) − a is positive for any letters.
fn root_outweighs(value: &Expr) -> bool {
    let Expr::Add(items) = value else { return false };
    let is_root = |item: &&Expr| match expr::split_coefficient(item) {
        (q, Expr::Pow(_, e)) => !q.is_negative() && e.as_num().is_some_and(|e| *e == Rational::fraction(1, 2)),
        _ => false,
    };
    let Some(root) = items.iter().find(is_root) else { return false };
    let squared = |value: Expr| pow(value, int(2)).and_then(|value| expand(&value));
    let apart =
        sub(value.clone(), root.clone()).and_then(squared).and_then(|rest| expand(&sub(squared(root.clone())?, rest)?));
    apart.is_ok_and(|apart| expr::known_positive(&apart))
}

/// Where a letter lies among some curves: each end by its number, and whether
/// the end is part of it.
#[derive(Clone, Copy, PartialEq)]
enum Between {
    Curves(Option<(usize, bool)>, Option<(usize, bool)>),
    Nowhere,
    /// The root has no value.
    Unknown,
}

const SAMPLES: usize = 120;

/// Values for some letters, spread out, of both signs and from hundredths to hundreds.
fn samples(names: &[char]) -> Vec<Vec<(char, Expr)>> {
    // One step for the size and one for the sign of each letter, none a multiple of another.
    const STEPS: [f64; 12] = [
        0.754_877_666,
        0.569_840_291,
        0.414_213_562,
        0.732_050_808,
        0.236_067_977,
        0.645_751_311,
        0.316_624_790,
        0.605_551_275,
        0.123_105_626,
        0.358_898_944,
        0.795_831_523,
        0.385_164_807,
    ];
    let value = |i: usize, j: usize| {
        let turn = |k: usize| (i as f64 * STEPS[(2 * j + k) % STEPS.len()]).fract();
        let size = 10f64.powf(4.0 * turn(0) - 2.0);
        let value = (size * 64.0).ceil() as i64 * if turn(1) < 0.5 { -1 } else { 1 };
        Expr::Num(Rational::fraction(value, 64))
    };
    (1..=SAMPLES).map(|i| names.iter().enumerate().map(|(j, name)| (*name, value(i, j))).collect()).collect()
}

/// A value with its letters given; `None` where it has none.
fn placed(value: &Expr, at: &[(char, Expr)]) -> Option<f64> {
    let value = at.iter().try_fold(value.clone(), |value, (name, number)| substitute(&value, *name, number)).ok()?;
    Some(real::estimate(&value)).filter(|x| !x.is_nan())
}

/// `None` when it is too close to zero to tell.
pub fn holds_at(condition: &Condition, at: &[(char, Expr)]) -> Option<bool> {
    let Some(value) = placed(condition.value(), at) else { return Some(false) };
    if near_zero(value) == 0.0 {
        return None;
    }
    Some(matches!(condition, Condition::NotZero(_)) || value > 0.0)
}

fn has_radical(value: &Expr) -> bool {
    matches!(value, Expr::Pow(_, e) if e.as_num().is_some_and(|q| !q.is_integer()))
        || value.children().into_iter().any(has_radical)
}

/// Without the rounding left by a sum that cancels.
fn near_zero(x: f64) -> f64 {
    if x.abs() < 1e-13 { 0.0 } else { x }
}

fn solves(f: &Expr, v: char, x: f64) -> Option<bool> {
    vanishes_at(f, &|term| Some(Real::of_expr(term, v)?.at(x)))
}

/// Whether the terms cancel out to rounding; `None` if one has no value.
fn vanishes_at(f: &Expr, at: &dyn Fn(&Expr) -> Option<f64>) -> Option<bool> {
    let terms = match f {
        Expr::Add(items) => &items[..],
        other => std::slice::from_ref(other),
    };
    let (mut sum, mut size) = (0.0, 0.0);
    for term in terms {
        let value = at(term).filter(|value| value.is_finite())?;
        sum += value;
        size += value.abs();
    }
    Some(sum.abs() <= 1e-8 * size.max(1e-3))
}

/// The whole line without a point.
pub fn all_but(value: &Expr) -> Vec<Interval> {
    let half = |low: Option<Expr>, high: Option<Expr>| Interval { low, high, low_closed: false, high_closed: false };
    vec![half(None, Some(value.clone())), half(Some(value.clone()), None)]
}

/// Where a value made of letters is zero, as a letter equal to something.
pub fn vanishing(value: &Expr) -> Vec<(char, Expr)> {
    let factors = match factored(value).unwrap_or_else(|_| value.clone()) {
        Expr::Mul(items) => items,
        other => vec![other],
    };
    let alone = |factor: &Expr| {
        unknowns(factor).into_iter().find_map(|name| match zeros(factor, name, 0)? {
            Zeros::At(roots) if roots.iter().all(|root| root.exact && root.period.is_none()) => {
                Some(roots.into_iter().map(|root| (name, root.value)).collect::<Vec<_>>())
            }
            _ => None,
        })
    };
    factors.iter().filter_map(alone).flatten().collect()
}

/// Whether some of `others` gives the root too, tried with numbers for the letters.
/// Roots that are only so at one value of a letter, as solutions there.
pub fn add_lonely(specials: &mut Vec<Special>, kept: &[Root], lonely: Vec<((char, Expr), Root)>) {
    let covered: Vec<_> = specials.iter().map(|one| one.at.clone()).collect();
    for ((name, value), root) in lonely {
        let at = vec![(name, value.clone())];
        let there = |root: &Root| Some(Root { value: substitute(&root.value, name, &value).ok()?, ..root.clone() });
        let Some(root) = there(&root) else { continue };
        if covered.contains(&at) || among(&root, &kept.iter().filter_map(there).collect::<Vec<_>>()) {
            continue;
        }
        let asks = (Vec::new(), Tried::Holds);
        match specials.iter_mut().find(|one| one.at == at) {
            Some(Special { solution: Solution { zeros: Zeros::At(own), .. }, demands, .. }) => {
                if !among(&root, own) {
                    own.push(root);
                    demands.push(asks);
                }
            }
            _ => specials.push(Special {
                at,
                known: true,
                solution: Solution { zeros: Zeros::At(vec![root]), pieces: None, limits: Vec::new(), searched: false },
                demands: vec![asks],
                further: Vec::new(),
            }),
        }
    }
}

fn vanishes_in_a_range(value: &Expr) -> bool {
    let zero = |at: &Vec<(char, Expr)>| placed(value, at).is_some_and(|y| y.abs() < 1e-12);
    has_bars_or_roots(value) && samples(&unknowns(value)).iter().take(40).filter(|at| zero(at)).count() > 3
}

fn has_bars_or_roots(value: &Expr) -> bool {
    let mut parts = Vec::new();
    guarded(value, &mut parts);
    !parts.is_empty()
}

fn among(root: &Root, others: &[Root]) -> bool {
    let mut names = unknowns(&root.value);
    names.extend(others.iter().flat_map(|other| unknowns(&other.value)));
    names.sort_unstable();
    names.dedup();
    let samples: &[f64] = if names.is_empty() { &[1.0] } else { &[1.0, -1.0, 0.1, -0.1, 7.0, -7.0] };
    samples.iter().all(|scale| {
        let at = |value: &Expr| {
            let placed = names.iter().enumerate().try_fold(value.clone(), |value, (i, name)| {
                let number = (scale * (1.37 + 0.83 * i as f64) * 64.0).round() as i64;
                substitute(&value, *name, &Expr::Num(Rational::fraction(number, 64)))
            });
            placed.map_or(f64::NAN, |value| real::estimate(&value))
        };
        let x = at(&root.value);
        x.is_nan()
            || others.iter().any(|other| {
                let apart = x - at(&other.value);
                let turns = match (&root.period, &other.period) {
                    (None, None) => 0.0,
                    (_, Some(period)) => (apart / at(period)).round() * at(period),
                    (Some(_), None) => return false,
                };
                (apart - turns).abs() < 1e-9 * x.abs().max(1.0)
            })
    })
}

/// Several letters that only appear together, as a + b or ab, and the value
/// that the first of them takes to stand for all.
fn joined(value: &Expr, names: &[char]) -> Option<(char, Expr, Expr)> {
    let holds_all = |part: &Expr| names.iter().all(|name| part.has(*name));
    let mut whole = value;
    while let Some(part) = whole.children().into_iter().find(|part| holds_all(part)) {
        whole = part;
    }
    let part = match whole {
        Expr::Add(items) => add(items.iter().filter(|item| item.has_unknowns()).cloned().collect()).ok()?,
        other => other.clone(),
    };
    let coefficient = match &part {
        Expr::Add(items) => expr::split_coefficient(&items[0]).0,
        other => expr::split_coefficient(other).0,
    };
    let part = expand(&div(part, Expr::Num(coefficient)).ok()?).ok()?;
    names.iter().find_map(|name| {
        let (slope, rest) = linear(&part, *name)?;
        let alone = div(sub(Expr::Var(*name), rest).ok()?, slope).ok()?;
        (unknowns(&with(value, *name, &alone)?) == [*name]).then(|| (*name, part.clone(), alone))
    })
}

fn with(value: &Expr, name: char, alone: &Expr) -> Option<Expr> {
    Some(simplified(&expand(&substitute(value, name, alone).ok()?).ok()?))
}

/// Where an inequality holds, and the letter, or the letters together, that it is about.
pub fn holding(condition: &Condition) -> Option<(Expr, Vec<Interval>)> {
    let relation = match condition {
        Condition::NotNegative(_) => Relation::GreaterEqual,
        Condition::Positive(_) => Relation::Greater,
        Condition::NotZero(_) => return None,
    };
    let (name, about, value) = match unknowns(condition.value())[..] {
        [] => return None,
        [name] => (name, Expr::Var(name), condition.value().clone()),
        // 1 − √(4a + 4b + 1) as 1 − √(4a + 1).
        ref names => {
            let (name, about, alone) = joined(condition.value(), names)?;
            (name, about, with(condition.value(), name, &alone)?)
        }
    };
    let node = syntax::parse(&print::text(&value)).ok()?;
    let found = Equation { left: &node, right: None, v: name, degrees: false }.intervals(relation).ok()?;
    found.period.is_none().then_some((about, found.pieces))
}

/// The values that two sets of intervals share.
pub fn both_hold(first: &[Interval], second: &[Interval]) -> Vec<Interval> {
    overlap(first, second)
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
                Function::Coth | Function::Csch => {
                    lower(&Node::Apply(Function::Sinh, inside.clone()), degrees).map(Condition::NotZero)
                }
                Function::Arcoth => w().and_then(|w| sub(pow(w, int(2))?, int(1))).map(Condition::Positive),
                Function::Arsech => w().and_then(|w| mul(vec![w.clone(), sub(int(1), w)?])).map(Condition::NotNegative),
                Function::Arcsch => w().map(Condition::NotZero),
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
/// Whether a root with letters breaks a condition whatever they are worth, as
/// the negative root of ln x + ln(x − a) does.
fn never_holds(condition: &Condition, v: char, value: &Expr) -> bool {
    let Condition::Positive(tested) = condition else { return false };
    let Ok(at) = substitute(tested, v, value) else { return false };
    let names = unknowns(&at);
    if names.is_empty() {
        return false;
    }
    [-23.0, -5.2, -1.7, -0.4, 0.0, 0.6, 2.1, 7.3, 31.0].iter().all(|sample| {
        let mut there = at.clone();
        for (i, name) in names.iter().enumerate() {
            let number = Expr::Num(crate::answer::decimal_of(sample * (i as f64 * 0.77 + 1.0)));
            there = match substitute(&there, *name, &number) {
                Ok(there) => there,
                Err(_) => return false,
            };
        }
        let value = real::estimate(&there);
        value.is_finite() && value <= 0.0
    })
}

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

/// Values of some letters that change the solutions: with a = 0, a·x = a holds
/// for any x and not only for 1, and so does a·x = b with a = 0 and b = 0.
pub struct Special {
    pub at: Vec<(char, Expr)>,
    /// Without it, only that the general solutions do not hold there.
    pub known: bool,
    pub solution: Solution,
    /// For each root of that solution, what it asks of the letters that are left.
    pub demands: Vec<(Vec<Condition>, Tried)>,
    /// Values of those letters at which there is yet another solution.
    pub further: Vec<(char, Expr)>,
}

/// a = −b and then b = 0 as a = 0 and b = 0.
fn joined_values((name, value): &(char, Expr), rest: &[(char, Expr)]) -> Option<Vec<(char, Expr)>> {
    let value = rest.iter().try_fold(value.clone(), |value, (other, known)| substitute(&value, *other, known)).ok()?;
    let mut all = vec![(*name, value)];
    all.extend(rest.iter().cloned());
    all.sort_by_key(|(name, _)| *name);
    Some(all)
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

    /// What a root with letters asks of them: that every expression of the
    /// input exists there, and that what a root, bar, power or inverse function
    /// is equal to lies among its values. √x = a needs a ≥ 0.
    pub fn demands(&self, root: &Expr) -> Result<Vec<Condition>> {
        let f = self.difference()?;
        let terms = match f {
            Expr::Add(items) => items,
            other => vec![other],
        };
        let at = |value: &Expr| substitute(value, self.v, root);
        let (mut found, mut radicands) = (Vec::new(), Vec::new());
        for (i, term) in terms.iter().enumerate() {
            let (inside, outside): (Vec<Expr>, Vec<Expr>) = match term {
                Expr::Mul(items) => items.iter().cloned().partition(|item| item.has(self.v)),
                other if other.has(self.v) => (vec![other.clone()], Vec::new()),
                _ => continue,
            };
            let signed = |item: &Expr| match item {
                Expr::Abs(_) => true,
                Expr::Pow(_, e) => e.as_num().is_some_and(|q| q.denominator().is_even()),
                _ => false,
            };
            // √x·(b − x) = c needs c/(b − x) ≥ 0.
            let (function, outside): (_, Vec<Expr>) = match &inside[..] {
                [function] => (function, outside),
                several => {
                    let mut with_sign = several.iter().filter(|item| signed(item));
                    let (Some(function), None) = (with_sign.next(), with_sign.next()) else { continue };
                    let others = several.iter().filter(|item| *item != function).cloned();
                    (function, outside.into_iter().chain(others).collect())
                }
            };
            let rest = terms.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, term)| term.clone()).collect();
            let (rest, outside) = (neg(add(rest)?)?, mul(outside)?);
            let Ok(value) = div(rest.clone(), outside.clone()) else { continue };
            let Ok(mut value) = at(&value) else { continue };
            if value.has_unknowns() {
                value = simplified(&value);
            }
            // c|x| = d is d/c ≥ 0, and also d·c ≥ 0, which has a value when c is zero.
            let gone = |(name, zero): &(char, Expr)| substitute(&value, *name, zero).is_err();
            let may_vanish = outside.has(self.v) || vanishing(&outside).iter().any(gone);
            if signed(function) && outside.has_unknowns() && may_vanish {
                value = simplified(&at(&mul(vec![rest, outside])?)?);
            }
            let half_turn = || div(pi(), int(2));
            match function {
                Expr::Abs(_) => found.push(Condition::NotNegative(value)),
                Expr::Arc(kind, _) => {
                    let (low, high) = match kind {
                        Arc::Cos => (int(0), pi()),
                        _ => (neg(half_turn()?)?, half_turn()?),
                    };
                    let (above, below) = (sub(value.clone(), low)?, sub(high, value)?);
                    let kept = if *kind == Arc::Tan { Condition::Positive } else { Condition::NotNegative };
                    found.extend([kept(above), kept(below)]);
                }
                Expr::Pow(base, e) if base.has(self.v) && !e.has(self.v) => {
                    let Some(q) = e.as_num().filter(|q| q.denominator().is_even()) else { continue };
                    radicands.push(at(base)?);
                    let kept = if q.is_negative() { Condition::Positive } else { Condition::NotNegative };
                    found.push(kept(value));
                }
                Expr::Pow(base, _) if !base.has(self.v) && (expr::known_positive(base) || base.has_unknowns()) => {
                    found.push(Condition::Positive(value));
                }
                _ => {}
            }
        }
        for condition in self.conditions() {
            let Ok(value) = at(condition.value()) else { continue };
            found.push(match condition {
                Condition::NotZero(_) => Condition::NotZero(value),
                // A square root equal to something that exists has a radicand to match.
                _ if radicands.contains(&value) => continue,
                Condition::NotNegative(_) => Condition::NotNegative(value),
                Condition::Positive(_) => Condition::Positive(value),
            });
        }
        found.retain(|condition| condition.value().has_unknowns());
        Ok(found)
    }

    /// Without roots, bars, logarithms or divisions every root that has a value is one.
    fn is_plain(&self) -> bool {
        let mut parts = Vec::new();
        let Ok(f) = self.difference() else { return false };
        guarded(&f, &mut parts);
        parts.is_empty() && !has_inverse(&f) && !self.conditions().iter().any(|limit| limit.value().has_unknowns())
    }

    /// What a root needs of the letters, with both of the ways to find it.
    pub fn asks(&self, root: &Root) -> Result<(Vec<Condition>, Tried)> {
        let mut names = unknowns(&self.difference()?);
        names.retain(|name| *name != self.v);
        if names.is_empty() || root.period.is_some() {
            return Ok((Vec::new(), Tried::Holds));
        }
        if self.is_plain() { Ok((Vec::new(), Tried::Holds)) } else { self.asks_of_any(root) }
    }

    /// The same for a value that does not come from solving this equation.
    fn asks_of_any(&self, root: &Root) -> Result<(Vec<Condition>, Tried)> {
        let names = unknowns(&self.difference()?).into_iter().filter(|name| *name != self.v).collect::<Vec<_>>();
        let mut demands = self.demands(&root.value)?;
        demands.retain(|condition| matches!(condition, Condition::NotZero(_)) || !root_outweighs(condition.value()));
        if has_radical(&root.value) {
            // √a already says that a is not negative.
            let places: Vec<_> = samples(&names).into_iter().filter(|at| placed(&root.value, at).is_some()).collect();
            let evident = |condition: &Condition| {
                matches!(condition, Condition::NotNegative(_))
                    && places.iter().all(|at| holds_at(condition, at) != Some(false))
            };
            demands.retain(|condition| places.len() < SAMPLES / 4 || !evident(condition));
        }
        let tried = self.tried(&root.value, &demands);
        let read = |condition: &Condition| matches!(condition, Condition::NotZero(_)) || holding(condition).is_some();
        if names.len() > 1 && (tried.is_err() || !demands.iter().all(read)) {
            if let Some(ranges) = self.region(&root.value, &names) {
                let tried = if ranges.is_empty() { Tried::Holds } else { Tried::Within(ranges) };
                return Ok((Vec::new(), tried));
            }
        }
        Ok((demands, tried?))
    }

    /// Tries a root with letters in the equation, at values of the letters. It
    /// finds what `demands` cannot see, inside one function there is another:
    /// a − 1 solves ||x| − 1| = a only up to a = 1.
    ///
    /// `NotSupported` when neither says where the root is one.
    fn tried(&self, root: &Expr, demands: &[Condition]) -> Result<Tried> {
        let f = self.difference()?;
        let mut names = unknowns(&f);
        names.retain(|name| *name != self.v);
        match names[..] {
            [] => return Ok(Tried::Holds),
            [name] => {
                if let Some(found) = self.tried_along(&f, root, name, &Expr::Var(name)) {
                    return Ok(found);
                }
            }
            _ => {
                let together = joined(root, &names).and_then(|(name, about, alone)| {
                    let (f, root) = (with(&f, name, &alone)?, with(root, name, &alone)?);
                    let mut left = unknowns(&f);
                    left.retain(|other| *other != self.v);
                    if left != [name] { None } else { self.tried_along(&f, &root, name, &about) }
                });
                if let Some(found) = together {
                    return Ok(found);
                }
            }
        }
        let (mut defined, mut agreed, mut wrong) = (0, 0, 0);
        // Next to e¹⁰⁰ the rest of a sum is lost.
        let powers = has_letters_above(root);
        for at in samples(&names) {
            if powers && at.iter().any(|(_, number)| real::estimate(number).abs() > 10.0) {
                continue;
            }
            let Some(x) = placed(root, &at) else { continue };
            defined += 1;
            let Some(expected) = demands.iter().map(|condition| holds_at(condition, &at)).collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let expected = expected.iter().all(|holds| *holds);
            let f = at.iter().try_fold(f.clone(), |f, (name, number)| substitute(&f, *name, number)).ok();
            let exact = at.iter().try_fold(root.clone(), |root, (name, number)| substitute(&root, *name, number)).ok();
            let works = f.is_some_and(|f| match exact.filter(|root| root.as_num().is_some()) {
                Some(root) if !has_inverse(&f) => substitute(&f, self.v, &root)
                    .is_ok_and(|rest| rest.is_zero() || eval::vanishes(&rest) == Some(true)),
                _ => [x, near_zero(x)].iter().any(|x| solves(&f, self.v, *x) == Some(true)),
            });
            match works {
                works if works != expected => wrong += 1,
                true => agreed += 1,
                false => {}
            }
        }
        match (agreed, wrong) {
            _ if defined < SAMPLES / 4 => Ok(Tried::Holds),
            (0, 0) => Ok(Tried::Fails),
            (_, 0) => Ok(Tried::Holds),
            _ => Err(EvaluationError::NotSupported),
        }
    }

    fn tried_along(&self, f: &Expr, root: &Expr, name: char, about: &Expr) -> Option<Tried> {
        // arcsin(sin a) = a stops where nothing changes sign; `demands` covers it.
        if has_inverse(f) {
            return None;
        }
        let turning = self.turning(f, root)?;
        let mut cuts: Vec<Expr> = Vec::new();
        for value in turning.iter().filter(|value| value.has(name)) {
            for cut in zeros(value, name, 0)?.points() {
                let place = real::estimate(&cut.value);
                if cut.period.is_some() {
                    return None;
                }
                if !place.is_nan() && cuts.iter().all(|other| (real::estimate(other) - place).abs() > 1e-12) {
                    cuts.push(cut.value);
                }
            }
        }
        cuts.sort_by(|a, b| real::estimate(a).total_cmp(&real::estimate(b)));
        let x = Real::of_expr(root, name)?;
        // `None` where the root itself has no value.
        let works = |a: f64| -> Option<bool> {
            let x = near_zero(x.at(a));
            let at = |term: &Expr| Real::of_letters(term, (self.v, Some(name))).map(|term| term.at_point(x, a));
            if x.is_nan() { None } else { Some(vanishes_at(f, &at) == Some(true)) }
        };
        let mut pieces: Vec<Interval> = Vec::new();
        let mut fails = false;
        let mut open = false;
        for i in 0..=cuts.len() {
            let (low, high) = (i.checked_sub(1).map(|i| &cuts[i]), cuts.get(i));
            let inside = |share: f64| match (low.map(real::estimate), high.map(real::estimate)) {
                (Some(low), Some(high)) => low + share * (high - low),
                (Some(low), None) => low + 5.0 * share,
                (None, Some(high)) => high - 5.0 * share,
                (None, None) => 10.0 * share - 5.0,
            };
            // √x + √b = |x| has x = 0 only for b = 0.
            if let Some(low) = low {
                let alone = !open && works(real::estimate(low)) == Some(true) && works(inside(0.327)) != Some(true);
                if alone && pieces.last().is_none_or(|last| last.high.as_ref() != Some(low)) {
                    let end = Some(low.clone());
                    pieces.push(Interval { low: end.clone(), high: end, low_closed: true, high_closed: true });
                }
            }
            let found = works(inside(0.327));
            if [0.041, 0.558, 0.773, 0.962].iter().any(|share| works(inside(*share)) != found) {
                return None;
            }
            fails |= found == Some(false);
            if found != Some(true) {
                open = false;
                continue;
            }
            let closed = |end: Option<&Expr>| end.is_some_and(|end| works(real::estimate(end)) == Some(true));
            match pieces.last_mut() {
                Some(last) if open && closed(low) => {
                    last.high = high.cloned();
                    last.high_closed = closed(high);
                }
                _ => pieces.push(Interval {
                    low: low.cloned(),
                    high: high.cloned(),
                    low_closed: closed(low),
                    high_closed: closed(high),
                }),
            }
            open = true;
        }
        Some(match (fails, pieces.is_empty()) {
            (false, _) => Tried::Holds,
            (true, true) => Tried::Fails,
            (true, false) => Tried::Within(vec![(about.clone(), pieces)]),
        })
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

    /// The solutions with letters, and the values of these that have others.
    /// Where a root is one, as a range of a letter whose ends are written with
    /// the others: √x + √(x + a) = b needs b > 0 and −b² ≤ a ≤ b².
    fn region(&self, root: &Expr, names: &[char]) -> Option<Vec<(Expr, Vec<Interval>)>> {
        let f = self.difference().ok()?;
        if has_inverse(&f) {
            return None;
        }
        let turning = self.turning(&f, root)?;
        let size = |ranges: &Vec<(Expr, Vec<Interval>)>| -> usize {
            let end = |end: &Option<Expr>| end.as_ref().map_or(0, |end| 2 + crate::algebra::cost(end));
            ranges.iter().flat_map(|(_, pieces)| pieces).map(|piece| 1 + end(&piece.low) + end(&piece.high)).sum()
        };
        names.iter().filter_map(|name| self.region_of(&f, root, *name, names, &turning)).min_by_key(size)
    }

    /// Only where one of these changes sign can the root start or stop being one.
    fn turning(&self, f: &Expr, root: &Expr) -> Option<Vec<Expr>> {
        let mut turning = Vec::new();
        guarded(f, &mut turning);
        for value in &mut turning {
            *value = substitute(value, self.v, root).ok()?;
        }
        guarded(root, &mut turning);
        Some(turning)
    }

    /// Whether the root is one for a number `a` in the place of `name`, with
    /// `rest` for the other letters. `None` where the root has no value.
    fn works(&self, f: &Expr, root: &Expr, name: char, a: f64, rest: &[(char, Expr)]) -> Option<bool> {
        let given = |value: &Expr| rest.iter().try_fold(value.clone(), |v, (name, known)| substitute(&v, *name, known));
        let (f, root) = (given(f).ok()?, given(root).ok()?);
        let x = near_zero(Real::of_expr(&root, name)?.at(a));
        let at = |term: &Expr| Real::of_letters(term, (self.v, Some(name))).map(|term| term.at_point(x, a));
        if x.is_nan() { None } else { Some(vanishes_at(&f, &at) == Some(true)) }
    }

    fn region_of(
        &self,
        f: &Expr,
        root: &Expr,
        name: char,
        names: &[char],
        turning: &[Expr],
    ) -> Option<Vec<(Expr, Vec<Interval>)>> {
        let others: Vec<char> = names.iter().copied().filter(|other| *other != name).collect();
        let places = samples(&others);
        let same = |a: &Expr, b: &Expr| {
            let close = |at: &Vec<(char, Expr)>| match (placed(a, at), placed(b, at)) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9 * a.abs().max(1.0),
                (None, None) => true,
                _ => false,
            };
            places.iter().take(24).all(close)
        };
        let mut curves: Vec<Expr> = Vec::new();
        for value in turning.iter().filter(|value| value.has(name)) {
            for point in zeros(value, name, 0)?.points() {
                if point.period.is_some() || !point.exact || curves.len() > 6 {
                    return None;
                }
                if !curves.iter().any(|other| same(other, &point.value)) {
                    curves.push(simplified(&point.value));
                }
            }
        }

        // Which of the curves the letter lies between, for values of the others.
        let between = |rest: &[(char, Expr)]| -> Option<Between> {
            let mut order: Vec<(f64, usize)> =
                curves.iter().enumerate().filter_map(|(i, curve)| Some((placed(curve, rest)?, i))).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            let works = |a: f64| self.works(f, root, name, a, rest);
            let mut inside = Vec::new();
            for i in 0..=order.len() {
                let (low, high) = (i.checked_sub(1).map(|i| order[i].0), order.get(i).map(|end| end.0));
                let at = |share: f64| match (low, high) {
                    (Some(low), Some(high)) => low + share * (high - low),
                    (Some(low), None) => low + 5.0 * share,
                    (None, Some(high)) => high - 5.0 * share,
                    (None, None) => 10.0 * share - 5.0,
                };
                let found = works(at(0.327));
                if [0.041, 0.773].iter().any(|share| works(at(*share)) != found) {
                    return None;
                }
                inside.push(found);
            }
            let ends: Vec<Option<bool>> = order.iter().map(|(a, _)| works(*a)).collect();
            let Some(first) = inside.iter().position(|found| *found == Some(true)) else {
                let never = inside.iter().chain(&ends).all(|found| *found != Some(true));
                return never.then_some(if inside.contains(&Some(false)) {
                    Between::Nowhere
                } else {
                    Between::Unknown
                });
            };
            let last = inside.iter().rposition(|found| *found == Some(true))?;
            if inside[first..=last].contains(&Some(false)) || ends[first..last].contains(&Some(false)) {
                return None;
            }
            // Where the root has no value nothing needs saying.
            let fails = |all: &[Option<bool>], points: &[Option<bool>]| {
                all.contains(&Some(false)) || points.contains(&Some(false))
            };
            let low =
                fails(&inside[..first], &ends[..first]).then(|| (order[first - 1].1, ends[first - 1] == Some(true)));
            let high = fails(&inside[last + 1..], &ends[last..]).then(|| (order[last].1, ends[last] == Some(true)));
            Some(Between::Curves(low, high))
        };

        let everywhere = || vec![Interval { low: None, high: None, low_closed: false, high_closed: false }];
        let (found, mut outside, rest) = match others[..] {
            [other] => {
                let mut cuts: Vec<Expr> = Vec::new();
                let mut values: Vec<Expr> = turning.iter().filter(|value| !value.has(name)).cloned().collect();
                for (i, curve) in curves.iter().enumerate() {
                    values.extend(curves[..i].iter().filter_map(|before| sub(curve.clone(), before.clone()).ok()));
                }
                for value in values.iter().filter(|value| value.has(other)) {
                    for point in zeros(value, other, 0).map(Zeros::points).unwrap_or_default() {
                        let place = real::estimate(&point.value);
                        if point.period.is_some() {
                            return None;
                        }
                        if !place.is_nan() && cuts.iter().all(|cut| (real::estimate(cut) - place).abs() > 1e-12) {
                            cuts.push(point.value);
                        }
                    }
                }
                cuts.sort_by(|a, b| real::estimate(a).total_cmp(&real::estimate(b)));
                let mut cells = Vec::new();
                for i in 0..=cuts.len() {
                    let low = i.checked_sub(1).map(|i| real::estimate(&cuts[i]));
                    let high = cuts.get(i).map(real::estimate);
                    let mut cell = None;
                    for share in [0.327, 0.041, 0.773] {
                        let place = match (low, high) {
                            (Some(low), Some(high)) => low + share * (high - low),
                            (Some(low), None) => low + 5.0 * share,
                            (None, Some(high)) => high - 5.0 * share,
                            (None, None) => 10.0 * share - 5.0,
                        };
                        let number = Expr::Num(Rational::fraction((place * 4096.0).round() as i64, 4096));
                        let here = between(&[(other, number)])?;
                        if cell.get_or_insert(here) != &here {
                            return None;
                        }
                    }
                    cells.push(cell?);
                }
                let mut found = None;
                for cell in &cells {
                    if matches!(cell, Between::Curves(..)) && found.get_or_insert(*cell) != cell {
                        return None;
                    }
                }
                let Some(Between::Curves(low, high)) = found else { return None };
                let end = |end: Option<(usize, bool)>, at: &Expr| {
                    end.map(|(i, _)| placed(&curves[i], &[(other, at.clone())]).unwrap_or(f64::NAN))
                };
                // At a cut, tried in the middle of what the curves leave there.
                let holds = |cut: &Expr| {
                    let a = match (end(low, cut), end(high, cut)) {
                        (Some(low), Some(high)) => (low + high) / 2.0,
                        (Some(low), None) => low + 1.37,
                        (None, Some(high)) => high - 1.37,
                        (None, None) => 1.37,
                    };
                    self.works(f, root, name, a, &[(other, cut.clone())])
                };
                let first = cells.iter().position(|cell| matches!(cell, Between::Curves(..)))?;
                let last = cells.iter().rposition(|cell| matches!(cell, Between::Curves(..)))?;
                if cells[first..=last].contains(&Between::Nowhere) {
                    return None;
                }
                let mut pieces = Vec::new();
                let mut low = cells[..first].contains(&Between::Nowhere).then(|| cuts[first - 1].clone());
                for cut in &cuts[first..last] {
                    if holds(cut) == Some(false) {
                        let (low, high) = (low.replace(cut.clone()), Some(cut.clone()));
                        pieces.push(Interval { low_closed: false, high_closed: false, low, high });
                    }
                }
                let high = cells[last + 1..].contains(&Between::Nowhere).then(|| cuts[last].clone());
                pieces.push(Interval { low_closed: false, high_closed: false, low, high });
                let closed = |end: &Option<Expr>| end.as_ref().is_some_and(|end| holds(end) == Some(true));
                pieces[0].low_closed = pieces[0].low.is_some() && first > 0 && closed(&pieces[0].low);
                let count = pieces.len();
                pieces[count - 1].high_closed = closed(&pieces[count - 1].high);
                (found?, pieces, Some(other))
            }
            _ => (between(&places[0])?, everywhere(), None),
        };
        let Between::Curves(low, high) = found else { return None };
        let end = |end: Option<(usize, bool)>| end.map(|(i, _)| curves[i].clone());
        let range = Interval {
            low: end(low),
            high: end(high),
            low_closed: low.is_some_and(|end| end.1),
            high_closed: high.is_some_and(|end| end.1),
        };
        let places = samples(names);
        let agrees = |outside: &[Interval]| {
            let mut held = 0;
            let right = places.iter().all(|at| {
                let rest: Vec<_> = at.iter().filter(|(other, _)| *other != name).cloned().collect();
                let Some((_, own)) = at.iter().find(|one| one.0 == name) else { return true };
                let a = real::estimate(own);
                let Some(works) = self.works(f, root, name, a, &rest) else { return true };
                held += usize::from(works);
                let within = |piece: &Interval, a: f64| {
                    let end = |end: &Option<Expr>, other: f64| {
                        end.as_ref().map_or(other, |end| placed(end, &rest).unwrap_or(f64::NAN))
                    };
                    let (low, high) = (end(&piece.low, f64::NEG_INFINITY), end(&piece.high, f64::INFINITY));
                    (a > low || piece.low_closed && a == low) && (a < high || piece.high_closed && a == high)
                };
                let beyond = rest.first().map_or(0.0, |(_, value)| real::estimate(value));
                works == (within(&range, a) && outside.iter().any(|piece| within(piece, beyond)))
            });
            right && held > 0
        };
        // −b ≤ a ≤ b already says that b is not negative.
        if agrees(&everywhere())
            && outside.iter().all(|piece| {
                [(&piece.low, piece.low_closed), (&piece.high, piece.high_closed)]
                    .iter()
                    .all(|(end, closed)| *closed || end.is_none())
            })
        {
            outside = everywhere();
        } else if !agrees(&outside) {
            return None;
        }
        let mut ranges = Vec::new();
        if let (Some(other), false) = (rest, outside == everywhere()) {
            ranges.push((Expr::Var(other), outside));
        }
        if range.low.is_some() || range.high.is_some() {
            ranges.push((Expr::Var(name), vec![range]));
        }
        Some(ranges)
    }

    pub fn solve_with_letters(&self) -> Result<(Solution, Vec<Special>)> {
        let (solution, supposed) = supposing(|| self.solve());
        let solution = solution.or_else(|error| self.shifted().filter(|found| !found.searched).ok_or(error))?;
        // |a| − a vanishes along a whole range of a, which no single value tells.
        if solution.pieces.is_none() && supposed.iter().any(vanishes_in_a_range) {
            return Err(EvaluationError::NotSupported);
        }
        let mut found: Vec<Special> = Vec::new();
        if let (Zeros::At(roots), false) = (&solution.zeros, solution.searched || solution.pieces.is_some()) {
            for (name, value) in supposed.iter().flat_map(vanishing) {
                for one in self.special(roots, name, value).unwrap_or_default() {
                    if found.len() < MAX_SPECIAL && !found.iter().any(|other| other.at == one.at) {
                        found.push(one);
                    }
                }
            }
        }
        Ok((solution, found))
    }

    /// |x + b| = x + b through |t| = t, with x = t − b.
    fn shifted(&self) -> Option<Solution> {
        let mut names = unknowns(&self.difference().ok()?);
        names.retain(|name| *name != self.v);
        let [name] = names[..] else { return None };
        ["-", "+"].iter().find_map(|sign| {
            let place = syntax::parse(&format!("{}{sign}{name}", self.v)).ok()?;
            let (left, right) = (self.left.with_letter(self.v, &place), self.right?.with_letter(self.v, &place));
            let there = Equation { left: &left, right: Some(&right), v: self.v, degrees: self.degrees };
            let f = there.difference().ok()?;
            // What was divided by would be forgotten in f.
            if f.has(name) || there.conditions().iter().any(|limit| matches!(limit, Condition::NotZero(_))) {
                return None;
            }
            let alone = syntax::parse(&print::text(&f)).ok()?;
            let mut solution = Equation { left: &alone, right: None, v: self.v, degrees: self.degrees }.solve().ok()?;
            let by = if *sign == "-" { neg(Expr::Var(name)).ok()? } else { Expr::Var(name) };
            let moved = |value: &Expr| add(vec![value.clone(), by.clone()]).ok();
            if !solution.limits.is_empty() || solution.pieces.as_ref().is_some_and(|all| all.period.is_some()) {
                return None;
            }
            if let Zeros::At(roots) = &mut solution.zeros {
                for root in roots {
                    root.value = moved(&root.value)?;
                }
            }
            for piece in solution.pieces.iter_mut().flat_map(|all| &mut all.pieces) {
                for end in [&mut piece.low, &mut piece.high] {
                    if let Some(value) = end {
                        *end = Some(moved(value)?);
                    }
                }
            }
            Some(solution)
        })
    }

    fn special(&self, roots: &[Root], name: char, value: Expr) -> Option<Vec<Special>> {
        let node = syntax::parse(&print::text(&value)).ok()?;
        let (left, right) = (self.left.with_letter(name, &node), self.right.map(|side| side.with_letter(name, &node)));
        let mut sides = (left, right);
        // |x − (−b) − b| is |x|: a letter that is gone may be any number.
        let there = Equation { left: &sides.0, right: sides.1.as_ref(), v: self.v, degrees: self.degrees };
        let rest = unknowns(&there.difference().ok()?);
        let one = syntax::parse("1").ok()?;
        for other in self.left.variables().into_iter().chain(self.right.iter().flat_map(|side| side.variables())) {
            if other != self.v && !rest.contains(&other) {
                sides = (sides.0.with_letter(other, &one), sides.1.map(|side| side.with_letter(other, &one)));
            }
        }
        let there = Equation { left: &sides.0, right: sides.1.as_ref(), v: self.v, degrees: self.degrees };
        let found = there.solve_with_letters().ok().or_else(|| Some((there.shifted()?, Vec::new())));
        let Some((solution, further)) = found.filter(|(solution, _)| !solution.searched) else {
            let solution = Solution { zeros: Zeros::At(Vec::new()), pieces: None, limits: Vec::new(), searched: false };
            let at = vec![(name, value)];
            return Some(vec![Special { at, known: false, solution, demands: Vec::new(), further: Vec::new() }]);
        };
        let general: Vec<Root> = roots
            .iter()
            .filter_map(|root| Some(Root { value: substitute(&root.value, name, &value).ok()?, ..root.clone() }))
            .collect();
        let new = match &solution.zeros {
            Zeros::At(own) if solution.pieces.is_none() => own.iter().any(|root| !among(root, &general)),
            _ => true,
        };
        let alone =
            further.iter().filter_map(|one| if let [at] = &one.at[..] { Some(at.clone()) } else { None }).collect();
        let mut found = Vec::new();
        for mut one in further {
            one.at = joined_values(&(name, value.clone()), &one.at)?;
            found.push(one);
        }
        if !new {
            return Some(found);
        }
        let demands = match &solution.zeros {
            Zeros::At(own) => own.iter().map(|root| there.asks(root)).collect::<Result<_>>().ok()?,
            _ => Vec::new(),
        };
        found.insert(0, Special { at: vec![(name, value)], known: true, solution, demands, further: alone });
        Some(found)
    }

    /// A product with other letters equal to zero, factor by factor as it was
    /// written: (x − a)(x − b) = 0.
    fn by_factors(&self, f: &Expr) -> Option<Zeros> {
        let apart = match self.right {
            Some(right) => lower(right, self.degrees).ok()?.is_zero(),
            None => true,
        };
        if !apart || unknowns(f).len() < 2 {
            return None;
        }
        let mut factors = Vec::new();
        let mut pending = vec![self.left.ungrouped()];
        while let Some(node) = pending.pop() {
            match node {
                Node::Multiply(a, b, _) => pending.extend([b.ungrouped(), a.ungrouped()]),
                Node::Negate(a) => pending.push(a.ungrouped()),
                other => factors.push(lower(other, self.degrees).ok()?),
            }
        }
        let (with, without): (Vec<Expr>, Vec<Expr>) = factors.into_iter().partition(|factor| factor.has(self.v));
        if with.len() < 2 {
            return None;
        }
        without.iter().for_each(suppose);
        both(with.iter().map(|factor| zeros(factor, self.v, 0)))
    }

    pub fn solve(&self) -> Result<Solution> {
        let f = self.difference()?;
        let limits = self.conditions();
        if let Some(found) = self.by_factors(&f).or_else(|| zeros(&f, self.v, 0)) {
            let mut solution = Solution { zeros: found, pieces: None, limits: Vec::new(), searched: false };
            match &solution.zeros {
                Zeros::At(roots) => {
                    let mut kept = Vec::new();
                    for root in roots {
                        kept.extend(self.accepted(&f, &limits, root)?);
                    }
                    solution.zeros = Zeros::At(sorted(without_repeats(kept)));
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

    /// The root if it fits, or the part of its family that does: of πn/2, the
    /// even ones when the odd ones are poles.
    fn accepted(&self, f: &Expr, limits: &[Condition], root: &Root) -> Result<Vec<Root>> {
        let whole = self.accepts(f, limits, root);
        let (Err(error), Some(period)) = (&whole, &root.period) else {
            return Ok(if whole? { vec![root.clone()] } else { Vec::new() });
        };
        for count in 2..=6 {
            let step = mul(vec![int(count), period.clone()])?;
            let families = (0..count).map(|k| {
                let value = add(vec![root.value.clone(), mul(vec![int(k), period.clone()])?])?;
                Ok(Root { value, period: Some(step.clone()), exact: root.exact })
            });
            let families = families.collect::<Result<Vec<_>>>()?;
            let fits: Result<Vec<bool>> = families.iter().map(|family| self.accepts(f, limits, family)).collect();
            if let Ok(fits) = fits {
                let kept = families.into_iter().zip(fits).filter(|(_, fits)| *fits).map(|(family, _)| family);
                return Ok(merged(kept.collect()));
            }
        }
        Err(error.clone())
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
            let allowed = limits
                .iter()
                .all(|limit| holds(limit, self.v, member) != Some(false) && !never_holds(limit, self.v, member));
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
pub fn members(start: &Expr, step: &Expr, low: f64, high: f64) -> Result<Vec<Expr>> {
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
            // At a pole the values grow instead of vanishing.
            found.extend(crossed(curve, known, last.0, next.0, last.1.abs().max(next.1.abs())));
        }
        // Where the values overflow every sample would look like a dip.
        let dips = before.1.is_finite()
            && next.1.is_finite()
            && before.1.abs() >= last.1.abs()
            && last.1.abs() <= next.1.abs();
        if dips && (before.1 < 0.0) == (last.1 < 0.0) && (last.1 < 0.0) == (next.1 < 0.0) {
            let side = if last.1 < 0.0 { -1.0 } else { 1.0 };
            let (mut low, mut high) = (before.0, next.0);
            for _ in 0..60 {
                let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
                if side * curve.at(a) < side * curve.at(b) { high = b } else { low = a }
            }
            let bottom = (low + high) / 2.0;
            if side * curve.at(bottom) < 0.0 && curve.at(bottom).abs() > 1e-13 * (1.0 + next.1.abs()) {
                // Two roots closer to each other than the samples are.
                found.extend(crossed(curve, known, before.0, bottom, before.1.abs()));
                found.extend(crossed(curve, known, bottom, next.0, next.1.abs()));
            } else if curve.at(bottom).abs() <= 1e-9 * (1.0 + next.1.abs()) {
                // The flatter the curve, the less the bottom tells where it is.
                let value = known(bottom, 2e-5).or_else(|| known(bottom, 2e-3));
                found.extend(value.map(exact).filter(|root| !found.contains(root)));
            }
        }
        (before, last) = (last, next);
    }
    found
}

/// The root between two points of different sign, if the curve comes down to it.
fn crossed(
    curve: &Real,
    known: &dyn Fn(f64, f64) -> Option<Expr>,
    mut low: f64,
    mut high: f64,
    reach: f64,
) -> Option<Root> {
    let negative = curve.at(low) < 0.0;
    for _ in 0..80 {
        let middle = (low + high) / 2.0;
        if (curve.at(middle) < 0.0) == negative { low = middle } else { high = middle }
    }
    let size = curve.at(low).abs().max(curve.at(high).abs());
    if !(size <= reach && size.is_finite()) {
        return None;
    }
    let root = (low + high) / 2.0;
    if let Some(value) = known(root, 2e-5) {
        return Some(exact(value));
    }
    let text = format!("{:.12}", if root.abs() < 1e-12 { 0.0 } else { root });
    let (whole, fraction) = text.trim_start_matches('-').split_once('.').expect("decimals");
    let q = Rational::parse_decimal(whole, fraction);
    let value = Expr::Num(if text.starts_with('-') { q.neg() } else { q });
    Some(Root { value, period: None, exact: false })
}

/// The unknowns of a system and every combination of values that solves it.
pub struct Assignments {
    pub names: Vec<char>,
    pub found: Vec<Vec<(char, Expr)>>,
    pub everywhere: bool,
    /// What the free letters cannot be for these to be all.
    pub special: Vec<(char, Expr)>,
    pub cases: Vec<Case>,
}

/// The other solutions of a system for some values of its free letters.
pub struct Case {
    pub at: Vec<(char, Expr)>,
    pub equations: Vec<Node>,
    pub found: Vec<(char, Expr)>,
}

/// For the letters in `main`, or else the ones most usual as unknowns.
fn system(equations: &[Node], degrees: bool, main: Option<&[char]>) -> Result<Assignments> {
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
    names.sort_by_key(|name| crate::syntax::preference(*name));
    if names.len() > 6 {
        return Err(EvaluationError::ResourceLimit);
    }
    // With more letters than equations the last ones stay as parameters.
    let solved: Vec<char> = match main {
        Some(main) => names.iter().copied().filter(|name| main.contains(name)).collect(),
        None => names.iter().copied().take(functions.len().max(1)).collect(),
    };
    let mut found = Vec::new();
    let (tried, supposed) = supposing(|| eliminate(functions.clone(), &solved, Vec::new(), &mut found, 0));
    // c = 2; x + a = 3: an equation may have none of the letters chosen.
    if solved.len() < names.len() && (tried.is_err() || found.is_empty() && !supposed.is_empty()) {
        found.clear();
        eliminate(functions.clone(), &names, Vec::new(), &mut found, 0)?;
    } else {
        tried?;
        supposed.iter().for_each(suppose);
    }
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
        assignment.sort_by_key(|(name, _)| crate::syntax::preference(*name));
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
    let covered = |i: usize| {
        let others: Vec<_> = distinct.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, one)| one.clone()).collect();
        // Of two that are the same, the first one stays.
        among_assignments(&distinct[i], &others)
            && !distinct[i + 1..].iter().any(|later| among_assignments(later, &distinct[i..=i]))
            || distinct[..i].iter().any(|earlier| among_assignments(&distinct[i], std::slice::from_ref(earlier)))
    };
    let covered: Vec<bool> = (0..distinct.len()).map(covered).collect();
    let mut covered = covered.into_iter();
    distinct.retain(|_| !covered.next().expect("one for each"));
    let everywhere = distinct.iter().any(Vec::is_empty);
    Ok(Assignments { names, found: distinct, everywhere, special: Vec::new(), cases: Vec::new() })
}

/// `system`, and the values of the free letters for which it has other solutions.
pub fn system_with_letters(equations: &[Node], degrees: bool) -> Result<Assignments> {
    system_for(equations, degrees, None)
}

fn system_for(equations: &[Node], degrees: bool, main: Option<&[char]>) -> Result<Assignments> {
    let (solved, supposed) = supposing(|| system(equations, degrees, main));
    let mut solved = solved?;
    let mut main: Vec<char> = match main {
        Some(main) => main.to_vec(),
        None => solved.found.iter().flatten().map(|(name, _)| *name).collect(),
    };
    if main.is_empty() {
        main = solved.names.iter().copied().take(equations.len()).collect();
    }
    let settled = |name: char| main.contains(&name);
    let (mut special, mut cases): (Vec<(char, Expr)>, Vec<Case>) = (Vec::new(), Vec::new());
    for (name, value) in supposed.iter().filter(|f| !unknowns(f).into_iter().any(settled)).flat_map(vanishing) {
        if special.contains(&(name, value.clone())) {
            continue;
        }
        let general: Vec<Vec<(char, Expr)>> = solved
            .found
            .iter()
            .filter_map(|one| {
                one.iter().map(|(other, root)| Some((*other, substitute(root, name, &value).ok()?))).collect()
            })
            .collect();
        // 1/(a − 1) already says that a is not 1.
        let defined = general.len() == solved.found.len() && !general.iter().flatten().any(|(_, root)| undefined(root));
        if cases.len() >= MAX_SPECIAL {
            if defined {
                special.push((name, value));
            }
            continue;
        }
        let Ok(node) = syntax::parse(&print::text(&value)) else { continue };
        let there: Vec<Node> = equations.iter().map(|equation| equation.with_letter(name, &node)).collect();
        // Letters that are gone may be any number.
        let there: Vec<Node> = there.iter().map(without_idle_letters).collect();
        let Ok(own) = system_for(&there, degrees, Some(&main)) else {
            if defined {
                special.push((name, value));
            }
            continue;
        };
        let mut new = own.found.is_empty();
        let nested = own.cases.into_iter().map(|case| (case.at, case.found));
        for (at, found) in own.found.into_iter().map(|one| (Vec::new(), one)).chain(nested) {
            if among_assignments(&found, &general) {
                continue;
            }
            new |= at.is_empty();
            let (found, more): (Vec<_>, Vec<_>) = found.into_iter().partition(|(name, _)| main.contains(name));
            let at = at.into_iter().chain(more).collect::<Vec<_>>();
            let Some(at) = joined_values(&(name, value.clone()), &at) else { continue };
            if !cases.iter().any(|case| case.at == at && case.found == found) {
                let place = |equation: &Node| {
                    at.iter().try_fold(equation.clone(), |equation, (name, value)| {
                        let value = syntax::parse(&print::text(value)).ok()?;
                        Some(equation.with_letter(*name, &value))
                    })
                };
                let Some(there) = equations.iter().map(place).collect::<Option<Vec<_>>>() else { continue };
                cases.push(Case { at, equations: there.iter().map(without_idle_letters).collect(), found });
            }
        }
        if defined && new {
            special.push((name, value));
        }
    }
    solved.special = special;
    solved.cases = cases;
    Ok(solved)
}

/// Sides that cancel to nothing hold letters that no longer matter.
fn without_idle_letters(equation: &Node) -> Node {
    let Node::Compare(left, _, right) = equation.ungrouped() else { return equation.clone() };
    let all = Equation { left, right: Some(right), v: '\0', degrees: false };
    let (Ok(rest), Ok(one)) = (all.difference(), syntax::parse("1")) else { return equation.clone() };
    let used = unknowns(&rest);
    equation
        .variables()
        .into_iter()
        .filter(|name| !used.contains(name))
        .fold(equation.clone(), |equation, name| equation.with_letter(name, &one))
}

/// Whether what `one` says is always part of what some of `others` say,
/// tried with numbers for the free letters.
fn among_assignments(one: &[(char, Expr)], others: &[Vec<(char, Expr)>]) -> bool {
    let within =
        |value: &Expr| one.iter().try_fold(value.clone(), |value, (name, known)| substitute(&value, *name, known)).ok();
    // What each of the others says a letter is, against what `one` says.
    let pairs: Vec<Option<Vec<(Expr, Expr)>>> = others
        .iter()
        .map(|other| other.iter().map(|(name, value)| Some((within(&Expr::Var(*name))?, within(value)?))).collect())
        .collect();
    let mut names: Vec<char> = one.iter().flat_map(|(_, value)| unknowns(value)).collect();
    names.extend(pairs.iter().flatten().flatten().flat_map(|(a, b)| [unknowns(a), unknowns(b)].concat()));
    names.sort_unstable();
    names.dedup();
    samples(&names).iter().filter(|at| one.iter().all(|(_, value)| placed(value, at).is_some())).take(12).all(|at| {
        pairs.iter().flatten().any(|pairs| {
            pairs.iter().all(|(a, b)| match (placed(a, at), placed(b, at)) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9 * a.abs().max(1.0),
                _ => false,
            })
        })
    })
}

/// What the values that solve a system ask of its free letters.
pub fn system_asks(equations: &[Node], found: &[(char, Expr)], degrees: bool) -> Result<Vec<(Vec<Condition>, Tried)>> {
    let sides = |equation: &'_ Node| match equation.ungrouped() {
        Node::Compare(left, _, right) => Some((left.clone(), right.clone())),
        _ => None,
    };
    let plain = |equation: &Node| {
        sides(equation)
            .is_none_or(|(left, right)| Equation { left: &left, right: Some(&right), v: '\0', degrees }.is_plain())
    };
    // The values that solve polynomials do so wherever they exist.
    if equations.iter().all(plain) {
        return Ok(Vec::new());
    }
    let mut all = Vec::new();
    for equation in equations {
        let names = equation.variables();
        let Some((v, value)) = found.iter().find(|(name, _)| names.contains(name)) else { continue };
        let mut equation = equation.clone();
        for (name, value) in found.iter().filter(|(name, _)| name != v) {
            let Ok(node) = syntax::parse(&print::text(value)) else { return Err(EvaluationError::NotSupported) };
            equation = equation.with_letter(*name, &node);
        }
        let Some((left, right)) = sides(&equation) else { continue };
        all.push(Equation { left: &left, right: Some(&right), v: *v, degrees }.asks_of_any(&exact(value.clone()))?);
    }
    Ok(all)
}

pub fn undefined(value: &Expr) -> bool {
    !value.has_unknowns() && real::estimate(value).is_nan()
}

/// Every combination of values that makes these expressions zero.
pub fn assignments(equations: Vec<Expr>, names: &[char]) -> Result<Vec<Vec<(char, Expr)>>> {
    let mut found = Vec::new();
    eliminate(equations, names, Vec::new(), &mut found, 0)?;
    let mut distinct: Vec<Vec<(char, Expr)>> = Vec::new();
    for mut assignment in found {
        assignment.sort_by_key(|(name, _)| *name);
        if !distinct.contains(&assignment) {
            distinct.push(assignment);
        }
    }
    Ok(distinct)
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
        if depth > 0 && !names.iter().any(|name| equation.has(*name)) {
            suppose(&equation);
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
        let (roots, supposed) = supposing(|| zeros(&left[index], name, 0));
        let Some(Zeros::At(roots)) = roots else { continue };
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
        // x·y = 0 is not only x = 0: what was taken as not zero may be so too.
        let tried = tried.and_then(|()| {
            supposed.into_iter().try_for_each(|factor| {
                if !names.iter().any(|name| factor.has(*name)) {
                    suppose(&factor);
                    return Ok(());
                }
                let mut all = left.clone();
                all.insert(0, factor);
                eliminate(all, names, known.clone(), &mut branch, depth + 1)
            })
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
