// SPDX-License-Identifier: GPL-3.0-only
//! Decimal results: exact rounding of a rational to significant digits,
//! half to even, and its text and LaTeX forms.

use crate::num::{Float, Nat, Rational};
use crate::print::grouped;
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    pub negative: bool,
    /// Significant digits without trailing zeros; empty for zero.
    pub digits: String,
    /// Decimal exponent of the first digit.
    pub order: i64,
}

/// Plain notation is kept while it is not longer than scientific notation
/// would be for a 30-digit display.
const PLAIN_ORDERS: std::ops::Range<i64> = -6..21;

impl Decimal {
    pub fn zero() -> Self {
        Self { negative: false, digits: String::new(), order: 0 }
    }

    pub fn of_rational(value: &Rational, significant: usize) -> Self {
        if value.is_zero() {
            return Self::zero();
        }
        let (n, d) = (value.numerator(), value.denominator());
        let mut order = n.digits() as i64 - d.digits() as i64;
        loop {
            // scaled = value × 10^(significant − 1 − order)
            let shift = significant as i64 - 1 - order;
            let (top, bottom) = if shift >= 0 {
                (n.mul_pow10(shift as usize), d.clone())
            } else {
                (n.clone(), d.mul_pow10(shift.unsigned_abs() as usize))
            };
            let (quotient, remainder) = top.divmod(&bottom);
            let digits = quotient.digits();
            if digits > significant {
                order += 1;
                continue;
            }
            if digits < significant {
                order -= 1;
                continue;
            }
            let up = match remainder.mul_small(2).cmp(&bottom) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => !quotient.is_even(),
            };
            let mut quotient = if up { quotient.add(&Nat::one()) } else { quotient };
            if quotient.digits() > significant {
                quotient = quotient.divmod_small(10).0;
                order += 1;
            }
            let text = quotient.to_string();
            return Self { negative: value.is_negative(), digits: text.trim_end_matches('0').to_owned(), order };
        }
    }

    pub fn of_float(value: &Float, significant: usize) -> Self {
        let (numerator, denominator) = if value.exponent >= 0 {
            (value.magnitude.mul_pow10(value.exponent as usize), Nat::one())
        } else {
            (value.magnitude.clone(), Nat::pow10(value.exponent.unsigned_abs() as usize))
        };
        Self::of_rational(&Rational::new(value.negative, numerator, denominator), significant)
    }

    pub fn to_rational(&self) -> Rational {
        if self.digits.is_empty() {
            return Rational::zero();
        }
        let shift = self.order - (self.digits.len() as i64 - 1);
        let digits = Nat::from_digits(&self.digits);
        if shift >= 0 {
            Rational::integer(self.negative, digits.mul_pow10(shift as usize))
        } else {
            Rational::new(self.negative, digits, Nat::pow10(shift.unsigned_abs() as usize))
        }
    }

    /// Whether the text needs no exponent.
    pub fn is_plain(&self) -> bool {
        PLAIN_ORDERS.contains(&self.order)
    }

    fn parts(&self) -> Option<(String, String, Option<i64>)> {
        if self.digits.is_empty() {
            return None;
        }
        if self.is_plain() {
            if self.order >= 0 {
                let whole_len = self.order as usize + 1;
                let padded = format!("{:0<width$}", self.digits, width = whole_len);
                let (whole, fraction) = padded.split_at(whole_len);
                Some((whole.to_owned(), fraction.to_owned(), None))
            } else {
                let zeros = "0".repeat((-self.order - 1) as usize);
                Some(("0".to_owned(), format!("{zeros}{}", self.digits), None))
            }
        } else {
            let (first, rest) = self.digits.split_at(1);
            Some((first.to_owned(), rest.to_owned(), Some(self.order)))
        }
    }

    /// Calculator text; scientific notation uses an upper-case E, which the
    /// parser reads back, while a lower-case e stays the constant.
    pub fn text(&self) -> String {
        let Some((whole, fraction, exponent)) = self.parts() else { return "0".into() };
        let sign = if self.negative { "-" } else { "" };
        let point = if fraction.is_empty() { String::new() } else { format!(".{fraction}") };
        match exponent {
            None => format!("{sign}{whole}{point}"),
            Some(exponent) => format!("{sign}{whole}{point}E{exponent}"),
        }
    }

    pub fn latex(&self) -> String {
        let Some((whole, fraction, exponent)) = self.parts() else { return "0".into() };
        let sign = if self.negative { "-" } else { "" };
        let point = if fraction.is_empty() { String::new() } else { format!(".{}", grouped_fraction(&fraction)) };
        match exponent {
            None => format!("{sign}{}{point}", grouped(&whole)),
            Some(exponent) => format!("{sign}{whole}{point}\\times10^{{{exponent}}}"),
        }
    }
}

/// Decimals group from the point onward: 0.333 333 3.
fn grouped_fraction(digits: &str) -> String {
    if digits.len() < 5 {
        return digits.to_owned();
    }
    let mut out = String::new();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && index % 3 == 0 {
            out.push_str("\\,");
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(numerator: i64, denominator: u64, significant: usize) -> Decimal {
        Decimal::of_rational(&Rational::fraction(numerator, denominator), significant)
    }

    #[test]
    fn rounding_and_notation() {
        assert_eq!(decimal(2, 3, 30).text(), "0.666666666666666666666666666667");
        assert_eq!(decimal(1, 8, 30).text(), "0.125");
        assert_eq!(decimal(-5, 2, 1).text(), "-2");
        assert_eq!(decimal(1, 3_000_000_000, 5).text(), "3.3333E-10");
        assert_eq!(decimal(123_456, 1, 3).text(), "123000");
        assert_eq!(decimal(1, 7, 10).latex(), "0.142\\,857\\,142\\,9");
        assert_eq!(decimal(1_234_567, 1, 30).latex(), "1\\,234\\,567");
    }
}
