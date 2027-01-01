// SPDX-License-Identifier: GPL-3.0-only
//! Complex numbers as pairs of exact real values: arithmetic, functions on
//! their principal branch, and the roots of polynomials.
//! Adapted from LMath's `complejos`.
//!
//! Input without `i` keeps its real meaning, where (−8)^(1/3) is −2. A letter
//! stands for a real number, except the unknown of an equation.

use crate::algebra::{div, expand, half, hidden, pi, simplified, sqrt, sub};
use crate::answer::{self, Writer, again, lines, result, verdict};
use crate::calculus::{derivative, primitive};
use crate::eval;
use crate::expr::{Arc, Expr, Trig, add, arc, int, ln, lower, mul, neg, pow, trig};
use crate::num::Rational;
use crate::operate::Outcome;
use crate::poly::{Poly, complex_roots, to_f64};
use crate::real::estimate;
use crate::solve;
use crate::syntax::{Bracket, Constant, Function, Node, Operation, Relation, juxtaposed, preferred};
use crate::{Calculation, EvaluationError, Notice, print};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

const MAX_EXPONENT: u64 = 2000;
const MAX_DEGREE: usize = 24;
const MAX_TERMS: i64 = 200;
const MAX_ROOTS: usize = 24;
/// Digits shown of a root found in double precision.
const ROUGH_DIGITS: usize = 10;
const DIGITS: usize = 12;
const MAX_WIDTH: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Complex {
    pub re: Expr,
    pub im: Expr,
}

fn is_zero(value: &Expr) -> bool {
    value.is_zero() || !value.has_unknowns() && eval::vanishes(value) == Some(true)
}

fn tidy(value: Expr) -> Result<Expr> {
    let value = expand(&value).unwrap_or(value);
    Ok(if value.is_zero() || value.as_num().is_none() && is_zero(&value) { int(0) } else { value })
}

fn square(value: &Expr) -> Result<Expr> {
    pow(value.clone(), int(2))
}

fn exponential(value: Expr) -> Result<Expr> {
    pow(Expr::Const(Constant::E), value)
}

impl Complex {
    pub fn new(re: Expr, im: Expr) -> Result<Complex> {
        Ok(Complex { re: tidy(re)?, im: tidy(im)? })
    }

    pub fn real(re: Expr) -> Complex {
        Complex { re, im: int(0) }
    }

    fn unit() -> Complex {
        Complex { re: int(0), im: int(1) }
    }

    pub fn is_real(&self) -> bool {
        self.im.is_zero()
    }

    fn is_zero(&self) -> bool {
        self.re.is_zero() && self.im.is_zero()
    }

    fn has_unknowns(&self) -> bool {
        self.re.has_unknowns() || self.im.has_unknowns()
    }

    fn plus(&self, other: &Complex) -> Result<Complex> {
        Complex::new(add(vec![self.re.clone(), other.re.clone()])?, add(vec![self.im.clone(), other.im.clone()])?)
    }

    fn negated(&self) -> Result<Complex> {
        Ok(Complex { re: neg(self.re.clone())?, im: neg(self.im.clone())? })
    }

    fn minus(&self, other: &Complex) -> Result<Complex> {
        self.plus(&other.negated()?)
    }

    fn conjugate(&self) -> Result<Complex> {
        Ok(Complex { re: self.re.clone(), im: neg(self.im.clone())? })
    }

    fn times(&self, other: &Complex) -> Result<Complex> {
        let part = |a: &Expr, b: &Expr| mul(vec![a.clone(), b.clone()]);
        Complex::new(
            sub(part(&self.re, &other.re)?, part(&self.im, &other.im)?)?,
            add(vec![part(&self.re, &other.im)?, part(&self.im, &other.re)?])?,
        )
    }

    fn scaled(&self, factor: &Expr) -> Result<Complex> {
        self.times(&Complex::real(factor.clone()))
    }

    /// Multiplied by i.
    fn turned(&self) -> Result<Complex> {
        Ok(Complex { re: neg(self.im.clone())?, im: self.re.clone() })
    }

    fn norm(&self) -> Result<Expr> {
        tidy(add(vec![square(&self.re)?, square(&self.im)?])?)
    }

    fn inverse(&self) -> Result<Complex> {
        let norm = self.norm()?;
        if norm.is_zero() {
            return Err(EvaluationError::Undefined);
        }
        let over = |part: &Expr| div(part.clone(), norm.clone());
        Complex::new(over(&self.re)?, neg(over(&self.im)?)?)
    }

    fn over(&self, other: &Complex) -> Result<Complex> {
        if self.is_zero() && other.is_zero() {
            return Err(EvaluationError::Indeterminate);
        }
        self.times(&other.inverse()?)
    }

    fn modulus(&self) -> Result<Expr> {
        if self.is_real() {
            return crate::expr::abs(self.re.clone());
        }
        if self.re.is_zero() {
            return crate::expr::abs(self.im.clone());
        }
        sqrt(self.norm()?)
    }

    /// The angle in (−π, π].
    pub fn argument(&self) -> Result<Expr> {
        if self.has_unknowns() {
            return Err(EvaluationError::NotSupported);
        }
        let sign = |value: &Expr| eval::sign(value)?.ok_or(EvaluationError::ResourceLimit);
        let above = sign(&self.im)?;
        let quarter = mul(vec![half(), pi()])?;
        match (sign(&self.re)?, above) {
            (Ordering::Equal, Ordering::Equal) => Err(EvaluationError::Undefined),
            (Ordering::Equal, Ordering::Greater) => Ok(quarter),
            (Ordering::Equal, Ordering::Less) => neg(quarter),
            (Ordering::Greater, Ordering::Equal) => Ok(int(0)),
            (Ordering::Less, Ordering::Equal) => Ok(pi()),
            (across, above) => {
                let slope = tidy(div(self.im.clone(), self.re.clone())?)?;
                let angle = arc(Arc::Tan, slope)?;
                match (across, above) {
                    (Ordering::Greater, _) => Ok(angle),
                    (_, Ordering::Greater) => add(vec![angle, pi()]),
                    _ => sub(angle, pi()),
                }
            }
        }
    }

    /// r·(cos θ + i·sin θ).
    fn at_angle(modulus: Expr, angle: Expr) -> Result<Complex> {
        Complex::new(
            mul(vec![modulus.clone(), trig(Trig::Cos, angle.clone())?])?,
            mul(vec![modulus, trig(Trig::Sin, angle)?])?,
        )
    }

    fn exponential(&self) -> Result<Complex> {
        Complex::at_angle(exponential(self.re.clone())?, self.im.clone())
    }

    fn logarithm(&self) -> Result<Complex> {
        if self.is_zero() {
            return Err(EvaluationError::Undefined);
        }
        let angle = self.argument()?;
        // ln√n reads better as half of ln n.
        let size = if self.is_real() || self.re.is_zero() {
            ln(self.modulus()?)?
        } else {
            mul(vec![half(), ln(self.norm()?)?])?
        };
        Complex::new(size, angle)
    }

    fn square_root(&self) -> Result<Complex> {
        if self.has_unknowns() {
            return Err(EvaluationError::NotSupported);
        }
        if self.is_real() {
            return match eval::sign(&self.re)?.ok_or(EvaluationError::ResourceLimit)? {
                Ordering::Less => Ok(Complex { re: int(0), im: sqrt(neg(self.re.clone())?)? }),
                _ => Ok(Complex::real(sqrt(self.re.clone())?)),
            };
        }
        let size = self.modulus()?;
        let part = |across: Expr| sqrt(tidy(mul(vec![half(), add(vec![size.clone(), across])?])?)?);
        let (re, im) = (part(self.re.clone())?, part(neg(self.re.clone())?)?);
        let below = eval::sign(&self.im)?.ok_or(EvaluationError::ResourceLimit)? == Ordering::Less;
        Complex::new(re, if below { neg(im)? } else { im })
    }

    fn whole_power(&self, n: i64) -> Result<Complex> {
        if n < 0 {
            return self.whole_power(-n)?.inverse();
        }
        if n as u64 > MAX_EXPONENT {
            return Err(EvaluationError::OutOfRange);
        }
        if n == 0 && self.is_zero() {
            return Err(EvaluationError::Indeterminate);
        }
        let (mut total, mut step, mut left) = (Complex::real(int(1)), self.clone(), n);
        while left > 0 {
            if left & 1 == 1 {
                total = total.times(&step)?;
            }
            left >>= 1;
            if left > 0 {
                step = step.times(&step)?;
            }
            if total.re.size() + total.im.size() + step.re.size() + step.im.size() > 600 {
                return Err(EvaluationError::ResourceLimit);
            }
        }
        Ok(total)
    }

    fn power(&self, exponent: &Complex) -> Result<Complex> {
        if exponent.is_real() {
            if let Some(q) = exponent.re.as_num() {
                if let Some(n) = q.to_i64() {
                    // i^(10^9) only depends on the remainder.
                    let n = if *self == Complex::unit() { n.rem_euclid(4) } else { n };
                    return self.whole_power(n);
                }
                if self.is_zero() {
                    return if q.is_positive() { Ok(self.clone()) } else { Err(EvaluationError::Undefined) };
                }
                if q.denominator().to_u64() == Some(2) {
                    let n = q.add(q).to_i64().ok_or(EvaluationError::OutOfRange)?;
                    return self.square_root()?.whole_power(n);
                }
                let angle = mul(vec![self.argument()?, exponent.re.clone()])?;
                return Complex::at_angle(pow(self.modulus()?, exponent.re.clone())?, angle);
            }
        }
        if self.is_zero() {
            return if eval::sign(&exponent.re)? == Some(Ordering::Greater) {
                Ok(self.clone())
            } else {
                Err(EvaluationError::Undefined)
            };
        }
        self.logarithm()?.times(exponent)?.exponential()
    }

    /// The n values whose n-th power is this one.
    fn roots(&self, n: usize) -> Result<Vec<Complex>> {
        if self.is_zero() {
            return Ok(vec![self.clone()]);
        }
        match n {
            1 => return Ok(vec![self.clone()]),
            2 => {
                let root = self.square_root()?;
                return Ok(vec![root.clone(), root.negated()?]);
            }
            _ => {}
        }
        let size = pow(self.modulus()?, Expr::Num(Rational::fraction(1, n as u64)))?;
        let angle = self.argument()?;
        let each = |k: usize| {
            let turns = mul(vec![int(2 * k as i64), pi()])?;
            let angle =
                expand(&mul(vec![add(vec![angle.clone(), turns])?, Expr::Num(Rational::fraction(1, n as u64))])?)?;
            Complex::at_angle(size.clone(), angle)
        };
        (0..n).map(each).collect()
    }

    fn sine(&self) -> Result<Complex> {
        let (up, down) = (exponential(self.im.clone())?, exponential(neg(self.im.clone())?)?);
        let wide = mul(vec![half(), add(vec![up.clone(), down.clone()])?])?;
        let steep = mul(vec![half(), sub(up, down)?])?;
        Complex::new(
            mul(vec![trig(Trig::Sin, self.re.clone())?, wide])?,
            mul(vec![trig(Trig::Cos, self.re.clone())?, steep])?,
        )
    }

    fn cosine(&self) -> Result<Complex> {
        // cos z = sin(z + π/2).
        Complex { re: add(vec![self.re.clone(), mul(vec![half(), pi()])?])?, im: self.im.clone() }.sine()
    }

    /// (sin 2a + i·sinh 2b)/(cos 2a + cosh 2b).
    fn tangent(&self) -> Result<Complex> {
        let double = |part: &Expr| mul(vec![int(2), part.clone()]);
        let (across, up) = (double(&self.re)?, double(&self.im)?);
        let (grown, shrunk) = (exponential(up.clone())?, exponential(neg(up)?)?);
        let bottom = add(vec![mul(vec![int(2), trig(Trig::Cos, across.clone())?])?, grown.clone(), shrunk.clone()])?;
        if is_zero(&bottom) {
            return Err(EvaluationError::Undefined);
        }
        let over = |top: Expr| div(top, bottom.clone());
        Ok(Complex { re: over(mul(vec![int(2), trig(Trig::Sin, across)?])?)?, im: over(sub(grown, shrunk)?)? })
    }

    fn arcsine(&self) -> Result<Complex> {
        let one = Complex::real(int(1));
        let root = one.minus(&self.times(self)?)?.square_root()?;
        self.turned()?.plus(&root)?.logarithm()?.turned()?.negated()
    }

    fn apply(&self, function: Function, degrees: bool) -> Result<Complex> {
        let one = Complex::real(int(1));
        let angle = || {
            if degrees {
                self.scaled(&mul(vec![pi(), Expr::Num(Rational::fraction(1, 180))])?)
            } else {
                Ok(self.clone())
            }
        };
        let shown = |angle: Complex| {
            if degrees { angle.scaled(&div(int(180), pi())?) } else { Ok(angle) }
        };
        let reciprocal = || self.inverse();
        let tangent_angle = |z: &Complex| -> Result<Complex> {
            let across = z.turned()?;
            let apart = one.minus(&across)?.logarithm()?.minus(&one.plus(&across)?.logarithm()?)?;
            apart.turned()?.scaled(&half())
        };
        match function {
            Function::Abs => self.modulus().map(Complex::real),
            Function::Sqrt => self.square_root(),
            Function::Exp => self.exponential(),
            Function::Ln => self.logarithm(),
            Function::Sin => angle()?.sine(),
            Function::Cos => angle()?.cosine(),
            Function::Tan => angle()?.tangent(),
            Function::Cot => angle()?.tangent()?.inverse(),
            Function::Sec => angle()?.cosine()?.inverse(),
            Function::Csc => angle()?.sine()?.inverse(),
            Function::Sinh => self.turned()?.sine()?.turned()?.negated(),
            Function::Cosh => self.turned()?.cosine(),
            Function::Tanh => self.turned()?.tangent()?.turned()?.negated(),
            Function::Coth => self.apply(Function::Tanh, degrees)?.inverse(),
            Function::Sech => self.apply(Function::Cosh, degrees)?.inverse(),
            Function::Csch => self.apply(Function::Sinh, degrees)?.inverse(),
            Function::Arcoth => reciprocal()?.apply(Function::Artanh, degrees),
            Function::Arsech => reciprocal()?.apply(Function::Arcosh, degrees),
            Function::Arcsch => reciprocal()?.apply(Function::Arsinh, degrees),
            Function::Arcsin => shown(self.arcsine()?),
            Function::Arccos => shown(Complex::real(mul(vec![half(), pi()])?).minus(&self.arcsine()?)?),
            Function::Arctan => shown(tangent_angle(self)?),
            Function::Arccot => shown(Complex::real(mul(vec![half(), pi()])?).minus(&tangent_angle(self)?)?),
            Function::Arcsec => reciprocal()?.apply(Function::Arccos, degrees),
            Function::Arccsc => reciprocal()?.apply(Function::Arcsin, degrees),
            Function::Arsinh => self.plus(&self.times(self)?.plus(&one)?.square_root()?)?.logarithm(),
            Function::Arcosh => {
                let root = self.plus(&one)?.square_root()?.times(&self.minus(&one)?.square_root()?)?;
                self.plus(&root)?.logarithm()
            }
            Function::Artanh => one.plus(self)?.logarithm()?.minus(&one.minus(self)?.logarithm()?)?.scaled(&half()),
            Function::Floor | Function::Ceil | Function::Round | Function::Sign => Err(EvaluationError::NotSupported),
        }
    }

    fn near(&self) -> (f64, f64) {
        (estimate(&self.re), estimate(&self.im))
    }
}

/// Whether the input asks for complex numbers.
pub fn involved(node: &Node) -> bool {
    use Operation::{Argument, ComplexSolve, Conjugate, ImaginaryPart, Polar, RealPart};
    let asks = |operation: &Operation| {
        matches!(operation, Conjugate | RealPart | ImaginaryPart | Argument | Polar | ComplexSolve)
    };
    matches!(node, Node::Imaginary)
        || matches!(node, Node::Call { operation, .. } if asks(operation))
        || node.children().into_iter().any(involved)
}

struct Reader {
    degrees: bool,
    /// The unknown of an equation and the complex value in its place.
    place: Option<(char, Complex)>,
}

impl Reader {
    fn read(&self, node: &Node) -> Result<Complex> {
        let replaced = self.place.as_ref().is_some_and(|(name, _)| node.variables().contains(name));
        if !replaced && !involved(node) {
            match lower(node, self.degrees) {
                Ok(value) => return Ok(Complex::real(value)),
                // √(−4) has a value here.
                Err(EvaluationError::NotReal) => {}
                Err(error) => return Err(error),
            }
        }
        let go = |node: &Node| self.read(node);
        match node {
            Node::Imaginary => Ok(Complex::unit()),
            Node::Variable(name) => match &self.place {
                Some((letter, value)) if letter == name => Ok(value.clone()),
                _ => Ok(Complex::real(Expr::Var(*name))),
            },
            Node::Group(a, _) | Node::Plus(a) => go(a),
            Node::Negate(a) => go(a)?.negated(),
            Node::Add(a, b) => go(a)?.plus(&go(b)?),
            Node::Subtract(a, b) => go(a)?.minus(&go(b)?),
            Node::Multiply(a, b, _) => go(a)?.times(&go(b)?),
            Node::Divide(a, b, _) => go(a)?.over(&go(b)?),
            Node::Percent(a) => go(a)?.scaled(&Expr::Num(Rational::fraction(1, 100))),
            Node::Degrees(a) if self.degrees => go(a),
            Node::Degrees(a) => go(a)?.scaled(&mul(vec![pi(), Expr::Num(Rational::fraction(1, 180))])?),
            Node::Power(a, b) => match a.ungrouped() {
                Node::Constant(Constant::E) => go(b)?.exponential(),
                _ => go(a)?.power(&go(b)?),
            },
            Node::Root { index, radicand } => {
                let index = go(index)?;
                go(radicand)?.power(&index.inverse()?)
            }
            Node::Log { base, argument } => {
                let base = match base {
                    Some(base) => go(base)?,
                    None => Complex::real(int(10)),
                };
                go(argument)?.logarithm()?.over(&base.logarithm()?)
            }
            Node::Apply(function, a) => go(a)?.apply(*function, self.degrees),
            Node::Call { operation, variable, arguments, .. } => self.call(*operation, *variable, arguments),
            _ => Err(EvaluationError::NotSupported),
        }
    }

    fn call(&self, operation: Operation, variable: Option<char>, arguments: &[Node]) -> Result<Complex> {
        let body = &arguments[0];
        let v = variable.unwrap_or_else(|| preferred(&body.variables()));
        match operation {
            Operation::Conjugate => self.read(body)?.conjugate(),
            Operation::RealPart => Ok(Complex::real(self.read(body)?.re)),
            Operation::ImaginaryPart => Ok(Complex::real(self.read(body)?.im)),
            Operation::Argument => {
                let angle = self.read(body)?.argument()?;
                let angle = if self.degrees { mul(vec![angle, div(int(180), pi())?])? } else { angle };
                Ok(Complex::real(angle))
            }
            Operation::Polar => self.read(body),
            Operation::Expand | Operation::Together => self.read(body),
            Operation::Sum | Operation::Product => {
                let end = |node: &Node| {
                    lower(node, self.degrees)?.as_num().and_then(Rational::to_i64).ok_or(EvaluationError::NotSupported)
                };
                let (from, to) = (end(&arguments[1])?, end(&arguments[2])?);
                if to.saturating_sub(from) >= MAX_TERMS {
                    return Err(EvaluationError::ResourceLimit);
                }
                let sum = operation == Operation::Sum;
                let mut total = Complex::real(int(i64::from(!sum)));
                for n in from..=to {
                    let term = self.read(&body.with_letter(v, &Node::whole(n)))?;
                    total = if sum { total.plus(&term)? } else { total.times(&term)? };
                }
                Ok(total)
            }
            // The letter is real, so both parts go on their own.
            Operation::Derivative if arguments.len() == 1 && self.place.is_none() => {
                let body = self.read(body)?;
                Complex::new(derivative(&body.re, v)?, derivative(&body.im, v)?)
            }
            Operation::Integral if arguments.len() == 1 && self.place.is_none() => {
                let body = self.read(body)?;
                let found = |part: &Expr| primitive(part, v).ok_or(EvaluationError::NotSupported);
                Complex::new(found(&body.re)?, found(&body.im)?)
            }
            _ => Err(EvaluationError::NotSupported),
        }
    }
}

pub fn evaluate(node: &Node, degrees: bool) -> Result<Complex> {
    let found = Reader { degrees, place: None }.read(node)?;
    if found.re.size() + found.im.size() > 2000 { Err(EvaluationError::ResourceLimit) } else { Ok(found) }
}

// ── Equations ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Root {
    pub value: Complex,
    pub exact: bool,
}

type Coefficients = Vec<Complex>;

fn product(a: &[Complex], b: &[Complex]) -> Result<Coefficients> {
    if a.len() + b.len() > MAX_DEGREE + 2 {
        return Err(EvaluationError::ResourceLimit);
    }
    let mut out = vec![Complex::real(int(0)); a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] = out[i + j].plus(&x.times(y)?)?;
        }
    }
    Ok(out)
}

fn sum(a: &[Complex], b: &[Complex]) -> Result<Coefficients> {
    let at = |list: &[Complex], i: usize| list.get(i).cloned().unwrap_or_else(|| Complex::real(int(0)));
    (0..a.len().max(b.len())).map(|i| at(a, i).plus(&at(b, i))).collect()
}

fn trimmed(mut p: Coefficients) -> Coefficients {
    while p.len() > 1 && p.last().is_some_and(Complex::is_zero) {
        p.pop();
    }
    p
}

/// The input as a quotient of polynomials in the unknown.
fn quotient(node: &Node, v: char, degrees: bool) -> Result<(Coefficients, Coefficients)> {
    let go = |node: &Node| quotient(node, v, degrees);
    let one = || vec![Complex::real(int(1))];
    if !node.variables().contains(&v) {
        return Ok((vec![evaluate(node, degrees)?], one()));
    }
    match node {
        Node::Variable(_) => Ok((vec![Complex::real(int(0)), Complex::real(int(1))], one())),
        Node::Group(a, _) | Node::Plus(a) => go(a),
        Node::Negate(a) => {
            let (top, bottom) = go(a)?;
            Ok((product(&top, &[Complex::real(int(-1))])?, bottom))
        }
        Node::Add(a, b) | Node::Subtract(a, b) => {
            let ((a, x), (b, y)) = (go(a)?, go(b)?);
            let sign = int(if matches!(node, Node::Add(..)) { 1 } else { -1 });
            if x == y {
                return Ok((sum(&a, &product(&b, &[Complex::real(sign)])?)?, x));
            }
            let right = product(&product(&b, &x)?, &[Complex::real(sign)])?;
            Ok((sum(&product(&a, &y)?, &right)?, product(&x, &y)?))
        }
        Node::Multiply(a, b, _) => {
            let ((a, x), (b, y)) = (go(a)?, go(b)?);
            Ok((product(&a, &b)?, product(&x, &y)?))
        }
        Node::Divide(a, b, _) => {
            let ((a, x), (b, y)) = (go(a)?, go(b)?);
            Ok((product(&a, &y)?, product(&x, &b)?))
        }
        Node::Power(a, n) => {
            let n = lower(n, degrees)?.as_num().and_then(Rational::to_i64).ok_or(EvaluationError::NotSupported)?;
            if n.unsigned_abs() as usize > MAX_DEGREE {
                return Err(EvaluationError::ResourceLimit);
            }
            let (top, bottom) = go(a)?;
            let raised = |p: &Coefficients| (0..n.unsigned_abs()).try_fold(one(), |total, _| product(&total, p));
            let (top, bottom) = (trimmed(raised(&top)?), trimmed(raised(&bottom)?));
            Ok(if n < 0 { (bottom, top) } else { (top, bottom) })
        }
        _ => Err(EvaluationError::NotSupported),
    }
}

/// a·w² + b·w + c = 0.
fn quadratic(a: &Complex, b: &Complex, c: &Complex) -> Result<Vec<Complex>> {
    let four = a.times(c)?.scaled(&int(4))?;
    let root = b.times(b)?.minus(&four)?.square_root()?;
    let bottom = a.scaled(&int(2))?;
    let start = b.negated()?;
    if root.is_zero() {
        return Ok(vec![start.over(&bottom)?]);
    }
    Ok(vec![start.plus(&root)?.over(&bottom)?, start.minus(&root)?.over(&bottom)?])
}

/// Roots in closed form of a polynomial in zⁿ of degree up to 2n.
fn closed(p: &[Complex]) -> Result<Option<Vec<Complex>>> {
    let degree = p.len() - 1;
    let step = (1..=degree).rev().find(|n| p.iter().enumerate().all(|(i, c)| i % n == 0 || c.is_zero())).unwrap_or(1);
    let inner = match degree / step {
        1 => vec![p[0].negated()?.over(&p[step])?],
        2 => quadratic(&p[2 * step], &p[step], &p[0])?,
        _ => return Ok(None),
    };
    let mut found = Vec::new();
    for value in inner {
        found.extend(value.roots(step)?);
    }
    Ok(Some(found))
}

fn rough(value: (f64, f64)) -> Root {
    let part = |x: f64| Expr::Num(answer::decimal_of(if x.abs() < 1e-13 { 0.0 } else { x }));
    Root { value: Complex { re: part(value.0), im: part(value.1) }, exact: false }
}

fn is_rational(p: &[Complex]) -> bool {
    p.iter().all(|c| c.re.as_num().is_some() && c.im.as_num().is_some())
}

/// Quotient and rest of polynomials with rational parts.
fn divided(p: &[Complex], by: &[Complex]) -> Result<(Coefficients, Coefficients)> {
    let mut rest = p.to_vec();
    let mut quotient = vec![Complex::real(int(0)); (p.len() + 1).saturating_sub(by.len()).max(1)];
    let inverse = by[by.len() - 1].inverse()?;
    while rest.len() >= by.len() && !(rest.len() == 1 && rest[0].is_zero()) {
        let place = rest.len() - by.len();
        let share = rest[rest.len() - 1].times(&inverse)?;
        for (i, c) in by.iter().enumerate() {
            rest[place + i] = rest[place + i].minus(&c.times(&share)?)?;
        }
        quotient[place] = share;
        rest = trimmed(rest);
    }
    Ok((trimmed(quotient), rest))
}

/// Yun's algorithm for rational real and imaginary parts: one polynomial for
/// the roots of each multiplicity.
fn without_repeats(p: &[Complex]) -> Result<Option<Vec<Coefficients>>> {
    if !is_rational(p) {
        return Ok(None);
    }
    let common = |a: &[Complex], b: &[Complex]| -> Result<Coefficients> {
        let (mut a, mut b) = (a.to_vec(), b.to_vec());
        while !(b.len() == 1 && b[0].is_zero()) {
            let inverse = b[b.len() - 1].inverse()?;
            b = b.iter().map(|c| c.times(&inverse)).collect::<Result<_>>()?;
            let rest = divided(&a, &b)?.1;
            a = std::mem::replace(&mut b, rest);
        }
        Ok(a)
    };
    let slope = |p: &[Complex]| -> Result<Coefficients> {
        let terms = p.iter().enumerate().skip(1).map(|(i, c)| c.scaled(&int(i as i64)));
        let terms: Coefficients = terms.collect::<Result<_>>()?;
        Ok(if terms.is_empty() { vec![Complex::real(int(0))] } else { trimmed(terms) })
    };
    let shared = common(p, &slope(p)?)?;
    // Every different root is once in p over what it shares with its slope.
    let mut once = divided(p, &shared)?.0;
    let mut left = shared;
    let mut parts = Vec::new();
    while once.len() > 1 {
        let still = common(&once, &left)?;
        let part = divided(&once, &still)?.0;
        if part.len() > 1 {
            parts.push(part);
        }
        left = divided(&left, &still)?.0;
        once = still;
    }
    Ok(Some(parts))
}

/// The roots of a polynomial without repeated ones: exact where a short
/// fraction is one, decimal the rest.
fn separate(p: &[Complex]) -> Result<Vec<Root>> {
    let coefficients: Vec<(f64, f64)> = p.iter().map(Complex::near).collect();
    let all = complex_roots(&coefficients).ok_or(EvaluationError::ResourceLimit)?;
    let short = |x: f64| {
        let below = (1..=60u64).find(|n| ((x * *n as f64).round() / *n as f64 - x).abs() < 1e-9)?;
        Some(Expr::Num(Rational::fraction((x * below as f64).round() as i64, below)))
    };
    all.into_iter()
        .map(|near| {
            if let (Some(re), Some(im)) = (short(near.0), short(near.1)) {
                let value = Complex { re, im };
                let start = Complex::real(int(0));
                let rest = p.iter().rev().try_fold(start, |sum, c| sum.times(&value)?.plus(c))?;
                if rest.is_zero() {
                    return Ok(Root { value, exact: true });
                }
            }
            Ok(rough(near))
        })
        .collect()
}

/// Every different root, the real ones first.
pub fn roots(p: Coefficients) -> Result<Vec<Root>> {
    let mut p = trimmed(p);
    if p.iter().any(Complex::has_unknowns) && p.len() > 3 {
        return Err(EvaluationError::NotSupported);
    }
    let mut found: Vec<Root> = Vec::new();
    if p.len() > 1 && p[0].is_zero() {
        found.push(Root { value: Complex::real(int(0)), exact: true });
        let zeros = p.iter().take_while(|c| c.is_zero()).count();
        p.drain(..zeros);
    }
    let exact = |value| Root { value, exact: true };
    let rational: Option<Vec<Rational>> = p.iter().map(|c| c.re.as_num().filter(|_| c.is_real()).cloned()).collect();
    if let Some(rational) = rational {
        for (factor, _) in Poly::new(rational).factor().1 {
            let whole: Coefficients =
                factor.coefficients().iter().map(|c| Complex::real(Expr::Num(c.clone()))).collect();
            if whole.len() < 2 {
                continue;
            }
            if let Some(values) = closed(&whole)? {
                found.extend(values.into_iter().map(exact));
                continue;
            }
            let real = |q| Root { value: Complex::real(Expr::Num(q)), exact: false };
            found.extend(factor.real_roots(45).into_iter().map(real));
            let coefficients: Vec<(f64, f64)> = factor.coefficients().iter().map(|c| (to_f64(c), 0.0)).collect();
            let all = complex_roots(&coefficients).ok_or(EvaluationError::ResourceLimit)?;
            let count = factor.degree() - factor.real_roots(45).len();
            let mut others = all;
            others.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
            found.extend(others.into_iter().take(count).map(rough));
        }
    } else if p.len() > 1 {
        match closed(&p)? {
            Some(values) => found.extend(values.into_iter().map(exact)),
            None => {
                if let Some(parts) = without_repeats(&p)? {
                    for part in parts {
                        match closed(&part)? {
                            Some(values) => found.extend(values.into_iter().map(exact)),
                            None => found.extend(separate(&part)?),
                        }
                    }
                    return Ok(in_order(found));
                }
                let coefficients: Vec<(f64, f64)> = p.iter().map(Complex::near).collect();
                let mut all = complex_roots(&coefficients).ok_or(EvaluationError::ResourceLimit)?;
                // The iteration leaves a small circle around a repeated root.
                let mut groups: Vec<Vec<(f64, f64)>> = Vec::new();
                while let Some(one) = all.pop() {
                    let close = |other: &(f64, f64)| {
                        (other.0 - one.0).hypot(other.1 - one.1) < 1e-4 * (1.0 + one.0.hypot(one.1))
                    };
                    match groups.iter_mut().find(|group| group.iter().any(close)) {
                        Some(group) => group.push(one),
                        None => groups.push(vec![one]),
                    }
                }
                for group in groups {
                    let size = group.len() as f64;
                    let middle = group.iter().fold((0.0, 0.0), |t, z| (t.0 + z.0 / size, t.1 + z.1 / size));
                    found.push(rough(middle));
                }
            }
        }
    }
    Ok(in_order(found))
}

fn in_order(found: Vec<Root>) -> Vec<Root> {
    let mut distinct: Vec<Root> = Vec::new();
    for root in found {
        if !distinct.iter().any(|other| other.value == root.value) {
            distinct.push(root);
        }
    }
    distinct.sort_by(|a, b| {
        let (x, y) = (a.value.near(), b.value.near());
        let real = |root: &Root| !root.value.is_real();
        let level = |x: f64, y: f64| if (x - y).abs() < 1e-9 { Ordering::Equal } else { x.total_cmp(&y) };
        real(a).cmp(&real(b)).then(level(x.0, y.0)).then(y.1.total_cmp(&x.1))
    });
    distinct
}

fn mentions(node: &Node, v: char, inside: bool) -> bool {
    let inside = inside
        || matches!(node, Node::Apply(Function::Abs, _))
        || matches!(
            node,
            Node::Call { operation: Operation::Conjugate | Operation::RealPart | Operation::ImaginaryPart, .. }
        );
    matches!(node, Node::Variable(name) if *name == v && inside)
        || node.children().into_iter().any(|child| mentions(child, v, inside))
}

/// With z = p + qi an equation in z and its conjugate is two real ones.
fn by_parts(left: &Node, right: Option<&Node>, v: char, degrees: bool) -> Result<Vec<Root>> {
    let (p, q) = (hidden(120), hidden(121));
    let apart = |value: Complex| -> Result<Complex> {
        let reader = Reader { degrees, place: Some((v, value)) };
        let left = reader.read(left)?;
        right.map_or(Ok(left.clone()), |right| left.minus(&reader.read(right)?))
    };
    let both = apart(Complex { re: Expr::Var(p), im: Expr::Var(q) })?;
    let mut found = Vec::new();
    for assignment in solve::assignments(vec![both.re, both.im], &[p, q])? {
        let part = |name: char| assignment.iter().find(|(other, _)| *other == name).map(|(_, value)| value.clone());
        let (Some(re), Some(im)) = (part(p), part(q)) else { return Err(EvaluationError::NotSupported) };
        if re.has_unknowns() || im.has_unknowns() {
            return Err(EvaluationError::NotSupported);
        }
        let value = Complex::new(re, im)?;
        // Squaring to remove a root may add values.
        let rest = apart(value.clone())?.near();
        if rest.0.hypot(rest.1) < 1e-9 {
            found.push(Root { value, exact: true });
        }
    }
    Ok(found)
}

pub fn equation(writer: &Writer, node: &Node, variable: Option<char>) -> Result<Calculation> {
    let degrees = writer.degrees();
    let (left, right) = match node.ungrouped() {
        Node::Compare(left, Relation::Equal, right) => (&**left, Some(&**right)),
        Node::Compare(..) | Node::Chain(..) | Node::System(_) => return Err(EvaluationError::NotSupported),
        other => (other, None),
    };
    let names = node.free_variables();
    if names.is_empty() {
        let left = evaluate(left, degrees)?;
        let apart = right.map_or(Ok(left.clone()), |right| left.minus(&evaluate(right, degrees)?))?;
        return Ok(verdict(apart.is_zero()));
    }
    let v = variable.unwrap_or_else(|| if names.contains(&'z') { 'z' } else { preferred(&names) });
    let found = if mentions(left, v, false) || right.is_some_and(|right| mentions(right, v, false)) {
        by_parts(left, right, v, degrees)?
    } else {
        let (mut top, mut bottom) = quotient(left, v, degrees)?;
        if let Some(right) = right {
            let (a, x) = quotient(right, v, degrees)?;
            let moved = product(&product(&a, &bottom)?, &[Complex::real(int(-1))])?;
            top = sum(&product(&top, &x)?, &moved)?;
            bottom = product(&bottom, &x)?;
        }
        let top = trimmed(top);
        if top.len() == 1 && top[0].is_zero() {
            let mark = format!("{v}\\in\\mathbb{{C}}");
            return Ok(result(mark, format!("{v}∈ℂ"), String::new(), true, Notice::AllReals));
        }
        let below = trimmed(bottom);
        let kept = |root: &Root| {
            let z = root.value.near();
            let value = below.iter().rev().map(Complex::near).fold((0.0, 0.0), |acc: (f64, f64), c| {
                (acc.0 * z.0 - acc.1 * z.1 + c.0, acc.0 * z.1 + acc.1 * z.0 + c.1)
            });
            value.0.is_nan() || value.0.hypot(value.1) > 1e-9
        };
        roots(top)?.into_iter().filter(kept).collect()
    };
    if found.is_empty() {
        let mark = format!("{v}\\in\\varnothing");
        return Ok(result(mark, format!("{v}∈∅"), String::new(), true, Notice::NoSolution));
    }
    let (mut latex, mut text, mut whole) = (Vec::new(), Vec::new(), true);
    for root in found.iter().take(MAX_ROOTS) {
        let shown = written(writer, &root.value, root.exact)?;
        let name = crate::syntax::letter_latex(v);
        latex.push(format!("{name}{}{}", if shown.exact { "=" } else { "\\approx " }, shown.latex));
        text.push(format!("{v}{}{}", if shown.exact { "=" } else { "≈" }, shown.text));
        whole &= shown.exact;
    }
    let continued = match &found[..] {
        [one] => again(&written(writer, &one.value, one.exact)?.text),
        _ => String::new(),
    };
    if latex.len() > 6 && latex.iter().all(|line| print::visible_width(line) <= 14) {
        latex = latex.chunks(2).map(|pair| pair.join(",\\quad ")).collect();
    }
    Ok(result(lines(&latex, 'l'), text.join("; "), continued, whole, Notice::None))
}

// ── Display ───────────────────────────────────────────────────────────────

pub struct Written {
    pub latex: String,
    pub text: String,
    /// Whether it is the value itself rather than its decimals.
    pub exact: bool,
}

/// Whether a sum shows at the outer level, which needs brackets before i.
fn has_terms(shown: &str) -> bool {
    let mut depth = 0;
    shown.char_indices().any(|(at, c)| {
        depth += i32::from(matches!(c, '(' | '{' | '[')) - i32::from(matches!(c, ')' | '}' | ']'));
        let after = &shown[..at];
        depth == 0 && at > 0 && matches!(c, '+' | '-') && !after.ends_with(['E', '^'])
    })
}

fn joined(re: &str, im: &str, latex: bool) -> String {
    // 1/2i would read as 1/(2i).
    let (sign, size) = if !latex && im.contains('/') && !has_terms(im) {
        match im.strip_prefix('-') {
            Some(size) => ("-", format!("({size})")),
            None => ("+", format!("({im})")),
        }
    } else if has_terms(im) {
        ("+", if latex { crate::syntax::bracketed(im, Bracket::Round) } else { format!("({im})") })
    } else {
        im.strip_prefix('-').map_or(("+", im.to_owned()), |size| ("-", size.to_owned()))
    };
    let turned = match size.as_str() {
        "1" => "i".into(),
        _ if latex && size.ends_with(['}', ' ']) => format!("{size}\\,i"),
        _ if latex => juxtaposed(&size, "i"),
        // pi would be read as π.
        _ if size.ends_with('p') => format!("{size}·i"),
        _ => format!("{size}i"),
    };
    let sign = if re.is_empty() && sign == "+" { "" } else { sign };
    format!("{re}{sign}{turned}")
}

pub fn written(writer: &Writer, value: &Complex, exact: bool) -> Result<Written> {
    let write = |writer: &Writer| -> Result<Written> {
        let mut whole = true;
        let mut part = |part: &Expr| -> Result<(String, String)> {
            let digits = if exact { DIGITS } else { ROUGH_DIGITS };
            let (latex, text, same) = if part.has_unknowns() {
                let shown = simplified(part);
                (writer.latex(&shown)?, writer.text(&shown)?, true)
            } else if exact {
                writer.value(part, true)?
            } else {
                let shown = writer.decimal(part, digits)?;
                (shown.latex(), shown.text(), false)
            };
            whole &= same;
            Ok((latex, text))
        };
        let re = if value.re.is_zero() { Default::default() } else { part(&value.re)? };
        if value.im.is_zero() {
            let (latex, text) = if value.re.is_zero() { ("0".into(), "0".into()) } else { re };
            return Ok(Written { latex, text, exact: whole });
        }
        let im = part(&value.im)?;
        Ok(Written { latex: joined(&re.0, &im.0, true), text: joined(&re.1, &im.1, false), exact: whole })
    };
    let shown = write(writer)?;
    // One part exact and the other in decimals would mix two notations.
    if exact && !value.has_unknowns() && (!shown.exact || print::visible_width(&shown.latex) > MAX_WIDTH) {
        return write(&writer.numerical());
    }
    Ok(shown)
}

/// √2·e^(iπ/4), or with the angle in degrees √2(cos 45° + i·sin 45°).
fn polar(writer: &Writer, value: &Complex) -> Result<Calculation> {
    let (size, angle) = (value.modulus()?, value.argument()?);
    let (size_latex, size_text, whole) = writer.value(&size, true)?;
    let one = size.as_num().is_some_and(Rational::is_one);
    if writer.degrees() {
        let angle = mul(vec![angle, div(int(180), pi())?])?;
        let (latex, text, same) = writer.numerical_unless_short(&angle)?;
        let before = if one { (String::new(), String::new()) } else { (size_latex, size_text) };
        let latex = format!("{}\\left(\\cos {latex}^{{\\circ}}+i\\sin {latex}^{{\\circ}}\\right)", before.0);
        let text = format!("{}(cos({text}°)+i sin({text}°))", before.1);
        return Ok(result(latex, text.clone(), again(&text), whole && same, Notice::None));
    }
    if angle.is_zero() {
        return Ok(result(size_latex, size_text.clone(), again(&size_text), whole, Notice::None));
    }
    let turn = written(writer, &Complex { re: int(0), im: angle }, true)?;
    let (latex, text) = if one {
        (format!("e^{{{}}}", turn.latex), format!("e^({})", turn.text))
    } else {
        (format!("{size_latex}\\,e^{{{}}}", turn.latex), format!("{size_text}·e^({})", turn.text))
    };
    let whole = whole && turn.exact;
    let latex = if whole { latex } else { format!("\\approx {latex}") };
    Ok(result(latex, text.clone(), again(&text), whole, Notice::None))
}

pub fn build(writer: &Writer, node: &Node, source: &str) -> Result<Calculation> {
    if let Node::Call { operation: Operation::ComplexSolve, variable, arguments, .. } = node {
        return equation(writer, &arguments[0], *variable);
    }
    if matches!(node, Node::Compare(..) | Node::Chain(..) | Node::System(_)) {
        return equation(writer, node, None);
    }
    if let Node::Call { operation: Operation::Polar, arguments, .. } = node {
        return polar(writer, &evaluate(&arguments[0], writer.degrees())?);
    }
    let value = evaluate(node, writer.degrees())?;
    if value.is_real() {
        return answer::shown(writer, node, Outcome::Value(value.re), source);
    }
    let shown = written(writer, &value, true)?;
    let integral = matches!(node, Node::Call { operation: Operation::Integral, .. });
    let latex = if shown.exact { shown.latex } else { format!("\\approx {}", shown.latex) };
    let (latex, text) =
        if integral { (format!("{latex}+C"), format!("{}+C", shown.text)) } else { (latex, shown.text.clone()) };
    let mut found = result(latex, text, again(&shown.text), shown.exact, Notice::None);
    if !value.has_unknowns() {
        let digits = |part: &Expr| -> Result<String> {
            Ok(if part.is_zero() { String::new() } else { eval::approximate(part)?.precise.text() })
        };
        found.precise = joined(&digits(&value.re)?, &digits(&value.im)?, false);
        let numerical = written(&writer.numerical(), &value, true)?;
        found.display = numerical.text;
    }
    Ok(found)
}
