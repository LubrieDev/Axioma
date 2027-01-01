// SPDX-License-Identifier: GPL-3.0-only
//! Exact values in canonical form. Subtraction, division and roots do not
//! exist here: `a − b` is `a + (−1)·b`, `a/b` is `a·b⁻¹` and `√a` is `a^(1/2)`,
//! so like terms and like powers meet and combine. Every constructor
//! simplifies, and decides domains whenever its operands are exact numbers.

use crate::EvaluationError;
use crate::eval;
use crate::num::{Nat, Rational};
use crate::syntax::{Constant, Function, Node, Number};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

/// Exact integers and fractions beyond this many digits stay as powers.
const MAX_EXACT_DIGITS: usize = 8192;
/// Radicands are factored only below this size.
const MAX_RADICAND_DIGITS: usize = 300;
/// Products of sums expand only up to this many terms.
const MAX_TERMS: usize = 32;
const MAX_NODES: usize = 4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Trig {
    Sin,
    Cos,
    Tan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Arc {
    Sin,
    Cos,
    Tan,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Expr {
    Num(Rational),
    Const(Constant),
    /// An unknown, which stands for any real number.
    Var(char),
    Add(Vec<Expr>),
    Mul(Vec<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Trig(Trig, Box<Expr>),
    Ln(Box<Expr>),
    /// `Log(base, argument)`.
    Log(Box<Expr>, Box<Expr>),
    /// Only for a value whose sign the engine cannot decide; every other
    /// absolute value is the value or its negation.
    Abs(Box<Expr>),
    /// An inverse trigonometric value, in radians.
    Arc(Arc, Box<Expr>),
}

pub fn int(value: i64) -> Expr {
    Expr::Num(Rational::from_i64(value))
}

fn frac(numerator: i64, denominator: u64) -> Expr {
    Expr::Num(Rational::fraction(numerator, denominator))
}

impl Expr {
    pub fn as_num(&self) -> Option<&Rational> {
        match self {
            Expr::Num(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.as_num().is_some_and(Rational::is_zero)
    }

    fn is_one(&self) -> bool {
        self.as_num().is_some_and(Rational::is_one)
    }

    pub fn size(&self) -> usize {
        1 + match self {
            Expr::Num(_) | Expr::Const(_) | Expr::Var(_) => 0,
            Expr::Add(items) | Expr::Mul(items) => items.iter().map(Expr::size).sum(),
            Expr::Pow(a, b) | Expr::Log(a, b) => a.size() + b.size(),
            Expr::Trig(_, a) | Expr::Arc(_, a) | Expr::Ln(a) | Expr::Abs(a) => a.size(),
        }
    }

    pub fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::Num(_) | Expr::Const(_) | Expr::Var(_) => Vec::new(),
            Expr::Add(items) | Expr::Mul(items) => items.iter().collect(),
            Expr::Pow(a, b) | Expr::Log(a, b) => vec![a, b],
            Expr::Trig(_, a) | Expr::Arc(_, a) | Expr::Ln(a) | Expr::Abs(a) => vec![a],
        }
    }

    pub fn contains(&self, part: &Expr) -> bool {
        self == part || self.children().into_iter().any(|child| child.contains(part))
    }

    pub fn has(&self, name: char) -> bool {
        self.contains(&Expr::Var(name))
    }

    pub fn has_unknowns(&self) -> bool {
        matches!(self, Expr::Var(_)) || self.children().into_iter().any(Expr::has_unknowns)
    }

    /// The square root of a positive integer, if this is one.
    pub fn radical(&self) -> Option<(&Nat, &Nat)> {
        match self {
            Expr::Pow(base, exponent) => match (base.as_ref(), exponent.as_ref()) {
                (Expr::Num(base), Expr::Num(exponent))
                    if base.is_integer() && exponent.numerator().is_one() && !exponent.is_negative() =>
                {
                    Some((base.numerator(), exponent.denominator()))
                }
                _ => None,
            },
            _ => None,
        }
    }
}

/// A product of numbers, constants, radicals and positive integer powers of
/// constants: the terms that read well over a common denominator.
pub fn is_monomial(expr: &Expr) -> bool {
    match expr {
        Expr::Num(_) | Expr::Const(_) | Expr::Var(_) => true,
        Expr::Mul(items) => items.iter().all(is_monomial),
        Expr::Pow(base, exponent) => {
            expr.radical().is_some()
                || matches!(**base, Expr::Const(_) | Expr::Var(_))
                    && exponent.as_num().is_some_and(|q| q.is_integer() && q.is_positive())
        }
        _ => false,
    }
}

/// `(c, rest)` with `self = c·rest`; `rest` is 1 for a pure number.
pub fn split_coefficient(expr: &Expr) -> (Rational, Expr) {
    match expr {
        Expr::Num(value) => (value.clone(), int(1)),
        Expr::Mul(factors) => match factors.first() {
            Some(Expr::Num(value)) => {
                let rest = factors[1..].to_vec();
                (value.clone(), if rest.len() == 1 { rest.into_iter().next().unwrap() } else { Expr::Mul(rest) })
            }
            _ => (Rational::one(), expr.clone()),
        },
        _ => (Rational::one(), expr.clone()),
    }
}

fn split_power(expr: &Expr) -> (Expr, Expr) {
    match expr {
        Expr::Pow(base, exponent) => ((**base).clone(), (**exponent).clone()),
        _ => (expr.clone(), int(1)),
    }
}

/// Structural positivity: true only when every reading of the expression is
/// a positive real number.
pub fn known_positive(expr: &Expr) -> bool {
    match expr {
        Expr::Num(value) => value.is_positive(),
        Expr::Const(_) => true,
        Expr::Pow(base, _) => known_positive(base),
        Expr::Mul(items) | Expr::Add(items) => items.iter().all(known_positive),
        Expr::Ln(argument) => argument.as_num().is_some_and(|q| *q > Rational::one()),
        _ => false,
    }
}

/// Like `known_positive`, for a value that may be zero.
pub fn never_negative(expr: &Expr) -> bool {
    match expr {
        Expr::Abs(_) => true,
        Expr::Pow(base, exponent) => {
            let even = |q: &Rational| q.denominator().is_even() || q.is_integer() && q.numerator().is_even();
            exponent.as_num().is_some_and(even) || never_negative(base)
        }
        Expr::Mul(items) | Expr::Add(items) => items.iter().all(never_negative),
        _ => known_positive(expr),
    }
}

fn known_nonzero(expr: &Expr) -> bool {
    match expr {
        // Canonical logarithms of numbers have arguments other than 1.
        Expr::Ln(argument) => argument.as_num().is_some(),
        Expr::Num(value) => !value.is_zero(),
        Expr::Const(_) => true,
        Expr::Pow(base, _) => known_nonzero(base),
        Expr::Mul(items) => items.iter().all(known_nonzero),
        _ => known_positive(expr),
    }
}

fn scaled(coefficient: Rational, rest: Expr) -> Expr {
    if coefficient.is_one() {
        return rest;
    }
    match rest {
        Expr::Num(value) => Expr::Num(value.mul(&coefficient)),
        Expr::Mul(mut factors) => {
            factors.insert(0, Expr::Num(coefficient));
            Expr::Mul(factors)
        }
        rest => Expr::Mul(vec![Expr::Num(coefficient), rest]),
    }
}

fn term_key(expr: &Expr) -> (Expr, Rational) {
    let (coefficient, rest) = split_coefficient(expr);
    (rest, coefficient)
}

pub fn add(terms: Vec<Expr>) -> Result<Expr> {
    let mut flat = Vec::new();
    let mut pending = terms;
    while let Some(term) = pending.pop() {
        match term {
            Expr::Add(items) => pending.extend(items),
            term => flat.push(term),
        }
    }
    let mut constant = Rational::zero();
    let mut groups: Vec<(Expr, Rational)> = Vec::new();
    for term in flat {
        if let Expr::Num(value) = &term {
            constant = constant.add(value);
            continue;
        }
        let (coefficient, rest) = split_coefficient(&term);
        match groups.iter_mut().find(|(existing, _)| *existing == rest) {
            Some((_, sum)) => *sum = sum.add(&coefficient),
            None => groups.push((rest, coefficient)),
        }
    }
    // c·sin²x + c·cos²x = c
    for index in 0..groups.len() {
        let Expr::Pow(base, exponent) = &groups[index].0 else { continue };
        let (Expr::Trig(Trig::Sin, argument), true) =
            (base.as_ref(), exponent.as_num().is_some_and(|q| q.to_i64() == Some(2)))
        else {
            continue;
        };
        let partner = Expr::Pow(Box::new(Expr::Trig(Trig::Cos, argument.clone())), exponent.clone());
        if let Some(other) = groups.iter().position(|(rest, c)| *rest == partner && *c == groups[index].1) {
            constant = constant.add(&groups[index].1);
            groups[index].1 = Rational::zero();
            groups[other].1 = Rational::zero();
        }
    }
    let mut result = Vec::new();
    if !constant.is_zero() {
        result.push(Expr::Num(constant));
    }
    result.extend(groups.into_iter().filter(|(_, c)| !c.is_zero()).map(|(rest, c)| scaled(c, rest)));
    result.sort_by_key(term_key);
    Ok(match result.len() {
        0 => int(0),
        1 => result.pop().unwrap(),
        _ => Expr::Add(result),
    })
}

pub fn neg(expr: Expr) -> Result<Expr> {
    mul(vec![int(-1), expr])
}

/// One pass of collecting coefficients and like bases. Returns the
/// coefficient, the factors and whether anything changed shape.
fn collect(factors: Vec<Expr>) -> Result<(Rational, Vec<Expr>, bool)> {
    let mut flat = Vec::new();
    let mut pending = factors;
    while let Some(factor) = pending.pop() {
        match factor {
            Expr::Mul(items) => pending.extend(items),
            factor => flat.push(factor),
        }
    }
    let mut coefficient = Rational::one();
    let mut entries: Vec<(Expr, Expr, usize)> = Vec::new();
    for factor in flat {
        if let Expr::Num(value) = &factor {
            coefficient = coefficient.mul(value);
            continue;
        }
        let (base, exponent) = split_power(&factor);
        let positive_number = |e: &Expr| e.as_num().is_some_and(Rational::is_positive);
        let slot = entries.iter_mut().find(|(b, e, _)| {
            // x/x = 1 wherever x/x exists; the caller reports the excluded points.
            *b == base
                && (known_nonzero(&base)
                    || base.has_unknowns()
                    || positive_number(e) && positive_number(&exponent)
                    || matches!(eval::sign(&base), Ok(Some(Ordering::Less | Ordering::Greater))))
        });
        match slot {
            Some((_, sum, count)) => {
                *sum = add(vec![sum.clone(), exponent])?;
                *count += 1;
            }
            None => entries.push((base, exponent, 1)),
        }
    }
    if coefficient.is_zero() {
        return Ok((coefficient, Vec::new(), false));
    }
    let mut changed = false;
    let mut result = Vec::new();
    for (base, exponent, count) in entries {
        // A lone factor is already canonical; only merged powers simplify again.
        let value = match (count, exponent.is_one()) {
            (1, true) => base,
            (1, false) => Expr::Pow(Box::new(base), Box::new(exponent)),
            _ => pow(base, exponent)?,
        };
        changed |= count > 1;
        match value {
            Expr::Num(number) => {
                coefficient = coefficient.mul(&number);
                changed = true;
            }
            Expr::Mul(items) => {
                result.extend(items);
                changed = true;
            }
            value => result.push(value),
        }
    }
    // Radicals of one index multiply under a single root: √2·√6 = √12 = 2√3.
    let mut merged: Vec<Expr> = Vec::new();
    let mut radicals: Vec<(Nat, Nat)> = Vec::new();
    for factor in result {
        match factor.radical() {
            Some((radicand, index)) => match radicals.iter_mut().find(|(_, i)| i == index) {
                Some((product, _)) => {
                    *product = product.mul(radicand);
                    changed = true;
                }
                None => radicals.push((radicand.clone(), index.clone())),
            },
            None => merged.push(factor),
        }
    }
    for (radicand, index) in radicals {
        let simplified = integer_power(&radicand, &Rational::new(false, Nat::one(), index));
        changed |= simplified.radical().is_none_or(|(r, _)| *r != radicand);
        merged.push(simplified);
    }
    Ok((coefficient, merged, changed))
}

pub fn mul(factors: Vec<Expr>) -> Result<Expr> {
    let (mut coefficient, mut factors, mut changed) = collect(factors)?;
    for _ in 0..8 {
        if !changed || coefficient.is_zero() {
            break;
        }
        let mut items = factors;
        items.push(Expr::Num(coefficient));
        (coefficient, factors, changed) = collect(items)?;
    }
    if coefficient.is_zero() {
        return Ok(int(0));
    }
    // Distribute over sums while the result stays small, so that exact
    // algebraic numbers keep one canonical form: (1+√2)(1−√2) = −1.
    // Other factors must be monomials: (π+1)/(π−1) stays one fraction.
    let sums = factors.iter().filter(|f| matches!(f, Expr::Add(_))).count();
    let monomials = factors.iter().all(|f| matches!(f, Expr::Add(_)) || is_monomial(f));
    if sums > 0 && monomials && (sums > 1 || factors.len() > 1 || !coefficient.is_one()) {
        let terms: usize = factors.iter().map(|f| if let Expr::Add(t) = f { t.len() } else { 1 }).product();
        if terms <= MAX_TERMS {
            let mut partial = vec![vec![Expr::Num(coefficient)]];
            for factor in &factors {
                let options: Vec<&Expr> = match factor {
                    Expr::Add(terms) => terms.iter().collect(),
                    other => vec![other],
                };
                partial = partial
                    .iter()
                    .flat_map(|prefix| {
                        options.iter().map(move |option| {
                            let mut next = prefix.clone();
                            next.push((*option).clone());
                            next
                        })
                    })
                    .collect();
            }
            let products = partial.into_iter().map(mul).collect::<Result<Vec<_>>>()?;
            return add(products);
        }
    }
    factors.sort();
    if factors.is_empty() {
        return Ok(Expr::Num(coefficient));
    }
    if coefficient.is_one() && factors.len() == 1 {
        return Ok(factors.pop().unwrap());
    }
    if !coefficient.is_one() {
        factors.insert(0, Expr::Num(coefficient));
    }
    Ok(Expr::Mul(factors))
}

fn primes_below(limit: u32) -> Vec<u32> {
    let mut sieve = vec![true; limit as usize];
    let mut primes = Vec::new();
    for n in 2..limit {
        if sieve[n as usize] {
            primes.push(n);
            let mut multiple = n * n;
            while multiple < limit {
                sieve[multiple as usize] = false;
                multiple += n;
            }
        }
    }
    primes
}

/// `m = c^k · r`, with `r` free of k-th powers as far as small primes and a
/// final exact-root test can tell.
fn extract_power(m: &Nat, k: u32) -> (Nat, Nat) {
    let mut outside = Nat::one();
    let mut inside = Nat::one();
    let mut rest = m.clone();
    for p in primes_below(1000) {
        if rest.is_one() {
            break;
        }
        let mut count = 0u32;
        loop {
            let (quotient, remainder) = rest.divmod_small(p);
            if remainder != 0 {
                break;
            }
            rest = quotient;
            count += 1;
        }
        let prime = Nat::from_u64(u64::from(p));
        outside = outside.mul(&prime.pow(u64::from(count / k)));
        inside = inside.mul(&prime.pow(u64::from(count % k)));
    }
    if !rest.is_one() {
        match rest.exact_root(k) {
            Some(root) => outside = outside.mul(&root),
            None => inside = inside.mul(&rest),
        }
    }
    (outside, inside)
}

/// The largest `j ≥ 2` with `n = r^j`, if any, found prime by prime.
fn perfect_power(n: &Nat) -> Option<(Nat, u32)> {
    if n.digits() > 200 || n.is_one() || n.is_zero() {
        return None;
    }
    let mut root = n.clone();
    let mut total = 1u32;
    'search: loop {
        let max = (root.digits() as f64 * std::f64::consts::LOG2_10).ceil() as u32;
        for p in primes_below(max + 1) {
            if let Some(smaller) = root.exact_root(p) {
                root = smaller;
                total *= p;
                continue 'search;
            }
        }
        break;
    }
    (total > 1).then_some((root, total))
}

/// `m^(a/k)` for a positive integer `m`, with roots of perfect powers taken
/// out and the remaining radicand under the smallest index.
fn integer_power(m: &Nat, exponent: &Rational) -> Expr {
    let unevaluated =
        || Expr::Pow(Box::new(Expr::Num(Rational::integer(false, m.clone()))), Box::new(Expr::Num(exponent.clone())));
    if m.is_one() {
        return int(1);
    }
    let (floor, fraction) = exponent.floor_split();
    let Some(whole_exponent) = floor.to_i64() else { return unevaluated() };
    if !power_fits(&Rational::integer(false, m.clone()), whole_exponent) {
        return unevaluated();
    }
    let whole = Rational::integer(false, m.clone()).pow(whole_exponent).expect("nonzero base");
    if fraction.is_zero() {
        return Expr::Num(whole);
    }
    let (Some(r), Some(k)) = (fraction.numerator().to_u64(), fraction.denominator().to_u64()) else {
        return unevaluated();
    };
    if k > 1000 || m.digits().saturating_mul(r as usize) > MAX_RADICAND_DIGITS {
        return unevaluated();
    }
    let (outside, mut inside) = extract_power(&m.pow(r), k as u32);
    let mut index = k;
    // A radicand that is itself a power lowers the index: ⁶√4 = ∛2.
    if let Some((root, j)) = perfect_power(&inside) {
        let divisor = gcd(u64::from(j), index);
        if divisor > 1 {
            inside = root.pow(u64::from(j) / divisor);
            index /= divisor;
        }
    }
    let coefficient = whole.mul(&Rational::integer(false, outside));
    if inside.is_one() {
        return Expr::Num(coefficient);
    }
    let radical = Expr::Pow(
        Box::new(Expr::Num(Rational::integer(false, inside))),
        Box::new(Expr::Num(Rational::fraction(1, index))),
    );
    if coefficient.is_one() { radical } else { Expr::Mul(vec![Expr::Num(coefficient), radical]) }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn rational_power(base: &Rational, exponent: &Rational) -> Result<Expr> {
    if exponent.is_integer() {
        if base.abs().is_one() {
            let odd = !exponent.numerator().is_even();
            return Ok(int(if base.is_negative() && odd { -1 } else { 1 }));
        }
        if let Some(n) = exponent.to_i64() {
            if power_fits(base, n) {
                return Ok(Expr::Num(base.pow(n).expect("zero base handled by the caller")));
            }
        }
        return Ok(Expr::Pow(Box::new(Expr::Num(base.clone())), Box::new(Expr::Num(exponent.clone()))));
    }
    if base.is_negative() {
        // Real odd roots of negative numbers exist; even roots do not. The
        // parity is read from the exact exponent, never from a rounded one.
        if exponent.denominator().is_even() {
            return Err(EvaluationError::NotReal);
        }
        let sign = if exponent.numerator().is_even() { 1 } else { -1 };
        return mul(vec![int(sign), rational_power(&base.abs(), exponent)?]);
    }
    let numerator = integer_power(base.numerator(), exponent);
    if base.is_integer() {
        return Ok(numerator);
    }
    let denominator = integer_power(base.denominator(), &exponent.neg());
    mul(vec![numerator, denominator])
}

/// The rational square of a number or of a rational multiple of a square root.
fn rational_square(term: &Expr) -> Option<Rational> {
    let (coefficient, rest) = split_coefficient(term);
    let square = coefficient.mul(&coefficient);
    if rest.is_one() {
        return Some(square);
    }
    let (radicand, index) = rest.radical()?;
    index.to_u64().is_some_and(|i| i == 2).then(|| square.mul(&Rational::integer(false, radicand.clone())))
}

/// `1/(x + y)` = `(x − y)/(x² − y²)` when both squares are rational, as in
/// `1/(1 + √2)` or `1/(√5 − √3)`.
fn rationalized(terms: &[Expr]) -> Result<Option<Expr>> {
    if let [x, y] = terms {
        let (Some(x2), Some(y2)) = (rational_square(x), rational_square(y)) else { return Ok(None) };
        let Some(inverse) = x2.sub(&y2).recip() else { return Ok(None) };
        let conjugate = add(vec![x.clone(), neg(y.clone())?])?;
        return Ok(Some(mul(vec![conjugate, Expr::Num(inverse)])?));
    }
    // Longer sums split off one radical: 1/(x + y) = (x − y)/(x² − y²), kept
    // only when x² − y² is a shorter sum, so that the recursion ends.
    let Some((y, rest)) = terms.split_last() else { return Ok(None) };
    let Some(y2) = rational_square(y) else { return Ok(None) };
    let x = add(rest.to_vec())?;
    let reduced = add(vec![pow(x.clone(), int(2))?, Expr::Num(y2.neg())])?;
    let shorter = match &reduced {
        Expr::Add(items) => items.len() < terms.len(),
        other => !other.is_zero(),
    };
    if !shorter {
        return Ok(None);
    }
    let conjugate = add(vec![x, neg(y.clone())?])?;
    Ok(Some(mul(vec![conjugate, pow(reduced, int(-1))?])?))
}

/// `√(a + b√c)` = `√((a + d)/2) ± √((a − d)/2)` when `a² − b²c` is the square
/// of a rational `d`: √(2 + √3) = (√6 + √2)/2.
fn denested(terms: &[Expr]) -> Result<Option<Expr>> {
    let [Expr::Num(a), other] = terms else { return Ok(None) };
    let (b, rest) = split_coefficient(other);
    let Some(b2c) = rational_square(other) else { return Ok(None) };
    if rest.is_one() || !a.is_positive() {
        return Ok(None);
    }
    let s = a.mul(a).sub(&b2c);
    if !s.is_positive() {
        return Ok(None);
    }
    let Expr::Num(d) = rational_power(&s, &Rational::fraction(1, 2))? else { return Ok(None) };
    let half = Rational::fraction(1, 2);
    let p = rational_power(&a.add(&d).mul(&half), &half)?;
    let q = rational_power(&a.sub(&d).mul(&half), &half)?;
    let q = if b.is_negative() { neg(q)? } else { q };
    add(vec![p, q]).map(Some)
}

/// Products of two sums, term by term. The terms are not sums, so `mul`
/// never meets the same sum twice and folds it back into a power.
fn distribute(left: &[Expr], right: &[Expr]) -> Result<Expr> {
    let mut products = Vec::with_capacity(left.len() * right.len());
    for a in left {
        for b in right {
            products.push(mul(vec![a.clone(), b.clone()])?);
        }
    }
    add(products)
}

fn expanded_power(terms: &[Expr], n: i64) -> Result<Option<Expr>> {
    if !(2..=64).contains(&n) {
        return Ok(None);
    }
    let mut result = terms.to_vec();
    for _ in 1..n {
        match distribute(&result, terms)? {
            Expr::Add(next) if next.len() <= MAX_TERMS => result = next,
            Expr::Add(_) => return Ok(None),
            single => result = vec![single],
        }
    }
    add(result).map(Some)
}

pub fn pow(base: Expr, exponent: Expr) -> Result<Expr> {
    if exponent.is_zero() {
        return if base.is_zero() { Err(EvaluationError::Indeterminate) } else { Ok(int(1)) };
    }
    if exponent.is_one() {
        return Ok(base);
    }
    if base.is_one() {
        return Ok(int(1));
    }
    if base.is_zero() {
        return match exponent.as_num() {
            Some(q) if q.is_positive() => Ok(int(0)),
            Some(_) => Err(EvaluationError::Undefined),
            None if known_positive(&exponent) => Ok(int(0)),
            None => Ok(Expr::Pow(Box::new(base), Box::new(exponent))),
        };
    }
    match (&base, &exponent) {
        (Expr::Num(b), Expr::Num(q)) => rational_power(b, q),
        // √(x²) = |x|: an even power forgets the sign that an even root cannot restore.
        (Expr::Pow(inner, e0), Expr::Num(q))
            if inner.has_unknowns()
                && q.denominator().is_even()
                && e0.as_num().is_some_and(|e| e.is_integer() && e.numerator().is_even()) =>
        {
            let whole = e0.as_num().unwrap().mul(q);
            pow(abs((**inner).clone())?, Expr::Num(whole))
        }
        (Expr::Pow(inner, e0), _) if exponent.as_num().is_some_and(Rational::is_integer) || known_positive(inner) => {
            let product = mul(vec![(**e0).clone(), exponent.clone()])?;
            pow((**inner).clone(), product)
        }
        (Expr::Mul(factors), _)
            if exponent.as_num().is_some_and(Rational::is_integer) || factors.iter().all(known_positive) =>
        {
            let powers = factors.iter().map(|f| pow(f.clone(), exponent.clone())).collect::<Result<Vec<_>>>()?;
            mul(powers)
        }
        (Expr::Mul(factors), Expr::Num(_)) if base.has_unknowns() => {
            // √(4x²y) = 2|x|√y: only factors that are never negative leave the root.
            let leaves = |f: &Expr| {
                known_positive(f)
                    || matches!(f, Expr::Pow(_, e) if e.as_num().is_some_and(|e| e.is_integer() && e.numerator().is_even()))
            };
            let mut outside = Vec::new();
            let mut inside = Vec::new();
            for factor in factors {
                match factor {
                    Expr::Num(q) if q.is_negative() && !q.abs().is_one() => {
                        outside.push(pow(Expr::Num(q.abs()), exponent.clone())?);
                        inside.push(int(-1));
                    }
                    factor if leaves(factor) => outside.push(pow(factor.clone(), exponent.clone())?),
                    factor => inside.push(factor.clone()),
                }
            }
            if outside.is_empty() {
                return Ok(Expr::Pow(Box::new(base), Box::new(exponent)));
            }
            let inside = mul(inside)?;
            outside.push(match &inside {
                Expr::Mul(_) => Expr::Pow(Box::new(inside), Box::new(exponent)),
                _ => pow(inside, exponent)?,
            });
            mul(outside)
        }
        (Expr::Add(terms), Expr::Num(q)) if q.is_integer() => {
            let n = q.to_i64().unwrap_or(0);
            if n < 0 {
                if let Some(inverse) = rationalized(terms)? {
                    return pow(inverse, int(-n));
                }
            }
            if let Some(value) = expanded_power(terms, n)? {
                return Ok(value);
            }
            Ok(Expr::Pow(Box::new(base), Box::new(exponent)))
        }
        (Expr::Add(terms), Expr::Num(q)) if q.denominator().to_u64() == Some(2) => {
            if let Some(root) = denested(terms)? {
                let n = q.add(q);
                return pow(root, Expr::Num(n));
            }
            Ok(Expr::Pow(Box::new(base), Box::new(exponent)))
        }
        (Expr::Const(Constant::E), Expr::Ln(argument)) => Ok((**argument).clone()),
        (Expr::Const(Constant::E), Expr::Mul(factors)) if factors.len() == 2 && matches!(factors[1], Expr::Ln(_)) => {
            let Expr::Ln(argument) = &factors[1] else { unreachable!() };
            pow((**argument).clone(), factors[0].clone())
        }
        _ => Ok(Expr::Pow(Box::new(base), Box::new(exponent))),
    }
}

fn sqrt_of(n: i64) -> Expr {
    Expr::Pow(Box::new(int(n)), Box::new(frac(1, 2)))
}

/// sin(jπ/12).
fn sin_twelfths(j: i64) -> Result<Expr> {
    let j = j.rem_euclid(24);
    if j >= 12 {
        return neg(sin_twelfths(j - 12)?);
    }
    if j > 6 {
        return sin_twelfths(12 - j);
    }
    Ok(match j {
        0 => int(0),
        1 => mul(vec![add(vec![sqrt_of(6), neg(sqrt_of(2))?])?, frac(1, 4)])?,
        2 => frac(1, 2),
        3 => mul(vec![sqrt_of(2), frac(1, 2)])?,
        4 => mul(vec![sqrt_of(3), frac(1, 2)])?,
        5 => mul(vec![add(vec![sqrt_of(6), sqrt_of(2)])?, frac(1, 4)])?,
        _ => int(1),
    })
}

fn tan_twelfths(j: i64) -> Result<Expr> {
    let j = j.rem_euclid(12);
    if j > 6 {
        return neg(tan_twelfths(12 - j)?);
    }
    Ok(match j {
        0 => int(0),
        1 => add(vec![int(2), neg(sqrt_of(3))?])?,
        2 => mul(vec![sqrt_of(3), frac(1, 3)])?,
        3 => int(1),
        4 => sqrt_of(3),
        5 => add(vec![int(2), sqrt_of(3)])?,
        _ => return Err(EvaluationError::Undefined),
    })
}

/// Sines and cosines of the eighths and tenths of π, which need at most a
/// root inside another.
fn finer_angle(function: Trig, k: &Rational) -> Result<Option<Expr>> {
    let fortieths = k.mul(&Rational::from_i64(40));
    let Some(j) = fortieths.to_i64().filter(|j| fortieths.is_integer() && (j % 5 == 0 || j % 4 == 0)) else {
        return Ok(None);
    };
    let j = j.rem_euclid(80);
    // Quarter and half turns have their own table.
    if j % 10 == 0 {
        return Ok(None);
    }
    let nested = |a: i64, b: i64, n: i64, scale: Expr| -> Result<Expr> {
        let inside = add(vec![int(a), mul(vec![int(b), sqrt_of(n)])?])?;
        mul(vec![pow(inside, frac(1, 2))?, scale])
    };
    let sine = |j: i64| -> Result<Expr> {
        let j = j.rem_euclid(80);
        let (j, negative) = if j >= 40 { (j - 40, true) } else { (j, false) };
        let value = match j.min(40 - j) {
            4 => mul(vec![add(vec![sqrt_of(5), int(-1)])?, frac(1, 4)])?,
            5 => nested(2, -1, 2, frac(1, 2))?,
            8 => nested(10, -2, 5, frac(1, 4))?,
            12 => mul(vec![add(vec![sqrt_of(5), int(1)])?, frac(1, 4)])?,
            15 => nested(2, 1, 2, frac(1, 2))?,
            _ => nested(10, 2, 5, frac(1, 4))?,
        };
        if negative { neg(value) } else { Ok(value) }
    };
    let tangent = |j: i64| -> Result<Expr> {
        let j = j.rem_euclid(40);
        let value = match j.min(40 - j) {
            4 => nested(25, -10, 5, frac(1, 5))?,
            5 => add(vec![sqrt_of(2), int(-1)])?,
            8 => nested(5, -2, 5, int(1))?,
            12 => nested(25, 10, 5, frac(1, 5))?,
            15 => add(vec![sqrt_of(2), int(1)])?,
            _ => nested(5, 2, 5, int(1))?,
        };
        if j > 20 { neg(value) } else { Ok(value) }
    };
    match function {
        Trig::Sin => sine(j),
        Trig::Cos => sine(j + 20),
        Trig::Tan => tangent(j),
    }
    .map(Some)
}

/// `(k, rest)` with `argument = kπ + rest`.
fn split_pi(argument: &Expr) -> Result<(Rational, Expr)> {
    let pi_multiple = |term: &Expr| match term {
        Expr::Const(Constant::Pi) => Some(Rational::one()),
        Expr::Mul(factors) if factors.len() == 2 && factors[1] == Expr::Const(Constant::Pi) => {
            factors[0].as_num().cloned()
        }
        _ => None,
    };
    if let Some(k) = pi_multiple(argument) {
        return Ok((k, int(0)));
    }
    if let Expr::Add(terms) = argument {
        let mut k = Rational::zero();
        let mut rest = Vec::new();
        for term in terms {
            match pi_multiple(term) {
                Some(multiple) => k = k.add(&multiple),
                None => rest.push(term.clone()),
            }
        }
        return Ok((k, add(rest)?));
    }
    Ok((Rational::zero(), argument.clone()))
}

pub fn trig(function: Trig, argument: Expr) -> Result<Expr> {
    let (k, rest) = split_pi(&argument)?;
    if !k.is_zero() {
        // Whole turns vanish exactly, whatever the size of k.
        let two = Rational::from_i64(2);
        let turns = k.div(&two).unwrap().floor_split().0;
        let k = k.sub(&turns.mul(&two));
        let twelfths = k.mul(&Rational::from_i64(12));
        let halves = k.mul(&two);
        if rest.is_zero() {
            if let Some(value) = finer_angle(function, &k)? {
                return Ok(value);
            }
        }
        if rest.is_zero() && twelfths.is_integer() {
            let j = twelfths.to_i64().unwrap();
            return match function {
                Trig::Sin => sin_twelfths(j),
                Trig::Cos => sin_twelfths(j + 6),
                Trig::Tan => tan_twelfths(j),
            };
        }
        if !rest.is_zero() && halves.is_integer() {
            // Quarter-turn shifts are identities, so a pole or zero hidden in
            // the shift is never computed from a rounded π.
            let j = halves.to_i64().unwrap();
            return match (function, j) {
                (Trig::Sin, 0) | (Trig::Cos, 3) => trig(Trig::Sin, rest),
                (Trig::Sin, 1) | (Trig::Cos, 0) => trig(Trig::Cos, rest),
                (Trig::Sin, 2) | (Trig::Cos, 1) => neg(trig(Trig::Sin, rest)?),
                (Trig::Sin, _) | (Trig::Cos, _) => neg(trig(Trig::Cos, rest)?),
                (Trig::Tan, 0 | 2) => trig(Trig::Tan, rest),
                (Trig::Tan, _) => neg(pow(trig(Trig::Tan, rest)?, int(-1))?),
            };
        }
        let reduced = add(vec![mul(vec![Expr::Num(k), Expr::Const(Constant::Pi)])?, rest])?;
        return Ok(Expr::Trig(function, Box::new(reduced)));
    }
    if rest.is_zero() {
        return Ok(int(if function == Trig::Cos { 1 } else { 0 }));
    }
    if let Expr::Arc(inverse, x) = &rest {
        return trig_of_arc(function, *inverse, (**x).clone());
    }
    let (coefficient, inner) = split_coefficient(&rest);
    if coefficient.is_negative() {
        let positive = scaled(coefficient.neg(), inner);
        let value = Expr::Trig(function, Box::new(positive));
        return if function == Trig::Cos { Ok(value) } else { neg(value) };
    }
    Ok(Expr::Trig(function, Box::new(rest)))
}

/// sin(arccos x) = √(1 − x²) and its relatives, read off a right triangle.
fn trig_of_arc(function: Trig, inverse: Arc, x: Expr) -> Result<Expr> {
    let square = pow(x.clone(), int(2))?;
    let half = || frac(1, 2);
    let ratio = |a: Expr, b: Expr| mul(vec![a, pow(b, int(-1))?]);
    if inverse == Arc::Tan {
        let hypotenuse = pow(add(vec![int(1), square])?, half())?;
        return match function {
            Trig::Sin => ratio(x, hypotenuse),
            Trig::Cos => pow(hypotenuse, int(-1)),
            Trig::Tan => Ok(x),
        };
    }
    let other = pow(add(vec![int(1), neg(square)?])?, half())?;
    match (function, inverse) {
        (Trig::Sin, Arc::Sin) | (Trig::Cos, Arc::Cos) => Ok(x),
        (Trig::Tan, Arc::Sin) => ratio(x, other),
        (Trig::Tan, _) => ratio(other, x),
        _ => Ok(other),
    }
}

/// The angle whose sine or tangent is `x`, as a multiple of π: from the
/// special angles, or because `x` is itself a sine or tangent of one.
fn special_arc(function: Arc, x: &Expr) -> Result<Option<Expr>> {
    let turn = |k: Rational| mul(vec![Expr::Num(k), Expr::Const(Constant::Pi)]).map(Some);
    let limit = if function == Arc::Tan { 5 } else { 6 };
    for j in -limit..=limit {
        let value = if function == Arc::Tan { tan_twelfths(j)? } else { sin_twelfths(j)? };
        if value == *x {
            return turn(Rational::fraction(j, 12));
        }
    }
    if matches!(x, Expr::Add(_) | Expr::Mul(_) | Expr::Pow(..)) {
        let trig = if function == Arc::Tan { Trig::Tan } else { Trig::Sin };
        for j in [4, 5, 8, 12, 15, 16].into_iter().flat_map(|j| [j, -j]) {
            let k = Rational::fraction(j, 40);
            if finer_angle(trig, &k)?.as_ref() == Some(x) {
                return turn(k);
            }
        }
    }
    let Expr::Trig(inner, angle) = x else { return Ok(None) };
    let (k, rest) = split_pi(angle)?;
    if !rest.is_zero() {
        return Ok(None);
    }
    let half = Rational::fraction(1, 2);
    // cos kπ = sin(1/2 − k)π
    let k = match (function, inner) {
        (Arc::Tan, Trig::Tan) | (Arc::Sin, Trig::Sin) => k,
        (Arc::Sin, Trig::Cos) => half.sub(&k),
        _ => return Ok(None),
    };
    // Bring kπ to the principal branch, from −π/2 to π/2.
    let turns = k.add(&half).floor_split().0;
    let reduced = k.sub(&turns);
    turn(if function == Arc::Sin && !turns.numerator().is_even() { reduced.neg() } else { reduced })
}

pub fn arc(function: Arc, x: Expr) -> Result<Expr> {
    if function != Arc::Tan {
        let margin = add(vec![int(1), neg(abs(x.clone())?)?])?;
        if eval::sign(&margin)? == Some(Ordering::Less) {
            return Err(EvaluationError::NotReal);
        }
    }
    let negative = split_coefficient(&x).0.is_negative();
    if function == Arc::Cos {
        let known = if negative {
            special_arc(Arc::Sin, &neg(x.clone())?)?.map(neg).transpose()?
        } else {
            special_arc(Arc::Sin, &x)?
        };
        return match known {
            Some(angle) => add(vec![mul(vec![frac(1, 2), Expr::Const(Constant::Pi)])?, neg(angle)?]),
            None => Ok(Expr::Arc(function, Box::new(x))),
        };
    }
    if let Some(angle) = special_arc(function, &x)? {
        return Ok(angle);
    }
    if negative {
        return neg(arc(function, neg(x)?)?);
    }
    Ok(Expr::Arc(function, Box::new(x)))
}

/// sinh, cosh and tanh through e^x, so that sinh(ln 2) is exactly 3/4.
fn hyperbolic(function: Function, x: Expr) -> Result<Expr> {
    let e = |exponent: Expr| pow(Expr::Const(Constant::E), exponent);
    if function == Function::Tanh {
        // Far to the right e^2x leaves the range while its reciprocal just vanishes.
        let far = add(vec![x.clone(), int(-1000)])?;
        if eval::sign(&far)? == Some(Ordering::Greater) {
            let falling = e(mul(vec![int(-2), x])?)?;
            let numerator = add(vec![int(1), neg(falling.clone())?])?;
            return mul(vec![numerator, pow(add(vec![int(1), falling])?, int(-1))?]);
        }
        let square = e(mul(vec![int(2), x])?)?;
        let numerator = add(vec![square.clone(), int(-1)])?;
        return mul(vec![numerator, pow(add(vec![square, int(1)])?, int(-1))?]);
    }
    let (rising, falling) = (e(x.clone())?, e(neg(x)?)?);
    let falling = if function == Function::Sinh { neg(falling)? } else { falling };
    mul(vec![frac(1, 2), add(vec![rising, falling])?])
}

/// The same value written for a calculator set to degrees, where `sin` reads
/// its argument in degrees and `arcsin` answers in them.
pub fn in_degrees(expr: &Expr) -> Result<Expr> {
    let all = |items: &[Expr]| items.iter().map(in_degrees).collect::<Result<Vec<_>>>();
    let boxed = |item: &Expr| in_degrees(item).map(Box::new);
    let pi = || Expr::Const(Constant::Pi);
    match expr {
        Expr::Num(_) | Expr::Const(_) | Expr::Var(_) => Ok(expr.clone()),
        Expr::Add(items) => add(all(items)?),
        Expr::Mul(items) => mul(all(items)?),
        Expr::Pow(base, exponent) => pow(in_degrees(base)?, in_degrees(exponent)?),
        Expr::Trig(function, argument) => {
            let scale = mul(vec![int(180), pow(pi(), int(-1))?])?;
            // Term by term, so that πx/180 + π/6 reads x + 30.
            let degrees = match in_degrees(argument)? {
                Expr::Add(items) => {
                    add(items.into_iter().map(|item| mul(vec![item, scale.clone()])).collect::<Result<_>>()?)?
                }
                other => mul(vec![other, scale])?,
            };
            Ok(Expr::Trig(*function, Box::new(degrees)))
        }
        Expr::Arc(function, argument) => mul(vec![Expr::Arc(*function, boxed(argument)?), frac(1, 180), pi()]),
        Expr::Ln(argument) => Ok(Expr::Ln(boxed(argument)?)),
        Expr::Log(base, argument) => Ok(Expr::Log(boxed(base)?, boxed(argument)?)),
        Expr::Abs(argument) => Ok(Expr::Abs(boxed(argument)?)),
    }
}

pub fn ln(argument: Expr) -> Result<Expr> {
    match &argument {
        Expr::Num(q) => {
            if q.is_zero() {
                return Err(EvaluationError::Undefined);
            }
            if q.is_negative() {
                return Err(EvaluationError::NotReal);
            }
            if q.is_one() {
                return Ok(int(0));
            }
            if *q < Rational::one() {
                return neg(ln(Expr::Num(q.recip().unwrap()))?);
            }
            if q.is_integer() {
                if let Some((root, j)) = perfect_power(q.numerator()) {
                    return mul(vec![int(i64::from(j)), Expr::Ln(Box::new(Expr::Num(Rational::integer(false, root))))]);
                }
            }
            Ok(Expr::Ln(Box::new(argument)))
        }
        Expr::Const(Constant::E) => Ok(int(1)),
        Expr::Pow(base, exponent) if known_positive(base) => {
            if **base == Expr::Const(Constant::E) {
                return Ok((**exponent).clone());
            }
            mul(vec![(**exponent).clone(), ln((**base).clone())?])
        }
        _ => Ok(Expr::Ln(Box::new(argument))),
    }
}

fn nat_log10(n: &Nat) -> f64 {
    let text = n.to_string();
    let leading: f64 = text[..text.len().min(15)].parse().unwrap_or(1.0);
    leading.log10() + (text.len() - text.len().min(15)) as f64
}

fn log10_estimate(value: &Rational) -> f64 {
    nat_log10(value.numerator()) - nat_log10(value.denominator())
}

/// Whether `base^n` stays within the exact digit budget, judged from the size
/// of the result rather than from digits × n, which overestimates 10^n twofold.
fn power_fits(base: &Rational, n: i64) -> bool {
    let size = nat_log10(base.numerator()).max(nat_log10(base.denominator()));
    size * n.unsigned_abs() as f64 <= MAX_EXACT_DIGITS as f64
}

/// The integer `m` with `r^m = x`, for positive rationals `r ≠ 1`.
fn exact_exponent(r: &Rational, x: &Rational) -> Option<i64> {
    let m = (log10_estimate(x) / log10_estimate(r)).round();
    if !m.is_finite() || m.abs() > 1e5 || r.digits() as f64 * m.abs() > MAX_EXACT_DIGITS as f64 {
        return None;
    }
    let m = m as i64;
    (r.pow(m)? == *x).then_some(m)
}

pub fn log(base: Expr, argument: Expr) -> Result<Expr> {
    if let Expr::Num(b) = &base {
        if !b.is_positive() || b.is_one() {
            return Err(EvaluationError::Undefined);
        }
    }
    if let Expr::Num(x) = &argument {
        if x.is_zero() {
            return Err(EvaluationError::Undefined);
        }
        if x.is_negative() {
            return Err(EvaluationError::NotReal);
        }
        if x.is_one() {
            return Ok(int(0));
        }
    }
    if base == argument {
        return Ok(int(1));
    }
    if let (Expr::Num(b), Expr::Num(x)) = (&base, &argument) {
        // b = r^i and x = r^m give log_b x = m/i exactly.
        let (root, i) = match (perfect_power(b.numerator()), perfect_power(b.denominator())) {
            _ if !b.is_integer() && !b.numerator().is_one() => (b.clone(), 1),
            (Some((root, i)), _) if b.is_integer() => (Rational::integer(false, root), i),
            (_, Some((root, i))) if b.numerator().is_one() => (Rational::new(false, Nat::one(), root), i),
            _ => (b.clone(), 1),
        };
        if let Some(m) = exact_exponent(&root, x) {
            return Ok(Expr::Num(Rational::fraction(m, u64::from(i))));
        }
    }
    if let Expr::Pow(inner, exponent) = &argument {
        if **inner == base && known_positive(&base) {
            return Ok((**exponent).clone());
        }
    }
    Ok(Expr::Log(Box::new(base), Box::new(argument)))
}

/// |x| as x or −x, with the sign decided on the exact value: |√2 − 2| is 2 − √2.
pub fn abs(value: Expr) -> Result<Expr> {
    if let Expr::Num(q) = &value {
        return Ok(Expr::Num(q.abs()));
    }
    if known_positive(&value) || matches!(value, Expr::Abs(_)) {
        return Ok(value);
    }
    if value.has_unknowns() {
        let even = |e: &Expr| e.as_num().is_some_and(|e| e.is_integer() && e.numerator().is_even());
        return match &value {
            Expr::Pow(_, exponent) if even(exponent) => Ok(value),
            Expr::Pow(base, exponent) if exponent.as_num().is_some_and(Rational::is_integer) => {
                Ok(Expr::Pow(Box::new(abs((**base).clone())?), exponent.clone()))
            }
            // Numbers and even powers leave the bars: |−2x³| = 2|x³|.
            Expr::Mul(factors) => {
                let certain =
                    |f: &Expr| f.as_num().is_some() || known_positive(f) || matches!(f, Expr::Pow(_, e) if even(e));
                let (outside, inside): (Vec<_>, Vec<_>) = factors.iter().cloned().partition(certain);
                if outside.is_empty() || inside.is_empty() {
                    return Ok(if inside.is_empty() {
                        mul(outside.into_iter().map(abs).collect::<Result<_>>()?)?
                    } else {
                        Expr::Abs(Box::new(value))
                    });
                }
                let mut items = outside.into_iter().map(abs).collect::<Result<Vec<_>>>()?;
                items.push(abs(mul(inside)?)?);
                mul(items)
            }
            _ => Ok(Expr::Abs(Box::new(value))),
        };
    }
    match eval::sign(&value)? {
        Some(Ordering::Less) => neg(value),
        Some(_) => Ok(value),
        None => Ok(Expr::Abs(Box::new(value))),
    }
}

/// 3249! is the first factorial beyond 10^9999, the largest order shown.
const MAX_FACTORIAL: u64 = 3248;
/// 5983!! is likewise the first double factorial beyond 10^9999.
const MAX_DOUBLE_FACTORIAL: u64 = 5982;

/// (n + 1/2)! from Γ(1/2) = √π and x! = x·(x − 1)!.
fn half_factorial(n: i64) -> Result<Expr> {
    let mut product = Rational::one();
    let (from, to) = if n >= 0 { (0, n) } else { (n + 1, -1) };
    for k in from..=to {
        product = product.mul(&Rational::from_i64(k).add(&Rational::fraction(1, 2)));
    }
    let coefficient = if n >= 0 { product } else { product.recip().expect("half-integers are not zero") };
    mul(vec![Expr::Num(coefficient), pow(Expr::Const(Constant::Pi), frac(1, 2))?])
}

/// The integer below, above or next to a value, decided on exact numbers.
fn stepped(function: Function, value: Expr) -> Result<Expr> {
    let half = || frac(1, 2);
    match function {
        // Halves round away from zero, as is usual by hand.
        Function::Round => {
            return if eval::sign(&value)? == Some(Ordering::Less) {
                neg(stepped(Function::Floor, add(vec![neg(value)?, half()])?)?)
            } else {
                stepped(Function::Floor, add(vec![value, half()])?)
            };
        }
        Function::Ceil => return neg(stepped(Function::Floor, neg(value)?)?),
        _ => {}
    }
    if let Expr::Num(q) = &value {
        return Ok(Expr::Num(q.floor_split().0));
    }
    let near = eval::approximate(&value)?.precise.to_rational().floor_split().0;
    // The last digit shown may round across an integer, so compare exactly.
    for shift in [0, -1, 1] {
        let candidate = near.add(&Rational::from_i64(shift));
        let above = add(vec![value.clone(), Expr::Num(candidate.neg())])?;
        let below = add(vec![above.clone(), int(-1)])?;
        if matches!(eval::sign(&above)?, Some(Ordering::Greater | Ordering::Equal))
            && eval::sign(&below)? == Some(Ordering::Less)
        {
            return Ok(Expr::Num(candidate));
        }
    }
    Err(EvaluationError::ResourceLimit)
}

/// n! (`step` 1) or n!! (`step` 2) for natural n. Other arguments would need
/// the gamma function.
pub fn factorial(value: Expr, step: u64) -> Result<Expr> {
    let half = Rational::fraction(1, 2);
    if let Some(n) =
        value.as_num().map(|q| q.sub(&half)).and_then(|n| n.to_i64()).filter(|n| step == 1 && n.abs() <= 500)
    {
        return half_factorial(n);
    }
    let Some(q) = value.as_num().filter(|q| q.is_integer()) else {
        return Err(EvaluationError::NotSupported);
    };
    if q.is_negative() {
        return Err(EvaluationError::Undefined);
    }
    let limit = if step == 1 { MAX_FACTORIAL } else { MAX_DOUBLE_FACTORIAL };
    let n = q.numerator().to_u64().filter(|n| *n <= limit).ok_or(EvaluationError::OutOfRange)?;
    let mut product = Nat::one();
    let mut k = n;
    while k > 1 {
        product = product.mul_small(k as u32);
        k -= step;
    }
    Ok(Expr::Num(Rational::integer(false, product)))
}

fn number(value: &Number) -> Expr {
    let mantissa = Rational::parse_decimal(&value.integer, &value.fraction);
    match value.exponent {
        None | Some(0) => Expr::Num(mantissa),
        Some(exponent) => {
            let scale = rational_power(&Rational::from_i64(10), &Rational::from_i64(exponent)).expect("positive base");
            mul(vec![Expr::Num(mantissa), scale]).expect("finite literal")
        }
    }
}

/// Functions defined through others: cot x = cos x/sin x, arsinh x = ln(x + √(x² + 1)).
fn derived(function: Function, x: Expr) -> Result<Expr> {
    let inverse = |value: Expr| {
        if value.is_zero() { Err(EvaluationError::Undefined) } else { pow(value, int(-1)) }
    };
    let square = |x: &Expr| pow(x.clone(), int(2));
    let half = || frac(1, 2);
    match function {
        Function::Cot => mul(vec![trig(Trig::Cos, x.clone())?, inverse(trig(Trig::Sin, x)?)?]),
        Function::Sec => inverse(trig(Trig::Cos, x)?),
        Function::Csc => inverse(trig(Trig::Sin, x)?),
        // The continuous branch, from 0 to π.
        Function::Arccot => add(vec![mul(vec![half(), Expr::Const(Constant::Pi)])?, neg(arc(Arc::Tan, x)?)?]),
        Function::Arcsec => arc(Arc::Cos, inverse(x)?),
        Function::Arccsc => arc(Arc::Sin, inverse(x)?),
        Function::Arsinh => ln(add(vec![x.clone(), pow(add(vec![square(&x)?, int(1)])?, half())?])?),
        Function::Arcosh => ln(add(vec![x.clone(), pow(add(vec![square(&x)?, int(-1)])?, half())?])?),
        Function::Artanh => {
            let bottom = add(vec![int(1), neg(x.clone())?])?;
            mul(vec![half(), ln(mul(vec![add(vec![int(1), x])?, inverse(bottom)?])?)?])
        }
        Function::Sign => match eval::sign(&x)? {
            Some(order) => Ok(int(order as i64)),
            None => Err(EvaluationError::NotSupported),
        },
        Function::Floor | Function::Ceil | Function::Round if x.has_unknowns() => Err(EvaluationError::NotSupported),
        _ => stepped(function, x),
    }
}

/// From the input tree to a canonical value. Angles in degrees become
/// rational multiples of π, which the trigonometric tables recognise.
pub fn lower(node: &Node, degrees: bool) -> Result<Expr> {
    let value = lower_node(node, degrees)?;
    if value.size() > MAX_NODES {
        return Err(EvaluationError::ResourceLimit);
    }
    Ok(value)
}

fn lower_node(node: &Node, degrees: bool) -> Result<Expr> {
    let go = |node: &Node| lower_node(node, degrees);
    match node {
        Node::Number(value) => Ok(number(value)),
        Node::Constant(constant) => Ok(Expr::Const(*constant)),
        Node::Variable(name) => Ok(Expr::Var(*name)),
        Node::Degrees(inner) if degrees => go(inner),
        Node::Degrees(inner) => mul(vec![go(inner)?, frac(1, 180), Expr::Const(Constant::Pi)]),
        Node::Sexagesimal { degrees: whole, minutes, seconds } => {
            let part = |value: &Option<crate::syntax::Number>| value.as_ref().map_or_else(|| int(0), number);
            let value = add(vec![
                number(whole),
                mul(vec![part(minutes), frac(1, 60)])?,
                mul(vec![part(seconds), frac(1, 3600)])?,
            ])?;
            if degrees { Ok(value) } else { mul(vec![value, frac(1, 180), Expr::Const(Constant::Pi)]) }
        }
        Node::Call { .. } => crate::operate::value(node, degrees),
        Node::Imaginary | Node::Infinity | Node::Compare(..) | Node::Chain(..) | Node::System(_) => {
            Err(EvaluationError::NotSupported)
        }
        Node::Matrix { .. } | Node::Transpose(_) => Err(EvaluationError::NotSupported),
        Node::Group(inner, _) | Node::Open(inner, _) | Node::Plus(inner) => go(inner),
        Node::Hole => Err(EvaluationError::syntax(0, crate::SyntaxIssue::Unfinished)),
        Node::Negate(inner) => neg(go(inner)?),
        Node::Add(a, b) => add(vec![go(a)?, go(b)?]),
        Node::Subtract(a, b) => add(vec![go(a)?, neg(go(b)?)?]),
        Node::Multiply(a, b, _) => mul(vec![go(a)?, go(b)?]),
        Node::Divide(a, b, _) => {
            let (numerator, denominator) = (go(a)?, go(b)?);
            if denominator.is_zero() {
                return Err(if numerator.is_zero() {
                    EvaluationError::Indeterminate
                } else {
                    EvaluationError::Undefined
                });
            }
            mul(vec![numerator, pow(denominator, int(-1))?])
        }
        Node::Power(base, exponent) => pow(go(base)?, go(exponent)?),
        Node::Percent(inner) => mul(vec![go(inner)?, frac(1, 100)]),
        Node::Factorial(inner) => factorial(go(inner)?, 1),
        Node::DoubleFactorial(inner) => factorial(go(inner)?, 2),
        Node::Apply(function, argument) => {
            if let Some(determinant) = crate::matrix::bars(node, degrees) {
                return determinant;
            }
            let argument = go(argument)?;
            let angle = |argument: Expr| {
                if degrees { mul(vec![argument, frac(1, 180), Expr::Const(Constant::Pi)]) } else { Ok(argument) }
            };
            let turned = |angle: Expr| {
                if degrees { mul(vec![angle, int(180), pow(Expr::Const(Constant::Pi), int(-1))?]) } else { Ok(angle) }
            };
            match function {
                Function::Sqrt => pow(argument, frac(1, 2)),
                Function::Exp => pow(Expr::Const(Constant::E), argument),
                Function::Ln => ln(argument),
                Function::Sin => trig(Trig::Sin, angle(argument)?),
                Function::Cos => trig(Trig::Cos, angle(argument)?),
                Function::Tan => trig(Trig::Tan, angle(argument)?),
                Function::Abs => abs(argument),
                Function::Arcsin => turned(arc(Arc::Sin, argument)?),
                Function::Arccos => turned(arc(Arc::Cos, argument)?),
                Function::Arctan => turned(arc(Arc::Tan, argument)?),
                Function::Sinh | Function::Cosh | Function::Tanh => hyperbolic(*function, argument),
                Function::Coth => pow(hyperbolic(Function::Tanh, argument)?, int(-1)),
                Function::Sech => pow(hyperbolic(Function::Cosh, argument)?, int(-1)),
                Function::Csch => pow(hyperbolic(Function::Sinh, argument)?, int(-1)),
                Function::Arcoth => derived(Function::Artanh, pow(argument, int(-1))?),
                Function::Arsech => derived(Function::Arcosh, pow(argument, int(-1))?),
                Function::Arcsch => derived(Function::Arsinh, pow(argument, int(-1))?),
                Function::Cot | Function::Sec | Function::Csc => derived(*function, angle(argument)?),
                Function::Arccot | Function::Arcsec | Function::Arccsc => turned(derived(*function, argument)?),
                _ => derived(*function, argument),
            }
        }
        Node::Log { base, argument } => {
            let base = match base {
                Some(base) => go(base)?,
                None => int(10),
            };
            log(base, go(argument)?)
        }
        Node::Root { index, radicand } => {
            let index = go(index)?;
            if index.is_zero() {
                return Err(EvaluationError::Undefined);
            }
            pow(go(radicand)?, pow(index, int(-1))?)
        }
    }
}
