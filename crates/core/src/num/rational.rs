// SPDX-License-Identifier: GPL-3.0-only
//! Reduced fractions with a separate sign. Zero is never negative.

use super::Nat;
use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Rational {
    negative: bool,
    numerator: Nat,
    denominator: Nat,
}

impl Rational {
    pub fn new(negative: bool, numerator: Nat, denominator: Nat) -> Self {
        assert!(!denominator.is_zero(), "zero denominator");
        let divisor = numerator.gcd(&denominator);
        let (numerator, denominator) = if divisor.is_one() || divisor.is_zero() {
            (numerator, denominator)
        } else {
            (numerator.divmod(&divisor).0, denominator.divmod(&divisor).0)
        };
        let denominator = if numerator.is_zero() { Nat::one() } else { denominator };
        Self { negative: negative && !numerator.is_zero(), numerator, denominator }
    }

    pub fn integer(negative: bool, magnitude: Nat) -> Self {
        Self { negative: negative && !magnitude.is_zero(), numerator: magnitude, denominator: Nat::one() }
    }

    pub fn from_i64(value: i64) -> Self {
        Self::integer(value < 0, Nat::from_u64(value.unsigned_abs()))
    }

    pub fn fraction(numerator: i64, denominator: u64) -> Self {
        Self::new(numerator < 0, Nat::from_u64(numerator.unsigned_abs()), Nat::from_u64(denominator))
    }

    pub fn zero() -> Self {
        Self::from_i64(0)
    }

    pub fn one() -> Self {
        Self::from_i64(1)
    }

    pub fn numerator(&self) -> &Nat {
        &self.numerator
    }

    pub fn denominator(&self) -> &Nat {
        &self.denominator
    }

    pub fn is_negative(&self) -> bool {
        self.negative
    }

    pub fn is_positive(&self) -> bool {
        !self.negative && !self.numerator.is_zero()
    }

    pub fn is_zero(&self) -> bool {
        self.numerator.is_zero()
    }

    pub fn is_one(&self) -> bool {
        !self.negative && self.numerator.is_one() && self.denominator.is_one()
    }

    pub fn is_integer(&self) -> bool {
        self.denominator.is_one()
    }

    pub fn to_i64(&self) -> Option<i64> {
        if !self.is_integer() {
            return None;
        }
        let magnitude = i64::try_from(self.numerator.to_u64()?).ok()?;
        Some(if self.negative { -magnitude } else { magnitude })
    }

    pub fn neg(&self) -> Self {
        Self { negative: !self.negative && !self.is_zero(), ..self.clone() }
    }

    pub fn abs(&self) -> Self {
        Self { negative: false, ..self.clone() }
    }

    pub fn add(&self, other: &Self) -> Self {
        let left = self.numerator.mul(&other.denominator);
        let right = other.numerator.mul(&self.denominator);
        let denominator = self.denominator.mul(&other.denominator);
        if self.negative == other.negative {
            return Self::new(self.negative, left.add(&right), denominator);
        }
        match left.cmp(&right) {
            Ordering::Less => Self::new(other.negative, right.sub(&left), denominator),
            _ => Self::new(self.negative, left.sub(&right), denominator),
        }
    }

    pub fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    pub fn mul(&self, other: &Self) -> Self {
        Self::new(
            self.negative != other.negative,
            self.numerator.mul(&other.numerator),
            self.denominator.mul(&other.denominator),
        )
    }

    pub fn recip(&self) -> Option<Self> {
        (!self.is_zero()).then(|| Self {
            negative: self.negative,
            numerator: self.denominator.clone(),
            denominator: self.numerator.clone(),
        })
    }

    pub fn div(&self, other: &Self) -> Option<Self> {
        Some(self.mul(&other.recip()?))
    }

    /// Integer power; `None` for 0 raised to a negative exponent.
    pub fn pow(&self, exponent: i64) -> Option<Self> {
        let magnitude = exponent.unsigned_abs();
        let value = Self {
            negative: self.negative && magnitude % 2 == 1,
            numerator: self.numerator.pow(magnitude),
            denominator: self.denominator.pow(magnitude),
        };
        if exponent < 0 { value.recip() } else { Some(value) }
    }

    /// ⌊self⌋ for the integer part and the remaining fraction in [0, 1).
    pub fn floor_split(&self) -> (Rational, Rational) {
        let (quotient, remainder) = self.numerator.divmod(&self.denominator);
        let mut floor = Self::integer(self.negative, quotient);
        if self.negative && !remainder.is_zero() {
            floor = floor.sub(&Self::one());
        }
        let fraction = self.sub(&floor);
        (floor, fraction)
    }

    /// Size estimate used to keep exact work bounded.
    pub fn digits(&self) -> usize {
        self.numerator.digits() + self.denominator.digits()
    }

    pub fn parse_decimal(integer: &str, fraction: &str) -> Self {
        let digits = format!("{integer}{fraction}");
        Self::new(false, Nat::from_digits(&digits), Nat::pow10(fraction.len()))
    }
}

impl Ord for Rational {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.negative, other.negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (negative, _) => {
                let order = self.numerator.mul(&other.denominator).cmp(&other.numerator.mul(&self.denominator));
                if negative { order.reverse() } else { order }
            }
        }
    }
}

impl PartialOrd for Rational {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        if self.is_integer() {
            write!(f, "{}", self.numerator)
        } else {
            write!(f, "{}/{}", self.numerator, self.denominator)
        }
    }
}

impl fmt::Debug for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
