// SPDX-License-Identifier: GPL-3.0-only
//! Decimal floating point: `±magnitude × 10^exponent`, rounded to a requested
//! number of significant digits. Every rounding reports whether it was exact,
//! so callers can carry a rigorous error bound.

use super::Nat;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rounding {
    Nearest,
    /// Away from zero; used for error bounds.
    Up,
    /// Toward zero; used for lower bounds.
    Down,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Float {
    pub negative: bool,
    pub magnitude: Nat,
    pub exponent: i64,
}

pub type Rounded = (Float, bool);

impl Float {
    pub const fn zero() -> Self {
        Self { negative: false, magnitude: Nat::zero(), exponent: 0 }
    }

    /// Trailing zeros move into the exponent so that equal values compare equal.
    pub fn new(negative: bool, magnitude: Nat, exponent: i64) -> Self {
        if magnitude.is_zero() {
            return Self::zero();
        }
        match magnitude.trailing_zeros() {
            0 => Self { negative, magnitude, exponent },
            zeros => Self { negative, magnitude: magnitude.divmod_pow10(zeros).0, exponent: exponent + zeros as i64 },
        }
    }

    pub fn from_i64(value: i64) -> Self {
        Self::new(value < 0, Nat::from_u64(value.unsigned_abs()), 0)
    }

    pub fn power_of_ten(exponent: i64) -> Self {
        Self::new(false, Nat::one(), exponent)
    }

    /// `magnitude / 10^scale` from a fixed-point integer.
    pub fn from_fixed(negative: bool, magnitude: Nat, scale: usize) -> Self {
        Self::new(negative, magnitude, -(scale as i64))
    }

    pub fn is_zero(&self) -> bool {
        self.magnitude.is_zero()
    }

    /// Decimal exponent of the leading digit.
    pub fn order(&self) -> i64 {
        self.exponent + self.magnitude.digits() as i64 - 1
    }

    pub fn neg(&self) -> Self {
        Self { negative: !self.negative && !self.is_zero(), ..self.clone() }
    }

    pub fn abs(&self) -> Self {
        Self { negative: false, ..self.clone() }
    }

    pub fn round(self, precision: usize, mode: Rounding) -> Rounded {
        let digits = self.magnitude.digits();
        if digits <= precision {
            return (self, false);
        }
        let drop = digits - precision;
        let (mut quotient, remainder) = self.magnitude.divmod_pow10(drop);
        if remainder.is_zero() {
            return (Self::new(self.negative, quotient, self.exponent + drop as i64), false);
        }
        let up = match mode {
            Rounding::Up => true,
            Rounding::Down => false,
            Rounding::Nearest => match remainder.cmp(&Nat::from_u64(5).mul_pow10(drop - 1)) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => !quotient.is_even(),
            },
        };
        let mut exponent = self.exponent + drop as i64;
        if up {
            quotient = quotient.add(&Nat::one());
            if quotient.digits() > precision {
                quotient = quotient.divmod_small(10).0;
                exponent += 1;
            }
        }
        (Self::new(self.negative, quotient, exponent), true)
    }

    pub fn add(&self, other: &Float, precision: usize, mode: Rounding) -> Rounded {
        if self.is_zero() {
            return other.clone().round(precision, mode);
        }
        if other.is_zero() {
            return self.clone().round(precision, mode);
        }
        let (big, small) = if self.order() >= other.order() { (self, other) } else { (other, self) };
        // An addend below both the rounding position and the last digit of the
        // larger one only decides the rounding direction, so any value of its
        // sign in that range stands in for it without a huge alignment.
        let limit = (big.order() - precision as i64 - 3).min(big.exponent - 1);
        let replaced = small.order() < limit;
        let stand_in = Float::new(small.negative, Nat::one(), limit - 1);
        let small = if replaced { &stand_in } else { small };
        let exponent = big.exponent.min(small.exponent);
        let a = big.magnitude.mul_pow10((big.exponent - exponent) as usize);
        let b = small.magnitude.mul_pow10((small.exponent - exponent) as usize);
        let sum = if big.negative == small.negative {
            Float::new(big.negative, a.add(&b), exponent)
        } else if a >= b {
            Float::new(big.negative, a.sub(&b), exponent)
        } else {
            Float::new(small.negative, b.sub(&a), exponent)
        };
        let (value, inexact) = sum.round(precision, mode);
        (value, inexact || replaced)
    }

    pub fn sub(&self, other: &Float, precision: usize, mode: Rounding) -> Rounded {
        self.add(&other.neg(), precision, mode)
    }

    pub fn mul(&self, other: &Float, precision: usize, mode: Rounding) -> Rounded {
        Float::new(
            self.negative != other.negative,
            self.magnitude.mul(&other.magnitude),
            self.exponent + other.exponent,
        )
        .round(precision, mode)
    }

    /// `other` must not be zero.
    pub fn div(&self, other: &Float, precision: usize, mode: Rounding) -> Rounded {
        if self.is_zero() {
            return (Float::zero(), false);
        }
        let shift = (precision as i64 + 2 + other.magnitude.digits() as i64 - self.magnitude.digits() as i64).max(0);
        let (quotient, remainder) = self.magnitude.mul_pow10(shift as usize).divmod(&other.magnitude);
        let exponent = self.exponent - other.exponent - shift;
        Self::sticky(self.negative != other.negative, quotient, exponent, !remainder.is_zero()).round(precision, mode)
    }

    /// `self` must not be negative.
    pub fn sqrt(&self, precision: usize, mode: Rounding) -> Rounded {
        if self.is_zero() {
            return (Float::zero(), false);
        }
        let mut shift = (2 * (precision as i64 + 2) - self.magnitude.digits() as i64).max(0);
        if (self.exponent - shift) % 2 != 0 {
            shift += 1;
        }
        let scaled = self.magnitude.mul_pow10(shift as usize);
        let root = scaled.root(2);
        let inexact = root.mul(&root) != scaled;
        Self::sticky(false, root, (self.exponent - shift) / 2, inexact).round(precision, mode)
    }

    /// Appends a nonzero digit when a remainder was dropped, so that later
    /// rounding sees a value strictly between the neighbours.
    fn sticky(negative: bool, magnitude: Nat, exponent: i64, inexact: bool) -> Float {
        if inexact {
            Float::new(negative, magnitude.mul_small(10).add(&Nat::one()), exponent - 1)
        } else {
            Float::new(negative, magnitude, exponent)
        }
    }

    pub fn from_rational(
        negative: bool,
        numerator: &Nat,
        denominator: &Nat,
        precision: usize,
        mode: Rounding,
    ) -> Rounded {
        Float::new(negative, numerator.clone(), 0).div(&Float::new(false, denominator.clone(), 0), precision, mode)
    }

    /// `round(self × 10^scale)` as a signed integer.
    pub fn to_fixed(&self, scale: usize) -> (bool, Nat) {
        let shift = self.exponent + scale as i64;
        if shift >= 0 {
            return (self.negative, self.magnitude.mul_pow10(shift as usize));
        }
        let drop = shift.unsigned_abs() as usize;
        if drop > self.magnitude.digits() {
            return (false, Nat::zero());
        }
        let (quotient, remainder) = self.magnitude.divmod_pow10(drop);
        let up = remainder >= Nat::from_u64(5).mul_pow10(drop - 1);
        let magnitude = if up { quotient.add(&Nat::one()) } else { quotient };
        (self.negative && !magnitude.is_zero(), magnitude)
    }

    pub fn cmp_abs(&self, other: &Float) -> Ordering {
        match (self.is_zero(), other.is_zero()) {
            (true, true) => return Ordering::Equal,
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        self.order().cmp(&other.order()).then_with(|| {
            let exponent = self.exponent.min(other.exponent);
            let a = self.magnitude.mul_pow10((self.exponent - exponent) as usize);
            let b = other.magnitude.mul_pow10((other.exponent - exponent) as usize);
            a.cmp(&b)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(text: &str, exponent: i64) -> Float {
        Float::new(false, Nat::from_digits(text), exponent)
    }

    #[test]
    fn rounding_is_half_even_and_reports_exactness() {
        assert_eq!(f("125", -3).round(2, Rounding::Nearest), (f("12", -2), true));
        assert_eq!(f("135", -3).round(2, Rounding::Nearest), (f("14", -2), true));
        assert_eq!(f("999", 0).round(2, Rounding::Nearest), (f("10", 2), true));
        assert_eq!(f("12", 0).round(5, Rounding::Nearest), (f("12", 0), false));
    }

    #[test]
    fn far_apart_addends_round_directionally() {
        let one = f("1", 0);
        let tiny = f("1", -500);
        assert_eq!(one.add(&tiny, 10, Rounding::Nearest), (one.clone(), true));
        assert_eq!(one.add(&tiny, 10, Rounding::Up).0, f("1000000001", -9));
        assert_eq!(one.sub(&tiny, 10, Rounding::Down).0, f("9999999999", -10));
    }

    #[test]
    fn division_and_square_root() {
        let (third, inexact) = f("1", 0).div(&f("3", 0), 5, Rounding::Nearest);
        assert!(inexact);
        assert_eq!(third, f("33333", -5));
        assert_eq!(f("2", 0).sqrt(10, Rounding::Nearest).0, f("1414213562", -9));
        assert_eq!(f("16", -2).sqrt(10, Rounding::Nearest), (f("4", -1), false));
    }
}
