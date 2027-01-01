// SPDX-License-Identifier: GPL-3.0-only
//! Fast evaluation in double precision, for drawing curves and for checking
//! symbolic results against the original. NaN means "no real value here".
//! Displayed numbers never come from this module unless marked as such.

use crate::expr::{self, Arc, Expr, Trig};
use crate::num::Rational;
use crate::operate;
use crate::poly::to_f64;
use crate::syntax::{Constant, Function, Node, Operation};
use std::f64::consts::{E, PI};

#[derive(Clone, Debug)]
pub enum Real {
    Constant(f64),
    Unknown,
    /// The second letter of a relation in the plane, y.
    Other,
    Sum(Vec<Real>),
    Product(Vec<Real>),
    Quotient(Box<Real>, Box<Real>),
    /// The exponent, and whether its reduced numerator and denominator are odd.
    RationalPower(Box<Real>, f64, bool, bool),
    Power(Box<Real>, Box<Real>),
    Function(Function, Box<Real>),
    Log(Box<Real>, Box<Real>),
    Gamma(Box<Real>),
}

/// Γ(x) by the approximation of Lanczos, and by reflection to the left of 1/2.
pub fn gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const TERMS: [f64; 8] = [
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        // The sine of the distance to a whole number, which π·x would blur.
        let (near, sign) = (x.round(), if x.round().rem_euclid(2.0) == 0.0 { 1.0 } else { -1.0 });
        return if x == near { f64::NAN } else { PI / (sign * (PI * (x - near)).sin() * gamma(1.0 - x)) };
    }
    let x = x - 1.0;
    let sum = TERMS.iter().enumerate().fold(0.999_999_999_999_809_9, |sum, (i, c)| sum + c / (x + i as f64 + 1.0));
    let top = x + G + 0.5;
    // In two halves, since the power alone overflows before the value does.
    let half = top.powf((x + 0.5) / 2.0);
    (2.0 * PI).sqrt() * half * (-top).exp() * half * sum
}

fn step(x: f64, function: Function) -> f64 {
    // 0.1·30 is 2.9999999999999996 and its floor is still 3.
    let near = x.round();
    if (x - near).abs() <= 1e-12 * x.abs().max(1.0) {
        return near;
    }
    if function == Function::Floor { x.floor() } else { x.ceil() }
}

fn apply(function: Function, x: f64) -> f64 {
    let inverse = |v: f64| if v == 0.0 { f64::NAN } else { 1.0 / v };
    match function {
        Function::Sin => x.sin(),
        Function::Cos => x.cos(),
        Function::Tan => x.tan(),
        Function::Cot => inverse(x.tan()),
        Function::Sec => inverse(x.cos()),
        Function::Csc => inverse(x.sin()),
        Function::Ln if x <= 0.0 => f64::NAN,
        Function::Ln => x.ln(),
        Function::Exp => x.exp(),
        Function::Sqrt => x.sqrt(),
        Function::Abs => x.abs(),
        Function::Arcsin => x.asin(),
        Function::Arccos => x.acos(),
        Function::Arctan => x.atan(),
        Function::Arccot => PI / 2.0 - x.atan(),
        Function::Arcsec => (1.0 / x).acos(),
        Function::Arccsc => (1.0 / x).asin(),
        Function::Sinh => x.sinh(),
        Function::Cosh => x.cosh(),
        Function::Tanh => x.tanh(),
        Function::Coth => inverse(x.tanh()),
        Function::Sech => inverse(x.cosh()),
        Function::Csch => inverse(x.sinh()),
        Function::Arcoth => inverse(x).atanh(),
        Function::Arsech => inverse(x).acosh(),
        Function::Arcsch => inverse(x).asinh(),
        Function::Arsinh => x.asinh(),
        Function::Arcosh => x.acosh(),
        Function::Artanh => x.atanh(),
        Function::Floor | Function::Ceil => step(x, function),
        Function::Round => x.round(),
        Function::Sign if x == 0.0 => 0.0,
        Function::Sign => x.signum(),
    }
}

/// The letter on the horizontal axis and, in relations, the one on the vertical.
pub type Letters = (char, Option<char>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Real {
    pub fn at(&self, x: f64) -> f64 {
        self.at_point(x, f64::NAN)
    }

    pub fn at_point(&self, x: f64, y: f64) -> f64 {
        match self {
            Real::Constant(value) => *value,
            Real::Unknown => x,
            Real::Other => y,
            Real::Sum(items) => items.iter().map(|item| item.at_point(x, y)).sum(),
            Real::Product(items) => items.iter().map(|item| item.at_point(x, y)).product(),
            Real::Quotient(a, b) => {
                let (a, b) = (a.at_point(x, y), b.at_point(x, y));
                // An infinity here would turn 1/(1/x) into a zero where there is no value.
                if b == 0.0 { f64::NAN } else { a / b }
            }
            Real::RationalPower(base, exponent, odd_top, odd_bottom) => {
                let base = base.at_point(x, y);
                if base == 0.0 && *exponent < 0.0 {
                    return f64::NAN;
                }
                if base >= 0.0 {
                    return base.powf(*exponent);
                }
                if !odd_bottom {
                    return f64::NAN;
                }
                let size = (-base).powf(*exponent);
                if *odd_top { -size } else { size }
            }
            Real::Power(a, b) => {
                let (a, b) = (a.at_point(x, y), b.at_point(x, y));
                if a == 0.0 && b <= 0.0 { f64::NAN } else { a.powf(b) }
            }
            Real::Function(function, argument) => apply(*function, argument.at_point(x, y)),
            Real::Gamma(argument) => gamma(argument.at_point(x, y)),
            Real::Log(base, argument) => {
                let (base, argument) = (base.at_point(x, y), argument.at_point(x, y));
                if base <= 0.0 || base == 1.0 || argument <= 0.0 { f64::NAN } else { argument.ln() / base.ln() }
            }
        }
    }

    fn power(base: Real, q: &Rational) -> Real {
        Real::RationalPower(Box::new(base), to_f64(q), !q.numerator().is_even(), !q.denominator().is_even())
    }

    /// Reads input as written, so that x/x keeps its hole at zero.
    pub fn of_node(node: &Node, unknown: char, degrees: bool) -> Option<Real> {
        Real::of_relation(node, (unknown, None), degrees)
    }

    /// The same with a second letter, for relations in the plane.
    pub fn of_relation(node: &Node, letters: Letters, degrees: bool) -> Option<Real> {
        let go = |node: &Node| Real::of_relation(node, letters, degrees);
        let boxed = |node: &Node| go(node).map(Box::new);
        let minus = |value: Real| Real::Product(vec![Real::Constant(-1.0), value]);
        if node.variables().is_empty() {
            if let Ok(value) = expr::lower(node, degrees) {
                return Real::of_letters(&value, letters);
            }
        }
        Some(match node {
            Node::Variable(name) if *name == letters.0 => Real::Unknown,
            Node::Variable(name) if Some(*name) == letters.1 => Real::Other,
            Node::Group(inner, _) | Node::Plus(inner) => go(inner)?,
            Node::Negate(inner) => minus(go(inner)?),
            Node::Percent(inner) => Real::Product(vec![Real::Constant(0.01), go(inner)?]),
            Node::Degrees(inner) => {
                let scale = if degrees { 1.0 } else { PI / 180.0 };
                Real::Product(vec![Real::Constant(scale), go(inner)?])
            }
            Node::Add(a, b) => Real::Sum(vec![go(a)?, go(b)?]),
            Node::Subtract(a, b) => Real::Sum(vec![go(a)?, minus(go(b)?)]),
            Node::Multiply(a, b, _) => Real::Product(vec![go(a)?, go(b)?]),
            Node::Divide(a, b, _) => Real::Quotient(boxed(a)?, boxed(b)?),
            Node::Power(a, b) => match expr::lower(b, degrees).ok().filter(|_| b.variables().is_empty()) {
                Some(Expr::Num(q)) => Real::power(go(a)?, &q),
                _ => Real::Power(boxed(a)?, boxed(b)?),
            },
            Node::Root { index, radicand } => match expr::lower(index, degrees).ok()? {
                Expr::Num(q) => Real::power(go(radicand)?, &q.recip()?),
                _ => return None,
            },
            Node::Log { base, argument } => {
                let base = base.as_ref().map_or(Some(Real::Constant(10.0)), |b| go(b))?;
                Real::Log(Box::new(base), boxed(argument)?)
            }
            Node::Apply(function, argument) => {
                use Function::*;
                let argument = go(argument)?;
                let scaled = |factor: f64, value: Real| Real::Product(vec![Real::Constant(factor), value]);
                match function {
                    Sin | Cos | Tan | Cot | Sec | Csc if degrees => {
                        Real::Function(*function, Box::new(scaled(PI / 180.0, argument)))
                    }
                    Arcsin | Arccos | Arctan | Arccot | Arcsec | Arccsc if degrees => {
                        scaled(180.0 / PI, Real::Function(*function, Box::new(argument)))
                    }
                    _ => Real::Function(*function, Box::new(argument)),
                }
            }
            Node::Call { operation: Operation::Gamma, arguments, .. } => Real::Gamma(boxed(&arguments[0])?),
            Node::Factorial(inner) => Real::Gamma(Box::new(Real::Sum(vec![go(inner)?, Real::Constant(1.0)]))),
            Node::Call { .. } if node.free_variables().is_empty() => match operate::outcome(node, degrees).ok()? {
                operate::Outcome::Decimal(value) => Real::Constant(value),
                _ => return None,
            },
            // A derivative or a primitive is drawn from its symbolic result.
            Node::Call { .. } => Real::of_letters(&expr::lower(node, degrees).ok()?, letters)?,
            _ => return None,
        })
    }

    pub fn of_expr(value: &Expr, unknown: char) -> Option<Real> {
        Real::of_letters(value, (unknown, None))
    }

    pub fn of_letters(value: &Expr, letters: Letters) -> Option<Real> {
        let go = |value: &Expr| Real::of_letters(value, letters);
        let boxed = |value: &Expr| go(value).map(Box::new);
        let all = |items: &[Expr]| items.iter().map(go).collect::<Option<Vec<_>>>();
        Some(match value {
            Expr::Num(q) => Real::Constant(to_f64(q)),
            Expr::Const(Constant::Pi) => Real::Constant(PI),
            Expr::Const(Constant::E) => Real::Constant(E),
            Expr::Var(name) if *name == letters.0 => Real::Unknown,
            Expr::Var(name) if Some(*name) == letters.1 => Real::Other,
            Expr::Var(_) => return None,
            Expr::Add(items) => Real::Sum(all(items)?),
            Expr::Mul(items) => Real::Product(all(items)?),
            Expr::Pow(base, exponent) => match (&**base, &**exponent) {
                (Expr::Const(Constant::E), _) => Real::Function(Function::Exp, boxed(exponent)?),
                (_, Expr::Num(q)) => Real::power(go(base)?, q),
                _ => Real::Power(boxed(base)?, boxed(exponent)?),
            },
            Expr::Trig(function, argument) => {
                let function = match function {
                    Trig::Sin => Function::Sin,
                    Trig::Cos => Function::Cos,
                    Trig::Tan => Function::Tan,
                };
                Real::Function(function, boxed(argument)?)
            }
            Expr::Arc(function, argument) => {
                let function = match function {
                    Arc::Sin => Function::Arcsin,
                    Arc::Cos => Function::Arccos,
                    Arc::Tan => Function::Arctan,
                };
                Real::Function(function, boxed(argument)?)
            }
            Expr::Ln(argument) => Real::Function(Function::Ln, boxed(argument)?),
            Expr::Abs(argument) => Real::Function(Function::Abs, boxed(argument)?),
            Expr::Log(base, argument) => Real::Log(boxed(base)?, boxed(argument)?),
        })
    }

    fn depends(&self, on: Axis) -> bool {
        match self {
            Real::Constant(_) => false,
            Real::Unknown => on == Axis::X,
            Real::Other => on == Axis::Y,
            Real::Sum(items) | Real::Product(items) => items.iter().any(|item| item.depends(on)),
            Real::Quotient(a, b) | Real::Power(a, b) | Real::Log(a, b) => a.depends(on) || b.depends(on),
            Real::RationalPower(a, ..) | Real::Function(_, a) | Real::Gamma(a) => a.depends(on),
        }
    }

    /// The k of k·y + g(x), or of k·x + g(y); `None` when it has no such form.
    pub fn slope(&self, on: Axis) -> Option<f64> {
        let constant = |value: &Real| !value.depends(Axis::X) && !value.depends(Axis::Y);
        match self {
            _ if !self.depends(on) => Some(0.0),
            Real::Unknown | Real::Other => Some(1.0),
            Real::Sum(items) => items.iter().map(|item| item.slope(on)).sum(),
            Real::Product(items) => {
                let (fixed, rest): (Vec<_>, Vec<_>) = items.iter().partition(|item| constant(item));
                let [only] = rest[..] else { return None };
                Some(only.slope(on)? * fixed.iter().map(|item| item.at(0.0)).product::<f64>())
            }
            Real::Quotient(a, b) if constant(b) => Some(a.slope(on)? / b.at(0.0)),
            _ => None,
        }
    }
}

/// The value of an expression without unknowns, for ordering and checks.
pub fn estimate(value: &Expr) -> f64 {
    Real::of_expr(value, '\0').map_or(f64::NAN, |real| real.at(0.0))
}

/// ∫ₐᵇ f by the tanh–sinh rule, which tolerates singular and infinite ends.
/// `None` when successive refinements do not agree.
pub fn integrate(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> Option<f64> {
    if a == f64::NEG_INFINITY {
        if b == f64::INFINITY {
            return Some(integrate(f, a, 0.0)? + integrate(f, 0.0, b)?);
        }
        return integrate(&|x| f(-x), -b, f64::INFINITY);
    }
    if b == f64::INFINITY {
        // x = a + t/(1 − t) maps the half-line to [0, 1).
        return bounded(&|t, gap| f(a + t / gap) / (gap * gap), 0.0, 1.0, true);
    }
    bounded(&|x, _| f(x), a, b, false)
}

/// `f` also receives the distance to `b`. With `mapped`, `f` relies on that
/// distance, which keeps its digits where x itself already rounds to `b`.
fn bounded(f: &dyn Fn(f64, f64) -> f64, a: f64, b: f64, mapped: bool) -> Option<f64> {
    let (middle, half) = ((a + b) / 2.0, (b - a) / 2.0);
    let rule = |step: f64| {
        let mut total = 0.0;
        let count = (3.8 / step) as i32;
        for k in -count..=count {
            let t = k as f64 * step;
            let s = PI / 2.0 * t.sinh();
            let near = half * (-s.abs()).exp() / s.cosh();
            let x = if k == 0 {
                middle
            } else if s < 0.0 {
                a + near
            } else {
                b - near
            };
            if x == a || x == b && !mapped {
                continue;
            }
            let weight = PI / 2.0 * t.cosh() / s.cosh().powi(2);
            let value = f(x, if s > 0.0 { near } else { b - x });
            if value.is_nan() || value.is_infinite() && weight > 1e-12 {
                return f64::NAN;
            }
            if value.is_finite() {
                total += value * weight;
            }
        }
        total * step * half
    };
    let mut previous = rule(0.1);
    for halvings in 1..7 {
        let next = rule(0.1 / f64::from(1 << halvings));
        if !next.is_finite() {
            return None;
        }
        if (next - previous).abs() <= 1e-11 * next.abs().max(1e-3) {
            return Some(next);
        }
        previous = next;
    }
    None
}
