// SPDX-License-Identifier: GPL-3.0-only
//! Natural numbers of any size, stored as little-endian base-10⁹ limbs so that
//! decimal shifts and printing never need a radix conversion.

use std::cmp::Ordering;
use std::fmt;

const BASE: u64 = 1_000_000_000;
const LIMB_DIGITS: usize = 9;
const POW10: [u32; 10] = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000, 100_000_000, 1_000_000_000];

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Nat {
    limbs: Vec<u32>,
}

impl Nat {
    pub const fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    pub fn one() -> Self {
        Self::from_u64(1)
    }

    pub fn from_u64(mut value: u64) -> Self {
        let mut limbs = Vec::new();
        while value > 0 {
            limbs.push((value % BASE) as u32);
            value /= BASE;
        }
        Self { limbs }
    }

    /// `digits` must be ASCII decimal digits.
    pub fn from_digits(digits: &str) -> Self {
        let bytes = digits.as_bytes();
        let mut limbs = Vec::with_capacity(bytes.len() / LIMB_DIGITS + 1);
        let mut end = bytes.len();
        while end > 0 {
            let start = end.saturating_sub(LIMB_DIGITS);
            limbs.push(bytes[start..end].iter().fold(0, |value, byte| value * 10 + u32::from(byte - b'0')));
            end = start;
        }
        Self { limbs }.trimmed()
    }

    pub fn pow10(exponent: usize) -> Self {
        Self::one().mul_pow10(exponent)
    }

    fn trimmed(mut self) -> Self {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        self
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn is_one(&self) -> bool {
        self.limbs == [1]
    }

    pub fn is_even(&self) -> bool {
        self.limbs.first().is_none_or(|limb| limb % 2 == 0)
    }

    pub fn to_u64(&self) -> Option<u64> {
        if self.limbs.len() > 3 {
            return None;
        }
        let value =
            self.limbs.iter().rev().fold(0u128, |value, &limb| value * u128::from(BASE as u32) + u128::from(limb));
        u64::try_from(value).ok()
    }

    /// Number of decimal digits; zero has none.
    pub fn digits(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() - 1) * LIMB_DIGITS + POW10.iter().take_while(|&&p| p <= top).count(),
        }
    }

    pub fn trailing_zeros(&self) -> usize {
        let mut count = 0;
        for &limb in &self.limbs {
            if limb == 0 {
                count += LIMB_DIGITS;
                continue;
            }
            let mut limb = limb;
            while limb % 10 == 0 {
                limb /= 10;
                count += 1;
            }
            break;
        }
        count
    }

    pub fn add(&self, other: &Nat) -> Nat {
        let (long, short) = if self.limbs.len() >= other.limbs.len() { (self, other) } else { (other, self) };
        let mut limbs = Vec::with_capacity(long.limbs.len() + 1);
        let mut carry = 0u64;
        for (index, &limb) in long.limbs.iter().enumerate() {
            let sum = u64::from(limb) + u64::from(short.limbs.get(index).copied().unwrap_or(0)) + carry;
            limbs.push((sum % BASE) as u32);
            carry = sum / BASE;
        }
        if carry > 0 {
            limbs.push(carry as u32);
        }
        Nat { limbs }
    }

    /// Panics when `other > self`: callers compare first.
    pub fn sub(&self, other: &Nat) -> Nat {
        assert!(*self >= *other, "natural subtraction underflow");
        let mut limbs = Vec::with_capacity(self.limbs.len());
        let mut borrow = 0i64;
        for (index, &limb) in self.limbs.iter().enumerate() {
            let mut difference = i64::from(limb) - i64::from(other.limbs.get(index).copied().unwrap_or(0)) - borrow;
            borrow = i64::from(difference < 0);
            if difference < 0 {
                difference += BASE as i64;
            }
            limbs.push(difference as u32);
        }
        Nat { limbs }.trimmed()
    }

    pub fn mul(&self, other: &Nat) -> Nat {
        if self.is_zero() || other.is_zero() {
            return Nat::zero();
        }
        let mut wide = vec![0u64; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let product = wide[i + j] + u64::from(a) * u64::from(b) + carry;
                wide[i + j] = product % BASE;
                carry = product / BASE;
            }
            let mut k = i + other.limbs.len();
            while carry > 0 {
                let sum = wide[k] + carry;
                wide[k] = sum % BASE;
                carry = sum / BASE;
                k += 1;
            }
        }
        Nat { limbs: wide.into_iter().map(|limb| limb as u32).collect() }.trimmed()
    }

    pub fn mul_small(&self, factor: u32) -> Nat {
        if factor == 0 || self.is_zero() {
            return Nat::zero();
        }
        let mut limbs = Vec::with_capacity(self.limbs.len() + 1);
        let mut carry = 0u64;
        for &limb in &self.limbs {
            let product = u64::from(limb) * u64::from(factor) + carry;
            limbs.push((product % BASE) as u32);
            carry = product / BASE;
        }
        while carry > 0 {
            limbs.push((carry % BASE) as u32);
            carry /= BASE;
        }
        Nat { limbs }
    }

    pub fn divmod_small(&self, divisor: u32) -> (Nat, u32) {
        assert!(divisor != 0, "division by zero");
        let mut limbs = vec![0u32; self.limbs.len()];
        let mut remainder = 0u64;
        for index in (0..self.limbs.len()).rev() {
            let current = remainder * BASE + u64::from(self.limbs[index]);
            limbs[index] = (current / u64::from(divisor)) as u32;
            remainder = current % u64::from(divisor);
        }
        (Nat { limbs }.trimmed(), remainder as u32)
    }

    /// Knuth's algorithm D in base 10⁹.
    pub fn divmod(&self, divisor: &Nat) -> (Nat, Nat) {
        assert!(!divisor.is_zero(), "division by zero");
        if self < divisor {
            return (Nat::zero(), self.clone());
        }
        if divisor.limbs.len() == 1 {
            let (quotient, remainder) = self.divmod_small(divisor.limbs[0]);
            return (quotient, Nat::from_u64(u64::from(remainder)));
        }
        let scale = (BASE / (u64::from(*divisor.limbs.last().unwrap()) + 1)) as u32;
        let v = divisor.mul_small(scale).limbs;
        let mut u = self.mul_small(scale).limbs;
        u.push(0);
        let n = v.len();
        let m = u.len() - n - 1;
        let base = BASE as i64;
        let mut quotient = vec![0u32; m + 1];
        for j in (0..=m).rev() {
            let numerator = i64::from(u[j + n]) * base + i64::from(u[j + n - 1]);
            let mut qhat = numerator / i64::from(v[n - 1]);
            let mut rhat = numerator % i64::from(v[n - 1]);
            while qhat >= base || qhat * i64::from(v[n - 2]) > rhat * base + i64::from(u[j + n - 2]) {
                qhat -= 1;
                rhat += i64::from(v[n - 1]);
                if rhat >= base {
                    break;
                }
            }
            let mut borrow = 0i64;
            let mut carry = 0i64;
            for i in 0..n {
                let product = qhat * i64::from(v[i]) + carry;
                carry = product / base;
                let mut difference = i64::from(u[i + j]) - product % base - borrow;
                borrow = i64::from(difference < 0);
                if difference < 0 {
                    difference += base;
                }
                u[i + j] = difference as u32;
            }
            let mut top = i64::from(u[j + n]) - carry - borrow;
            if top < 0 {
                top += base;
                qhat -= 1;
                let mut carry = 0i64;
                for i in 0..n {
                    let sum = i64::from(u[i + j]) + i64::from(v[i]) + carry;
                    u[i + j] = (sum % base) as u32;
                    carry = sum / base;
                }
                top = (top + carry) % base;
            }
            u[j + n] = top as u32;
            quotient[j] = qhat as u32;
        }
        u.truncate(n);
        let (remainder, _) = Nat { limbs: u }.trimmed().divmod_small(scale);
        (Nat { limbs: quotient }.trimmed(), remainder)
    }

    pub fn mul_pow10(&self, exponent: usize) -> Nat {
        if self.is_zero() {
            return Nat::zero();
        }
        let mut limbs = vec![0u32; exponent / LIMB_DIGITS];
        limbs.extend_from_slice(&self.mul_small(POW10[exponent % LIMB_DIGITS]).limbs);
        Nat { limbs }
    }

    pub fn divmod_pow10(&self, exponent: usize) -> (Nat, Nat) {
        let whole = exponent / LIMB_DIGITS;
        if whole >= self.limbs.len() {
            return (Nat::zero(), self.clone());
        }
        let low = Nat { limbs: self.limbs[..whole].to_vec() }.trimmed();
        let high = Nat { limbs: self.limbs[whole..].to_vec() };
        let (quotient, remainder) = high.divmod_small(POW10[exponent % LIMB_DIGITS]);
        let mut remainder = Nat::from_u64(u64::from(remainder));
        if !remainder.is_zero() {
            let mut limbs = vec![0u32; whole];
            limbs.extend_from_slice(&remainder.limbs);
            remainder = Nat { limbs };
        }
        (quotient, remainder.add(&low))
    }

    pub fn pow(&self, mut exponent: u64) -> Nat {
        let mut result = Nat::one();
        let mut base = self.clone();
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = result.mul(&base);
            }
            exponent >>= 1;
            if exponent > 0 {
                base = base.mul(&base);
            }
        }
        result
    }

    pub fn gcd(&self, other: &Nat) -> Nat {
        let (mut a, mut b) = (self.clone(), other.clone());
        while !b.is_zero() {
            let remainder = a.divmod(&b).1;
            a = b;
            b = remainder;
        }
        a
    }

    /// ⌊ⁿ√self⌋ by Newton's iteration from an overestimate.
    pub fn root(&self, n: u32) -> Nat {
        if self.is_zero() || n == 1 {
            return self.clone();
        }
        let mut x = Nat::pow10(self.digits().div_ceil(n as usize));
        loop {
            let power = x.pow(u64::from(n - 1));
            let y = x.mul_small(n - 1).add(&self.divmod(&power).0).divmod_small(n).0;
            if y >= x {
                return x;
            }
            x = y;
        }
    }

    pub fn exact_root(&self, n: u32) -> Option<Nat> {
        let root = self.root(n);
        (root.pow(u64::from(n)) == *self).then_some(root)
    }
}

impl Ord for Nat {
    fn cmp(&self, other: &Self) -> Ordering {
        self.limbs.len().cmp(&other.limbs.len()).then_with(|| self.limbs.iter().rev().cmp(other.limbs.iter().rev()))
    }
}

impl PartialOrd for Nat {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Nat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.limbs.split_last() {
            None => f.write_str("0"),
            Some((top, rest)) => {
                write!(f, "{top}")?;
                rest.iter().rev().try_for_each(|limb| write!(f, "{limb:09}"))
            }
        }
    }
}

impl fmt::Debug for Nat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(text: &str) -> Nat {
        Nat::from_digits(text)
    }

    #[test]
    fn long_division_matches_multiplication() {
        let a = n("123456789012345678901234567890123456789012345678901234567890");
        let b = n("987654321098765432109876543");
        let (q, r) = a.divmod(&b);
        assert!(r < b);
        assert_eq!(q.mul(&b).add(&r), a);
        assert_eq!(n("1000000000000000000").divmod(&n("999999999")).0.to_string(), "1000000001");
    }

    #[test]
    fn decimal_shifts_and_roots() {
        assert_eq!(n("12345").mul_pow10(11).to_string(), "1234500000000000");
        let (q, r) = n("1234567890123").divmod_pow10(10);
        assert_eq!((q.to_string(), r.to_string()), ("123".into(), "4567890123".into()));
        assert_eq!(n("1000000").root(2).to_string(), "1000");
        assert_eq!(n("26").root(3).to_string(), "2");
        assert_eq!(Nat::from_u64(2).pow(200).digits(), 61);
    }
}
