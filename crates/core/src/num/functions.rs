// SPDX-License-Identifier: GPL-3.0-only
//! Elementary functions on [`Float`], evaluated as fixed-point series with
//! guard digits. Each result is within one unit of its last digit at the
//! requested precision; `exp` and `sqrt` relatively, `ln`, `sin`, `cos` and
//! `atan` absolutely (see `eval`, which turns these promises into error bounds).

use super::Nat;
use super::float::{Float, Rounding};
use std::sync::Mutex;

const GUARD: usize = 20;

/// Signed fixed-point integer, scaled by a power of ten the caller tracks.
#[derive(Clone, Debug)]
struct Fixed {
    negative: bool,
    magnitude: Nat,
}

impl Fixed {
    fn new(negative: bool, magnitude: Nat) -> Self {
        Self { negative: negative && !magnitude.is_zero(), magnitude }
    }

    fn add(&self, other: &Fixed) -> Fixed {
        if self.negative == other.negative {
            return Fixed::new(self.negative, self.magnitude.add(&other.magnitude));
        }
        if self.magnitude >= other.magnitude {
            Fixed::new(self.negative, self.magnitude.sub(&other.magnitude))
        } else {
            Fixed::new(other.negative, other.magnitude.sub(&self.magnitude))
        }
    }

    fn sub(&self, other: &Fixed) -> Fixed {
        self.add(&Fixed::new(!other.negative, other.magnitude.clone()))
    }
}

fn cached(cache: &Mutex<(usize, Nat)>, scale: usize, compute: fn(usize) -> Nat) -> Nat {
    let mut entry = cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if entry.0 < scale {
        let target = scale.max(entry.0 * 2).max(128);
        *entry = (target, compute(target));
    }
    entry.1.divmod_pow10(entry.0 - scale).0
}

/// `atan(1/n) × 10^scale`, truncated.
fn atan_inverse(n: u32, scale: usize) -> Nat {
    let square = n * n;
    let mut power = Nat::pow10(scale).divmod_small(n).0;
    let (mut positive, mut negative) = (Nat::zero(), Nat::zero());
    let mut k = 0u32;
    while !power.is_zero() {
        let term = power.divmod_small(2 * k + 1).0;
        if k % 2 == 0 {
            positive = positive.add(&term);
        } else {
            negative = negative.add(&term);
        }
        power = power.divmod_small(square).0;
        k += 1;
    }
    positive.sub(&negative)
}

/// `atanh(1/n) × 10^scale`, truncated.
fn atanh_inverse(n: u32, scale: usize) -> Nat {
    let square = n * n;
    let mut power = Nat::pow10(scale).divmod_small(n).0;
    let mut sum = Nat::zero();
    let mut k = 0u32;
    while !power.is_zero() {
        sum = sum.add(&power.divmod_small(2 * k + 1).0);
        power = power.divmod_small(square).0;
        k += 1;
    }
    sum
}

static PI: Mutex<(usize, Nat)> = Mutex::new((0, Nat::zero()));
static LN2: Mutex<(usize, Nat)> = Mutex::new((0, Nat::zero()));
static LN10: Mutex<(usize, Nat)> = Mutex::new((0, Nat::zero()));

/// π × 10^scale by Machin's formula.
fn pi_fixed(scale: usize) -> Nat {
    cached(&PI, scale, |scale| {
        let work = scale + 10;
        atan_inverse(5, work).mul_small(16).sub(&atan_inverse(239, work).mul_small(4)).divmod_pow10(10).0
    })
}

fn ln2_fixed(scale: usize) -> Nat {
    cached(&LN2, scale, |scale| atanh_inverse(3, scale + 10).mul_small(2).divmod_pow10(10).0)
}

/// ln 10 = 3 ln 2 + ln(5/4), and ln(5/4) = 2 atanh(1/9).
fn ln10_fixed(scale: usize) -> Nat {
    cached(&LN10, scale, |scale| {
        let work = scale + 10;
        ln2_fixed(work).mul_small(3).add(&atanh_inverse(9, work).mul_small(2)).divmod_pow10(10).0
    })
}

pub fn pi(precision: usize) -> Float {
    let scale = precision + GUARD;
    Float::from_fixed(false, pi_fixed(scale), scale).round(precision, Rounding::Nearest).0
}

fn fixed_mul(a: &Nat, b: &Nat, scale: usize) -> Nat {
    a.mul(b).divmod_pow10(scale).0
}

fn digits_of(value: i64) -> usize {
    value.unsigned_abs().to_string().len()
}

/// `None` when the result leaves the representable range.
pub fn exp(x: &Float, precision: usize) -> Option<Float> {
    if x.is_zero() {
        return Some(Float::from_i64(1));
    }
    if x.order() >= 6 {
        return None;
    }
    let ln10 = Float::from_fixed(false, ln10_fixed(40), 40);
    let ratio = x.div(&ln10, 30, Rounding::Nearest).0;
    let (negative, whole) = ratio.to_fixed(0);
    let n = whole.to_u64()? as i64 * if negative { -1 } else { 1 };
    let halvings = 12u32;
    let scale = precision + GUARD + digits_of(n) + 4;
    let one = Nat::pow10(scale);
    let (x_negative, x_fixed) = x.to_fixed(scale);
    let reduced =
        Fixed::new(x_negative, x_fixed).sub(&Fixed::new(n < 0, ln10_fixed(scale).mul_small(n.unsigned_abs() as u32)));
    let r = Fixed::new(reduced.negative, reduced.magnitude.divmod_small(1 << halvings).0);
    let mut sum = Fixed::new(false, one.clone());
    let mut term = Fixed::new(false, one);
    let mut k = 1u32;
    loop {
        term =
            Fixed::new(term.negative != r.negative, fixed_mul(&term.magnitude, &r.magnitude, scale).divmod_small(k).0);
        if term.magnitude.is_zero() {
            break;
        }
        sum = sum.add(&term);
        k += 1;
    }
    let mut value = sum.magnitude;
    for _ in 0..halvings {
        value = fixed_mul(&value, &value, scale);
    }
    Some(Float::new(false, value, n - scale as i64).round(precision, Rounding::Nearest).0)
}

/// Natural logarithm of a positive value.
pub fn ln(x: &Float, precision: usize) -> Float {
    let order = x.order();
    let scale = precision + GUARD + digits_of(order);
    let one = Nat::pow10(scale);
    let mantissa = Float::new(false, x.magnitude.clone(), x.exponent - order);
    let mut m = mantissa.to_fixed(scale).1;
    let limit = one.mul_small(3).divmod_small(2).0;
    let mut halvings = 0u32;
    while m > limit {
        m = m.divmod_small(2).0;
        halvings += 1;
    }
    let tolerance = one.divmod_small(1000).0;
    let mut roots = 0u32;
    while (if m >= one { m.sub(&one) } else { one.sub(&m) }) > tolerance {
        m = m.mul_pow10(scale).root(2);
        roots += 1;
    }
    // ln m = 2 atanh((m − 1)/(m + 1))
    let difference = Fixed::new(m < one, if m >= one { m.sub(&one) } else { one.sub(&m) });
    let z = Fixed::new(difference.negative, difference.magnitude.mul_pow10(scale).divmod(&m.add(&one)).0);
    let square = fixed_mul(&z.magnitude, &z.magnitude, scale);
    let mut sum = Nat::zero();
    let mut power = z.magnitude.clone();
    let mut k = 0u32;
    while !power.is_zero() {
        sum = sum.add(&power.divmod_small(2 * k + 1).0);
        power = fixed_mul(&power, &square, scale);
        k += 1;
    }
    let mut result = Fixed::new(z.negative, sum.mul_small(2).mul_small(1 << roots));
    result = result.add(&Fixed::new(false, ln2_fixed(scale).mul_small(halvings)));
    result = result.add(&Fixed::new(order < 0, ln10_fixed(scale).mul(&Nat::from_u64(order.unsigned_abs()))));
    Float::from_fixed(result.negative, result.magnitude, scale).round(precision, Rounding::Nearest).0
}

/// Sine and cosine together; `None` when the argument is too large to reduce.
pub fn sin_cos(x: &Float, precision: usize) -> Option<(Float, Float)> {
    if x.order() > 4000 {
        return None;
    }
    if x.order() <= -3 {
        return Some(small_sin_cos(x, precision));
    }
    let scale = precision + GUARD + (x.order() + 1).max(0) as usize;
    let one = Nat::pow10(scale);
    let (negative, magnitude) = x.to_fixed(scale);
    let half_pi = pi_fixed(scale).divmod_small(2).0;
    let (mut quarter_turns, mut rest) = magnitude.divmod(&half_pi);
    let mut r_negative = false;
    if rest.mul_small(2) > half_pi {
        quarter_turns = quarter_turns.add(&Nat::one());
        rest = half_pi.sub(&rest);
        r_negative = true;
    }
    // x = sign · (q·π/2 ± r)
    let quadrant = quarter_turns.divmod_small(4).1;
    let quadrant = if negative { (4 - quadrant) % 4 } else { quadrant };
    let r_negative = r_negative != negative;
    let square = fixed_mul(&rest, &rest, scale);
    let (mut sin, mut cos) = (Fixed::new(false, Nat::zero()), Fixed::new(false, Nat::zero()));
    let mut term = rest.clone();
    let mut k = 1u32;
    let mut subtract = false;
    while !term.is_zero() {
        sin = sin.add(&Fixed::new(subtract, term.clone()));
        term = fixed_mul(&term, &square, scale).divmod_small((k + 1) * (k + 2)).0;
        k += 2;
        subtract = !subtract;
    }
    let mut term = one;
    let mut k = 0u32;
    let mut subtract = false;
    while !term.is_zero() {
        cos = cos.add(&Fixed::new(subtract, term.clone()));
        term = fixed_mul(&term, &square, scale).divmod_small((k + 1) * (k + 2)).0;
        k += 2;
        subtract = !subtract;
    }
    let sin = Fixed::new(sin.negative != r_negative, sin.magnitude);
    let flip = |value: &Fixed| Fixed::new(!value.negative, value.magnitude.clone());
    let (s, c) = match quadrant {
        0 => (sin, cos),
        1 => (cos.clone(), flip(&sin)),
        2 => (flip(&sin), flip(&cos)),
        _ => (flip(&cos), sin),
    };
    let to_float =
        |value: Fixed| Float::from_fixed(value.negative, value.magnitude, scale).round(precision, Rounding::Nearest).0;
    Some((to_float(s), to_float(c)))
}

/// Taylor series in floating point for |x| < 10⁻², so that the sine keeps
/// its relative precision however small the argument is.
fn small_sin_cos(x: &Float, precision: usize) -> (Float, Float) {
    let work = precision + 10;
    let square = x.mul(x, work, Rounding::Nearest).0;
    let mut sin = x.clone();
    let mut cos = Float::from_i64(1);
    let mut sin_term = x.clone();
    let mut cos_term = Float::from_i64(1);
    let mut k = 1i64;
    loop {
        let step = |term: &Float, a: i64, b: i64| {
            let product = term.mul(&square, work, Rounding::Nearest).0;
            product.div(&Float::from_i64(-a * b), work, Rounding::Nearest).0
        };
        sin_term = step(&sin_term, 2 * k, 2 * k + 1);
        cos_term = step(&cos_term, 2 * k - 1, 2 * k);
        let small = |term: &Float, total: &Float| term.is_zero() || term.order() < total.order() - work as i64;
        if small(&sin_term, &sin) && small(&cos_term, &cos) {
            break;
        }
        sin = sin.add(&sin_term, work, Rounding::Nearest).0;
        cos = cos.add(&cos_term, work, Rounding::Nearest).0;
        k += 1;
    }
    (sin.round(precision, Rounding::Nearest).0, cos.round(precision, Rounding::Nearest).0)
}

/// Inverse tangent, between −π/2 and π/2.
pub fn atan(x: &Float, precision: usize) -> Float {
    if x.is_zero() || x.order() <= -3 {
        return small_atan(x, precision);
    }
    let scale = precision + GUARD;
    let one = Nat::pow10(scale);
    let inverted = x.order() >= 0;
    let reduced = if inverted {
        Float::from_i64(1).div(&x.abs(), scale, Rounding::Nearest).0.to_fixed(scale).1
    } else {
        x.to_fixed(scale).1
    };
    // atan t = 2 atan(t / (1 + √(1 + t²)))
    let halvings = 8u32;
    let mut t = reduced;
    for _ in 0..halvings {
        let root = one.add(&fixed_mul(&t, &t, scale)).mul_pow10(scale).root(2);
        t = t.mul_pow10(scale).divmod(&one.add(&root)).0;
    }
    let square = fixed_mul(&t, &t, scale);
    let mut sum = Fixed::new(false, Nat::zero());
    let mut power = t;
    let mut k = 0u32;
    while !power.is_zero() {
        sum = sum.add(&Fixed::new(k % 2 == 1, power.divmod_small(2 * k + 1).0));
        power = fixed_mul(&power, &square, scale);
        k += 1;
    }
    let mut angle = sum.magnitude.mul_small(1 << halvings);
    if inverted {
        angle = pi_fixed(scale).divmod_small(2).0.sub(&angle);
    }
    Float::from_fixed(x.negative, angle, scale).round(precision, Rounding::Nearest).0
}

/// The series in floating point, which keeps the relative precision of an
/// argument however small it is.
fn small_atan(x: &Float, precision: usize) -> Float {
    let work = precision + 10;
    let square = x.mul(x, work, Rounding::Nearest).0.neg();
    let mut sum = x.clone();
    let mut power = x.clone();
    let mut k = 1i64;
    while !power.is_zero() {
        power = power.mul(&square, work, Rounding::Nearest).0;
        let term = power.div(&Float::from_i64(2 * k + 1), work, Rounding::Nearest).0;
        if term.is_zero() || term.order() < sum.order() - work as i64 {
            break;
        }
        sum = sum.add(&term, work, Rounding::Nearest).0;
        k += 1;
    }
    sum.round(precision, Rounding::Nearest).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &Float) -> String {
        format!("{}{}e{}", if value.negative { "-" } else { "" }, value.magnitude, value.exponent)
    }

    #[test]
    fn constants() {
        assert_eq!(text(&pi(30)), "314159265358979323846264338328e-29");
        assert_eq!(
            Float::from_fixed(false, ln10_fixed(30), 30).magnitude.to_string(),
            "2302585092994045684017991454684"
        );
    }

    #[test]
    fn exponential_and_logarithm() {
        assert_eq!(text(&exp(&Float::from_i64(1), 30).unwrap()), "271828182845904523536028747135e-29");
        assert_eq!(text(&exp(&Float::from_i64(-1), 20).unwrap()), "3678794411714423216e-19");
        assert_eq!(text(&exp(&Float::from_i64(100), 20).unwrap()), "26881171418161354484e24");
        assert_eq!(text(&ln(&Float::from_i64(2), 30)), "693147180559945309417232121458e-30");
        assert_eq!(text(&ln(&Float::new(false, Nat::from_digits("5"), -1), 20)), "-69314718055994530942e-20");
        assert_eq!(text(&ln(&Float::from_i64(1000), 20)), "69077552789821370521e-19");
    }

    #[test]
    fn trigonometry() {
        let (s, c) = sin_cos(&Float::from_i64(1), 25).unwrap();
        assert_eq!(text(&s), "8414709848078965066525023e-25");
        assert_eq!(text(&c), "5403023058681397174009366e-25");
        let (s, c) = sin_cos(&Float::from_i64(-4), 20).unwrap();
        assert_eq!(text(&s), "75680249530792825137e-20");
        assert_eq!(text(&c), "-65364362086361191464e-20");
    }

    #[test]
    fn inverse_tangent() {
        assert_eq!(text(&atan(&Float::from_i64(1), 25)), "7853981633974483096156608e-25");
        assert_eq!(text(&atan(&Float::from_i64(-2), 20)), "-1107148717794090503e-18");
        assert_eq!(text(&atan(&Float::new(false, Nat::from_u64(5), -1), 20)), "46364760900080611621e-20");
        assert_eq!(text(&atan(&Float::new(false, Nat::from_u64(1), -3), 20)), "99999966666686666652e-23");
    }
}
