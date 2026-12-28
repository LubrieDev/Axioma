// SPDX-License-Identifier: GPL-3.0-only
//! Conics from their general equation: kind, reduced equation and elements.
//! Adapted from LMath's `conica` and `desarrolloConica`.

use crate::algebra::{coefficients, div, expand, half, simplified, sqrt, sub, together};
use crate::answer::{Writer, lines, result};
use crate::complex::Complex;
use crate::eval;
use crate::expr::{Expr, add, int, mul, neg, pow};
use crate::solve::Equation;
use crate::syntax::{Node, Relation, bracketed};
use crate::{Calculation, EvaluationError, Notice, print};
use std::cmp::Ordering;

type Result<T> = std::result::Result<T, EvaluationError>;

type Point = (Expr, Expr);

/// A x² + B xy + C y² + D x + E y + F, in that order.
pub type General = [Expr; 6];

fn tidy(value: Expr) -> Result<Expr> {
    let value = expand(&value)?;
    Ok(if !value.is_zero() && eval::vanishes(&value) == Some(true) { int(0) } else { value })
}

fn sum(terms: Vec<Expr>) -> Result<Expr> {
    tidy(add(terms)?)
}

fn times(a: &Expr, b: &Expr) -> Result<Expr> {
    tidy(mul(vec![a.clone(), b.clone()])?)
}

fn over(a: &Expr, b: &Expr) -> Result<Expr> {
    tidy(div(a.clone(), b.clone())?)
}

fn square(a: &Expr) -> Result<Expr> {
    tidy(pow(a.clone(), int(2))?)
}

fn sign(value: &Expr) -> Result<Ordering> {
    eval::sign(value)?.ok_or(EvaluationError::ResourceLimit)
}

/// `origin + size·direction`.
fn moved(origin: &Point, direction: &Point, size: &Expr) -> Result<Point> {
    Ok((
        sum(vec![origin.0.clone(), times(size, &direction.0)?])?,
        sum(vec![origin.1.clone(), times(size, &direction.1)?])?,
    ))
}

/// The coefficients of an equation of the second degree in x and y.
pub fn general(node: &Node, degrees: bool) -> Result<General> {
    let (left, right) = match node.ungrouped() {
        Node::Compare(left, Relation::Equal, right) => (&**left, Some(&**right)),
        Node::Compare(..) | Node::Chain(..) | Node::System(_) => return Err(EvaluationError::NotSupported),
        other => (other, None),
    };
    let apart = Equation { left, right, v: 'x', degrees }.difference()?;
    let (top, bottom) = together(&apart)?;
    if bottom.has_unknowns() {
        return Err(EvaluationError::NotSupported);
    }
    let value = div(expand(&top)?, bottom)?;
    let mut found: General = std::array::from_fn(|_| int(0));
    let across = coefficients(&expand(&value)?, 'x').ok_or(EvaluationError::NotSupported)?;
    for (i, c) in across.iter().enumerate() {
        for (j, c) in coefficients(c, 'y').ok_or(EvaluationError::NotSupported)?.into_iter().enumerate() {
            let place = match (i, j) {
                (2, 0) => 0,
                (1, 1) => 1,
                (0, 2) => 2,
                (1, 0) => 3,
                (0, 1) => 4,
                (0, 0) => 5,
                _ if c.is_zero() => continue,
                _ => return Err(EvaluationError::NotSupported),
            };
            if c.has_unknowns() {
                return Err(EvaluationError::NotSupported);
            }
            found[place] = c;
        }
    }
    if found[..3].iter().all(Expr::is_zero) {
        return Err(EvaluationError::NotSupported);
    }
    Ok(found)
}

/// Axes turned until the xy term vanishes, and the coefficients along them.
struct Axes {
    u: Point,
    v: Point,
    /// Of u² and v².
    squares: Point,
    /// Of u and v.
    linear: Point,
    /// cos 2θ and sin 2θ, unless the axes are the usual ones.
    turn: Option<Point>,
}

fn axes([a, b, c, d, e, _]: &General) -> Result<Axes> {
    if b.is_zero() {
        return Ok(Axes {
            u: (int(1), int(0)),
            v: (int(0), int(1)),
            squares: (a.clone(), c.clone()),
            linear: (d.clone(), e.clone()),
            turn: None,
        });
    }
    let apart = sum(vec![a.clone(), neg(c.clone())?])?;
    let size = sqrt(sum(vec![square(&apart)?, square(b)?])?)?;
    let size = if sign(b)? == Ordering::Less { neg(size)? } else { size };
    // θ between 0° and 90°, so sin 2θ is positive.
    let double = (over(&apart, &size)?, over(b, &size)?);
    let part = |sign: i64| -> Result<Expr> {
        let inside = sum(vec![int(1), mul(vec![int(sign), double.0.clone()])?])?;
        tidy(sqrt(tidy(mul(vec![half(), inside])?)?)?)
    };
    let (cos, sin) = (part(1)?, part(-1)?);
    let along = |sign: i64| -> Result<Expr> {
        tidy(mul(vec![half(), add(vec![a.clone(), c.clone(), mul(vec![int(sign), size.clone()])?])?])?)
    };
    Ok(Axes {
        linear: (sum(vec![times(d, &cos)?, times(e, &sin)?])?, sum(vec![times(e, &cos)?, neg(times(d, &sin)?)?])?),
        squares: (along(1)?, along(-1)?),
        u: (cos.clone(), sin.clone()),
        v: (neg(sin)?, cos),
        turn: Some(double),
    })
}

/// The two directions in which A x² + B xy + C y² is zero.
fn directions([a, b, c, ..]: &General, discriminant: &Expr) -> Result<[Point; 2]> {
    if c.is_zero() {
        return Ok([(int(0), int(1)), (b.clone(), neg(a.clone())?)]);
    }
    // The steeper one first.
    let root = sqrt(discriminant.clone())?;
    let root = if sign(c)? == Ordering::Less { neg(root)? } else { root };
    let run = sum(vec![c.clone(), c.clone()])?;
    let rise = |root: Expr| sum(vec![neg(b.clone())?, root]);
    Ok([(run.clone(), rise(root.clone())?), (run, rise(neg(root)?)?)])
}

struct Report<'a> {
    writer: &'a Writer,
    latex: Vec<String>,
    text: Vec<String>,
    exact: bool,
}

impl Report<'_> {
    fn value(&mut self, value: &Expr) -> Result<(String, String, bool)> {
        let shown = self.writer.value(value, true)?;
        self.exact &= shown.2;
        Ok(shown)
    }

    fn push(&mut self, latex: String, text: String) {
        self.latex.push(latex);
        self.text.push(text);
    }

    fn sizes(&mut self, named: &[(&str, &Expr)]) -> Result<()> {
        let (mut latex, mut text) = (Vec::new(), Vec::new());
        for (name, value) in named {
            let (a, b, whole) = self.value(value)?;
            latex.push(format!("{name}{}{a}", if whole { "=" } else { "\\approx " }));
            text.push(format!("{name}{}{b}", if whole { "=" } else { "≈" }));
        }
        self.push(latex.join(",\\quad "), text.join(", "));
        Ok(())
    }

    fn points(&mut self, name: &str, points: &[Point]) -> Result<()> {
        let (mut latex, mut text, mut whole) = (Vec::new(), Vec::new(), true);
        for (x, y) in points {
            let ((a, x, p), (b, y, q)) = (self.value(x)?, self.value(y)?);
            latex.push(bracketed(&format!("{a},\\,{b}"), crate::syntax::Bracket::Round));
            text.push(format!("({x}; {y})"));
            whole &= p && q;
        }
        let (sign, mark) = if whole { ("=", "=") } else { ("\\approx ", "≈") };
        self.push(format!("{name}{sign}{}", latex.join(",\\;")), format!("{name}{mark}{}", text.join(", ")));
        Ok(())
    }

    /// The line through a point with a direction, solved for y when it can be.
    fn line(&mut self, name: &str, point: &Point, direction: &Point) -> Result<()> {
        let (value, left) = if direction.0.is_zero() {
            (point.0.clone(), 'x')
        } else {
            let slope = over(&direction.1, &direction.0)?;
            let start = sum(vec![point.1.clone(), neg(times(&slope, &point.0)?)?])?;
            let short = |value: &Expr| crate::answer::short(value) || value.is_zero();
            let exact = short(&slope) && short(&start) && self.writer.options.format == crate::ResultFormat::Exact;
            let part = |value: Expr| -> Result<Expr> {
                Ok(if exact {
                    value
                } else {
                    Expr::Num(eval::approximate(&value)?.shown_with(6).display.to_rational())
                })
            };
            let (slope, start) = (part(slope)?, part(start)?);
            if !exact {
                self.exact = false;
                let shown = |value: &Expr| self.writer.decimal(value, 6);
                let (m, n) = (shown(&slope)?, shown(&start)?);
                let plus = if start.is_zero() || n.negative { "" } else { "+" };
                let rest = |shown: String| if start.is_zero() { String::new() } else { shown };
                self.push(
                    format!("{name}y\\approx {}x{plus}{}", m.latex(), rest(n.latex())),
                    format!("{name}y≈{}x{plus}{}", m.text(), rest(n.text())),
                );
                return Ok(());
            }
            (add(vec![mul(vec![slope, Expr::Var('x')])?, start])?, 'y')
        };
        self.push(format!("{name}{left}={}", print::latex(&value)), format!("{name}{left}={}", print::text(&value)));
        Ok(())
    }

    fn finish(self, notice: Notice) -> Calculation {
        result(lines(&self.latex, 'l'), self.text.join("; "), String::new(), self.exact, notice)
    }
}

/// (x − h)², or x′² along turned axes, whose origin is the centre or the vertex.
fn squared(writer: &Writer, turned: bool, name: char, start: &Expr) -> Result<(String, String)> {
    if turned {
        return Ok((format!("{name}'^{{2}}"), format!("{name}'^2")));
    }
    if start.is_zero() {
        return Ok((format!("{name}^{{2}}"), format!("{name}^2")));
    }
    let (latex, text) = shifted(writer, name, start)?;
    Ok((format!("{}^{{2}}", bracketed(&latex, crate::syntax::Bracket::Round)), format!("({text})^2")))
}

fn shifted(writer: &Writer, name: char, start: &Expr) -> Result<(String, String)> {
    if start.is_zero() {
        return Ok((name.to_string(), name.to_string()));
    }
    let (latex, text, _) = writer.value(&neg(start.clone())?, true)?;
    let plus = if latex.starts_with('-') { "" } else { "+" };
    Ok((format!("{name}{plus}{latex}"), format!("{name}{plus}{text}")))
}

fn over_size(square: (String, String), size: (String, String, bool)) -> (String, String) {
    if size.0 == "1" {
        return square;
    }
    let below = if size.1.contains(['+', '-', '/']) { format!("({})", size.1) } else { size.1 };
    (format!("\\frac{{{}}}{{{}}}", square.0, size.0), format!("{}/{below}", square.1))
}

pub fn build(writer: &Writer, node: &Node) -> Result<Calculation> {
    let conic = general(node, writer.degrees())?;
    let axes = axes(&conic)?;
    let [a, b, c, d, e, f] = &conic;
    let mut report = Report { writer, latex: Vec::new(), text: Vec::new(), exact: true };
    let turned = axes.turn.is_some();
    let discriminant = sum(vec![square(b)?, mul(vec![int(-4), a.clone(), c.clone()])?])?;
    let angle = |report: &mut Report| -> Result<()> {
        let Some((cos, sin)) = &axes.turn else { return Ok(()) };
        let double = Complex { re: cos.clone(), im: sin.clone() }.argument()?;
        let degrees = simplified(&mul(vec![double, int(90), pow(crate::algebra::pi(), int(-1))?])?);
        let (latex, text, whole) = match degrees.as_num() {
            Some(_) => writer.value(&degrees, true)?,
            None => {
                let shown = writer.decimal(&degrees, 6)?;
                (shown.latex(), shown.text(), false)
            }
        };
        let (sign, mark) = if whole { ("=", "=") } else { ("\\approx ", "≈") };
        report.push(format!("\\theta {sign}{latex}^{{\\circ}}"), format!("θ{mark}{text}°"));
        Ok(())
    };
    if !discriminant.is_zero() {
        let below = neg(discriminant.clone())?;
        let centre = (
            over(&sum(vec![times(b, e)?, mul(vec![int(-2), c.clone(), d.clone()])?])?, &below)?,
            over(&sum(vec![times(b, d)?, mul(vec![int(-2), a.clone(), e.clone()])?])?, &below)?,
        );
        let linear = sum(vec![times(d, &centre.0)?, times(e, &centre.1)?])?;
        let rest = sum(vec![f.clone(), mul(vec![half(), linear])?])?;
        if rest.is_zero() {
            if sign(&discriminant)? == Ordering::Less {
                report.points("P", &[centre])?;
                return Ok(report.finish(Notice::Point));
            }
            for direction in &directions(&conic, &discriminant)? {
                report.line("", &centre, direction)?;
            }
            return Ok(report.finish(Notice::Lines));
        }
        let size = |along: &Expr| neg(over(&rest, along)?);
        let (p, q) = (tidy(size(&axes.squares.0)?)?, tidy(size(&axes.squares.1)?)?);
        let (positive, other) = (sign(&p)? == Ordering::Greater, sign(&q)? == Ordering::Greater);
        if !positive && !other {
            let (latex, text) = ("(x,\\,y)\\in\\varnothing".into(), "(x; y)∈∅".into());
            return Ok(result(latex, text, String::new(), true, Notice::NoSolution));
        }
        let (x, y) = (squared(writer, turned, 'x', &centre.0)?, squared(writer, turned, 'y', &centre.1)?);
        if positive && other && p == q {
            let square = report.value(&p)?;
            report.push(format!("{}+{}={}", x.0, y.0, square.0), format!("{}+{}={}", x.1, y.1, square.1));
            report.points("C", &[centre])?;
            report.sizes(&[("r", &sqrt(p)?)])?;
            return Ok(report.finish(Notice::Circle));
        }
        let ellipse = positive && other;
        let wide = if ellipse { sign(&sub(p.clone(), q.clone())?)? == Ordering::Greater } else { positive };
        let (long, short) = if wide { (&p, &q) } else { (&q, &p) };
        let short = if ellipse { short.clone() } else { neg(short.clone())? };
        let (first, second) = if ellipse || wide { ((x, &p), (y, &q)) } else { ((y, &q), (x, &p)) };
        let shown = report.value(first.1)?;
        let left = over_size(first.0, shown);
        let shown = report.value(if ellipse { second.1 } else { &short })?;
        let right = over_size(second.0, shown);
        let mark = if ellipse { "+" } else { "-" };
        report.push(format!("{}{mark}{}=1", left.0, right.0), format!("{}{mark}{}=1", left.1, right.1));
        angle(&mut report)?;
        let (major, minor) = if wide { (&axes.u, &axes.v) } else { (&axes.v, &axes.u) };
        let (a, b) = (sqrt(long.clone())?, sqrt(short.clone())?);
        let focal = if ellipse { sub(long.clone(), short)? } else { add(vec![long.clone(), short])? };
        let focal = sqrt(tidy(focal)?)?;
        let both = |size: &Expr, direction: &Point| -> Result<[Point; 2]> {
            Ok([moved(&centre, direction, &neg(size.clone())?)?, moved(&centre, direction, size)?])
        };
        report.points("C", std::slice::from_ref(&centre))?;
        report.sizes(&[("a", &a), ("b", &b), ("c", &focal)])?;
        report.points("V", &both(&a, major)?)?;
        if ellipse {
            report.points("B", &both(&b, minor)?)?;
        }
        report.points("F", &both(&focal, major)?)?;
        report.sizes(&[("e", &over(&focal, &a)?)])?;
        if !ellipse {
            for direction in &directions(&conic, &discriminant)? {
                report.line("", &centre, direction)?;
            }
        }
        return Ok(report.finish(if ellipse { Notice::Ellipse } else { Notice::Hyperbola }));
    }
    // One of the squares is gone: a parabola, or lines.
    let flat = axes.squares.0.is_zero();
    let (square, across, along, normal, axis) = if flat {
        (&axes.squares.1, &axes.linear.1, &axes.linear.0, &axes.v, &axes.u)
    } else {
        (&axes.squares.0, &axes.linear.0, &axes.linear.1, &axes.u, &axes.v)
    };
    let double = mul(vec![int(2), square.clone()])?;
    let height = neg(over(across, &double)?)?;
    if along.is_zero() {
        let inside = sum(vec![pow(across.clone(), int(2))?, mul(vec![int(-4), square.clone(), f.clone()])?])?;
        let origin = (int(0), int(0));
        let foot = moved(&origin, normal, &height)?;
        return match sign(&inside)? {
            Ordering::Less => {
                let (latex, text) = ("(x,\\,y)\\in\\varnothing".into(), "(x; y)∈∅".into());
                Ok(result(latex, text, String::new(), true, Notice::NoSolution))
            }
            Ordering::Equal => {
                report.line("", &foot, axis)?;
                Ok(report.finish(Notice::Lines))
            }
            Ordering::Greater => {
                let step = over(&sqrt(inside)?, &double)?;
                for step in [step.clone(), neg(step)?] {
                    report.line("", &moved(&foot, normal, &step)?, axis)?;
                }
                Ok(report.finish(Notice::Lines))
            }
        };
    }
    let lifted = sum(vec![f.clone(), neg(times(square, &tidy(pow(height.clone(), int(2))?)?)?)?])?;
    let start = neg(over(&lifted, along)?)?;
    let four = neg(over(along, square)?)?;
    let p = tidy(mul(vec![four.clone(), pow(int(4), int(-1))?])?)?;
    let vertex = moved(&moved(&(int(0), int(0)), normal, &height)?, axis, &start)?;
    let (up, side) = if flat { ('y', 'x') } else { ('x', 'y') };
    let (left, right) = if turned {
        (squared(writer, true, up, &height)?, (format!("{side}'"), format!("{side}'")))
    } else {
        (squared(writer, false, up, &height)?, shifted(writer, side, &start)?)
    };
    let factor = report.value(&four)?;
    let grouped = !turned && right.1.len() > 1 && factor.0 != "1";
    let right = if grouped { (format!("({})", right.0), format!("({})", right.1)) } else { right };
    let factor = match factor.0.as_str() {
        "1" => (String::new(), String::new()),
        "-1" => ("-".into(), "-".into()),
        _ => (factor.0, factor.1),
    };
    report.push(format!("{}={}{}", left.0, factor.0, right.0), format!("{}={}{}", left.1, factor.1, right.1));
    angle(&mut report)?;
    report.points("V", std::slice::from_ref(&vertex))?;
    report.points("F", &[moved(&vertex, axis, &p)?])?;
    report.sizes(&[("p", &crate::expr::abs(p.clone())?)])?;
    report.line("d:\\;", &moved(&vertex, axis, &neg(p)?)?, normal)?;
    if let Some(text) = report.text.last_mut() {
        *text = text.replace("d:\\;", "d: ");
    }
    Ok(report.finish(Notice::Parabola))
}
