// SPDX-License-Identifier: GPL-3.0-only
//! Polynomials in one unknown with rational coefficients: exact division,
//! factorisation over ℚ and real roots isolated with Sturm sequences.
//! Adapted from LMath's `polinomio`, `factorizacionRacional` and `raicesReales`.

use crate::num::{Nat, Rational};

/// Coefficients from the constant term up, without leading zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Poly(Vec<Rational>);

pub const MAX_DEGREE: usize = 64;
/// Splitting tries subsets of the roots, so it stops at this degree.
const MAX_SPLIT_DEGREE: usize = 12;

impl Poly {
    pub fn new(mut coefficients: Vec<Rational>) -> Poly {
        while coefficients.last().is_some_and(Rational::is_zero) {
            coefficients.pop();
        }
        Poly(coefficients)
    }

    pub fn constant(value: Rational) -> Poly {
        Poly::new(vec![value])
    }

    pub fn unknown() -> Poly {
        Poly(vec![Rational::zero(), Rational::one()])
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }

    /// The degree, counting zero as a constant.
    pub fn degree(&self) -> usize {
        self.0.len().saturating_sub(1)
    }

    pub fn coefficients(&self) -> &[Rational] {
        &self.0
    }

    pub fn coefficient(&self, power: usize) -> Rational {
        self.0.get(power).cloned().unwrap_or_else(Rational::zero)
    }

    pub fn lead(&self) -> Rational {
        self.0.last().cloned().unwrap_or_else(Rational::zero)
    }

    pub fn add(&self, other: &Poly) -> Poly {
        let length = self.0.len().max(other.0.len());
        Poly::new((0..length).map(|i| self.coefficient(i).add(&other.coefficient(i))).collect())
    }

    pub fn sub(&self, other: &Poly) -> Poly {
        self.add(&other.scale(&Rational::from_i64(-1)))
    }

    pub fn scale(&self, factor: &Rational) -> Poly {
        Poly::new(self.0.iter().map(|c| c.mul(factor)).collect())
    }

    pub fn mul(&self, other: &Poly) -> Poly {
        if self.is_zero() || other.is_zero() {
            return Poly(Vec::new());
        }
        let mut product = vec![Rational::zero(); self.0.len() + other.0.len() - 1];
        for (i, a) in self.0.iter().enumerate().filter(|(_, a)| !a.is_zero()) {
            for (j, b) in other.0.iter().enumerate() {
                product[i + j] = product[i + j].add(&a.mul(b));
            }
        }
        Poly::new(product)
    }

    pub fn pow(&self, exponent: usize) -> Poly {
        (0..exponent).fold(Poly::constant(Rational::one()), |acc, _| acc.mul(self))
    }

    /// Quotient and remainder. The divisor is not zero.
    pub fn divmod(&self, divisor: &Poly) -> (Poly, Poly) {
        let inverse = divisor.lead().recip().expect("nonzero divisor");
        let mut rest = self.0.clone();
        let size = divisor.0.len();
        let mut quotient = vec![Rational::zero(); (rest.len() + 1).saturating_sub(size)];
        while rest.len() >= size {
            let shift = rest.len() - size;
            let factor = rest.last().unwrap().mul(&inverse);
            for (i, c) in divisor.0.iter().enumerate() {
                rest[shift + i] = rest[shift + i].sub(&c.mul(&factor));
            }
            quotient[shift] = factor;
            rest.pop();
        }
        (Poly::new(quotient), Poly::new(rest))
    }

    pub fn exact_div(&self, divisor: &Poly) -> Option<Poly> {
        let (quotient, rest) = self.divmod(divisor);
        rest.is_zero().then_some(quotient)
    }

    pub fn monic(&self) -> Poly {
        self.lead().recip().map_or_else(|| self.clone(), |inverse| self.scale(&inverse))
    }

    pub fn gcd(&self, other: &Poly) -> Poly {
        let (mut a, mut b) = (self.monic(), other.monic());
        while !b.is_zero() {
            let rest = a.divmod(&b).1.monic();
            a = b;
            b = rest;
        }
        a
    }

    pub fn derivative(&self) -> Poly {
        Poly::new(self.0.iter().enumerate().skip(1).map(|(i, c)| c.mul(&Rational::from_i64(i as i64))).collect())
    }

    pub fn eval(&self, x: &Rational) -> Rational {
        let (value, unit) = self.scaled(x);
        Rational::new(value.is_negative(), value.numerator().clone(), unit)
    }

    /// The value at x as an integer over another one, not reduced: one common
    /// divisor per step is most of the work when the degree is high.
    fn scaled(&self, x: &Rational) -> (Rational, Nat) {
        let shared =
            self.0.iter().fold(Nat::one(), |all, c| all.mul(&c.denominator().divmod(&all.gcd(c.denominator())).0));
        let (a, b) = (Rational::integer(x.is_negative(), x.numerator().clone()), x.denominator());
        let mut unit = shared.clone();
        let mut value = Rational::zero();
        for (i, c) in self.0.iter().rev().enumerate() {
            if i > 0 {
                value = value.mul(&a);
                unit = unit.mul(b);
            }
            if !c.is_zero() {
                let size = c.numerator().mul(&unit.divmod(c.denominator()).0);
                value = value.add(&Rational::integer(c.is_negative(), size));
            }
        }
        (value, unit)
    }

    fn sign(&self, x: &Rational) -> std::cmp::Ordering {
        let value = self.scaled(x).0;
        compare(&value, &Rational::zero())
    }

    /// `(c, p)` with `self = c·p`, where p has integer coefficients without a
    /// common divisor and a positive leading one.
    pub fn primitive(&self) -> (Rational, Poly) {
        let lcm = self.0.iter().fold(Nat::one(), |acc, c| {
            let g = acc.gcd(c.denominator());
            acc.mul(&c.denominator().divmod(&g).0)
        });
        let whole = self.scale(&Rational::integer(false, lcm.clone()));
        let common = whole.0.iter().fold(Nat::from_u64(0), |acc, c| acc.gcd(c.numerator()));
        let mut content = Rational::new(false, common, lcm);
        if self.lead().is_negative() {
            content = content.neg();
        }
        let inverse = content.recip().unwrap_or_else(Rational::one);
        (content, self.scale(&inverse))
    }

    /// Yun's algorithm: factors without repeated roots and their multiplicity.
    fn squarefree(&self) -> Vec<(Poly, usize)> {
        let mut parts = Vec::new();
        let slope = self.derivative();
        let common = self.gcd(&slope);
        let mut b = self.divmod(&common).0;
        let mut d = slope.divmod(&common).0.sub(&b.derivative());
        let mut multiplicity = 1;
        while b.degree() > 0 {
            let a = b.gcd(&d);
            b = b.divmod(&a).0;
            d = d.divmod(&a).0.sub(&b.derivative());
            if a.degree() > 0 {
                parts.push((a, multiplicity));
            }
            multiplicity += 1;
        }
        parts
    }

    /// `(c, factors)` with `self = c·∏ pᵏ`. Every factor is primitive and the
    /// product is exact; factors of high degree may be left unsplit.
    pub fn factor(&self) -> (Rational, Vec<(Poly, usize)>) {
        let mut factors = Vec::new();
        for (part, multiplicity) in self.squarefree() {
            for factor in split(&part.primitive().1) {
                factors.push((factor, multiplicity));
            }
        }
        factors.sort_by_key(|(p, _)| (p.degree(), size(p)));
        let product = factors.iter().fold(Poly::constant(Rational::one()), |acc, (p, k)| acc.mul(&p.pow(*k)));
        let content = self.lead().div(&product.lead()).unwrap_or_else(Rational::zero);
        (content, factors)
    }

    fn sturm(&self) -> Vec<Poly> {
        let mut chain = vec![self.clone(), self.derivative()];
        loop {
            let last = chain.len() - 1;
            if chain[last].is_zero() {
                chain.pop();
                return chain;
            }
            let rest = chain[last - 1].divmod(&chain[last]).1;
            // Only signs matter, so a positive factor keeps the numbers short.
            let content = rest.primitive().0.abs();
            chain.push(rest.scale(&content.recip().map_or_else(Rational::one, |c| c.neg())));
        }
    }

    /// The only root between two points, by Newton's method from a double.
    /// `None` when the sign on both sides of the result does not prove it.
    fn refined(&self, low: &Rational, high: &Rational, digits: usize) -> Option<Rational> {
        let coefficients: Vec<f64> = self.0.iter().map(to_f64).collect();
        let at = |x: f64| coefficients.iter().rev().fold(0.0, |acc, c| acc * x + c);
        let (mut a, mut b) = (to_f64(low), to_f64(high));
        let falls = at(a) > 0.0;
        if falls == (at(b) > 0.0) {
            return None;
        }
        for _ in 0..100 {
            let middle = (a + b) / 2.0;
            if (at(middle) > 0.0) == falls { a = middle } else { b = middle }
        }
        let rounded = |q: &Rational, digits: usize| {
            let unit = Nat::pow10(digits);
            let whole = q.abs().mul(&Rational::new(false, unit.clone(), Nat::one())).floor_split().0;
            let near = Rational::new(false, whole.numerator().clone(), unit);
            if q.is_negative() { near.neg() } else { near }
        };
        let text = format!("{:.18}", a.abs());
        let (whole, fraction) = text.split_once('.')?;
        let start = Rational::parse_decimal(whole, fraction);
        let mut x = if a < 0.0 { start.neg() } else { start };
        let slope = self.derivative();
        for precision in [32, 64, digits + 8] {
            let precision = precision.min(digits + 8);
            let ((above, unit), (below, other)) = (self.scaled(&x), slope.scaled(&x));
            if below.is_zero() {
                return None;
            }
            let size = above.numerator().mul(&other).mul(&Nat::pow10(precision + 2));
            let size = size.divmod(&below.numerator().mul(&unit)).0;
            let step = Rational::new(above.is_negative() != below.is_negative(), size, Nat::pow10(precision + 2));
            x = rounded(&x.sub(&step), precision);
        }
        let margin = Rational::new(false, Nat::one(), Nat::pow10(digits + 1));
        let (before, after) = (x.sub(&margin), x.add(&margin));
        let proven = compare(&before, low).is_gt()
            && compare(&after, high).is_lt()
            && self.sign(&before).is_lt() != self.sign(&after).is_lt();
        proven.then_some(x)
    }

    /// Real roots of a polynomial without repeated ones, in order, each as a
    /// rational number closer to the root than 10^-`digits`.
    pub fn real_roots(&self, digits: usize) -> Vec<Rational> {
        if self.degree() == 0 {
            return Vec::new();
        }
        let chain = self.sturm();
        let changes = |x: &Rational| {
            let signs: Vec<bool> =
                chain.iter().map(|p| p.sign(x)).filter(|sign| sign.is_ne()).map(|sign| sign.is_lt()).collect();
            signs.windows(2).filter(|pair| pair[0] != pair[1]).count()
        };
        // Cauchy's bound on the size of every root.
        let lead = self.lead().abs();
        let largest = self.0.iter().map(|c| c.abs().div(&lead).unwrap()).max_by(compare).unwrap();
        let bound = largest.floor_split().0.add(&Rational::from_i64(2));
        let half = Rational::fraction(1, 2);
        let tolerance = Rational::new(false, Nat::one(), Nat::pow10(digits));
        let mut pending = vec![(bound.neg(), bound)];
        let mut roots = Vec::new();
        while let Some((low, high)) = pending.pop() {
            let count = changes(&low).saturating_sub(changes(&high));
            if count == 0 {
                continue;
            }
            let middle = low.add(&high).mul(&half);
            if count > 1 {
                pending.push((low, middle.clone()));
                pending.push((middle, high));
                continue;
            }
            if let Some(root) = self.refined(&low, &high, digits) {
                roots.push(root);
                continue;
            }
            // One root in (low, high]: bisect on the sign.
            let (mut low, mut high) = (low, high);
            if self.sign(&high).is_eq() {
                roots.push(high);
                continue;
            }
            let above = self.sign(&high).is_lt();
            while compare(&high.sub(&low), &tolerance).is_gt() {
                let middle = low.add(&high).mul(&half);
                let sign = self.sign(&middle);
                if sign.is_eq() {
                    low = middle.clone();
                    high = middle;
                } else if sign.is_lt() == above {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            roots.push(low.add(&high).mul(&half));
        }
        roots.sort_by(compare);
        roots
    }
}

pub fn compare(a: &Rational, b: &Rational) -> std::cmp::Ordering {
    a.cmp(b)
}

fn size(p: &Poly) -> (usize, String) {
    let text = p.0.iter().map(|c| c.abs().numerator().to_string()).collect::<Vec<_>>().join(",");
    (text.len(), text)
}

/// The nearest double, for estimates only.
pub fn to_f64(q: &Rational) -> f64 {
    let scientific = |n: &Nat| {
        let text = n.to_string();
        let kept = text.len().min(17);
        (text[..kept].parse::<f64>().unwrap_or(0.0), (text.len() - kept) as i32)
    };
    let ((a, i), (b, j)) = (scientific(q.numerator()), scientific(q.denominator()));
    let value = a / b * 10f64.powi(i - j);
    if q.is_negative() { -value } else { value }
}

type Complex = (f64, f64);

fn times(a: Complex, b: Complex) -> Complex {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

/// All complex roots at once, by the Durand–Kerner iteration, of a polynomial
/// given from its constant term up.
pub fn complex_roots(coefficients: &[Complex]) -> Option<Vec<Complex>> {
    let lead = coefficients.last()?;
    let size = lead.0 * lead.0 + lead.1 * lead.1;
    let monic: Vec<Complex> = coefficients.iter().map(|c| times(*c, (lead.0 / size, -lead.1 / size))).collect();
    if monic.iter().any(|c| !c.0.is_finite() || !c.1.is_finite()) {
        return None;
    }
    let n = monic.len() - 1;
    let radius = 1.0 + monic[..n].iter().fold(0.0f64, |m, c| m.max(c.0.hypot(c.1)));
    let radius = radius.min(monic[0].0.hypot(monic[0].1).powf(1.0 / n as f64).max(1.0) * 2.0);
    let mut roots: Vec<Complex> = (0..n)
        .map(|k| {
            let angle = std::f64::consts::TAU * k as f64 / n as f64 + 0.4;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    for _ in 0..500 {
        let mut moved = 0.0f64;
        for i in 0..n {
            let z = roots[i];
            let value = monic.iter().rev().fold((0.0, 0.0), |acc, c| {
                let t = times(acc, z);
                (t.0 + c.0, t.1 + c.1)
            });
            let below =
                (0..n).filter(|j| *j != i).fold((1.0, 0.0), |acc, j| times(acc, (z.0 - roots[j].0, z.1 - roots[j].1)));
            let norm = below.0 * below.0 + below.1 * below.1;
            if norm == 0.0 {
                return None;
            }
            let step = times(value, (below.0 / norm, -below.1 / norm));
            roots[i] = (z.0 - step.0, z.1 - step.1);
            moved = moved.max(step.0.abs() + step.1.abs());
        }
        if !moved.is_finite() {
            return None;
        }
        if moved < 1e-15 * radius {
            break;
        }
    }
    Some(roots)
}

/// Splits an integer polynomial without repeated roots. A factor over ℚ is
/// the product of some of the complex roots: the subsets whose product rounds
/// to integers are candidates, and only an exact division accepts one.
fn split(p: &Poly) -> Vec<Poly> {
    if p.degree() < 2 || p.degree() > MAX_SPLIT_DEGREE {
        return vec![p.clone()];
    }
    if p.coefficient(0).is_zero() {
        let rest = p.divmod(&Poly::unknown()).0;
        return [vec![Poly::unknown()], split(&rest)].concat();
    }
    let coefficients: Vec<Complex> = p.0.iter().map(|c| (to_f64(c), 0.0)).collect();
    let Some(roots) = complex_roots(&coefficients) else { return vec![p.clone()] };
    let (n, lead) = (roots.len(), to_f64(&p.lead()));
    let mut subsets: Vec<u32> = (1..1u32 << n).filter(|s| s.count_ones() as usize <= n / 2).collect();
    subsets.sort_by_key(|s| s.count_ones());
    for subset in subsets {
        let mut product: Vec<Complex> = vec![(lead, 0.0)];
        for root in roots.iter().enumerate().filter(|(i, _)| subset >> i & 1 == 1).map(|(_, r)| *r) {
            let mut next = vec![(0.0, 0.0); product.len() + 1];
            for (i, c) in product.iter().enumerate() {
                next[i + 1] = (next[i + 1].0 + c.0, next[i + 1].1 + c.1);
                let t = times(*c, root);
                next[i] = (next[i].0 - t.0, next[i].1 - t.1);
            }
            product = next;
        }
        let whole = |c: &Complex| {
            let scale = 1.0 + c.0.abs();
            c.1.abs() < 1e-5 * scale && (c.0 - c.0.round()).abs() < 1e-5 * scale && c.0.abs() < 9e15
        };
        if !product.iter().all(whole) {
            continue;
        }
        let candidate = Poly::new(product.iter().map(|c| Rational::from_i64(c.0.round() as i64)).collect());
        if candidate.degree() == 0 {
            continue;
        }
        let candidate = candidate.primitive().1;
        if let Some(quotient) = p.exact_div(&candidate) {
            return [vec![candidate], split(&quotient.primitive().1)].concat();
        }
    }
    vec![p.clone()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(coefficients: &[i64]) -> Poly {
        Poly::new(coefficients.iter().map(|c| Rational::from_i64(*c)).collect())
    }

    #[test]
    fn factorisation_is_exact() {
        let shapes = |p: &Poly| p.factor().1.iter().map(|(f, k)| (f.degree(), *k)).collect::<Vec<_>>();
        assert_eq!(shapes(&poly(&[-1, 0, 0, 0, 1])), [(1, 1), (1, 1), (2, 1)]);
        assert_eq!(shapes(&poly(&[4, 0, 0, 0, 1])), [(2, 1), (2, 1)]);
        assert_eq!(shapes(&poly(&[1, 0, 0, 0, 1])), [(4, 1)]);
        assert_eq!(shapes(&poly(&[1, 1]).pow(5)), [(1, 5)]);
        let p = poly(&[-6, 11, -6, 1]).mul(&poly(&[-3, 0, 2]));
        let (content, factors) = p.factor();
        let back = factors.iter().fold(Poly::constant(content), |acc, (f, k)| acc.mul(&f.pow(*k)));
        assert_eq!(back, p);
        assert_eq!(factors.len(), 4);
    }

    #[test]
    fn sturm_finds_every_real_root() {
        let roots = poly(&[1, -3, 0, 1]).real_roots(20);
        let values: Vec<f64> = roots.iter().map(to_f64).collect();
        assert_eq!(values.len(), 3);
        for (value, expected) in values.iter().zip([-1.879385241571817, 0.347296355333861, 1.532088886237956]) {
            assert!((value - expected).abs() < 1e-14);
        }
        assert!(poly(&[1, 0, 1]).real_roots(10).is_empty());
    }
}
