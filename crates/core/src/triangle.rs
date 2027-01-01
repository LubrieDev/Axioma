// SPDX-License-Identifier: GPL-3.0-only
//! `triangle(…)`: the rest of a triangle from three of its parts. Angles are
//! the ones written with °, and their place says the case: between two sides
//! (3; 90°; 4), after them (3; 4; 30°), between two angles (30°; 5; 60°).

use crate::algebra::{div, pi, sqrt, sub};
use crate::answer::{Writer, lines, result};
use crate::expr::{self, Expr, Trig, add, int, mul};
use crate::poly::to_f64;
use crate::syntax::Node;
use crate::{Calculation, EvaluationError, Notice, ResultFormat, angle, eval};

type Result<T> = std::result::Result<T, EvaluationError>;

/// Measures are read and copied to a notebook, so six digits are plenty.
const DIGITS: usize = 6;

/// Sides a, b, c, each opposite the angle of its place, in degrees.
pub struct Triangle {
    pub sides: [Expr; 3],
    pub angles: [Expr; 3],
}

enum Part {
    Side(Expr),
    Angle(Expr),
}

fn value(expr: &Expr) -> Result<f64> {
    Ok(to_f64(&eval::approximate(expr)?.precise.to_rational()))
}

fn radians(degrees: &Expr) -> Result<Expr> {
    div(mul(vec![degrees.clone(), pi()])?, int(180))
}

pub fn sine(degrees: &Expr) -> Result<Expr> {
    expr::trig(Trig::Sin, radians(degrees)?)
}

fn cosine(degrees: &Expr) -> Result<Expr> {
    expr::trig(Trig::Cos, radians(degrees)?)
}

fn square(x: &Expr) -> Result<Expr> {
    mul(vec![x.clone(), x.clone()])
}

/// An exact length or area while it reads well: 5√3, but not 5·sin(10717π/81000).
fn measure(writer: &Writer, name: char, value: &Expr) -> Result<(String, String)> {
    let shown = writer.decimal(value, DIGITS)?;
    let whole = value.as_num().is_some_and(|q| shown.to_rational() == *q);
    let surd = value.as_num().is_none_or(|q| q.digits() < 8);
    if !unevaluated(value) && surd && (writer.options.format == ResultFormat::Exact || whole) {
        let (latex, text, _) = writer.value(value, true)?;
        return Ok((format!("{name}={latex}"), format!("{name}={text}")));
    }
    let (sign, mark) = if whole { ("=", "=") } else { ("\\approx ", "≈") };
    Ok((format!("{name}{sign}{}", shown.latex()), format!("{name}{mark}{}", shown.text())))
}

/// Whether a sine or cosine stayed as written, having no exact value to show.
pub fn unevaluated(value: &Expr) -> bool {
    match value {
        Expr::Trig(..) => true,
        Expr::Add(items) | Expr::Mul(items) => items.iter().any(unevaluated),
        Expr::Pow(a, b) => unevaluated(a) || unevaluated(b),
        _ => false,
    }
}

/// The third side from two and the angle between them.
fn opposite(b: &Expr, c: &Expr, between: &Expr) -> Result<Expr> {
    let product = mul(vec![int(-2), b.clone(), c.clone(), cosine(between)?])?;
    sqrt(add(vec![square(b)?, square(c)?, product])?)
}

/// The angle opposite `a` from the three sides.
fn facing(a: &Expr, b: &Expr, c: &Expr) -> Result<Expr> {
    let top = sub(add(vec![square(b)?, square(c)?])?, square(a)?)?;
    let cosine = div(top, mul(vec![int(2), b.clone(), c.clone()])?)?;
    in_degrees_of(&cosine, true)
}

/// The angle with this cosine or sine. Multiples of 15° stay exact.
fn in_degrees_of(ratio: &Expr, of_cosine: bool) -> Result<Expr> {
    let x = value(ratio)?.clamp(-1.0, 1.0);
    let degrees = if of_cosine { x.acos() } else { x.asin() }.to_degrees();
    let near = (degrees / 15.0).round() * 15.0;
    if (degrees - near).abs() < 1e-7 {
        let exact = int(near as i64);
        let back = if of_cosine { cosine(&exact)? } else { sine(&exact)? };
        if eval::sign(&sub(back, ratio.clone())?)? == Some(std::cmp::Ordering::Equal) {
            return Ok(exact);
        }
    }
    Ok(Expr::Num(crate::answer::decimal_of(degrees)))
}

fn from_sides([a, b, c]: [Expr; 3]) -> Result<Vec<Triangle>> {
    let (x, y, z) = (value(&a)?, value(&b)?, value(&c)?);
    if x + y <= z || y + z <= x || x + z <= y {
        return Ok(Vec::new());
    }
    let first = facing(&a, &b, &c)?;
    let second = facing(&b, &c, &a)?;
    let third = facing(&c, &a, &b)?;
    Ok(vec![Triangle { sides: [a, b, c], angles: [first, second, third] }])
}

/// a, b and the angle C between them.
fn between(a: Expr, c_angle: Expr, b: Expr) -> Result<Vec<Triangle>> {
    let c = opposite(&a, &b, &c_angle)?;
    let first = facing(&a, &b, &c)?;
    let second = sub(sub(int(180), first.clone())?, c_angle.clone())?;
    Ok(vec![Triangle { sides: [a, b, c], angles: [first, second, c_angle] }])
}

/// a, b and the angle A opposite the first: none, one or two triangles.
fn adjacent(a: Expr, b: Expr, angle: Expr) -> Result<Vec<Triangle>> {
    let ratio = div(mul(vec![b.clone(), sine(&angle)?])?, a.clone())?;
    let height = value(&ratio)?;
    if height > 1.0 + 1e-12 {
        return Ok(Vec::new());
    }
    let acute = in_degrees_of(&ratio, false)?;
    let mut second = vec![acute.clone()];
    if height < 1.0 - 1e-12 {
        second.push(sub(int(180), acute)?);
    }
    let mut found = Vec::new();
    for b_angle in second {
        let rest = sub(sub(int(180), angle.clone())?, b_angle.clone())?;
        if value(&rest)? > 1e-9 {
            let c = div(mul(vec![a.clone(), sine(&rest)?])?, sine(&angle)?)?;
            found.push(Triangle { sides: [a.clone(), b.clone(), c], angles: [angle.clone(), b_angle, rest] });
        }
    }
    Ok(found)
}

/// Two angles, A and B, and the side of one place.
fn from_angles(a_angle: Expr, b_angle: Expr, side: Expr, place: usize) -> Result<Vec<Triangle>> {
    let c_angle = sub(sub(int(180), a_angle.clone())?, b_angle.clone())?;
    if value(&c_angle)? <= 1e-9 {
        return Ok(Vec::new());
    }
    let angles = [a_angle, b_angle, c_angle];
    let ratio = div(side, sine(&angles[place])?)?;
    let sides = [
        mul(vec![ratio.clone(), sine(&angles[0])?])?,
        mul(vec![ratio.clone(), sine(&angles[1])?])?,
        mul(vec![ratio, sine(&angles[2])?])?,
    ];
    Ok(vec![Triangle { sides, angles }])
}

fn part(node: &Node, degrees: bool) -> Result<Part> {
    let angle = angle::is_angle(node);
    // Angles are kept in degrees; a side such as 5·sin(1) follows the unit in use.
    let found = expr::lower(node, angle || degrees)?;
    if found.has_unknowns() {
        return Err(EvaluationError::NotSupported);
    }
    let size = value(&found)?;
    if size <= 0.0 || angle && size >= 180.0 {
        return Err(EvaluationError::Undefined);
    }
    Ok(if angle { Part::Angle(found) } else { Part::Side(found) })
}

/// Which three parts are known, each under its name in the answer.
pub enum Case {
    Sides([Expr; 3]),
    /// a, the angle C and b.
    Between(Expr, Expr, Expr),
    /// a, b and the angle A.
    Adjacent(Expr, Expr, Expr),
    /// A, B and the side of one place.
    Angles {
        a: Expr,
        b: Expr,
        side: Expr,
        place: usize,
    },
}

pub fn case(arguments: &[Node], degrees: bool) -> Result<Case> {
    use Part::{Angle, Side};
    let parts: Vec<Part> = arguments.iter().map(|node| part(node, degrees)).collect::<Result<_>>()?;
    let [x, y, z]: [Part; 3] = parts.try_into().map_err(|_| EvaluationError::NotSupported)?;
    Ok(match (x, y, z) {
        (Side(a), Side(b), Side(c)) => Case::Sides([a, b, c]),
        (Side(a), Angle(c), Side(b)) => Case::Between(a, c, b),
        (Side(a), Side(b), Angle(angle)) => Case::Adjacent(a, b, angle),
        // The same case read backwards: the angle faces the last side.
        (Angle(angle), Side(b), Side(a)) => Case::Adjacent(a, b, angle),
        // c lies between A and B.
        (Angle(a), Side(side), Angle(b)) => Case::Angles { a, b, side, place: 2 },
        (Angle(a), Angle(b), Side(side)) | (Side(side), Angle(b), Angle(a)) => Case::Angles { a, b, side, place: 0 },
        _ => return Err(EvaluationError::NotSupported),
    })
}

impl Case {
    pub fn solve(&self) -> Result<Vec<Triangle>> {
        match self {
            Case::Sides(sides) => from_sides(sides.clone()),
            Case::Between(a, c, b) => between(a.clone(), c.clone(), b.clone()),
            Case::Adjacent(a, b, angle) => adjacent(a.clone(), b.clone(), angle.clone()),
            Case::Angles { a, b, side, place } => from_angles(a.clone(), b.clone(), side.clone(), *place),
        }
    }
}

/// The angle up to 90° with this sine.
pub fn arcsine(ratio: &Expr) -> Result<Expr> {
    in_degrees_of(ratio, false)
}

impl Triangle {
    fn rows(&self, writer: &Writer, sexagesimal: bool) -> Result<Vec<(String, String)>> {
        let mut rows = Vec::new();
        for (name, side) in ['a', 'b', 'c'].into_iter().zip(&self.sides) {
            rows.push(measure(writer, name, side)?);
        }
        for (name, degrees) in ['A', 'B', 'C'].into_iter().zip(&self.angles) {
            let (latex, text, whole) = if sexagesimal {
                angle::written(degrees)?
            } else {
                let exact = degrees.as_num().is_some_and(|q| q.is_integer());
                let shown = writer.decimal(degrees, DIGITS)?;
                (format!("{}^{{\\circ}}", shown.latex()), format!("{}°", shown.text()), exact)
            };
            let (sign, mark) = if whole { ("=", "=") } else { ("\\approx ", "≈") };
            rows.push((format!("{name}{sign}{latex}"), format!("{name}{mark}{text}")));
        }
        rows.push(measure(writer, 'S', &self.area()?)?);
        Ok(rows)
    }

    pub fn area(&self) -> Result<Expr> {
        let [a, b, _] = &self.sides;
        div(mul(vec![a.clone(), b.clone(), sine(&self.angles[2])?])?, int(2))
    }
}

/// Each side beside the angle it faces, and the area below.
fn table(rows: &[String]) -> String {
    let pairs: Vec<String> = (0..3).map(|i| format!("{}&{}", rows[i], rows[i + 3])).collect();
    format!("\\begin{{array}}{{@{{}}l@{{\\qquad}}l@{{}}}}{}\\\\[4pt]{}\\end{{array}}", pairs.join("\\\\[4pt]"), rows[6])
}

pub fn build(writer: &Writer, arguments: &[Node]) -> Result<Calculation> {
    let found = case(arguments, writer.degrees())?.solve()?;
    if found.is_empty() {
        return Ok(result(String::new(), String::new(), String::new(), true, Notice::NoSolution));
    }
    let sexagesimal = arguments.iter().any(angle::written_so);
    let mut latex = Vec::new();
    let mut text = Vec::new();
    for triangle in &found {
        let (rows, plain): (Vec<_>, Vec<_>) = triangle.rows(writer, sexagesimal)?.into_iter().unzip();
        latex.push(table(&rows));
        text.push(plain.join(", "));
    }
    let latex = lines(&latex, 'l');
    Ok(result(latex, text.join("; "), String::new(), false, Notice::None))
}
