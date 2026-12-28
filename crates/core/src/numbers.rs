// SPDX-License-Identifier: GPL-3.0-only
//! Whole numbers: primes, divisors, remainders and continued fractions.
//! Adapted from LMath's `enteros` and `continuas`.

use crate::EvaluationError;
use crate::eval;
use crate::expr::{Expr, split_coefficient};
use crate::num::{Nat, Rational};

type Result<T> = std::result::Result<T, EvaluationError>;

const WITNESSES: [u32; 13] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41];
/// Below this bound, passing the test with those thirteen witnesses proves that
/// a number is prime (Sorenson and Webster).
const PROVEN: &str = "3317044064679887385961981";
const MAX_PRIME_DIGITS: usize = 300;
const TRIAL_LIMIT: u32 = 2000;
/// Steps of Pollard's method: enough for a second prime factor of about ten digits.
const RHO_STEPS: usize = 400_000;
const RHO_BATCH: usize = 128;
const MAX_DIVISORS: usize = 2000;
const MAX_GAP: usize = 5000;
pub const MAX_FRACTION_TERMS: usize = 60;
const DECIMAL_TERMS: usize = 10;

fn remainder(a: &Nat, m: &Nat) -> Nat {
    a.divmod(m).1
}

fn times(a: &Nat, b: &Nat, m: &Nat) -> Nat {
    match (a.to_u64(), b.to_u64(), m.to_u64()) {
        (Some(a), Some(b), Some(m)) => Nat::from_u64((u128::from(a) * u128::from(b) % u128::from(m)) as u64),
        _ => remainder(&a.mul(b), m),
    }
}

fn halved(n: &Nat) -> (Nat, bool) {
    let (half, odd) = n.divmod_small(2);
    (half, odd == 1)
}

fn power(a: &Nat, n: &Nat, m: &Nat) -> Nat {
    let (mut result, mut base, mut left) = (remainder(&Nat::one(), m), remainder(a, m), n.clone());
    while !left.is_zero() {
        let (half, odd) = halved(&left);
        if odd {
            result = times(&result, &base, m);
        }
        base = times(&base, &base, m);
        left = half;
    }
    result
}

/// `None` when the test passes for a number too large for it to be a proof.
fn decided_prime(n: &Nat) -> Option<bool> {
    let one = Nat::one();
    if n.is_zero() || n.is_one() {
        return Some(false);
    }
    for p in WITNESSES {
        if n.divmod_small(p).1 == 0 {
            return Some(n.to_u64() == Some(u64::from(p)));
        }
    }
    let last = n.sub(&one);
    let (mut odd, mut twos) = (last.clone(), 0);
    while let (half, false) = halved(&odd) {
        odd = half;
        twos += 1;
    }
    for p in WITNESSES {
        let mut x = power(&Nat::from_u64(u64::from(p)), &odd, n);
        let mut passes = x.is_one() || x == last;
        for _ in 1..twos {
            if passes {
                break;
            }
            x = times(&x, &x, n);
            passes = x == last;
        }
        if !passes {
            return Some(false);
        }
    }
    (*n < Nat::from_digits(PROVEN)).then_some(true)
}

pub fn is_prime(n: &Rational) -> Result<bool> {
    if n.is_negative() {
        return Ok(false);
    }
    if n.numerator().digits() > MAX_PRIME_DIGITS {
        return Err(EvaluationError::ResourceLimit);
    }
    decided_prime(n.numerator()).ok_or(EvaluationError::ResourceLimit)
}

/// The nearest prime above, or below.
pub fn neighbour(n: &Rational, below: bool) -> Result<Rational> {
    let two = Rational::from_i64(2);
    if below && *n <= two {
        return Err(EvaluationError::Undefined);
    }
    if *n < two {
        return Ok(two);
    }
    let step = Rational::from_i64(if below { -1 } else { 1 });
    let mut candidate = n.add(&step);
    for _ in 0..MAX_GAP {
        if is_prime(&candidate)? {
            return Ok(candidate);
        }
        candidate = candidate.add(&step);
    }
    Err(EvaluationError::ResourceLimit)
}

/// A proper divisor of a composite number, by Pollard's method.
fn divisor(n: &Nat, steps: &mut usize) -> Option<Nat> {
    let apart = |x: &Nat, y: &Nat| if x > y { x.sub(y) } else { y.sub(x) };
    for c in 1u64.. {
        let c = Nat::from_u64(c);
        let next = |x: &Nat| remainder(&times(x, x, n).add(&c), n);
        let mut x = Nat::from_u64(2);
        let mut y = x.clone();
        let mut common = Nat::one();
        let mut before = (x.clone(), y.clone());
        while common.is_one() {
            *steps += RHO_BATCH;
            if *steps > RHO_STEPS {
                return None;
            }
            before = (x.clone(), y.clone());
            let mut product = Nat::one();
            for _ in 0..RHO_BATCH {
                x = next(&x);
                y = next(&next(&y));
                product = times(&product, &apart(&x, &y), n);
            }
            common = product.gcd(n);
        }
        if common == *n {
            (x, y) = before;
            common = Nat::one();
            while common.is_one() {
                x = next(&x);
                y = next(&next(&y));
                common = apart(&x, &y).gcd(n);
            }
        }
        if common != *n {
            return Some(common);
        }
    }
    None
}

/// The prime factors of a positive number, or `None` when one is out of reach.
pub fn primes(n: &Nat) -> Option<Vec<(Nat, usize)>> {
    let mut rest = n.clone();
    let mut found: Vec<Nat> = Vec::new();
    let mut p = 2u32;
    while p < TRIAL_LIMIT && !rest.is_one() {
        let (quotient, left) = rest.divmod_small(p);
        if left == 0 {
            found.push(Nat::from_u64(u64::from(p)));
            rest = quotient;
        } else {
            p += if p == 2 { 1 } else { 2 };
        }
    }
    let mut pending = vec![rest];
    let mut steps = 0;
    while let Some(part) = pending.pop() {
        if part.is_one() {
            continue;
        }
        if decided_prime(&part)? {
            found.push(part);
            continue;
        }
        let one = divisor(&part, &mut steps)?;
        pending.push(part.divmod(&one).0);
        pending.push(one);
    }
    found.sort();
    let mut counted: Vec<(Nat, usize)> = Vec::new();
    for p in found {
        match counted.last_mut() {
            Some((last, count)) if *last == p => *count += 1,
            _ => counted.push((p, 1)),
        }
    }
    Some(counted)
}

fn factors(n: &Rational) -> Result<Vec<(Nat, usize)>> {
    if n.is_zero() {
        return Err(EvaluationError::Undefined);
    }
    if n.numerator().digits() > 40 {
        return Err(EvaluationError::ResourceLimit);
    }
    primes(n.numerator()).ok_or(EvaluationError::ResourceLimit)
}

pub fn divisors(n: &Rational) -> Result<Vec<Rational>> {
    let factors = factors(n)?;
    if factors.iter().map(|(_, k)| k + 1).product::<usize>() > MAX_DIVISORS {
        return Err(EvaluationError::ResourceLimit);
    }
    let mut found = vec![Nat::one()];
    for (p, k) in factors {
        found = found.iter().flat_map(|d| (0..=k).map(|i| d.mul(&p.pow(i as u64))).collect::<Vec<_>>()).collect();
    }
    found.sort();
    Ok(found.into_iter().map(|d| Rational::integer(false, d)).collect())
}

/// How many of the numbers from 1 to n share no factor with it.
pub fn totient(n: &Rational) -> Result<Rational> {
    if !n.is_positive() {
        return Err(EvaluationError::Undefined);
    }
    let shrink = |total: Nat, (p, _): (Nat, usize)| total.divmod(&p).0.mul(&p.sub(&Nat::one()));
    Ok(Rational::integer(false, factors(n)?.into_iter().fold(n.numerator().clone(), shrink)))
}

fn modulo(a: &Rational, m: &Rational) -> Result<Rational> {
    if !m.is_positive() {
        return Err(EvaluationError::Undefined);
    }
    let quotient = a.div(m).expect("a positive modulus").floor_split().0;
    Ok(a.sub(&m.mul(&quotient)))
}

/// `(g, s)` with g = gcd(a, b) and a·s ≡ g (mod b), for a and b not negative.
fn bezout(a: &Rational, b: &Rational) -> (Rational, Rational) {
    let (mut r, mut q, mut s, mut u) = (a.clone(), b.clone(), Rational::one(), Rational::zero());
    while !q.is_zero() {
        let c = r.div(&q).expect("not zero").floor_split().0;
        let (r_next, s_next) = (r.sub(&c.mul(&q)), s.sub(&c.mul(&u)));
        (r, q, s, u) = (q, r_next, u, s_next);
    }
    (r, s)
}

/// The x with a·x ≡ 1 (mod m).
pub fn inverse(a: &Rational, m: &Rational) -> Result<Rational> {
    let (common, x) = bezout(&modulo(a, m)?, m);
    if common.is_one() { modulo(&x, m) } else { Err(EvaluationError::Undefined) }
}

pub fn power_modulo(a: &Rational, n: &Rational, m: &Rational) -> Result<Rational> {
    if n.numerator().digits() > MAX_PRIME_DIGITS || m.digits() > MAX_PRIME_DIGITS {
        return Err(EvaluationError::ResourceLimit);
    }
    let base = if n.is_negative() { inverse(a, m)? } else { modulo(a, m)? };
    Ok(Rational::integer(false, power(base.numerator(), n.numerator(), m.numerator())))
}

/// The common solution of x ≡ rᵢ (mod mᵢ) and its modulus. The moduli may share
/// factors, as long as the remainders agree on them.
pub fn congruences(pairs: &[Rational]) -> Result<(Rational, Rational)> {
    let (mut x, mut m) = (Rational::zero(), Rational::one());
    for pair in pairs.chunks_exact(2) {
        let (r, n) = (&pair[0], &pair[1]);
        let r = modulo(r, n)?;
        let (common, s) = bezout(&m, n);
        let steps = r.sub(&x).div(&common).expect("a positive divisor");
        if !steps.is_integer() {
            return Err(EvaluationError::Undefined);
        }
        let joint = m.div(&common).expect("a positive divisor").mul(n);
        if joint.digits() > 2000 {
            return Err(EvaluationError::OutOfRange);
        }
        x = modulo(&x.add(&m.mul(&steps).mul(&s)), &joint)?;
        m = joint;
    }
    Ok((x, m))
}

/// [a₀; a₁, a₂, …].
#[derive(Debug, PartialEq)]
pub struct Continued {
    pub terms: Vec<Rational>,
    /// How many of the last terms repeat for ever.
    pub period: usize,
    /// There are more terms than the ones here.
    pub goes_on: bool,
}

fn of_rational(value: &Rational, most: usize) -> Continued {
    let (mut terms, mut rest) = (Vec::new(), value.clone());
    loop {
        if terms.len() == most {
            return Continued { terms, period: 0, goes_on: true };
        }
        let (whole, part) = rest.floor_split();
        terms.push(whole);
        match part.recip() {
            Some(next) => rest = next,
            None => return Continued { terms, period: 0, goes_on: false },
        }
    }
}

/// `p + q√d` with whole d, not a square.
fn quadratic(value: &Expr) -> Option<(Rational, Rational, Nat)> {
    let root = |term: &Expr| {
        let (q, rest) = split_coefficient(term);
        let (d, index) = rest.radical()?;
        (index.to_u64() == Some(2)).then(|| (q, d.clone()))
    };
    match value {
        Expr::Add(items) => match &items[..] {
            [Expr::Num(p), other] | [other, Expr::Num(p)] => root(other).map(|(q, d)| (p.clone(), q, d)),
            _ => None,
        },
        other => root(other).map(|(q, d)| (Rational::zero(), q, d)),
    }
}

/// The terms of (P + √N)/Q repeat as soon as the same P and Q come back.
fn of_quadratic((p, q, d): (Rational, Rational, Nat), most: usize, with_period: bool) -> Continued {
    let whole = |n: &Nat| Rational::integer(false, n.clone());
    let (over_p, over_q) = (whole(p.denominator()), whole(q.denominator()));
    let sign = Rational::from_i64(if q.is_negative() { -1 } else { 1 });
    let b = whole(q.numerator()).mul(&over_p);
    let mut top = sign.mul(&p).mul(&over_p).mul(&over_q);
    let mut bottom = sign.mul(&over_p).mul(&over_q);
    let mut inside = b.mul(&b).mul(&whole(&d));
    if !inside.sub(&top.mul(&top)).div(&bottom).expect("not zero").is_integer() {
        let k = bottom.abs();
        (top, bottom, inside) = (top.mul(&k), bottom.mul(&k), inside.mul(&k).mul(&k));
    }
    let root = whole(&inside.numerator().root(2));
    let mut terms: Vec<Rational> = Vec::new();
    let mut seen: Vec<(Rational, Rational)> = Vec::new();
    loop {
        let state = (top.clone(), bottom.clone());
        if let Some(first) = seen.iter().position(|old| *old == state).filter(|_| with_period) {
            let mut period = terms.len() - first;
            if first == 0 {
                // The whole part is written apart even when it repeats too: [1; 1, 1, …].
                terms.push(terms[0].clone());
                period = terms.len() - 1;
            }
            return Continued { terms, period, goes_on: false };
        }
        if terms.len() == most {
            return Continued { terms, period: 0, goes_on: true };
        }
        seen.push(state);
        let edge = if bottom.is_negative() { Rational::one() } else { Rational::zero() };
        let term = top.add(&root).add(&edge).div(&bottom).expect("not zero").floor_split().0;
        top = term.mul(&bottom).sub(&top);
        bottom = inside.sub(&top.mul(&top)).div(&bottom).expect("not zero");
        terms.push(term);
    }
}

/// The continued fraction of a number. Without a count, a square root is written
/// up to its period.
pub fn continued(value: &Expr, count: Option<usize>) -> Result<Continued> {
    if let Expr::Num(q) = value {
        return Ok(of_rational(q, count.unwrap_or(MAX_FRACTION_TERMS)));
    }
    if let Some(surd) = quadratic(value) {
        return Ok(of_quadratic(surd, count.unwrap_or(MAX_FRACTION_TERMS), count.is_none()));
    }
    // The terms that both ends of an interval share belong to every number in it.
    let most = count.unwrap_or(DECIMAL_TERMS);
    let precise = eval::approximate(value)?.precise.to_rational();
    let margin = precise.abs().mul(&Rational::from_i64(10).pow(-38).expect("not zero"));
    let (low, high) = (of_rational(&precise.sub(&margin), most), of_rational(&precise.add(&margin), most));
    let terms: Vec<Rational> =
        low.terms.into_iter().zip(high.terms).take_while(|(a, b)| a == b).map(|(a, _)| a).collect();
    if terms.is_empty() || count.is_some_and(|count| terms.len() < count) {
        return Err(EvaluationError::ResourceLimit);
    }
    Ok(Continued { terms, period: 0, goes_on: true })
}

/// The fractions that come from stopping at each term.
pub fn convergents(terms: &[Rational]) -> Vec<Rational> {
    let (mut p, mut q) = ((Rational::one(), Rational::zero()), (Rational::zero(), Rational::one()));
    let mut found = Vec::with_capacity(terms.len());
    for a in terms {
        p = (a.mul(&p.0).add(&p.1), p.0);
        q = (a.mul(&q.0).add(&q.1), q.0);
        found.push(p.0.div(&q.0).expect("denominators grow"));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(digits: &str) -> Rational {
        Rational::integer(false, Nat::from_digits(digits))
    }

    #[test]
    fn primes_agree_with_a_sieve() {
        let mut composite = vec![false; 5000];
        for n in 2..5000usize {
            assert_eq!(is_prime(&Rational::from_i64(n as i64)), Ok(!composite[n]), "{n}");
            (2 * n..5000).step_by(n).for_each(|m| composite[m] = true);
        }
        // Strong pseudoprimes to the first bases, and a large prime.
        for (n, prime) in [("3215031751", false), ("341550071728321", false), ("1000000000000000003", true)] {
            assert_eq!(is_prime(&whole(n)), Ok(prime), "{n}");
        }
    }

    #[test]
    fn factors_multiply_back() {
        for digits in
            ["2", "4", "9409", "1000003000002", "18446744073709551615", "10000000016000000063", "121932631112635269"]
        {
            let n = Nat::from_digits(digits);
            let found = primes(&n).unwrap_or_else(|| panic!("{digits}"));
            let product = found.iter().fold(Nat::one(), |acc, (p, k)| acc.mul(&p.pow(*k as u64)));
            assert_eq!(product, n);
            assert!(found.iter().all(|(p, _)| decided_prime(p) == Some(true)), "{digits}");
            assert!(found.windows(2).all(|pair| pair[0].0 < pair[1].0), "{digits}");
        }
    }

    #[test]
    fn remainders_agree_with_counting() {
        let q = Rational::from_i64;
        for m in 1..40i64 {
            let units = (1..=m).filter(|a| Nat::from_u64(*a as u64).gcd(&Nat::from_u64(m as u64)).is_one()).count();
            assert_eq!(totient(&q(m)), Ok(q(units as i64)));
            for a in -10..40i64 {
                let expected = (0..m).find(|x| (a * x - 1).rem_euclid(m) == 0).map(q);
                assert_eq!(inverse(&q(a), &q(m)).ok(), expected, "{a} mod {m}");
            }
        }
        for (r, m, s, n) in
            (0..6).flat_map(|r| (1..7).flat_map(move |m| (0..6).flat_map(move |s| (1..7).map(move |n| (r, m, s, n)))))
        {
            let found = congruences(&[q(r), q(m), q(s), q(n)]).ok().map(|(x, _)| x);
            let expected = (0..m * n).find(|x| (x - r) % m == 0 && (x - s) % n == 0).map(q);
            assert_eq!(found, expected, "{r} mod {m}, {s} mod {n}");
        }
    }
}
