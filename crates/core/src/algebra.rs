// SPDX-License-Identifier: GPL-3.0-only
//! Rewriting expressions with unknowns: substitution, rational functions,
//! expansion, factorisation and the choice of the shortest equivalent form.
//! Adapted from LMath's `simbolico` and `factorizacionRacional`.

use crate::EvaluationError;
use crate::expr::{self, Expr, add, int, mul, neg, pow, split_coefficient};
use crate::num::{Nat, Rational};
use crate::poly::{MAX_DEGREE, Poly};
use crate::print;
use crate::syntax::Constant;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_EXPANDED_TERMS: usize = 300;

pub fn sub(a: Expr, b: Expr) -> Result<Expr> {
    add(vec![a, neg(b)?])
}

pub fn div(a: Expr, b: Expr) -> Result<Expr> {
    if b.is_zero() {
        return Err(if a.is_zero() { EvaluationError::Indeterminate } else { EvaluationError::Undefined });
    }
    mul(vec![a, pow(b, int(-1))?])
}

pub fn half() -> Expr {
    Expr::Num(Rational::fraction(1, 2))
}

pub fn pi() -> Expr {
    Expr::Const(Constant::Pi)
}

pub fn exp(x: Expr) -> Result<Expr> {
    pow(Expr::Const(Constant::E), x)
}

pub fn sqrt(x: Expr) -> Result<Expr> {
    pow(x, half())
}

/// An unknown that no input can name, for substitutions.
pub fn hidden(depth: usize) -> char {
    char::from_u32(0xE000 + depth as u32).expect("private use area")
}

/// Rebuilds an expression from transformed children.
pub fn map(value: &Expr, change: &mut dyn FnMut(&Expr) -> Result<Expr>) -> Result<Expr> {
    match value {
        Expr::Num(_) | Expr::Const(_) | Expr::Var(_) => Ok(value.clone()),
        Expr::Add(items) => add(items.iter().map(change).collect::<Result<_>>()?),
        Expr::Mul(items) => mul(items.iter().map(change).collect::<Result<_>>()?),
        Expr::Pow(a, b) => pow(change(a)?, change(b)?),
        Expr::Trig(f, a) => expr::trig(*f, change(a)?),
        Expr::Arc(f, a) => expr::arc(*f, change(a)?),
        Expr::Ln(a) => expr::ln(change(a)?),
        Expr::Log(a, b) => expr::log(change(a)?, change(b)?),
        Expr::Abs(a) => expr::abs(change(a)?),
    }
}

/// Every occurrence of `part` becomes `with`.
pub fn replace(value: &Expr, part: &Expr, with: &Expr) -> Result<Expr> {
    if value == part {
        return Ok(with.clone());
    }
    if !value.contains(part) {
        return Ok(value.clone());
    }
    map(value, &mut |child| replace(child, part, with))
}

pub fn substitute(value: &Expr, name: char, with: &Expr) -> Result<Expr> {
    replace(value, &Expr::Var(name), with)
}

/// Replaces a kernel and its powers: with u = eˣ, e²ˣ becomes u².
pub fn replace_kernel(value: &Expr, kernel: &Expr, with: &Expr) -> Result<Expr> {
    if value == kernel {
        return Ok(with.clone());
    }
    if let (Expr::Pow(base, exponent), Expr::Pow(b, e)) = (value, kernel) {
        if base == b {
            if let Some(ratio) = ratio(exponent, e) {
                if ratio.is_integer() {
                    return pow(with.clone(), Expr::Num(ratio));
                }
            }
        }
    }
    map(value, &mut |child| replace_kernel(child, kernel, with))
}

/// `a/b` when it is a rational number.
pub fn ratio(a: &Expr, b: &Expr) -> Option<Rational> {
    let quotient = |a: &Expr, b: &Expr| {
        let ((p, x), (q, y)) = (split_coefficient(a), split_coefficient(b));
        if x == y { p.div(&q) } else { None }
    };
    match (a, b) {
        (Expr::Add(x), Expr::Add(y)) if x.len() == y.len() => {
            let first = quotient(&x[0], &y[0])?;
            x.iter().zip(y).all(|(p, q)| quotient(p, q).as_ref() == Some(&first)).then_some(first)
        }
        _ => quotient(a, b),
    }
}

/// All distinct subexpressions that contain the unknown, smallest first.
pub fn parts(value: &Expr, v: char) -> Vec<Expr> {
    fn walk(value: &Expr, v: char, found: &mut Vec<Expr>) {
        if !value.has(v) {
            return;
        }
        for child in value.children() {
            walk(child, v, found);
        }
        if !found.contains(value) {
            found.push(value.clone());
        }
    }
    let mut found = Vec::new();
    walk(value, v, &mut found);
    found.sort_by_key(Expr::size);
    found
}

/// The value as a reduced quotient of polynomials in `v` over ℚ.
pub fn fraction(value: &Expr, v: char) -> Option<(Poly, Poly)> {
    let one = || Poly::constant(Rational::one());
    let reduce = |top: Poly, bottom: Poly| {
        if top.degree() > MAX_DEGREE || bottom.degree() > MAX_DEGREE || bottom.is_zero() {
            return None;
        }
        if bottom.degree() == 0 {
            return Some((top.scale(&bottom.lead().recip()?), one()));
        }
        let common = top.gcd(&bottom);
        let (top, bottom) = (top.divmod(&common).0, bottom.divmod(&common).0);
        let inverse = bottom.lead().recip()?;
        Some((top.scale(&inverse), bottom.scale(&inverse)))
    };
    match value {
        Expr::Num(q) => Some((Poly::constant(q.clone()), one())),
        Expr::Var(name) if *name == v => Some((Poly::unknown(), one())),
        Expr::Add(items) => {
            let mut total = (Poly::constant(Rational::zero()), one());
            for item in items {
                let (top, bottom) = fraction(item, v)?;
                total = reduce(total.0.mul(&bottom).add(&top.mul(&total.1)), total.1.mul(&bottom))?;
            }
            Some(total)
        }
        Expr::Mul(items) => {
            let mut total = (one(), one());
            for item in items {
                let (top, bottom) = fraction(item, v)?;
                total = reduce(total.0.mul(&top), total.1.mul(&bottom))?;
            }
            Some(total)
        }
        Expr::Pow(base, exponent) => {
            let n = exponent.as_num()?.to_i64()?;
            let (top, bottom) = fraction(base, v)?;
            let size = n.unsigned_abs() as usize;
            if size.saturating_mul(top.degree().max(bottom.degree()).max(1)) > MAX_DEGREE {
                return None;
            }
            let (top, bottom) = (top.pow(size), bottom.pow(size));
            if n < 0 { reduce(bottom, top) } else { Some((top, bottom)) }
        }
        _ => None,
    }
}

pub fn polynomial(value: &Expr, v: char) -> Option<Poly> {
    let (top, bottom) = fraction(value, v)?;
    (bottom.degree() == 0).then_some(top)
}

pub fn from_poly(p: &Poly, unknown: &Expr) -> Result<Expr> {
    let terms = p
        .coefficients()
        .iter()
        .enumerate()
        .map(|(power, c)| mul(vec![Expr::Num(c.clone()), pow_or_one(unknown.clone(), power)?]));
    add(terms.collect::<Result<_>>()?)
}

fn pow_or_one(base: Expr, power: usize) -> Result<Expr> {
    if power == 0 { Ok(int(1)) } else { pow(base, int(power as i64)) }
}

/// Coefficients in `v`, from the constant term up, each free of `v`.
pub fn coefficients(value: &Expr, v: char) -> Option<Vec<Expr>> {
    let product = |a: &[Expr], b: &[Expr]| -> Option<Vec<Expr>> {
        let mut out = vec![int(0); a.len() + b.len() - 1];
        if out.len() > MAX_DEGREE {
            return None;
        }
        for (i, x) in a.iter().enumerate() {
            for (j, y) in b.iter().enumerate() {
                out[i + j] = add(vec![out[i + j].clone(), mul(vec![x.clone(), y.clone()]).ok()?]).ok()?;
            }
        }
        Some(out)
    };
    if !value.has(v) {
        return Some(vec![value.clone()]);
    }
    let mut found = match value {
        Expr::Var(_) => vec![int(0), int(1)],
        Expr::Add(items) => {
            let mut total: Vec<Expr> = Vec::new();
            for item in items {
                for (power, c) in coefficients(item, v)?.into_iter().enumerate() {
                    if power == total.len() {
                        total.push(int(0));
                    }
                    total[power] = add(vec![total[power].clone(), c]).ok()?;
                }
            }
            total
        }
        Expr::Mul(items) => {
            let mut total = vec![int(1)];
            for item in items {
                total = product(&total, &coefficients(item, v)?)?;
            }
            total
        }
        Expr::Pow(base, exponent) => {
            let n = exponent.as_num()?.to_i64().filter(|n| (1..=MAX_DEGREE as i64).contains(n))?;
            let base = coefficients(base, v)?;
            let mut total = vec![int(1)];
            for _ in 0..n {
                total = product(&total, &base)?;
            }
            total
        }
        _ => return None,
    };
    while found.len() > 1 && found.last().is_some_and(Expr::is_zero) {
        found.pop();
    }
    Some(found)
}

/// `(a, b)` with `value = a·v + b` and `a ≠ 0`.
pub fn linear(value: &Expr, v: char) -> Option<(Expr, Expr)> {
    let mut found = coefficients(value, v)?;
    if found.len() != 2 {
        return None;
    }
    let slope = found.pop()?;
    Some((slope, found.pop()?))
}

/// Numerator and denominator of a sum put over one denominator.
pub fn together(value: &Expr) -> Result<(Expr, Expr)> {
    match value {
        Expr::Mul(items) => {
            let (mut top, mut bottom) = (Vec::new(), Vec::new());
            for item in items {
                let (a, b) = together(item)?;
                top.push(a);
                bottom.push(b);
            }
            Ok((mul(top)?, mul(bottom)?))
        }
        Expr::Pow(base, exponent) => match exponent.as_num() {
            Some(q) if q.is_integer() => {
                let (a, b) = together(base)?;
                let size = Expr::Num(q.abs());
                let (a, b) = (pow(a, size.clone())?, pow(b, size)?);
                Ok(if q.is_negative() { (b, a) } else { (a, b) })
            }
            Some(q) if q.is_negative() => Ok((int(1), pow((**base).clone(), Expr::Num(q.neg()))?)),
            _ => Ok((value.clone(), int(1))),
        },
        Expr::Num(q) if !q.is_integer() => Ok((
            Expr::Num(Rational::integer(q.is_negative(), q.numerator().clone())),
            Expr::Num(Rational::integer(false, q.denominator().clone())),
        )),
        Expr::Add(items) => {
            let pairs = items.iter().map(together).collect::<Result<Vec<_>>>()?;
            let mut common = int(1);
            for (_, bottom) in &pairs {
                // Only what the denominator does not have yet joins it.
                let missing = together_denominator(&div(bottom.clone(), common.clone())?)?.0;
                common = mul(vec![common, missing])?;
            }
            let mut tops = Vec::new();
            for (top, bottom) in pairs {
                tops.push(expand(&mul(vec![top, div(common.clone(), bottom)?])?)?);
            }
            Ok((add(tops)?, common))
        }
        _ => Ok((value.clone(), int(1))),
    }
}

/// Splits the factors of a product by the sign of their exponents.
pub fn together_denominator(value: &Expr) -> Result<(Expr, Expr)> {
    let items = match value {
        Expr::Mul(items) => items.clone(),
        other => vec![other.clone()],
    };
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for item in items {
        match &item {
            Expr::Num(q) => {
                top.push(Expr::Num(Rational::integer(q.is_negative(), q.numerator().clone())));
                bottom.push(Expr::Num(Rational::integer(false, q.denominator().clone())));
            }
            Expr::Pow(_, e) if split_coefficient(e).0.is_negative() => bottom.push(pow(item, int(-1))?),
            _ => top.push(item),
        }
    }
    Ok((mul(top)?, mul(bottom)?))
}

/// Products and whole powers of sums written out term by term.
pub fn expand(value: &Expr) -> Result<Expr> {
    let terms = |value: Expr| match value {
        Expr::Add(items) => items,
        other => vec![other],
    };
    let times = |a: Vec<Expr>, b: &[Expr]| -> Result<Vec<Expr>> {
        if a.len() * b.len() > MAX_EXPANDED_TERMS * 4 {
            return Err(EvaluationError::ResourceLimit);
        }
        let mut out = Vec::with_capacity(a.len() * b.len());
        for x in &a {
            for y in b {
                out.push(mul(vec![x.clone(), y.clone()])?);
            }
        }
        let gathered = terms(add(out)?);
        if gathered.len() > MAX_EXPANDED_TERMS { Err(EvaluationError::ResourceLimit) } else { Ok(gathered) }
    };
    let value = map(value, &mut expand)?;
    match &value {
        Expr::Mul(items) if items.iter().any(|i| matches!(i, Expr::Add(_))) => {
            let mut total = vec![int(1)];
            for item in items {
                total = times(total, &terms(item.clone()))?;
            }
            add(total)
        }
        Expr::Pow(base, exponent) => match (&**base, exponent.as_num().and_then(Rational::to_i64)) {
            (Expr::Add(items), Some(n @ 2..=64)) => {
                let mut total = vec![int(1)];
                for _ in 0..n {
                    total = times(total, items)?;
                }
                add(total)
            }
            _ => Ok(value),
        },
        _ => Ok(value),
    }
}

/// A product shown as it stands: the canonical form would multiply it out.
fn shown_product(content: &Rational, factors: Vec<Expr>) -> Expr {
    let mut items = Vec::new();
    if !content.is_one() || factors.is_empty() {
        items.push(Expr::Num(content.clone()));
    }
    items.extend(factors);
    if items.len() == 1 { items.pop().unwrap() } else { Expr::Mul(items) }
}

fn shown_power(base: Expr, k: usize) -> Expr {
    if k == 1 { base } else { Expr::Pow(Box::new(base), Box::new(int(k as i64))) }
}

fn poly_factors(p: &Poly, unknown: &Expr) -> Result<(Rational, Vec<Expr>)> {
    if p.degree() == 0 {
        return Ok((p.coefficient(0), Vec::new()));
    }
    let (mut content, factors) = p.factor();
    let mut shown = Vec::new();
    for (f, k) in &factors {
        match irrational_pair(f, unknown)? {
            Some(pair) => {
                content = content.mul(&f.lead().pow(*k as i64).expect("nonzero"));
                for line in pair {
                    // (2x − 1 − √5)(2x − 1 + √5)/4 instead of fractions inside.
                    let (whole, below) = cleared(&line)?;
                    let below = Rational::integer(false, below).recip().expect("nonzero");
                    content = content.mul(&below.pow(*k as i64).expect("nonzero"));
                    shown.push(shown_power(whole, *k));
                }
            }
            None => shown.push(shown_power(from_poly(f, unknown)?, *k)),
        }
    }
    Ok((content, shown))
}

/// (x + n₁)(x + n₂) with n₁ and n₂ the opposites of the roots, which also
/// splits x² − 2 where no rational pair has the product and the sum.
fn irrational_pair(p: &Poly, unknown: &Expr) -> Result<Option<[Expr; 2]>> {
    if p.degree() != 2 {
        return Ok(None);
    }
    let (a, b, c) = (p.lead(), p.coefficient(1), p.coefficient(0));
    let discriminant = b.mul(&b).sub(&a.mul(&c).mul(&Rational::from_i64(4)));
    if !discriminant.is_positive() {
        return Ok(None);
    }
    let scale = Expr::Num(a.mul(&Rational::from_i64(2)).recip().expect("nonzero"));
    let root = sqrt(Expr::Num(discriminant))?;
    let line = |root: Expr| {
        let n = mul(vec![scale.clone(), add(vec![Expr::Num(b.clone()), root])?])?;
        add(vec![unknown.clone(), n])
    };
    Ok(Some([line(neg(root.clone())?)?, line(root)?]))
}

/// A sum times the common denominator of its terms, and that denominator.
fn cleared(value: &Expr) -> Result<(Expr, Nat)> {
    let Expr::Add(terms) = value else { return Ok((value.clone(), Nat::one())) };
    let below = terms.iter().fold(Nat::one(), |acc, term| {
        let d = split_coefficient(term).0.denominator().clone();
        let shared = acc.gcd(&d);
        acc.mul(&d.divmod(&shared).0)
    });
    let scale = Expr::Num(Rational::integer(false, below.clone()));
    let terms = terms.iter().map(|term| mul(vec![term.clone(), scale.clone()])).collect::<Result<_>>()?;
    Ok((add(terms)?, below))
}

/// a·ln p + b·ln q as one logarithm of a rational number.
pub fn gathered_logarithms(value: &Expr) -> Result<Expr> {
    let Expr::Add(terms) = value else { return Ok(value.clone()) };
    let logarithm = |term: &Expr| match split_coefficient(term) {
        (c, Expr::Ln(x)) => x.as_num().map(|q| (c, q.clone())),
        _ => None,
    };
    let (logs, mut rest): (Vec<Expr>, Vec<Expr>) = terms.iter().cloned().partition(|t| logarithm(t).is_some());
    let logs: Vec<(Rational, Rational)> = logs.iter().filter_map(logarithm).collect();
    let below = logs.iter().fold(Nat::one(), |acc, (c, _)| {
        let shared = acc.gcd(c.denominator());
        acc.mul(&c.denominator().divmod(&shared).0)
    });
    let scale = Rational::integer(false, below);
    let mut product = Rational::one();
    for (c, q) in &logs {
        let power = c.mul(&scale).to_i64().filter(|n| n.abs() <= 12);
        let Some(factor) = power.and_then(|n| q.pow(n)) else { return Ok(value.clone()) };
        product = product.mul(&factor);
    }
    if logs.len() < 2 || product.digits() > 6 {
        return Ok(value.clone());
    }
    rest.push(div(expr::ln(Expr::Num(product))?, Expr::Num(scale))?);
    add(rest)
}

/// The two crossed products and the product that prove a factorisation
/// (px + q)(rx + s) of ax² + bx + c: ps + qr = b and qs = c.
pub struct Cross {
    pub sum: [(Expr, Expr); 2],
    pub middle: Expr,
    pub product: (Expr, Expr),
    pub last: Expr,
}

pub fn cross(factored: &Expr, v: char) -> Option<Cross> {
    let Expr::Mul(items) = factored else { return None };
    let lines: Vec<(Expr, Expr)> = items.iter().filter(|i| i.has(v)).map(|i| linear(i, v)).collect::<Option<_>>()?;
    let [(p, q), (r, s)] = &lines[..] else { return None };
    let whole = items.iter().filter_map(Expr::as_num).all(Rational::is_integer);
    if q.is_zero() || s.is_zero() || !whole {
        return None;
    }
    let sum = [(q.clone(), r.clone()), (p.clone(), s.clone())];
    let each = sum.iter().map(|(a, b)| mul(vec![a.clone(), b.clone()])).collect::<Result<Vec<_>>>().ok()?;
    let middle = add(each).ok()?;
    let last = mul(vec![q.clone(), s.clone()]).ok()?;
    Some(Cross { sum, middle, product: (q.clone(), s.clone()), last })
}

/// The prime factors of a whole number, or `None` when one is out of reach.
fn primes(n: &Nat) -> Option<Vec<(Nat, usize)>> {
    let mut rest = n.clone();
    let mut found = Vec::new();
    let mut p = 2u32;
    while !rest.is_one() {
        let small = rest.to_u64();
        if small.is_some_and(|r| u64::from(p) * u64::from(p) > r) {
            found.push((rest, 1));
            break;
        }
        // A 64-bit remainder with factors past this limit takes too long on a phone.
        if p > 3_000_000 {
            return None;
        }
        let mut count = 0;
        loop {
            let (quotient, remainder) = match rest.to_u64() {
                Some(r) => (Nat::from_u64(r / u64::from(p)), (r % u64::from(p)) as u32),
                None => rest.divmod_small(p),
            };
            if remainder != 0 {
                break;
            }
            rest = quotient;
            count += 1;
        }
        if count > 0 {
            found.push((Nat::from_u64(u64::from(p)), count));
        }
        p += if p == 2 { 1 } else { 2 };
    }
    Some(found)
}

/// The value as a product: primes of a number, irreducible factors of a
/// polynomial over ℚ, or whatever its terms have in common.
pub fn factored(value: &Expr) -> Result<Expr> {
    if let Expr::Num(q) = value {
        if q.digits() > 40 {
            return Err(EvaluationError::ResourceLimit);
        }
        let mut items = Vec::new();
        for (n, sign) in [(q.numerator(), 1i64), (q.denominator(), -1)] {
            if n.is_zero() || n.is_one() {
                continue;
            }
            for (p, k) in primes(n).ok_or(EvaluationError::ResourceLimit)? {
                let base = Expr::Num(Rational::integer(false, p));
                let k = k as i64 * sign;
                items.push(Expr::Pow(Box::new(base), Box::new(int(k))));
            }
        }
        let unit = if q.is_negative() { int(-1).as_num().unwrap().clone() } else { Rational::one() };
        return Ok(if items.is_empty() { value.clone() } else { shown_product(&unit, items) });
    }
    let unknowns = unknowns(value);
    if let [v] = unknowns[..] {
        if let Some((top, bottom)) = fraction(value, v) {
            return quotient_of(&top, &bottom, &Expr::Var(v));
        }
        // A polynomial in one function of the unknown, or in its root: e²ˣ − 1.
        let whole: Vec<Expr> =
            parts(value, v).into_iter().filter(|p| !matches!(p, Expr::Var(_) | Expr::Add(_) | Expr::Mul(_))).collect();
        let roots = whole.iter().filter_map(|p| match p {
            Expr::Pow(base, e) if !base.has(v) => {
                Some(Expr::Pow(base.clone(), Box::new(mul(vec![half(), (**e).clone()]).ok()?)))
            }
            _ => None,
        });
        for kernel in whole.iter().cloned().chain(roots.collect::<Vec<_>>()) {
            let u = hidden(90);
            let Ok(changed) = replace_kernel(value, &kernel, &Expr::Var(u)) else { continue };
            if changed.has(v) {
                continue;
            }
            if let Some((top, bottom)) = fraction(&changed, u) {
                let factors = quotient_of(&top, &bottom, &kernel)?;
                let split = match &factors {
                    Expr::Mul(items) => items.iter().filter(|i| i.has(v)).count() > 1,
                    other => matches!(other, Expr::Pow(base, _) if matches!(**base, Expr::Add(_))),
                };
                if split {
                    return Ok(factors);
                }
            }
        }
    }
    let (common, rest) = common_factor(value)?;
    // A form such as x² − y² factors like x² − 1.
    if let [x, y] = unknowns_of_form(&rest)[..] {
        let flat = substitute(&rest, y, &int(1))?;
        if let Some(p) = polynomial(&flat, x) {
            let total = p.degree();
            let (content, factors) = p.factor();
            if factors.len() > 1 || factors.first().is_some_and(|f| f.1 > 1) {
                let mut items = common;
                for (f, k) in &factors {
                    let terms = f.coefficients().iter().enumerate().map(|(power, c)| {
                        mul(vec![
                            Expr::Num(c.clone()),
                            pow_or_one(Expr::Var(x), power)?,
                            pow_or_one(Expr::Var(y), f.degree() - power)?,
                        ])
                    });
                    items.push(shown_power(add(terms.collect::<Result<_>>()?)?, *k));
                }
                debug_assert!(factors.iter().map(|(f, k)| f.degree() * k).sum::<usize>() == total);
                let (coefficient, items) = split_number(items);
                return Ok(shown_product(&coefficient.mul(&content), items));
            }
        }
    }
    if common.is_empty() {
        return Ok(value.clone());
    }
    let mut items = common;
    items.push(rest);
    let (coefficient, items) = split_number(items);
    Ok(shown_product(&coefficient, items))
}

fn split_number(items: Vec<Expr>) -> (Rational, Vec<Expr>) {
    let mut coefficient = Rational::one();
    let mut rest = Vec::new();
    for item in items {
        match item {
            Expr::Num(q) => coefficient = coefficient.mul(&q),
            other => rest.push(other),
        }
    }
    (coefficient, rest)
}

fn quotient_of(top: &Poly, bottom: &Poly, unknown: &Expr) -> Result<Expr> {
    let (a, mut items) = poly_factors(top, unknown)?;
    let (b, below) = poly_factors(bottom, unknown)?;
    let content = a.div(&b).ok_or(EvaluationError::Undefined)?;
    for item in below {
        let (base, k) = match item {
            Expr::Pow(base, k) if k.as_num().is_some_and(|k| k.is_integer()) => (*base, k.as_num().unwrap().neg()),
            other => (other, Rational::from_i64(-1)),
        };
        items.push(Expr::Pow(Box::new(base), Box::new(Expr::Num(k))));
    }
    Ok(shown_product(&content, items))
}

pub fn unknowns(value: &Expr) -> Vec<char> {
    let mut found = Vec::new();
    let mut pending = vec![value];
    while let Some(item) = pending.pop() {
        if let Expr::Var(name) = item {
            if !found.contains(name) {
                found.push(*name);
            }
        }
        pending.extend(item.children());
    }
    found.sort_unstable();
    found
}

/// The two unknowns of a sum whose terms all have the same total degree.
fn unknowns_of_form(value: &Expr) -> Vec<char> {
    let names = unknowns(value);
    let Expr::Add(terms) = value else { return Vec::new() };
    if names.len() != 2 {
        return Vec::new();
    }
    let degree =
        |term: &Expr| -> Option<usize> { names.iter().map(|v| coefficients(term, *v).map(|c| c.len() - 1)).sum() };
    let first = degree(&terms[0]);
    if first.is_some() && terms.iter().all(|term| degree(term) == first) { names } else { Vec::new() }
}

/// What every term of a sum shares, and the sum without it.
fn common_factor(value: &Expr) -> Result<(Vec<Expr>, Expr)> {
    let Expr::Add(terms) = value else { return Ok((Vec::new(), value.clone())) };
    let factors = |term: &Expr| -> Vec<(Expr, Rational)> {
        let items = match split_coefficient(term).1 {
            Expr::Mul(items) => items,
            other => vec![other],
        };
        items
            .into_iter()
            .filter(|i| i.as_num().is_none())
            .map(|item| match &item {
                Expr::Pow(base, e) if e.as_num().is_some() => ((**base).clone(), e.as_num().unwrap().clone()),
                _ => (item, Rational::one()),
            })
            .collect()
    };
    let mut shared = factors(&terms[0]);
    for term in &terms[1..] {
        let other = factors(term);
        shared = shared
            .into_iter()
            .filter_map(|(base, e)| {
                let (_, f) = other.iter().find(|(b, _)| *b == base)?;
                (e.is_negative() == f.is_negative()).then(|| {
                    let smaller = if e.abs() < f.abs() { e } else { f.clone() };
                    (base, smaller)
                })
            })
            .collect();
    }
    let mut common = Vec::new();
    let (mut top, mut bottom) = (Nat::from_u64(0), Nat::one());
    for term in terms {
        let c = split_coefficient(term).0;
        top = top.gcd(c.numerator());
        let shared = bottom.gcd(c.denominator());
        bottom = bottom.mul(&c.denominator().divmod(&shared).0);
    }
    let content = Rational::new(false, top, bottom);
    if !content.is_one() {
        common.push(Expr::Num(content));
    }
    for (base, e) in shared {
        common.push(pow(base, Expr::Num(e))?);
    }
    let mut rest = Vec::new();
    for term in terms {
        let mut items = vec![term.clone()];
        for factor in &common {
            items.push(pow(factor.clone(), int(-1))?);
        }
        rest.push(mul(items)?);
    }
    Ok((common, add(rest)?))
}

/// How long a form looks, with a price on fractions inside fractions.
fn cost(value: &Expr) -> usize {
    let latex = print::latex(value);
    print::visible_width(&latex) + 3 * latex.matches("\\frac").count()
}

/// The shortest of the equivalent forms the engine knows how to write.
pub fn simplified(value: &Expr) -> Expr {
    let mut forms = vec![value.clone()];
    if let [v] = unknowns(value)[..] {
        if let Some((top, bottom)) = fraction(value, v) {
            let (a, b) = (top.primitive(), bottom.primitive());
            let content = a.0.div(&b.0).unwrap_or_else(Rational::one);
            let unknown = Expr::Var(v);
            if bottom.degree() > 0 {
                let split = |q: &Rational| {
                    (
                        Rational::integer(q.is_negative(), q.numerator().clone()),
                        Rational::integer(false, q.denominator().clone()),
                    )
                };
                let (up, down) = split(&content);
                if let (Ok(x), Ok(y)) = (from_poly(&a.1.scale(&up), &unknown), from_poly(&b.1.scale(&down), &unknown)) {
                    let inverse = Expr::Pow(Box::new(y), Box::new(int(-1)));
                    forms.push(match x {
                        Expr::Num(q) if q.is_one() => inverse,
                        x => Expr::Mul(vec![x, inverse]),
                    });
                }
                forms.extend(quotient_of(&top, &bottom, &unknown));
            } else {
                forms.extend(from_poly(&top, &unknown));
            }
        }
    }
    if let Ok((common, rest)) = common_factor(value) {
        if !common.is_empty() {
            let mut items = common;
            items.push(rest);
            let (coefficient, items) = split_number(items);
            forms.push(shown_product(&coefficient, items));
        }
    }
    let first = cost(&forms[0]);
    forms
        .into_iter()
        .enumerate()
        .min_by_key(|(index, form)| (if *index == 0 { first } else { cost(form) + 1 }, *index))
        .map(|(_, form)| form)
        .expect("the form itself")
}
