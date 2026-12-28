//! Polynomials in several letters over ℚ, to cancel what a quotient has in common.

use std::collections::BTreeMap;

use crate::algebra::together_denominator;
use crate::error::EvaluationError;
use crate::expr::{Expr, add, int, mul, pow};
use crate::num::Rational;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_ATOMS: usize = 6;
const MAX_TERMS: usize = 120;
const MAX_DEGREE: u32 = 24;
const MAX_DIGITS: usize = 200;

/// Exponents of the atoms, and the coefficient of each product.
type Poly = BTreeMap<Vec<u32>, Rational>;

fn constant(value: Rational, atoms: usize) -> Poly {
    if value.is_zero() { Poly::new() } else { Poly::from([(vec![0; atoms], value)]) }
}

fn fits(p: Poly) -> Option<Poly> {
    let small =
        |(powers, c): (&Vec<u32>, &Rational)| powers.iter().all(|k| *k <= MAX_DEGREE) && c.digits() <= MAX_DIGITS;
    (p.len() <= MAX_TERMS && p.iter().all(small)).then_some(p)
}

fn insert(p: &mut Poly, powers: Vec<u32>, c: &Rational) {
    let sum = p.get(&powers).map_or_else(|| c.clone(), |old| old.add(c));
    if sum.is_zero() {
        p.remove(&powers);
    } else {
        p.insert(powers, sum);
    }
}

fn plus(a: &Poly, b: &Poly) -> Option<Poly> {
    let mut out = a.clone();
    b.iter().for_each(|(powers, c)| insert(&mut out, powers.clone(), c));
    fits(out)
}

fn times(a: &Poly, b: &Poly) -> Option<Poly> {
    let mut out = Poly::new();
    for (p, c) in a {
        for (q, d) in b {
            insert(&mut out, p.iter().zip(q).map(|(x, y)| x + y).collect(), &c.mul(d));
        }
    }
    fits(out)
}

/// a/b when nothing is left over.
fn divided(a: &Poly, b: &Poly) -> Option<Poly> {
    let (lead, c) = b.last_key_value()?;
    let (mut rest, mut out) = (a.clone(), Poly::new());
    while let Some((top, d)) = rest.last_key_value() {
        let powers: Vec<u32> = top.iter().zip(lead).map(|(x, y)| x.checked_sub(*y)).collect::<Option<_>>()?;
        let part = Poly::from([(powers.clone(), d.div(c)?.neg())]);
        rest = plus(&rest, &times(&part, b)?)?;
        out.insert(powers, part.into_values().next()?.neg());
    }
    fits(out)
}

/// The coefficients of the powers of one atom, from the lowest.
fn along(p: &Poly, atom: usize) -> Vec<Poly> {
    let degree = p.keys().map(|powers| powers[atom]).max().unwrap_or(0) as usize;
    let mut out = vec![Poly::new(); degree + 1];
    for (powers, c) in p {
        let mut rest = powers.clone();
        rest[atom] = 0;
        out[powers[atom] as usize].insert(rest, c.clone());
    }
    out
}

/// With coefficients whose leading one is 1, so that they do not grow.
fn monic(p: Poly) -> Option<Poly> {
    let inverse = p.last_key_value()?.1.recip()?;
    Some(p.into_iter().map(|(powers, c)| (powers, c.mul(&inverse))).collect())
}

fn content(p: &Poly, atom: usize) -> Option<Poly> {
    let mut parts = along(p, atom).into_iter().filter(|part| !part.is_empty());
    let first = parts.next()?;
    parts.try_fold(first, |so_far, part| gcd(&so_far, &part))
}

/// By remainders in one atom, free at each step of what its coefficients share.
fn gcd(a: &Poly, b: &Poly) -> Option<Poly> {
    if a.is_empty() || b.is_empty() {
        return monic(if a.is_empty() { b.clone() } else { a.clone() });
    }
    let atoms = a.keys().next()?.len();
    let used = |p: &Poly, atom: usize| p.keys().any(|powers| powers[atom] > 0);
    let Some(atom) = (0..atoms).find(|atom| used(a, *atom) || used(b, *atom)) else {
        return Some(constant(Rational::one(), atoms));
    };
    let (of_a, of_b) = (content(a, atom)?, content(b, atom)?);
    let shared = gcd(&of_a, &of_b)?;
    let (mut a, mut b) = (divided(a, &of_a)?, divided(b, &of_b)?);
    loop {
        let (mut top, bottom) = (along(&a, atom), along(&b, atom));
        if top.len() < bottom.len() {
            std::mem::swap(&mut a, &mut b);
            continue;
        }
        if bottom.len() == 1 {
            // Free of the atom and without content: only a constant divides both.
            return monic(shared);
        }
        let lead = bottom.last()?;
        while top.len() >= bottom.len() {
            let first = top.pop()?;
            let shift = top.len() + 1 - bottom.len();
            for (k, part) in top.iter_mut().enumerate() {
                *part = times(part, lead)?;
                if let Some(other) = k.checked_sub(shift).map(|k| &bottom[k]) {
                    let less = times(&first, other)?.into_iter().map(|(powers, c)| (powers, c.neg())).collect();
                    *part = plus(part, &less)?;
                }
            }
            while top.last().is_some_and(Poly::is_empty) {
                top.pop();
            }
        }
        if top.is_empty() {
            return monic(times(&b, &shared)?);
        }
        let mut rest = Poly::new();
        for (k, part) in top.into_iter().enumerate() {
            for (mut powers, c) in part {
                powers[atom] = k as u32;
                rest.insert(powers, c);
            }
        }
        let common = content(&rest, atom)?;
        a = std::mem::replace(&mut b, monic(divided(&rest, &common)?)?);
    }
}

/// One of the two values whose square this is, without the bars of √(a²) = |a|.
pub fn signless_root(value: &Expr) -> Option<Expr> {
    let mut found = Vec::new();
    atoms(value, &mut found);
    if found.is_empty() || found.len() > MAX_ATOMS {
        return None;
    }
    let (top, bottom) = quotient(value, &found)?;
    let (top_scale, top) = root_of(&top)?;
    let (bottom_scale, bottom) = root_of(&bottom)?;
    let scale = pow(Expr::Num(top_scale.div(&bottom_scale)?), crate::algebra::half()).ok()?;
    let (top, bottom) = (written(&top, &found).ok()?, written(&bottom, &found).ok()?);
    let root = mul(vec![scale, top, pow(bottom, int(-1)).ok()?]).ok()?;
    Some(crate::algebra::simplified(&root))
}

/// p as c·q², term by term from the leading one.
fn root_of(p: &Poly) -> Option<(Rational, Poly)> {
    let (lead, scale) = p.last_key_value()?;
    if scale.is_negative() || lead.iter().any(|k| k % 2 == 1) {
        return None;
    }
    let first: Vec<u32> = lead.iter().map(|k| k / 2).collect();
    let monic = monic(p.clone())?;
    let mut root = Poly::from([(first.clone(), Rational::one())]);
    loop {
        let square = times(&root, &root)?.into_iter().map(|(powers, c)| (powers, c.neg())).collect();
        let rest = plus(&monic, &square)?;
        let Some((powers, c)) = rest.last_key_value() else { return Some((scale.clone(), root)) };
        let next: Vec<u32> = powers.iter().zip(&first).map(|(x, y)| x.checked_sub(*y)).collect::<Option<_>>()?;
        // Each term is smaller than the one before, or there is no such root.
        if root.first_key_value().is_some_and(|(last, _)| next >= *last) {
            return None;
        }
        root.insert(next, c.div(&Rational::from_i64(2))?);
    }
}

/// Letters, and roots or functions taken whole.
fn atoms(value: &Expr, found: &mut Vec<Expr>) {
    match value {
        Expr::Num(_) => {}
        Expr::Add(items) | Expr::Mul(items) => items.iter().for_each(|item| atoms(item, found)),
        Expr::Pow(base, e) if e.as_num().is_some_and(Rational::is_integer) => atoms(base, found),
        other if !found.contains(other) => found.push(other.clone()),
        _ => {}
    }
}

fn quotient(value: &Expr, atoms: &[Expr]) -> Option<(Poly, Poly)> {
    let one = || constant(Rational::one(), atoms.len());
    match value {
        Expr::Num(q) => Some((constant(q.clone(), atoms.len()), one())),
        Expr::Add(items) => items.iter().try_fold((Poly::new(), one()), |(top, bottom), item| {
            let (a, b) = quotient(item, atoms)?;
            if b == bottom {
                return Some((plus(&top, &a)?, bottom));
            }
            Some((plus(&times(&top, &b)?, &times(&a, &bottom)?)?, times(&bottom, &b)?))
        }),
        Expr::Mul(items) => items.iter().try_fold((one(), one()), |(top, bottom), item| {
            let (a, b) = quotient(item, atoms)?;
            Some((times(&top, &a)?, times(&bottom, &b)?))
        }),
        Expr::Pow(base, e) if e.as_num().is_some_and(Rational::is_integer) => {
            let n = e.as_num()?.to_i64().filter(|n| n.unsigned_abs() <= u64::from(MAX_DEGREE))?;
            let (a, b) = quotient(base, atoms)?;
            let raised = |p: &Poly| (0..n.unsigned_abs()).try_fold(one(), |so_far, _| times(&so_far, p));
            let (a, b) = (raised(&a)?, raised(&b)?);
            if n < 0 { (!a.is_empty()).then_some((b, a)) } else { Some((a, b)) }
        }
        other => {
            let mut powers = vec![0; atoms.len()];
            powers[atoms.iter().position(|atom| atom == other)?] = 1;
            Some((Poly::from([(powers, Rational::one())]), one()))
        }
    }
}

fn written(p: &Poly, atoms: &[Expr]) -> Result<Expr> {
    let terms = p.iter().map(|(powers, c)| {
        let mut items = vec![Expr::Num(c.clone())];
        for (atom, k) in atoms.iter().zip(powers).filter(|(_, k)| **k > 0) {
            items.push(pow(atom.clone(), int(i64::from(*k)))?);
        }
        mul(items)
    });
    add(terms.collect::<Result<_>>()?)
}

/// Fractions in a denominator, or a denominator that starts with a minus: −ab/(−a − b).
fn untidy(value: &Expr) -> bool {
    let below = |part: &Expr| matches!(part, Expr::Pow(_, e) if e.as_num().is_some_and(Rational::is_negative));
    let nested = match value {
        Expr::Pow(base, _) if below(value) => match &**base {
            Expr::Add(items) => {
                let divided = |item: &Expr| below(item) || matches!(item, Expr::Mul(parts) if parts.iter().any(below));
                items.iter().any(divided) || crate::print::text(base).starts_with('-')
            }
            _ => false,
        },
        _ => false,
    };
    nested || value.children().into_iter().any(untidy)
}

/// 2(a/2 − b)/b, which is (a − 2b)/b.
fn hides_a_fraction(value: &Expr) -> bool {
    let fractional = |item: &Expr| !crate::expr::split_coefficient(item).0.is_integer();
    let Expr::Mul(items) = value else { return false };
    items
        .iter()
        .any(|item| matches!(item, Expr::Add(terms) if terms.iter().any(fractional)) || matches!(item, Expr::Mul(_)))
}

/// The quotient without the factors that both of its parts have, when there
/// are any or it can be tidier: (a² − b²)/(a − b) as a + b.
pub fn reduced(value: &Expr) -> Option<Expr> {
    let mut found = Vec::new();
    atoms(value, &mut found);
    if found.len() > MAX_ATOMS {
        return None;
    }
    let (top, bottom) = quotient(value, &found)?;
    if top.is_empty() || bottom.len() == 1 && bottom.keys().next()?.iter().all(|k| *k == 0) {
        return None;
    }
    let common = gcd(&top, &bottom)?;
    if common.keys().all(|powers| powers.iter().all(|k| *k == 0))
        && !untidy(value)
        && !matches!(value, Expr::Add(_))
        && !hides_a_fraction(value)
    {
        return None;
    }
    let (top, bottom) = (divided(&top, &common)?, divided(&bottom, &common)?);
    // Whole coefficients without a common divisor, the first of the denominator positive.
    let size = |p: &Poly| {
        let mut parts = p.values();
        let first = parts.next().expect("a term").abs();
        parts.fold(first, |a, b| {
            let top = a.numerator().mul(b.denominator()).gcd(&b.numerator().mul(a.denominator()));
            Rational::new(false, top, a.denominator().mul(b.denominator()))
        })
    };
    let scaled = |p: Poly, by: &Rational| -> Poly { p.into_iter().map(|(powers, c)| (powers, c.mul(by))).collect() };
    let (of_top, mut of_bottom) = (size(&top), size(&bottom));
    if written(&bottom, &found).ok().is_some_and(|b| crate::print::text(&b).starts_with('-')) {
        of_bottom = of_bottom.neg();
    }
    let content = of_top.div(&of_bottom)?;
    let above =
        scaled(top, &of_top.recip()?.mul(&Rational::integer(content.is_negative(), content.numerator().clone())));
    let below = scaled(bottom, &of_bottom.recip()?.mul(&Rational::integer(false, content.denominator().clone())));
    let (above, below) = (written(&above, &found).ok()?, written(&below, &found).ok()?);
    if below.as_num().is_some_and(Rational::is_one) {
        return Some(above);
    }
    // A single product in the denominator joins the factors above.
    if !matches!(below, Expr::Add(_)) || !matches!(above, Expr::Add(_)) {
        return mul(vec![above, pow(below, int(-1)).ok()?]).ok().filter(|shown| together_denominator(shown).is_ok());
    }
    Some(Expr::Mul(vec![above, Expr::Pow(Box::new(below), Box::new(int(-1)))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(source: &str) -> Expr {
        crate::expr::lower(&crate::syntax::parse(source).unwrap(), false).unwrap()
    }

    fn shown(value: Option<Expr>) -> String {
        value.map_or("nothing".into(), |value| crate::print::text(&value))
    }

    #[test]
    fn common_factors_cancel() {
        for (source, expected) in [
            ("(a^2-b^2)/(a-b)", "a+b"),
            ("(a*x+a*b)/a", "b+x"),
            ("(a^3-b^3)/(a-b)", "a^2+ab+b^2"),
            ("(a*sqrt(c)+b*sqrt(c))/(a+b)", "√c"),
            ("a/(a+b)", "nothing"),
        ] {
            assert_eq!(shown(reduced(&read(source))), expected, "{source}");
        }
    }

    #[test]
    fn squares_have_a_root() {
        for (source, expected) in [
            ("a^2-2a*b+b^2", "a-b"),
            ("4a^2+4a+1", "2a+1"),
            ("a^2/b^2", "a/b"),
            ("(a-b-1)^2", "a-b-1"),
            ("a^2+b^2", "nothing"),
            ("a^2+a+1", "nothing"),
            ("-a^2", "nothing"),
        ] {
            assert_eq!(shown(signless_root(&read(source))), expected, "{source}");
        }
    }
}
