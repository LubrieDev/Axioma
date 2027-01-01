// SPDX-License-Identifier: GPL-3.0-only
//! Angles in degrees, minutes and seconds: arithmetic on angles written that way
//! is answered that way, and `dms(x)` writes any number of degrees so. One angle
//! on its own is converted instead, as 75° is.

use crate::expr::Expr;
use crate::num::{Nat, Rational};
use crate::syntax::{self, Node, Operation};
use crate::{Calculation, EvaluationError, Notice, Options, answer, eval, expr, print};

/// Seconds are shown with at most this many decimals.
const PLACES: usize = 4;

/// The part of the input whose value is to be written as an angle.
pub fn asked(node: &Node) -> Option<&Node> {
    match node.ungrouped() {
        Node::Call { operation: Operation::Sexagesimal, arguments, .. } => arguments.first(),
        other => (computes(other) && is_angle(other) && written_so(other)).then_some(other),
    }
}

fn computes(node: &Node) -> bool {
    match node {
        Node::Group(a, _) | Node::Negate(a) | Node::Plus(a) => computes(a),
        other => matches!(other, Node::Add(..) | Node::Subtract(..) | Node::Multiply(..) | Node::Divide(..)),
    }
}

/// Angles added, subtracted or scaled by numbers.
pub fn is_angle(node: &Node) -> bool {
    match node {
        Node::Degrees(_) | Node::Sexagesimal { .. } => true,
        Node::Call { operation: Operation::Sexagesimal, .. } => true,
        Node::Group(a, _) | Node::Negate(a) | Node::Plus(a) => is_angle(a),
        Node::Add(a, b) | Node::Subtract(a, b) => is_angle(a) && is_angle(b),
        Node::Multiply(a, b, _) => is_angle(a) && is_number(b) || is_number(a) && is_angle(b),
        Node::Divide(a, b, _) => is_angle(a) && is_number(b),
        _ => false,
    }
}

fn is_number(node: &Node) -> bool {
    match node {
        Node::Number(_) => true,
        Node::Group(a, _) | Node::Negate(a) | Node::Plus(a) => is_number(a),
        Node::Add(a, b) | Node::Subtract(a, b) | Node::Multiply(a, b, _) | Node::Divide(a, b, _) => {
            is_number(a) && is_number(b)
        }
        _ => false,
    }
}

/// Whether minutes or seconds appear: 30° + 60° is left as it was.
pub fn written_so(node: &Node) -> bool {
    matches!(node, Node::Sexagesimal { .. } | Node::Call { operation: Operation::Sexagesimal, .. })
        || node.children().into_iter().any(written_so)
}

/// The input when it is one angle on its own with minutes or seconds.
pub fn lone(node: &Node) -> Option<&Node> {
    fn one(node: &Node) -> bool {
        match node {
            Node::Sexagesimal { .. } => true,
            Node::Group(a, _) | Node::Negate(a) | Node::Plus(a) => one(a),
            _ => false,
        }
    }
    one(node).then_some(node)
}

/// One angle in DEG: its decimal degrees, which is what converting it asks for,
/// and not the fraction of them.
pub fn decimal(angle: &Node, options: Options) -> Result<Calculation, EvaluationError> {
    let value = expr::lower(angle, true)?;
    let approximation = eval::approximate(&value)?.shown_with(options.digits);
    let exact = approximation.exact;
    let mark = if exact { "" } else { "\\approx " };
    let latex = format!("{mark}{}^{{\\circ}}", approximation.display.latex());
    let text = format!("{}°", approximation.display.text());
    // Carried on as it was written, so that nothing is lost to rounding.
    let again = format!("({})", syntax::to_latex(angle));
    let mut found = answer::result(syntax::commands(&latex), text, again, exact, Notice::None);
    found.exact = print::text(&value);
    found.precise = approximation.precise.text();
    Ok(found)
}

pub fn shown(angle: &Node) -> Result<Calculation, EvaluationError> {
    let value = expr::lower(angle, true)?;
    let (latex, text, exact) = written(&value)?;
    let mut found = answer::result(
        syntax::commands(&format!("{}{latex}", if exact { "" } else { "\\approx " })),
        text.clone(),
        answer::again(&text),
        exact,
        Notice::None,
    );
    found.precise = eval::approximate(&value)?.precise.text();
    Ok(found)
}

/// A number of degrees as LaTeX and text, and whether no rounding was needed.
pub fn written(value: &Expr) -> Result<(String, String, bool), EvaluationError> {
    let approximation = eval::approximate(value)?;
    let degrees = value.as_num().cloned().unwrap_or_else(|| approximation.precise.to_rational());
    if degrees.numerator().digits() > degrees.denominator().digits() + 15 {
        return Err(EvaluationError::OutOfRange);
    }

    // Rounded as a whole, so that 59.99999″ carries into the minutes.
    let scale = Nat::pow10(PLACES);
    let scaled = degrees.abs().mul(&Rational::integer(false, Nat::from_u64(3600).mul(&scale)));
    let (mut units, rest) = scaled.numerator().divmod(scaled.denominator());
    if &rest.add(&rest) >= scaled.denominator() {
        units = units.add(&Nat::one());
    }
    let rounded = !rest.is_zero() || value.as_num().is_none();

    let (seconds, fraction) = units.divmod(&scale);
    let (minutes, seconds) = seconds.divmod(&Nat::from_u64(60));
    let (whole, minutes) = minutes.divmod(&Nat::from_u64(60));
    let fraction = format!("{:0>PLACES$}", fraction.to_string());
    let fraction = fraction.trim_end_matches('0');
    let mut seconds = seconds.to_string();
    if !fraction.is_empty() {
        seconds = format!("{seconds}.{fraction}");
    }
    let sign = if degrees.is_negative() && !units.is_zero() { "-" } else { "" };
    let (whole, minutes) = (whole.to_string(), minutes.to_string());
    let text = format!("{sign}{whole}°{minutes}′{seconds}″");
    let latex = format!("{sign}{whole}^{{\\circ}}{minutes}'{seconds}''");
    Ok((latex, text, !rounded))
}
