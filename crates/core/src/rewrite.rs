// SPDX-License-Identifier: GPL-3.0-only
//! Rewriting on request: partial fractions, completing the square, logarithms
//! and products of sines. The sum of waves, where no two sines multiply each
//! other, is also what proves an identity. Adapted from LMath's `transformar`.

use crate::EvaluationError;
use crate::algebra::*;
use crate::expr::{self, Expr, Trig, abs, add, int, mul, neg, pow, split_coefficient, trig};
use crate::num::{Nat, Rational};
use crate::poly::Poly;
use crate::syntax::{Constant, Node, preferred};

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_ROUNDS: usize = 40;
const MAX_TERMS: usize = 200;
/// The largest n in sin(nx) worth writing with sin(x).
const MAX_MULTIPLE: i64 = 12;

fn terms_of(value: &Expr) -> Vec<Expr> {
    if let Expr::Add(items) = value { items.clone() } else { vec![value.clone()] }
}

pub fn factors_of(value: &Expr) -> Vec<Expr> {
    if let Expr::Mul(items) = value { items.clone() } else { vec![value.clone()] }
}

fn whole_power(e: &Expr) -> Option<i64> {
    e.as_num().filter(|q| q.is_integer())?.to_i64()
}

// Sines and cosines

/// tan u as sin u/cos u.
pub fn without_tangents(value: &Expr) -> Result<Expr> {
    let value = map(value, &mut without_tangents)?;
    match &value {
        Expr::Trig(Trig::Tan, x) => div(trig(Trig::Sin, (**x).clone())?, trig(Trig::Cos, (**x).clone())?),
        _ => Ok(value),
    }
}

/// One sine or cosine with its angle written in a single way: sin(y − x) is
/// −sin(x − y). With `open`, a shift such as π/3 also leaves the angle.
fn wave(kind: Trig, angle: &Expr, open: bool) -> Result<Expr> {
    let found = trig(kind, expand(angle)?)?;
    let (c, rest) = split_coefficient(&found);
    let Expr::Trig(kind, angle) = &rest else { return Ok(found) };
    let Expr::Add(items) = &**angle else { return Ok(found) };
    if open {
        let (shift, moving): (Vec<Expr>, Vec<Expr>) =
            items.iter().cloned().partition(|item| split_coefficient(item).1 == Expr::Const(Constant::Pi));
        if !shift.is_empty() {
            let (shift, moving) = (add(shift)?, add(moving)?);
            let (s, c0) = (trig(Trig::Sin, shift.clone())?, trig(Trig::Cos, shift)?);
            if !matches!(s, Expr::Trig(..)) && !matches!(c0, Expr::Trig(..)) {
                let (sine, cosine) = (wave(Trig::Sin, &moving, open)?, wave(Trig::Cos, &moving, open)?);
                let sum = if *kind == Trig::Sin {
                    add(vec![mul(vec![sine, c0])?, mul(vec![cosine, s])?])?
                } else {
                    sub(mul(vec![cosine, c0])?, mul(vec![sine, s])?)?
                };
                return expand(&mul(vec![Expr::Num(c), sum])?);
            }
        }
    }
    if !split_coefficient(&items[0]).0.is_negative() {
        return Ok(found);
    }
    let turned = Expr::Trig(*kind, Box::new(neg((**angle).clone())?));
    let c = if *kind == Trig::Sin { c.neg() } else { c };
    mul(vec![Expr::Num(c), turned])
}

/// The value as a sum where every term has at most one sine or cosine above:
/// 2 sin x cos x is sin 2x. Two equal values made of them have the same sum.
pub fn waves(value: &Expr, open: bool) -> Result<Expr> {
    let mut value = expand(value)?;
    for _ in 0..MAX_ROUNDS {
        let mut changed = false;
        let mut total = Vec::new();
        for term in terms_of(&value) {
            let mut pair: Vec<(Trig, Expr)> = Vec::new();
            let mut rest = Vec::new();
            for factor in factors_of(&term) {
                let (base, mut left) = match &factor {
                    Expr::Pow(base, e) => match whole_power(e).filter(|n| *n > 0) {
                        Some(n) => ((**base).clone(), n),
                        None => (factor.clone(), 0),
                    },
                    _ => (factor.clone(), 1),
                };
                let Expr::Trig(kind @ (Trig::Sin | Trig::Cos), angle) = &base else {
                    rest.push(factor);
                    continue;
                };
                while left > 0 && pair.len() < 2 {
                    pair.push((*kind, (**angle).clone()));
                    left -= 1;
                }
                if left > 0 {
                    rest.push(pow(base, int(left))?);
                }
            }
            let new = match &pair[..] {
                [] => term.clone(),
                [(kind, angle)] => {
                    rest.push(wave(*kind, angle, open)?);
                    expand(&mul(rest)?)?
                }
                [(first, a), (second, b), ..] => {
                    let (apart, both) = (sub(a.clone(), b.clone())?, add(vec![a.clone(), b.clone()])?);
                    let kind = if first == second { Trig::Cos } else { Trig::Sin };
                    let (apart, both) = (wave(kind, &apart, open)?, wave(kind, &both, open)?);
                    let sum = match (first, second) {
                        (Trig::Sin, Trig::Sin) => sub(apart, both)?,
                        (Trig::Cos, Trig::Cos) | (Trig::Sin, _) => add(vec![apart, both])?,
                        _ => sub(both, apart)?,
                    };
                    rest.push(mul(vec![half(), sum])?);
                    expand(&mul(rest)?)?
                }
            };
            changed |= new != term;
            total.push(new);
        }
        value = add(total)?;
        if terms_of(&value).len() > MAX_TERMS {
            return Err(EvaluationError::ResourceLimit);
        }
        if !changed {
            return Ok(value);
        }
    }
    Err(EvaluationError::ResourceLimit)
}

/// How many sines, cosines and tangents a value multiplies or adds.
pub fn count_waves(value: &Expr) -> i64 {
    match value {
        Expr::Trig(..) => 1,
        Expr::Pow(base, e) => count_waves(base) * whole_power(e).map_or(1, i64::abs) + count_waves(e),
        other => other.children().into_iter().map(count_waves).sum(),
    }
}

/// The value with its products of sines and cosines as one wave, if that is less to read.
pub fn fewer_waves(value: &Expr) -> Option<Expr> {
    let before = count_waves(value);
    if !(2..=12).contains(&before) {
        return None;
    }
    let found = waves(value, false).ok()?;
    (count_waves(&found) < before).then_some(found)
}

/// (sin u, cos u) with the sums and whole multiples inside `u` opened, or
/// (tan u, 1) by the same rules, where only the quotient matters.
fn opened(u: &Expr, plain: &dyn Fn(&Expr) -> Result<(Expr, Expr)>) -> Result<(Expr, Expr)> {
    let joined = |(s1, c1): (Expr, Expr), (s2, c2): (Expr, Expr)| -> Result<(Expr, Expr)> {
        let sine = add(vec![mul(vec![s1.clone(), c2.clone()])?, mul(vec![c1.clone(), s2.clone()])?])?;
        let cosine = sub(mul(vec![c1, c2])?, mul(vec![s1, s2])?)?;
        Ok((expand(&sine)?, expand(&cosine)?))
    };
    if let Expr::Add(items) = u {
        let mut total = opened(&items[0], plain)?;
        for item in &items[1..] {
            total = joined(total, opened(item, plain)?)?;
        }
        return Ok(total);
    }
    let (c, rest) = split_coefficient(u);
    let times = c.numerator().to_u64().and_then(|n| i64::try_from(n).ok()).filter(|n| (2..=MAX_MULTIPLE).contains(n));
    let (Some(times), true) = (times, u.has_unknowns()) else { return plain(u) };
    let single = c.div(&Rational::from_i64(times)).ok_or(EvaluationError::Undefined)?;
    let one = plain(&mul(vec![Expr::Num(single), rest])?)?;
    let mut total = one.clone();
    for _ in 1..times {
        total = joined(total, one.clone())?;
    }
    Ok(total)
}

/// Even powers of one of them written with the other.
fn with_only(value: &Expr, kept: Trig) -> Result<Expr> {
    let gone = if kept == Trig::Sin { Trig::Cos } else { Trig::Sin };
    let changed = map(value, &mut |part| with_only(part, kept))?;
    let Expr::Pow(base, e) = &changed else { return expand(&changed) };
    let (Expr::Trig(kind, x), Some(n @ 2..)) = (&**base, whole_power(e)) else { return Ok(changed) };
    if *kind != gone {
        return Ok(changed);
    }
    let square = sub(int(1), pow(Expr::Trig(kept, x.clone()), int(2))?)?;
    let odd = if n % 2 == 1 { (**base).clone() } else { int(1) };
    expand(&mul(vec![pow(square, int(n / 2))?, odd])?)
}

/// sin(x + y) and cos 3x with the sines and cosines of x and y.
pub fn open_angles(value: &Expr) -> Result<Expr> {
    let value = map(value, &mut open_angles)?;
    let Expr::Trig(kind, u) = &value else { return Ok(value) };
    if *kind == Trig::Tan {
        let (top, bottom) = opened(u, &|u| Ok((trig(Trig::Tan, u.clone())?, int(1))))?;
        return div(top, bottom);
    }
    let (s, c) = opened(u, &|u| Ok((trig(Trig::Sin, u.clone())?, trig(Trig::Cos, u.clone())?)))?;
    let form = if *kind == Trig::Sin { s } else { c };
    let others = [with_only(&form, Trig::Sin)?, with_only(&form, Trig::Cos)?];
    Ok(std::iter::once(form).chain(others).min_by_key(cost).expect("a form"))
}

/// Two waves as a product, or a sine and a cosine of the same angle as one:
/// sin 5x + sin 3x = 2 sin 4x cos x, sin x + cos x = √2 sin(x + π/4).
pub fn product_of_waves(value: &Expr) -> Result<Option<Expr>> {
    let Expr::Add(items) = value else { return Ok(None) };
    let [x, y] = &items[..] else { return Ok(None) };
    let split = |term: &Expr| -> Option<(Expr, Trig, Expr)> {
        let (waves, rest): (Vec<Expr>, Vec<Expr>) =
            factors_of(term).into_iter().partition(|f| matches!(f, Expr::Trig(Trig::Sin | Trig::Cos, _)));
        let [Expr::Trig(kind, angle)] = &waves[..] else { return None };
        Some((mul(rest).ok()?, *kind, (**angle).clone()))
    };
    let (Some((p, first, a)), Some((q, second, b))) = (split(x), split(y)) else { return Ok(None) };
    if first != second && a != b {
        // cos u is sin(u + π/2)
        let quarter = mul(vec![half(), pi()])?;
        let (a, b) = if first == Trig::Sin { (a, add(vec![b, quarter])?) } else { (add(vec![a, quarter])?, b) };
        return product_of_two(p, Trig::Sin, a, b, q);
    }
    if first != second {
        if p.has_unknowns() || q.has_unknowns() {
            return Ok(None);
        }
        let (p, q) = if first == Trig::Sin { (p, q) } else { (q, p) };
        let size = sqrt(add(vec![pow(p.clone(), int(2))?, pow(q.clone(), int(2))?])?)?;
        let shift = expr::arc(expr::Arc::Tan, div(q, p.clone())?)?;
        let size = if crate::eval::sign(&p)? == Some(std::cmp::Ordering::Less) { neg(size)? } else { size };
        return Ok(Some(mul(vec![size, trig(Trig::Sin, add(vec![a, shift])?)?])?));
    }
    product_of_two(p, first, a, b, q)
}

/// p·f(a) + q·f(b) when p = ±q.
fn product_of_two(p: Expr, kind: Trig, a: Expr, b: Expr, q: Expr) -> Result<Option<Expr>> {
    let same = p == q;
    if !same && p != neg(q)? {
        return Ok(None);
    }
    let middle = expand(&mul(vec![half(), add(vec![a.clone(), b.clone()])?])?)?;
    let apart = expand(&mul(vec![half(), sub(a, b)?])?)?;
    let twice = mul(vec![int(2), p])?;
    let (c, f, g) = match (kind, same) {
        (Trig::Sin, true) => (twice, Trig::Sin, Trig::Cos),
        (Trig::Sin, false) => (twice, Trig::Cos, Trig::Sin),
        (_, true) => (twice, Trig::Cos, Trig::Cos),
        _ => (neg(twice)?, Trig::Sin, Trig::Sin),
    };
    Ok(Some(mul(vec![c, wave(f, &middle, false)?, wave(g, &apart, false)?])?))
}

// Fractions

/// A sum of squares or fractions that `add` would open or join.
fn sum_as_written(mut terms: Vec<Expr>) -> Expr {
    terms.retain(|term| !term.is_zero());
    if terms.len() == 1 { terms.remove(0) } else { Expr::Add(terms) }
}

fn raised(base: &Expr, k: i64) -> Expr {
    if k == 1 { base.clone() } else { Expr::Pow(Box::new(base.clone()), Box::new(int(k))) }
}

/// top/(b·below) for a numerator top/b.
fn over(top: &Expr, below: &Expr) -> Expr {
    let (above, under) = together(top).unwrap_or_else(|_| (top.clone(), int(1)));
    // −(4x + 1) rather than −4x − 1
    let negative = |term: &Expr| split_coefficient(term).0.is_negative();
    let (c, rest) = match &above {
        Expr::Add(terms) if terms.iter().all(negative) => {
            (Rational::from_i64(-1), neg(above.clone()).unwrap_or_else(|_| above.clone()))
        }
        _ => split_coefficient(&above),
    };
    let (d, letters) = split_coefficient(&under);
    let mut items = vec![Expr::Num(c.div(&d).expect("a denominator")), rest];
    let mut inverse = |value: Expr| match value {
        Expr::Pow(base, e) if e.as_num().is_some() => {
            items.push(Expr::Pow(base, Box::new(Expr::Num(e.as_num().expect("a power").neg()))));
        }
        value => items.push(Expr::Pow(Box::new(value), Box::new(int(-1)))),
    };
    let letters = factored(&letters).unwrap_or(letters);
    factors_of(&letters).into_iter().filter(|item| *item != int(1)).for_each(&mut inverse);
    inverse(below.clone());
    items.retain(|item| *item != int(1));
    if items.len() == 1 { items.remove(0) } else { Expr::Mul(items) }
}

/// A quotient split over the powers of the factors below.
pub struct Apart {
    pub whole: Expr,
    /// Numerator, factor and its power.
    pub parts: Vec<(Expr, Expr, i64)>,
}

impl Apart {
    pub fn sum(&self) -> Result<Expr> {
        let mut terms = vec![self.whole.clone()];
        for (top, factor, k) in &self.parts {
            terms.push(over(top, &raised(factor, *k)));
        }
        Ok(sum_as_written(terms))
    }
}

/// The inverse of `a` modulo `m`, which share no factor.
fn inverse_modulo(a: &Poly, m: &Poly) -> Option<Poly> {
    let (mut r, mut s) = (m.clone(), a.divmod(m).1);
    let (mut x, mut y) = (Poly::constant(Rational::zero()), Poly::constant(Rational::one()));
    while s.degree() > 0 {
        let (q, rest) = r.divmod(&s);
        (r, s) = (s, rest);
        let next = x.sub(&q.mul(&y));
        (x, y) = (y, next);
    }
    Some(y.scale(&s.coefficient(0).recip()?).divmod(m).1)
}

/// The factors of the denominators as they were typed: x − a and x − b.
pub fn written_below(node: &Node, degrees: bool) -> Vec<Expr> {
    fn factors(node: &Node, degrees: bool, found: &mut Vec<Expr>) {
        match node.ungrouped() {
            Node::Multiply(a, b, _) => {
                factors(a, degrees, found);
                factors(b, degrees, found);
            }
            Node::Power(a, _) | Node::Negate(a) => factors(a, degrees, found),
            other => found.extend(expr::lower(other, degrees)),
        }
    }
    let mut found = Vec::new();
    if let Node::Divide(top, bottom, _) = node.ungrouped() {
        factors(bottom, degrees, &mut found);
        found.extend(written_below(top, degrees));
    }
    found
}

pub fn apart(value: &Expr, v: char, typed: &[Expr]) -> Result<Option<Apart>> {
    let Some((top, bottom)) = fraction(value, v) else { return apart_with_letters(value, v, typed) };
    let unknown = Expr::Var(v);
    let (whole, rest) = top.divmod(&bottom);
    let mut parts = Vec::new();
    for (factor, k) in bottom.factor().1 {
        let raised = factor.pow(k);
        let cofactor = bottom.exact_div(&raised).ok_or(EvaluationError::NotSupported)?;
        let inverse = inverse_modulo(&cofactor, &raised).ok_or(EvaluationError::NotSupported)?;
        let mut above = rest.mul(&inverse).divmod(&raised).1;
        let mut found = Vec::new();
        for j in (1..=k).rev() {
            let (next, digit) = above.divmod(&factor);
            if !digit.is_zero() {
                found.push((from_poly(&digit, &unknown)?, from_poly(&factor, &unknown)?, j as i64));
            }
            above = next;
        }
        parts.extend(found.into_iter().rev());
    }
    if parts.len() + usize::from(!whole.is_zero()) < 2 {
        return Ok(None);
    }
    Ok(Some(Apart { whole: from_poly(&whole, &unknown)?, parts }))
}

/// The lines whose product, but for a number, is the polynomial: those typed
/// that divide it, and the two of a quadratic whose discriminant is a square.
fn lines_of(p: &[Expr], v: char, typed: &[Expr]) -> Result<Option<Vec<(Expr, i64)>>> {
    let mut rest = p.to_vec();
    let mut lines: Vec<(Expr, i64)> = Vec::new();
    let mut roots: Vec<(Expr, Expr)> = Vec::new();
    for line in typed {
        if let Some((slope, start)) = linear(line, v) {
            roots.push((line.clone(), simplified(&div(neg(start)?, slope)?)));
        }
    }
    let mut divided = |rest: &mut Vec<Expr>, line: &Expr, root: &Expr| -> Result<bool> {
        // Horner: the last value is the remainder.
        let mut values: Vec<Expr> = Vec::new();
        for c in rest.iter().rev() {
            let next = match values.last() {
                Some(last) => add(vec![mul(vec![last.clone(), root.clone()])?, c.clone()])?,
                None => c.clone(),
            };
            values.push(simplified(&expand(&next)?));
        }
        let exact = values.pop().is_some_and(|left| left.is_zero());
        if exact {
            values.reverse();
            *rest = values;
            match lines.iter_mut().find(|(other, _)| other == line) {
                Some((_, times)) => *times += 1,
                None => lines.push((line.clone(), 1)),
            }
        }
        Ok(exact)
    };
    for (line, root) in &roots {
        while rest.len() > 1 && divided(&mut rest, line, root)? {}
    }
    let mut found = Vec::new();
    if let [c, b, a] = &rest[..] {
        let discriminant = sub(mul(vec![b.clone(), b.clone()])?, mul(vec![int(4), a.clone(), c.clone()])?)?;
        let Some(root) = crate::multi::signless_root(&expand(&discriminant)?) else { return Ok(None) };
        for root in [root.clone(), neg(root)?] {
            found.push(simplified(&div(sub(root, b.clone())?, mul(vec![int(2), a.clone()])?)?));
        }
    } else if let [b, a] = &rest[..] {
        found.push(simplified(&div(neg(b.clone())?, a.clone())?));
    }
    for root in found {
        divided(&mut rest, &sub(Expr::Var(v), root.clone())?, &root)?;
    }
    Ok((rest.len() == 1).then_some(lines))
}

/// 1/((x − a)(x − b)): each numerator is what is left at the zero of its factor.
fn apart_with_letters(value: &Expr, v: char, typed: &[Expr]) -> Result<Option<Apart>> {
    let (top, bottom) = together(value)?;
    let (Some(above), Some(below)) = (coefficients(&top, v), coefficients(&bottom, v)) else { return Ok(None) };
    let x = Expr::Var(v);
    let (mut rest, mut whole) = (above, Vec::new());
    while rest.len() >= below.len() {
        let power = rest.len() - below.len();
        let digit = simplified(&div(rest[rest.len() - 1].clone(), below[below.len() - 1].clone())?);
        for (i, c) in below.iter().enumerate() {
            let taken = mul(vec![digit.clone(), c.clone()])?;
            rest[power + i] = simplified(&expand(&sub(rest[power + i].clone(), taken)?)?);
        }
        rest.pop();
        whole.push(mul(vec![digit, pow(x.clone(), int(power as i64))?])?);
    }
    let whole = add(whole)?;
    let rest = rest.into_iter().enumerate().map(|(i, c)| mul(vec![c, pow(x.clone(), int(i as i64))?]));
    let top = add(rest.collect::<Result<_>>()?)?;
    let Some(lines) = lines_of(&below, v, typed)? else { return Ok(None) };
    if whole.is_zero() && lines.len() < 2 && lines[0].1 < 2 {
        return Ok(None);
    }
    let mut parts = Vec::new();
    for (line, k) in &lines {
        let (slope, start) = linear(line, v).ok_or(EvaluationError::NotSupported)?;
        let place = simplified(&div(neg(start)?, slope.clone())?);
        let others: Vec<Expr> = lines
            .iter()
            .filter(|(other, _)| other != line)
            .map(|(other, k)| pow(other.clone(), int(-k)))
            .collect::<Result<_>>()?;
        // What multiplies the product of the factors to give the denominator.
        let lead = lines
            .iter()
            .map(|(other, k)| pow(linear(other, v).expect("a line").0, int(*k)))
            .collect::<Result<Vec<_>>>()?;
        let scale = div(mul(lead)?, below[below.len() - 1].clone())?;
        let mut f = mul(std::iter::once(top.clone()).chain(others).chain([scale]).collect())?;
        let mut divisor = int(1);
        for j in 0..*k {
            if j > 0 {
                f = crate::calculus::derivative(&f, v)?;
                divisor = mul(vec![divisor, int(j), slope.clone()])?;
            }
            let digit = simplified(&div(substitute(&f, v, &place)?, divisor.clone())?);
            if !digit.is_zero() {
                parts.push((digit, line.clone(), k - j));
            }
        }
    }
    Ok(Some(Apart { whole, parts }))
}

/// A sum over one denominator, without what both parts share.
pub fn one_fraction(value: &Expr) -> Result<Expr> {
    let (top, bottom) = together(value)?;
    let found = simplified(&div(top, bottom)?);
    if !matches!(found, Expr::Add(_)) {
        return Ok(found);
    }
    let (top, bottom) = together(&found)?;
    Ok(if bottom == int(1) { found } else { Expr::Mul(vec![top, pow(bottom, int(-1))?]) })
}

// Squares

/// What completing the square takes out of each letter: a, its letter and h in a(x + h)².
pub struct Squares {
    pub squares: Vec<(Expr, char, Expr)>,
    pub rest: Expr,
}

impl Squares {
    pub fn sum(&self) -> Result<Expr> {
        let mut terms = vec![self.rest.clone()];
        for (a, name, h) in &self.squares {
            let square = raised(&add(vec![Expr::Var(*name), h.clone()])?, 2);
            let mut items = factors_of(a);
            items.retain(|item| *item != int(1));
            items.push(square);
            terms.push(if items.len() == 1 { items.remove(0) } else { Expr::Mul(items) });
        }
        Ok(sum_as_written(terms))
    }
}

pub fn squares(value: &Expr) -> Result<Squares> {
    let value = expand(value)?;
    let quadratic = |name: &char| coefficients(&value, *name).filter(|c| c.len() == 3);
    let names: Vec<char> = unknowns(&value).into_iter().filter(|name| quadratic(name).is_some()).collect();
    // In x² + y² − 4x every letter has its square; in ax² + bx + c only x does.
    let fixed = |name: &char| quadratic(name).is_some_and(|c| c[1..].iter().all(|c| !c.has_unknowns()));
    let chosen: Vec<char> =
        if names.iter().any(fixed) { names.into_iter().filter(fixed).collect() } else { vec![preferred(&names)] };
    let mut rest = value.clone();
    let mut found = Vec::new();
    for name in chosen {
        let c = coefficients(&rest, name).filter(|c| c.len() == 3).ok_or(EvaluationError::NotSupported)?;
        let h = simplified(&div(c[1].clone(), mul(vec![int(2), c[2].clone()])?)?);
        rest = sub(c[0].clone(), mul(vec![c[2].clone(), pow(h.clone(), int(2))?])?)?;
        found.push((c[2].clone(), name, h));
    }
    if found.is_empty() {
        return Err(EvaluationError::NotSupported);
    }
    let rest = if rest.has_unknowns() { one_fraction(&rest)? } else { rest };
    Ok(Squares { squares: found, rest })
}

// Logarithms

fn logarithm(base: Option<&Expr>, x: Expr) -> Result<Expr> {
    match base {
        None => expr::ln(x),
        Some(base) => expr::log(base.clone(), x),
    }
}

/// ln(x²y) as 2 ln|x| + ln|y|, and ln 12 as 2 ln 2 + ln 3.
pub fn split_logarithms(value: &Expr) -> Result<Expr> {
    let value = map(value, &mut split_logarithms)?;
    let (base, inside) = match &value {
        Expr::Ln(x) => (None, &**x),
        Expr::Log(base, x) => (Some(&**base), &**x),
        _ => return Ok(value),
    };
    let mut number = Rational::one();
    let mut items: Vec<(Expr, Expr)> = Vec::new();
    for item in factors_of(&factored(inside)?).iter().flat_map(factors_of) {
        match item {
            Expr::Num(q) => number = number.mul(&q),
            Expr::Pow(base, e) => items.push((*base, *e)),
            other => items.push((other, int(1))),
        }
    }
    // √x already asks for x ≥ 0, and an even power never tells the sign.
    let odd = |e: &Expr| e.as_num().is_some_and(|q| q.is_integer() && !q.numerator().is_even());
    let even = |e: &Expr| e.as_num().is_some_and(|q| q.is_integer() && q.numerator().is_even());
    let open: Vec<usize> = (0..items.len())
        .filter(|i| odd(&items[*i].1) && !expr::known_positive(&items[*i].0) && !expr::never_negative(&items[*i].0))
        .collect();
    let mut total = Vec::new();
    for (i, (inner, e)) in items.iter().enumerate() {
        let inner = if even(e) && !expr::known_positive(inner) || open.contains(&i) && open.len() > 1 {
            abs(inner.clone())?
        } else if open.contains(&i) && number.is_negative() {
            neg(inner.clone())?
        } else {
            inner.clone()
        };
        total.push(mul(vec![e.clone(), logarithm(base, inner)?])?);
    }
    if !number.abs().is_one() {
        total.push(logarithm(base, Expr::Num(number.abs()))?);
    }
    add(total)
}

/// 2 ln x − ln(x + 1) as ln(x²/(x + 1)).
pub fn join_logarithms(value: &Expr) -> Result<Expr> {
    let value = if matches!(value, Expr::Add(_)) { value.clone() } else { map(value, &mut join_logarithms)? };
    let mut rest = Vec::new();
    // By base: the coefficients and what is inside.
    type Terms = Vec<(Rational, Expr)>;
    let mut groups: Vec<(Option<Expr>, Terms)> = Vec::new();
    for term in terms_of(&value) {
        let (c, inner) = split_coefficient(&term);
        let (base, x) = match inner {
            Expr::Ln(x) => (None, *x),
            Expr::Log(base, x) => (Some(*base), *x),
            _ => {
                rest.push(term);
                continue;
            }
        };
        match groups.iter_mut().find(|(other, _)| *other == base) {
            Some((_, items)) => items.push((c, x)),
            None => groups.push((base, vec![(c, x)])),
        }
    }
    let joined = !groups.is_empty();
    for (base, items) in groups {
        let below = items.iter().fold(Nat::one(), |acc, (c, _)| {
            let shared = acc.gcd(c.denominator());
            acc.mul(&c.denominator().divmod(&shared).0)
        });
        let scale = Rational::integer(false, below);
        let powers = items.into_iter().map(|(c, x)| pow(x, Expr::Num(c.mul(&scale)))).collect::<Result<_>>()?;
        let inside = Box::new(simplified(&mul(powers)?));
        let whole = match base {
            None => Expr::Ln(inside),
            Some(base) => Expr::Log(Box::new(base), inside),
        };
        rest.push(div(whole, Expr::Num(scale))?);
    }
    if joined { add(rest) } else { Ok(value) }
}
