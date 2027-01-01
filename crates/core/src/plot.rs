// SPDX-License-Identifier: GPL-3.0-only
//! What an expression draws on the plane: a function, a relation between x and y,
//! or the region of an inequality. Functions follow `trace.rs`. A relation that
//! cannot be read as one is outlined cell by cell where its sign changes, which
//! costs the same however many pieces it has.
//! Adapted from LMath's `marchingSquares`, `notablesImplicita` and `interseccionesRamas`.

use crate::algebra;
use crate::expr::{self, Expr};
use crate::num::Rational;
use crate::piecewise::{self, From, Range};
use crate::real::{Axis, Letters, Real};
use crate::solve::Equation;
use crate::syntax::{self, Constant, Function, Node, Number, Operation, Product, Quotient, Relation};
use crate::trace::{Mark, MarkKind, Region, Trace, Viewport, roots, show_marks, trace_function, valley};
use crate::{AngleUnit, EvaluationError, read};
use std::collections::HashMap;

/// Side in pixels of a cell of an outline and of a region.
const OUTLINE: f64 = 3.0;
const SHADE: f64 = 2.0;
const MAX_NODES: f64 = 260_000.0;
const MAX_PARTS: usize = 12;
const MAX_CROSSINGS: usize = 40;
const MAX_FACTORED: usize = 60;

/// Something to draw, ready to evaluate many times.
#[derive(Clone, Debug)]
pub struct Curve {
    latex: String,
    borders: Vec<Border>,
    /// Positive inside the region; empty for a curve.
    conditions: Vec<Real>,
}

#[derive(Clone, Debug)]
struct Border {
    shape: Shape,
    /// Not part of its region.
    open: bool,
}

#[derive(Clone, Debug)]
enum Shape {
    /// (x(t), y(t)) for t from one bound to the other.
    Path(Real, Real, f64, f64),
    /// y = f(x), each rule over its own stretch of x.
    Pieces(Vec<(Rule, Range)>),
    /// y = f(x)
    Height(Rule),
    /// x = g(y)
    Width(Rule),
    /// F(x, y) = 0
    Outline(Real),
}

/// Something + slope·t = 0 solved for t, unless it was already written as t = f.
#[derive(Clone, Debug)]
struct Rule {
    body: Real,
    slope: f64,
}

impl Shape {
    fn new(difference: Real) -> Shape {
        let slope = |axis| difference.slope(axis).filter(|slope| *slope != 0.0 && slope.is_finite());
        if let Some(slope) = slope(Axis::Y) {
            return Shape::Height(Rule { body: difference, slope });
        }
        if let Some(slope) = slope(Axis::X) {
            return Shape::Width(Rule { body: difference, slope });
        }
        Shape::Outline(difference)
    }

    fn height(&self, x: f64) -> f64 {
        match self {
            Shape::Pieces(pieces) => {
                let holds = pieces.iter().find(|(_, range)| range.holds(None, x, From::Here));
                holds.map_or(f64::NAN, |(rule, _)| rule.body.at_point(x, 0.0))
            }
            Shape::Height(rule) if rule.slope == -1.0 => rule.body.at_point(x, 0.0),
            Shape::Height(rule) => -rule.body.at_point(x, 0.0) / rule.slope,
            _ => f64::NAN,
        }
    }

    fn width(&self, y: f64) -> f64 {
        match self {
            Shape::Width(rule) => -rule.body.at_point(0.0, y) / rule.slope,
            _ => f64::NAN,
        }
    }

    /// Zero on the curve, with a different sign on each side.
    fn difference(&self, x: f64, y: f64) -> f64 {
        match self {
            Shape::Height(_) | Shape::Pieces(_) => y - self.height(x),
            Shape::Width(_) => x - self.width(y),
            Shape::Outline(body) => body.at_point(x, y),
            Shape::Path(..) => f64::NAN,
        }
    }

    fn trace(&self, view: Viewport) -> Trace {
        match self {
            Shape::Height(_) => trace_function(&|x| self.height(x), view),
            Shape::Width(_) => {
                let mut trace = trace_function(&|y| self.width(y), view.turned());
                for branch in &mut trace.branches {
                    branch.chunks_exact_mut(2).for_each(|point| point.swap(0, 1));
                }
                trace.asymptotes.clear();
                trace.marks = axis_marks(self, view);
                trace
            }
            Shape::Outline(body) => outline(self, body, view),
            Shape::Path(x, y, from, to) => walk(x, y, (*from, *to), view),
            Shape::Pieces(pieces) => trace_pieces(pieces, view),
        }
    }
}

/// Each piece is traced over its own stretch, so that a jump is not joined.
fn trace_pieces(pieces: &[(Rule, Range)], view: Viewport) -> Trace {
    let mut whole = Trace::default();
    for (index, (rule, range)) in pieces.iter().enumerate() {
        let left = range.low.as_ref().map_or(view.left, |bound| bound.at.max(view.left));
        let right = range.high.as_ref().map_or(view.right, |bound| bound.at.min(view.right));
        if left >= right {
            continue;
        }
        let width = view.width * (right - left) / (view.right - view.left);
        let part = Viewport { left, right, width: width.max(2.0), ..view };
        // An earlier condition wins where two of them overlap.
        let height = |x: f64| {
            let taken = pieces[..index].iter().any(|(_, other)| other.holds(None, x, From::Here));
            if taken || !range.holds(None, x, From::Here) { f64::NAN } else { rule.body.at_point(x, 0.0) }
        };
        let trace = trace_function(&height, part);
        whole.branches.extend(trace.branches);
        whole.asymptotes.extend(trace.asymptotes);
        whole.marks.extend(trace.marks);
    }
    let ends = jump_ends(pieces);
    let near = |a: f64, b: f64, size: f64| (a - b).abs() < size * 1e-6;
    // A hollow zero or intercept on an end that is included would say the opposite.
    whole.marks.retain(|mark| {
        !ends
            .iter()
            .any(|end| near(end.x, mark.x, view.right - view.left) && near(end.y, mark.y, view.top - view.bottom))
    });
    show_marks(&mut whole, view, ends);
    whole
}

/// The ends of the pieces where one does not run into the next, each with
/// whether the point belongs to the curve.
fn jump_ends(pieces: &[(Rule, Range)]) -> Vec<Mark> {
    let mut cuts: Vec<f64> =
        pieces.iter().flat_map(|(_, range)| range.low.iter().chain(&range.high)).map(|bound| bound.at).collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    let mut ends: Vec<Mark> = Vec::new();
    for x in cuts {
        let from = |side: From| {
            let holds = pieces.iter().find(|(_, range)| range.holds(None, x, side));
            holds.map(|(rule, _)| rule.body.at_point(x, 0.0)).filter(|y| y.is_finite())
        };
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * (1.0 + a.abs());
        let (here, beside) = (from(From::Here), [from(From::Left), from(From::Right)]);
        if let Some(y) = here {
            if beside.iter().all(|side| side.is_some_and(|other| same(other, y))) {
                continue;
            }
            ends.push(Mark { kind: MarkKind::Included, x, y });
        }
        for y in beside.into_iter().flatten() {
            if !ends.iter().any(|end| end.x == x && same(end.y, y)) {
                ends.push(Mark { kind: MarkKind::Excluded, x, y });
            }
        }
    }
    ends
}

/// Samples of a path, enough for twelve turns to look round.
const STEPS: usize = 6000;
/// Turns drawn when the bounds of an angle are not given, in radians.
const TURNS: f64 = 12.0 * std::f64::consts::PI;

/// Coordinates walked by one letter: `curve(x(t); y(t))`, or r = f(θ).
struct Path {
    x: Node,
    y: Node,
    letter: char,
    bounds: Option<(Node, Node)>,
    polar: bool,
}

fn is_two(node: &Node) -> bool {
    expr::lower(node.ungrouped(), false).is_ok_and(|value| value == expr::int(2))
}

fn path(node: &Node) -> Option<Path> {
    match node.ungrouped() {
        Node::Call { operation: Operation::Path, arguments, .. } => {
            let both: Vec<char> = arguments[..2].iter().flat_map(Node::free_variables).collect();
            let letter = if both.contains(&'t') { 't' } else { syntax::preferred(&both) };
            let bounds = match &arguments[2..] {
                [from, to] => Some((from.clone(), to.clone())),
                _ => None,
            };
            Some(Path { x: arguments[0].clone(), y: arguments[1].clone(), letter, bounds, polar: false })
        }
        Node::Compare(left, Relation::Equal, right) => {
            let radius = match left.ungrouped() {
                Node::Variable('r') => (**right).clone(),
                // r² = f(θ), as in a lemniscate: −r is reached half a turn away.
                Node::Power(base, two) if *base.ungrouped() == Node::Variable('r') && is_two(two) => {
                    Node::Apply(Function::Sqrt, right.clone())
                }
                _ => return None,
            };
            let names = right.free_variables();
            // Without the angle, r = 2 is a circle.
            let letter = match ['θ', 't'].into_iter().find(|name| names.contains(name)) {
                Some(name) => name,
                None if names.is_empty() => 'θ',
                None => return None,
            };
            if names.iter().any(|name| matches!(name, 'x' | 'y' | 'r')) {
                return None;
            }
            let along = |wave| {
                let turn = Node::Apply(wave, Box::new(Node::Variable(letter)));
                Node::Multiply(Box::new(radius.clone()), Box::new(turn), Product::Dot)
            };
            let (x, y) = (along(Function::Cos), along(Function::Sin));
            Some(Path { x, y, letter, bounds: None, polar: true })
        }
        _ => None,
    }
}

impl Path {
    fn parameters(&self) -> Vec<char> {
        let mut names: Vec<char> = self.x.free_variables();
        names.extend(self.y.free_variables());
        names.retain(|name| *name != self.letter);
        names
    }

    fn curve(&self, degrees: bool, given: impl Fn(char) -> f64) -> Result<Shape, EvaluationError> {
        let filled = |node: &Node| {
            self.parameters().into_iter().fold(node.clone(), |node, name| node.with_letter(name, &decimal(given(name))))
        };
        let real =
            |node: &Node| Real::of_node(&filled(node), self.letter, degrees).ok_or(EvaluationError::NotSupported);
        let turn = if degrees { 180.0 / std::f64::consts::PI } else { 1.0 };
        let (from, to) = match &self.bounds {
            Some((from, to)) => (real(from)?.at(0.0), real(to)?.at(0.0)),
            None if self.polar || periodic(&self.x) || periodic(&self.y) => (0.0, TURNS * turn),
            None => (-10.0, 10.0),
        };
        if !(from < to && from.is_finite() && to.is_finite()) {
            return Err(EvaluationError::NotSupported);
        }
        Ok(Shape::Path(real(&self.x)?, real(&self.y)?, from, to))
    }
}

fn periodic(node: &Node) -> bool {
    matches!(node, Node::Apply(Function::Sin | Function::Cos | Function::Tan, _))
        || node.children().into_iter().any(periodic)
}

/// The points of a path, broken where it has none or jumps off the screen.
fn walk(x: &Real, y: &Real, (from, to): (f64, f64), view: Viewport) -> Trace {
    let (across, up) = (view.right - view.left, view.top - view.bottom);
    let mut trace = Trace::default();
    let mut branch: Vec<f64> = Vec::new();
    let point = |t: f64| Some((x.at(t), y.at(t))).filter(|(a, b)| a.is_finite() && b.is_finite());
    // Where the path begins or ends between two samples, as r = √cos θ does at the pole.
    let edge = |mut has: f64, mut lacks: f64| {
        for _ in 0..50 {
            let middle = (has + lacks) / 2.0;
            if point(middle).is_some() { has = middle } else { lacks = middle }
        }
        point(has)
    };
    let mut before: Option<(f64, bool)> = None;
    for step in 0..=STEPS {
        let t = from + (to - from) * step as f64 / STEPS as f64;
        let (a, b) = (x.at(t), y.at(t));
        let there = point(t).is_some();
        if let Some((last, was)) = before.filter(|(_, was)| *was != there) {
            let end = if was { edge(last, t) } else { edge(t, last) };
            let on_screen = |(a, b): &(f64, f64)| {
                a.abs() <= view.left.abs().max(view.right.abs()) + across
                    && b.abs() <= view.top.abs().max(view.bottom.abs()) + up
            };
            if let Some((a, b)) = end.filter(on_screen) {
                branch.extend([a, b]);
            }
        }
        before = Some((t, there));
        let jumps = branch.last_chunk::<2>().is_some_and(|[c, d]| (a - c).abs() > across || (b - d).abs() > up);
        if !a.is_finite() || !b.is_finite() || jumps {
            trace.branches.push(std::mem::take(&mut branch));
        }
        if a.is_finite() && b.is_finite() {
            branch.extend([a, b]);
        }
    }
    trace.branches.push(branch);
    trace.branches.retain(|branch| branch.len() >= 4);
    trace
}

/// The letters that are neither of the axes and take a value, as in y = a·x + b.
fn parameters(node: &Node) -> Vec<char> {
    let mut names: Vec<char> = node.free_variables().into_iter().filter(|name| *name != 'y').collect();
    if !names.is_empty() {
        let across = if names.contains(&'x') { 'x' } else { syntax::preferred(&names) };
        // y = a is a level, not the curve of a letter that happens to be a.
        names.retain(|name| *name != across);
    }
    names
}

fn with_values(node: &Node, given: impl Fn(char) -> f64) -> Node {
    parameters(node).into_iter().fold(node.clone(), |node, name| node.with_letter(name, &decimal(given(name))))
}

fn decimal(value: f64) -> Node {
    let shown = format!("{:.12}", value.abs());
    let (integer, fraction) = shown.split_once('.').expect("a decimal");
    let number =
        Number { integer: integer.into(), fraction: fraction.trim_end_matches('0').into(), ..Number::default() };
    let number = Node::Number(number);
    if value < 0.0 { Node::Negate(Box::new(number)) } else { number }
}

/// The letters that need a value before drawing any part of the input.
pub fn letters_with_values(source: &str) -> Result<Vec<String>, EvaluationError> {
    let node = read(source)?;
    let mut parts = Vec::new();
    split(&node, &mut parts);
    let needed = |part: &Node| path(part).map_or_else(|| parameters(part), |path| path.parameters());
    let mut names: Vec<String> = parts.into_iter().flat_map(needed).map(String::from).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// The letters of the axes for something written with these.
fn letters(names: &[char]) -> Result<Letters, EvaluationError> {
    let across =
        if names.contains(&'x') { 'x' } else { names.iter().copied().find(|name| *name != 'y').unwrap_or('x') };
    if names.iter().any(|name| *name != across && *name != 'y') {
        return Err(EvaluationError::NotSupported);
    }
    Ok((across, Some('y')))
}

/// The difference with every repeated factor written once: (x − y)² never changes
/// sign, so an outline would miss it, but x − y does.
fn without_powers(left: &Node, right: &Node, letters: Letters, degrees: bool) -> Option<Real> {
    let zero = |node: &Node| expr::lower(node, degrees).is_ok_and(|value| value.is_zero());
    for (side, other) in [(left, right), (right, left)] {
        if zero(other) {
            let (side, repeated) = written_once(side, degrees);
            if repeated {
                return Real::of_relation(&side, letters, degrees);
            }
        }
    }
    let difference = algebra::sub(expr::lower(left, degrees).ok()?, expr::lower(right, degrees).ok()?).ok()?;
    if difference.size() > MAX_FACTORED {
        return None;
    }
    let factors = match algebra::factored(&difference).ok()? {
        Expr::Mul(items) => items,
        other => vec![other],
    };
    let mut repeated = false;
    let once = factors.into_iter().map(|factor| match factor {
        Expr::Pow(base, power) if base.has_unknowns() && power.as_num().is_some_and(is_even) => {
            repeated = true;
            *base
        }
        other => other,
    });
    let once = Expr::Mul(once.collect());
    if repeated { Real::of_letters(&once, letters) } else { None }
}

/// A product without the even powers, roots and bars around its factors, none of
/// which move its zeros, and whether it had any.
fn written_once(node: &Node, degrees: bool) -> (Node, bool) {
    match node {
        Node::Group(inner, _) | Node::Negate(inner) => written_once(inner, degrees),
        Node::Multiply(a, b, product) => {
            let ((a, one), (b, other)) = (written_once(a, degrees), written_once(b, degrees));
            (Node::Multiply(Box::new(a), Box::new(b), *product), one || other)
        }
        Node::Apply(Function::Abs | Function::Sqrt, inner) => (written_once(inner, degrees).0, true),
        Node::Power(base, power) => {
            let power = expr::lower(power, degrees).ok();
            if power.as_ref().and_then(Expr::as_num).is_some_and(is_even) {
                (written_once(base, degrees).0, true)
            } else {
                (node.clone(), false)
            }
        }
        _ => (node.clone(), false),
    }
}

fn is_even(power: &Rational) -> bool {
    power.is_integer() && power.is_positive() && power.numerator().is_even()
}

/// sin u = ±1, cos u = ±1 and their squares only touch zero. This is a wave with
/// the same solutions that crosses it: sin u = 1 where cos((u + π/2)/2) = 0.
fn crossing_wave(side: &Node, other: &Node, degrees: bool) -> Option<Node> {
    let value = expr::lower(other, degrees).ok()?.as_num().cloned()?;
    let one = value.abs().is_one().then(|| value.is_negative());
    let quarter = if degrees {
        decimal(90.0)
    } else {
        let two = Box::new(decimal(2.0));
        Node::Divide(Box::new(Node::Constant(Constant::Pi)), two, Quotient::Slash)
    };
    let half = |u: Node| Node::Divide(Box::new(u), Box::new(decimal(2.0)), Quotient::Slash);
    let turned = |u: &Node| half(Node::Add(Box::new(u.clone()), Box::new(quarter.clone())));
    let (wave, inside) = match side.ungrouped() {
        Node::Apply(Function::Sin, u) if one == Some(false) => (Function::Cos, turned(u)),
        Node::Apply(Function::Sin, u) if one == Some(true) => (Function::Sin, turned(u)),
        Node::Apply(Function::Cos, u) if one == Some(false) => (Function::Sin, half((**u).clone())),
        Node::Apply(Function::Cos, u) if one == Some(true) => (Function::Cos, half((**u).clone())),
        Node::Power(base, power) if one == Some(false) => {
            if expr::lower(power, degrees).ok()?.as_num() != Some(&Rational::from_i64(2)) {
                return None;
            }
            match base.ungrouped() {
                Node::Apply(Function::Sin, u) => (Function::Cos, (**u).clone()),
                Node::Apply(Function::Cos, u) => (Function::Sin, (**u).clone()),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(Node::Apply(wave, Box::new(inside)))
}

impl Curve {
    /// Reads `f(x)`, an equation or an inequality in x and y, with a value for
    /// each of its other letters. Those not given are 1.
    pub fn new(source: &str, angle: AngleUnit, values: &[(char, f64)]) -> Result<Curve, EvaluationError> {
        let node = gathered(drawn(*read(source)?), angle)?;
        let given = |name: char| values.iter().find(|(other, _)| *other == name).map_or(1.0, |(_, value)| *value);
        let degrees = angle == AngleUnit::Degrees;
        if let Some(path) = path(&node) {
            let border = Border { shape: path.curve(degrees, given)?, open: false };
            let latex = syntax::to_latex(node.ungrouped());
            return Ok(Curve { latex, borders: vec![border], conditions: Vec::new() });
        }
        if let Some(arguments) = piecewise::arguments(&node) {
            let filled = with_values(&node, given);
            let filled = piecewise::arguments(&filled).unwrap_or(arguments);
            let border = Border { shape: pieces(filled, degrees)?, open: false };
            let shown = syntax::to_latex(node.ungrouped());
            let latex = if matches!(node.ungrouped(), Node::Compare(..)) { shown } else { format!("y={shown}") };
            return Ok(Curve { latex, borders: vec![border], conditions: Vec::new() });
        }
        let curve = Curve::of_node(&with_values(&node, given), degrees)?;
        let alone = !matches!(node.ungrouped(), Node::Compare(..) | Node::Chain(..));
        let latex = syntax::to_latex(if alone { &node } else { node.ungrouped() });
        Ok(Curve { latex: if alone { format!("y={latex}") } else { latex }, ..curve })
    }

    /// How to write it: an expression alone is the y of its graph.
    pub fn latex(&self) -> &str {
        &self.latex
    }

    fn of_node(node: &Node, degrees: bool) -> Result<Curve, EvaluationError> {
        let failed = EvaluationError::NotSupported;
        let (first, rest): (&Node, Vec<(Relation, &Node)>) = match node.ungrouped() {
            Node::Compare(left, relation, right) => (left, vec![(*relation, right)]),
            Node::Chain(first, rest) => (first, rest.iter().map(|(relation, node)| (*relation, node)).collect()),
            Node::System(_) => return Err(failed),
            body => return Curve::function(body, degrees),
        };
        if let [(Relation::Equal, right)] = rest[..] {
            for (side, other) in [(first, right), (right, first)] {
                if *side.ungrouped() == Node::Variable('y') && !other.free_variables().contains(&'y') {
                    return Curve::function(other.ungrouped(), degrees);
                }
            }
        }
        let names = node.free_variables();
        if names.is_empty() {
            return Err(failed);
        }
        let letters = letters(&names)?;
        let real = |node: &Node| Real::of_relation(node, letters, degrees).ok_or(EvaluationError::NotSupported);
        let mut curve = Curve { latex: String::new(), borders: Vec::new(), conditions: Vec::new() };
        let mut left = real(first)?;
        for (relation, node) in &rest {
            let right = real(node)?;
            let minus =
                |a: &Real, b: &Real| Real::Sum(vec![a.clone(), Real::Product(vec![Real::Constant(-1.0), b.clone()])]);
            let difference = minus(&left, &right);
            let open = matches!(relation, Relation::Less | Relation::Greater);
            match relation {
                Relation::Equal if rest.len() == 1 => {}
                Relation::Less | Relation::LessEqual => curve.conditions.push(minus(&right, &left)),
                Relation::Greater | Relation::GreaterEqual => curve.conditions.push(difference.clone()),
                _ => return Err(failed),
            }
            let equal = *relation == Relation::Equal && rest.len() == 1;
            let agreed = if equal { agreement(&left, &right) } else { 0.0 };
            if agreed == 1.0 || equal && always_equal(first, node, degrees) {
                // Every point with both sides defined, so a region without a border.
                let defined = Real::Product(vec![Real::Constant(0.0), difference]);
                curve.conditions.push(Real::Sum(vec![Real::Constant(1.0), defined]));
                break;
            }
            if agreed > 0.0 {
                // |x| = x holds on a whole half of the plane.
                curve.conditions.push(both_equal(&left, &right));
            }
            let wave =
                equal.then(|| crossing_wave(first, node, degrees).or_else(|| crossing_wave(node, first, degrees)));
            let simple = match wave.flatten() {
                Some(wave) => Real::of_relation(&wave, letters, degrees),
                None => (*relation == Relation::Equal).then(|| without_powers(first, node, letters, degrees)).flatten(),
            };
            curve.borders.push(Border { shape: Shape::new(simple.unwrap_or(difference)), open });
            left = right;
        }
        Ok(curve)
    }

    fn function(body: &Node, degrees: bool) -> Result<Curve, EvaluationError> {
        // `int(t;t;0;x)` names other letters inside, so x wins when present.
        let names = body.variables();
        let unknown = if names.contains(&'x') { 'x' } else { names.first().copied().unwrap_or('x') };
        let body = Real::of_node(body, unknown, degrees).ok_or(EvaluationError::NotSupported)?;
        let shape = Shape::Height(Rule { body, slope: -1.0 });
        Ok(Curve { latex: String::new(), borders: vec![Border { shape, open: false }], conditions: Vec::new() })
    }

    fn shape(&self) -> Option<&Shape> {
        match &self.borders[..] {
            [border] if self.conditions.is_empty() => Some(&border.shape),
            _ => None,
        }
    }

    /// Whether every x has at most one y, so that it can be read and listed.
    pub fn is_function(&self) -> bool {
        matches!(self.shape(), Some(Shape::Height(_) | Shape::Pieces(_)))
    }

    /// The value at `x`; NaN where there is none, or where it is not a function.
    pub fn at(&self, x: f64) -> f64 {
        self.shape().map_or(f64::NAN, |shape| shape.height(x))
    }

    pub fn trace(&self, view: Viewport) -> Trace {
        if !view.is_valid() {
            return Trace::default();
        }
        if self.conditions.is_empty() {
            return self.borders[0].shape.trace(view);
        }
        let mut whole = Trace::default();
        for (index, border) in self.borders.iter().enumerate() {
            let mut trace = border.shape.trace(view);
            if !border.open {
                whole.marks.extend(trace.marks.iter().filter(|mark| mark.kind == MarkKind::Isolated));
            }
            if self.borders.len() > 1 {
                trace.branches = self.kept(trace.branches, index);
            }
            if border.open {
                whole.dashed.append(&mut trace.branches)
            } else {
                whole.branches.append(&mut trace.branches)
            }
        }
        whole.region = Some(self.shade(view));
        whole
    }

    /// The pieces of a border next to which the other conditions hold.
    fn kept(&self, branches: Vec<Vec<f64>>, index: usize) -> Vec<Vec<f64>> {
        let holds = |x: f64, y: f64| {
            self.conditions
                .iter()
                .enumerate()
                .all(|(other, condition)| other == index || condition.at_point(x, y) >= 0.0)
        };
        let mut pieces = Vec::new();
        for branch in branches {
            let mut piece = Vec::new();
            for point in points_of(&branch) {
                if holds(point[0], point[1]) {
                    piece.extend(point);
                } else {
                    pieces.push(std::mem::take(&mut piece));
                }
            }
            pieces.push(piece);
        }
        pieces.retain(|piece| piece.len() >= 4);
        pieces
    }

    fn shade(&self, view: Viewport) -> Region {
        let (columns, rows) = cells(view, SHADE);
        let (dx, dy) = ((view.right - view.left) / columns as f64, (view.top - view.bottom) / rows as f64);
        let mut shades = Vec::with_capacity(columns * rows);
        for row in 0..rows {
            let y = view.top - (row as f64 + 0.5) * dy;
            for column in 0..columns {
                let x = view.left + (column as f64 + 0.5) * dx;
                let inside = self.conditions.iter().all(|condition| condition.at_point(x, y) > 0.0);
                shades.push(if inside { u8::MAX } else { 0 });
            }
        }
        Region { columns, rows, cells: shades }
    }
}

fn points_of(branch: &[f64]) -> Vec<[f64; 2]> {
    branch.chunks_exact(2).map(|point| [point[0], point[1]]).collect()
}

fn cells(view: Viewport, side: f64) -> (usize, usize) {
    let side = side.max((view.width * view.height / MAX_NODES).sqrt());
    let count = |pixels: f64| (pixels / side).round().max(2.0) as usize;
    (count(view.width), count(view.height))
}

fn pieces(arguments: &[Node], degrees: bool) -> Result<Shape, EvaluationError> {
    let v = piecewise::letter(arguments)?;
    let found = piecewise::pieces(arguments, degrees)?
        .into_iter()
        .map(|piece| {
            let body = Real::of_node(piece.body, v, degrees).ok_or(EvaluationError::NotSupported)?;
            Ok((Rule { body, slope: -1.0 }, piece.range))
        })
        .collect::<Result<_, EvaluationError>>()?;
    Ok(Shape::Pieces(found))
}

/// The curves worth drawing for an input: each condition of a system, and both
/// sides of an equation in one letter, whose roots are then where they cross.
pub fn parts(source: &str, angle: AngleUnit) -> Result<Vec<String>, EvaluationError> {
    let node = gathered(drawn(*read(source)?), angle)?;
    let mut found = Vec::new();
    split(&node, &mut found);
    if found.len() > MAX_PARTS {
        return Err(EvaluationError::ResourceLimit);
    }
    for part in &found {
        let degrees = angle == AngleUnit::Degrees;
        match path(part) {
            Some(path) => drop(path.curve(degrees, |_| 1.0)?),
            None => {
                let filled = with_values(part, |_| 1.0);
                match piecewise::arguments(&filled) {
                    Some(arguments) => drop(pieces(arguments, degrees)?),
                    None => drop(Curve::of_node(&filled, degrees)?),
                }
            }
        }
    }
    if let [_] = found[..] {
        return Ok(vec![source.to_owned()]);
    }
    Ok(found.into_iter().map(syntax::to_latex).collect())
}

fn always_equal(left: &Node, right: &Node, degrees: bool) -> bool {
    let equation = Equation { left, right: Some(right), v: 'x', degrees };
    equation.difference().is_ok_and(|f| f.is_zero() || algebra::simplified(&f).is_zero())
}

/// The share of the plane where both sides match to rounding, judged at points
/// with nothing in common: sin 2x = 2 sin x cos x is not proved by the algebra.
fn agreement(left: &Real, right: &Real) -> f64 {
    let equal = both_equal(left, right);
    let (mut defined, mut matching) = (0, 0);
    for i in 1..=96 {
        let i = f64::from(i);
        let (x, y) = (6.0 * (i * 0.754_877_666).fract() - 3.0, 6.0 * (i * 0.569_840_291).fract() - 3.0);
        let value = equal.at_point(x, y);
        defined += i32::from(!value.is_nan());
        matching += i32::from(value > 0.0);
    }
    if matching < 4 { 0.0 } else { f64::from(matching) / f64::from(defined) }
}

/// Positive where the sides are the same but for rounding.
fn both_equal(left: &Real, right: &Real) -> Real {
    let size = |value: Real| Real::Function(Function::Abs, Box::new(value));
    let times = |factor: f64, value: Real| Real::Product(vec![Real::Constant(factor), value]);
    let apart = size(Real::Sum(vec![left.clone(), times(-1.0, right.clone())]));
    Real::Sum(vec![
        Real::Constant(f64::MIN_POSITIVE),
        times(1e-13, size(left.clone())),
        times(1e-13, size(right.clone())),
        times(-1.0, apart),
    ])
}

/// `conic(…)` draws the conic it describes, whose `= 0` may be left out.
/// With its functions by pieces ready to draw: 2f and f′ are defined by pieces too.
fn gathered(node: Node, angle: AngleUnit) -> Result<Node, EvaluationError> {
    Ok(piecewise::gathered(&node, angle == AngleUnit::Degrees)?.unwrap_or(node))
}

fn drawn(node: Node) -> Node {
    let Node::Call { operation: Operation::Conic, arguments, .. } = node.ungrouped() else { return node };
    match &arguments[..] {
        [equation @ Node::Compare(..)] => equation.clone(),
        [expression] => {
            let zero = Node::Number(Number { integer: "0".into(), ..Number::default() });
            Node::Compare(Box::new(expression.clone()), Relation::Equal, Box::new(zero))
        }
        _ => node,
    }
}

fn split<'a>(node: &'a Node, found: &mut Vec<&'a Node>) {
    match node.ungrouped() {
        Node::System(items) => items.iter().for_each(|item| split(item, found)),
        Node::Compare(left, Relation::Equal, right) => {
            let names = node.free_variables();
            let line = |a: &Node, b: &Node| matches!(a.ungrouped(), Node::Variable(_)) && b.free_variables().is_empty();
            if names.len() == 1 && names[0] != 'y' && !line(left, right) && !line(right, left) {
                found.extend([left.ungrouped(), right.ungrouped()]);
            } else {
                found.push(node);
            }
        }
        _ => found.push(node),
    }
}

/// Where a relation meets the axes.
fn axis_marks(shape: &Shape, view: Viewport) -> Vec<Mark> {
    let across = |f: &dyn Fn(f64) -> f64, from: f64, to: f64, pixels: f64| {
        let scale = [0.1, 0.3, 0.7, 0.9].iter().map(|t| f(from + (to - from) * t).abs()).filter(|v| v.is_finite());
        roots(f, from, to, (pixels / 2.0) as usize + 2, scale.fold(0.0, f64::max).max(f64::MIN_POSITIVE))
    };
    let zeros = across(&|x| shape.difference(x, 0.0), view.left, view.right, view.width);
    let rises = across(&|y| shape.difference(0.0, y), view.bottom, view.top, view.height);
    let zeros = zeros.into_iter().map(|x| Mark { kind: MarkKind::Zero, x, y: 0.0 });
    zeros.chain(rises.into_iter().map(|y| Mark { kind: MarkKind::Intercept, x: 0.0, y })).collect()
}

/// F = 0 by marching squares: each cell whose corners differ in sign holds a piece,
/// and pieces that share a side make a branch.
fn outline(shape: &Shape, body: &Real, view: Viewport) -> Trace {
    let (columns, rows) = cells(view, OUTLINE);
    let (dx, dy) = ((view.right - view.left) / columns as f64, (view.top - view.bottom) / rows as f64);
    let place = |i: usize, j: usize| (view.left + i as f64 * dx, view.bottom + j as f64 * dy);
    let across = columns + 1;
    let mut values = Vec::with_capacity(across * (rows + 1));
    for j in 0..=rows {
        for i in 0..=columns {
            let (x, y) = place(i, j);
            values.push(body.at_point(x, y));
        }
    }
    let value = |i: usize, j: usize| values[j * across + i];

    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut known: HashMap<(usize, usize, bool), Option<usize>> = HashMap::new();
    // The crossing on the side from a corner to the right, or upwards.
    let mut side = |i: usize, j: usize, up: bool| -> Option<usize> {
        *known.entry((i, j, up)).or_insert_with(|| {
            let (a, b) = (value(i, j), if up { value(i, j + 1) } else { value(i + 1, j) });
            let point = crossing(body, place(i, j), if up { place(i, j + 1) } else { place(i + 1, j) }, a, b)?;
            points.push(point);
            Some(points.len() - 1)
        })
    };
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    for j in 0..rows {
        for i in 0..columns {
            let corners = [value(i, j), value(i + 1, j), value(i + 1, j + 1), value(i, j + 1)];
            if !corners.iter().all(|v| v.is_finite()) {
                continue;
            }
            let signs = corners.map(|v| v >= 0.0);
            if signs.iter().all(|sign| *sign == signs[0]) {
                continue;
            }
            let mut sides = [None; 4];
            for (k, (i, j, up)) in
                [(i, j, false), (i + 1, j, true), (i, j + 1, false), (i, j, true)].into_iter().enumerate()
            {
                if signs[k] != signs[(k + 1) % 4] {
                    sides[k] = side(i, j, up);
                }
            }
            let mut join = |a: usize, b: usize| {
                if let (Some(a), Some(b)) = (sides[a], sides[b]) {
                    pieces.push((a, b));
                }
            };
            if signs[0] == signs[2] && signs[1] == signs[3] {
                let (x, y) = place(i, j);
                let middle = body.at_point(x + dx / 2.0, y + dy / 2.0) >= 0.0;
                if middle == signs[0] {
                    (join(0, 1), join(2, 3))
                } else {
                    (join(3, 0), join(1, 2))
                };
            } else {
                let mut crossed = (0..4).filter(|k| signs[*k] != signs[(k + 1) % 4]);
                if let (Some(a), Some(b)) = (crossed.next(), crossed.next()) {
                    join(a, b);
                }
            }
        }
    }
    // A relation such as x² + y² = 0 touches zero without changing sign.
    let mut alone = Vec::new();
    for j in 1..rows {
        for i in 1..columns {
            let here = value(i, j);
            let ring = (0..9).filter(|k| *k != 4).map(|k| value(i + k % 3 - 1, j + k / 3 - 1));
            let lowest = |v: f64| v.is_finite() && (v >= 0.0) == (here >= 0.0) && v.abs() >= here.abs();
            if here.is_finite() && ring.clone().all(lowest) && ring.clone().any(|v| v != here) {
                alone.extend(isolated(body, place(i, j), dx, dy));
            }
        }
    }
    let mut trace = Trace { branches: link(&points, &pieces), ..Trace::default() };
    let mut marks: Vec<Mark> = alone.into_iter().map(|(x, y)| Mark { kind: MarkKind::Isolated, x, y }).collect();
    let mut meets = axis_marks(shape, view);
    meets.retain(|mark| marks.iter().all(|point| (point.x - mark.x).abs() > dx || (point.y - mark.y).abs() > dy));
    marks.append(&mut meets);
    marks.extend(turns(body, &trace.branches, dx, dy));
    show_marks(&mut trace, view, marks);
    trace
}

/// The point next to a corner where F touches zero, if it is zero nowhere around it.
fn isolated(body: &Real, (mut x, mut y): (f64, f64), dx: f64, dy: f64) -> Option<(f64, f64)> {
    let size = |x: f64, y: f64| Some(body.at_point(x, y).abs()).filter(|v| v.is_finite()).unwrap_or(f64::MAX);
    let around = |x: f64, y: f64, step: f64| {
        (0..16).map(move |k| {
            let angle = f64::from(k) * std::f64::consts::PI / 8.0;
            (x + step * dx * angle.cos(), y + step * dy * angle.sin())
        })
    };
    let mut step = 0.5;
    let mut best = size(x, y);
    while step > 1e-9 {
        let next = around(x, y, step).map(|(x, y)| (size(x, y), x, y)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        if next.0 < best { (best, x, y) = next } else { step /= 2.0 }
    }
    let ring: Vec<f64> = around(x, y, 1.0).map(|(x, y)| size(x, y)).collect();
    let scale = ring.iter().copied().fold(0.0, f64::max);
    let surrounded = ring.iter().all(|v| *v > scale * 1e-4);
    (scale.is_finite() && surrounded && best <= scale * 1e-12).then_some((x, y))
}

/// Where F crosses zero between two corners; `None` across a pole or a jump.
fn crossing(body: &Real, from: (f64, f64), to: (f64, f64), a: f64, b: f64) -> Option<(f64, f64)> {
    let at = |t: f64| (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
    let (mut low, mut high) = ((0.0, a), (1.0, b));
    for _ in 0..26 {
        let t = (low.0 + high.0) / 2.0;
        let (x, y) = at(t);
        let middle = body.at_point(x, y);
        if (middle >= 0.0) == (a >= 0.0) { low = (t, middle) } else { high = (t, middle) }
    }
    let left = low.1.abs().max(high.1.abs());
    (left <= 0.05 * a.abs().max(b.abs())).then(|| at((low.0 + high.0) / 2.0))
}

fn link(points: &[(f64, f64)], pieces: &[(usize, usize)]) -> Vec<Vec<f64>> {
    let mut touching: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
    for (index, (a, b)) in pieces.iter().enumerate() {
        touching[*a].push(index);
        touching[*b].push(index);
    }
    let mut used = vec![false; pieces.len()];
    let mut branches = Vec::new();
    // Open branches start at their ends; what is left are loops.
    let ends = (0..points.len()).filter(|point| touching[*point].len() == 1);
    for start in ends.chain(0..points.len()) {
        let mut here = start;
        let mut branch = vec![points[here].0, points[here].1];
        while let Some(piece) = touching[here].iter().copied().find(|piece| !used[*piece]) {
            used[piece] = true;
            here = if pieces[piece].0 == here { pieces[piece].1 } else { pieces[piece].0 };
            branch.extend([points[here].0, points[here].1]);
        }
        if branch.len() >= 4 {
            branches.push(branch);
        }
    }
    branches
}

/// The highest and lowest points of each branch, found on the curve itself.
fn turns(body: &Real, branches: &[Vec<f64>], dx: f64, dy: f64) -> Vec<Mark> {
    let mut found = Vec::new();
    for branch in branches {
        let points = points_of(branch);
        let count = points.len();
        let closed = count > 6 && points[0] == points[count - 1];
        let around = |i: usize, shift: isize| -> Option<[f64; 2]> {
            let place = i as isize + shift;
            if closed {
                return Some(points[place.rem_euclid(count as isize - 1) as usize]);
            }
            usize::try_from(place).ok().and_then(|place| points.get(place).copied())
        };
        for (i, [x, y]) in points.iter().copied().enumerate().take(if closed { count - 1 } else { count }) {
            let Some(near) = [-3, -2, -1, 1, 2, 3].into_iter().map(|k| around(i, k)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let peak = near.iter().all(|p| p[1] <= y);
            let hollow = near.iter().all(|p| p[1] >= y);
            // The curve must go on to both sides, not turn back at a corner of the grid.
            if peak == hollow || (near[0][0] - x).signum() == (near[5][0] - x).signum() {
                continue;
            }
            let steepness = |x: f64, y: f64| (body.at_point(x, y + dy / 8.0) - body.at_point(x, y - dy / 8.0)).abs();
            let height = |x: f64| level(body, x, y, dy);
            let sign = if peak { -1.0 } else { 1.0 };
            let best = valley(
                &|x| Some(sign * height(x)).filter(|v| v.is_finite()).unwrap_or(f64::MAX),
                x - 2.0 * dx,
                x + 2.0 * dx,
            );
            let top = height(best);
            // Where the curve crosses itself both derivatives vanish and there is no tangent.
            let singular =
                steepness(best, top) < 0.05 * steepness(best, top + 3.0 * dy).max(steepness(best, top - 3.0 * dy));
            if top.is_finite() && !singular && (best - x).abs() < 1.9 * dx {
                found.push(Mark { kind: if peak { MarkKind::Maximum } else { MarkKind::Minimum }, x: best, y: top });
            }
        }
    }
    found
}

/// The y next to `near` where F(x, y) = 0.
fn level(body: &Real, x: f64, near: f64, dy: f64) -> f64 {
    let (mut a, mut b) = (near - dy / 4.0, near + dy / 4.0);
    let (mut p, mut q) = (body.at_point(x, a), body.at_point(x, b));
    for _ in 0..40 {
        if q == 0.0 || a == b {
            break;
        }
        let next = b - q * (b - a) / (q - p);
        if !next.is_finite() || (next - near).abs() > 3.0 * dy {
            return if p == q && q.abs() < 1e-14 { b } else { f64::NAN };
        }
        (a, p) = (b, q);
        (b, q) = (next, body.at_point(x, next));
    }
    b
}

/// The points that two curves share in the window. Regions have none, nor do
/// curves that run together or meet too often to tell apart.
pub fn crossings(one: &Curve, other: &Curve, view: Viewport) -> Vec<(f64, f64)> {
    let (Some(one), Some(other)) = (one.shape(), other.shape()) else { return Vec::new() };
    if !view.is_valid() {
        return Vec::new();
    }
    let height = view.top - view.bottom;
    let columns = |pixels: f64| (pixels / 2.0) as usize + 2;
    let along = |f: &dyn Fn(f64) -> f64, from: f64, to: f64, pixels: f64| {
        let mut sizes: Vec<f64> =
            (0..=64).map(|i| f(from + (to - from) * f64::from(i) / 64.0).abs()).filter(|v| v.is_finite()).collect();
        sizes.sort_by(f64::total_cmp);
        let scale = sizes.get(sizes.len() / 2).copied().unwrap_or(1.0);
        // Rounding alone would make the same curve written twice cross itself everywhere.
        if scale < 1e-12 * height { Vec::new() } else { roots(f, from, to, columns(pixels), scale) }
    };
    let mut found: Vec<(f64, f64)> = match (one, other) {
        // A path is only known by its points.
        (Shape::Path(..), _) | (_, Shape::Path(..)) => {
            met(&one.trace(view).branches, &other.trace(view).branches, view)
        }
        (Shape::Height(_) | Shape::Pieces(_), curve) | (curve, Shape::Height(_) | Shape::Pieces(_)) => {
            let function = if matches!(one, Shape::Height(_) | Shape::Pieces(_)) { one } else { other };
            let curve = if std::ptr::eq(function, one) { other } else { curve };
            along(&|x| curve.difference(x, function.height(x)), view.left, view.right, view.width)
                .into_iter()
                .map(|x| (x, function.height(x)))
                .collect()
        }
        (Shape::Width(_), curve) | (curve, Shape::Width(_)) => {
            let function = if matches!(one, Shape::Width(_)) { one } else { other };
            let curve = if std::ptr::eq(function, one) { other } else { curve };
            along(&|y| curve.difference(function.width(y), y), view.bottom, view.top, view.height)
                .into_iter()
                .map(|y| (function.width(y), y))
                .collect()
        }
        (Shape::Outline(f), Shape::Outline(g)) => {
            let sides = |shape: &Shape| shape.trace(view).branches;
            let (mine, theirs) = (sides(one), sides(other));
            let crossed = met(&mine, &theirs, view).into_iter().filter_map(|point| polish(f, g, point, view));
            let mut found: Vec<(f64, f64)> = crossed.collect();
            found.extend(touched(f, g, &mine, view));
            found
        }
    };
    let (dx, dy) = ((view.right - view.left) / view.width, height / view.height);
    let mut kept: Vec<(f64, f64)> = Vec::new();
    found.retain(|(x, y)| view.contains(*x, *y));
    for (x, y) in found {
        if kept.iter().all(|(a, b)| (a - x).abs() > dx || (b - y).abs() > dy) {
            let clean = |v: f64, unit: f64| if v.abs() < unit * 1e-5 { 0.0 } else { v };
            kept.push((clean(x, dx), clean(y, dy)));
        }
    }
    if kept.len() > MAX_CROSSINGS { Vec::new() } else { kept }
}

/// Where two sets of polylines cut each other, comparing only pieces in the same strip.
fn met(one: &[Vec<f64>], other: &[Vec<f64>], view: Viewport) -> Vec<(f64, f64)> {
    type Piece = [f64; 4];
    let strips = (view.width / 8.0).ceil() as usize + 1;
    let strip = |x: f64| ((x - view.left) / (view.right - view.left) * (strips - 1) as f64).max(0.0) as usize;
    let sort = |branches: &[Vec<f64>]| {
        let mut sorted: Vec<Vec<Piece>> = vec![Vec::new(); strips];
        for branch in branches {
            for pair in points_of(branch).windows(2) {
                let ([a, b], [c, d]) = (pair[0], pair[1]);
                let last = strip(a.max(c)).min(strips - 1);
                sorted.iter_mut().take(last + 1).skip(strip(a.min(c))).for_each(|strip| strip.push([a, b, c, d]));
            }
        }
        sorted
    };
    let mut found = Vec::new();
    for (here, there) in sort(one).iter().zip(&sort(other)) {
        for a in here {
            for b in there {
                if a[1].max(a[3]) < b[1].min(b[3]) || b[1].max(b[3]) < a[1].min(a[3]) {
                    continue;
                }
                let (r, s) = ((a[2] - a[0], a[3] - a[1]), (b[2] - b[0], b[3] - b[1]));
                let turn = r.0 * s.1 - r.1 * s.0;
                let gap = (b[0] - a[0], b[1] - a[1]);
                let (t, u) = ((gap.0 * s.1 - gap.1 * s.0) / turn, (gap.0 * r.1 - gap.1 * r.0) / turn);
                if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u) {
                    found.push((a[0] + t * r.0, a[1] + t * r.1));
                }
                if found.len() > 50 * MAX_CROSSINGS {
                    return Vec::new();
                }
            }
        }
    }
    found
}

/// Where a curve comes to meet another without crossing it, as tangent circles
/// do: the drawings never cut, but g falls to zero along f.
fn touched(f: &Real, g: &Real, branches: &[Vec<f64>], view: Viewport) -> Vec<(f64, f64)> {
    let (dx, dy) = ((view.right - view.left) / view.width, (view.top - view.bottom) / view.height);
    let slope = |body: &Real, (x, y): (f64, f64)| {
        let (h, k) = (dx * 1e-3, dy * 1e-3);
        (
            (body.at_point(x + h, y) - body.at_point(x - h, y)) / (2.0 * h),
            (body.at_point(x, y + k) - body.at_point(x, y - k)) / (2.0 * k),
        )
    };
    let onto = |mut point: (f64, f64)| {
        for _ in 0..4 {
            let (a, b) = slope(f, point);
            let size = f.at_point(point.0, point.1) / (a * a + b * b);
            if !size.is_finite() {
                break;
            }
            point = (point.0 - size * a, point.1 - size * b);
        }
        point
    };
    // How far the other curve is, in pixels.
    let gap = |point: (f64, f64)| {
        let (a, b) = slope(g, point);
        let away = g.at_point(point.0, point.1).abs() / (a * dx).hypot(b * dy);
        if away.is_finite() { away } else { f64::MAX }
    };
    let mut found = Vec::new();
    let (mut near, mut seen) = (0, 0);
    for branch in branches {
        let points = points_of(branch);
        let gaps: Vec<f64> = points.iter().map(|[x, y]| gap((*x, *y))).collect();
        seen += gaps.len();
        near += gaps.iter().filter(|gap| **gap < 1e-3).count();
        for i in 1..points.len().saturating_sub(1) {
            if !(gaps[i] <= gaps[i - 1] && gaps[i] < gaps[i + 1] && gaps[i] < 8.0) {
                continue;
            }
            let ([a, b], [c, d]) = (points[i - 1], points[i + 1]);
            let along = |t: f64| onto((a + (c - a) * t, b + (d - b) * t));
            let best = along(valley(&|t| gap(along(t)), 0.0, 1.0));
            if gap(best) < 1e-3 && view.contains(best.0, best.1) {
                found.push(best);
            }
        }
    }
    // Curves that run together touch everywhere, which marks nothing.
    if near * 4 > seen || found.len() > MAX_CROSSINGS { Vec::new() } else { found }
}

/// Newton's method from a point of the drawing to the exact one next to it.
fn polish(f: &Real, g: &Real, start: (f64, f64), view: Viewport) -> Option<(f64, f64)> {
    let (dx, dy) = ((view.right - view.left) / view.width, (view.top - view.bottom) / view.height);
    let (mut x, mut y) = start;
    for _ in 0..20 {
        let slope = |body: &Real| {
            let (h, k) = (dx * 1e-3, dy * 1e-3);
            (
                (body.at_point(x + h, y) - body.at_point(x - h, y)) / (2.0 * h),
                (body.at_point(x, y + k) - body.at_point(x, y - k)) / (2.0 * k),
            )
        };
        let ((a, b), (c, d)) = (slope(f), slope(g));
        let (p, q) = (f.at_point(x, y), g.at_point(x, y));
        let turn = a * d - b * c;
        let (step, rise) = ((p * d - b * q) / turn, (a * q - p * c) / turn);
        if !step.is_finite() || !rise.is_finite() {
            break;
        }
        (x, y) = (x - step, y - rise);
        if step.abs() < 1e-13 * x.abs().max(dx) && rise.abs() < 1e-13 * y.abs().max(dy) {
            break;
        }
    }
    let near = (x - start.0).abs() < 6.0 * dx && (y - start.1).abs() < 6.0 * dy;
    Some(if near { (x, y) } else { start })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport =
        Viewport { left: -10.0, right: 10.0, bottom: -10.0, top: 10.0, width: 1000.0, height: 1000.0 };

    fn curve(source: &str) -> Curve {
        Curve::new(source, AngleUnit::Radians, &[]).unwrap()
    }

    fn marks(trace: &Trace, kind: MarkKind) -> Vec<(f64, f64)> {
        let round = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
        let mut found: Vec<_> =
            trace.marks.iter().filter(|m| m.kind == kind).map(|m| (round(m.x), round(m.y))).collect();
        found.sort_by(|a, b| a.partial_cmp(b).unwrap());
        found
    }

    fn shared(one: &str, other: &str) -> Vec<(f64, f64)> {
        let round = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
        let mut found: Vec<_> =
            crossings(&curve(one), &curve(other), VIEW).into_iter().map(|(x, y)| (round(x), round(y))).collect();
        found.sort_by(|a, b| a.partial_cmp(b).unwrap());
        found
    }

    fn shaded(source: &str, x: f64, y: f64) -> bool {
        let region = curve(source).trace(VIEW).region.unwrap();
        let column = ((x + 10.0) / 20.0 * region.columns as f64) as usize;
        let row = ((10.0 - y) / 20.0 * region.rows as f64) as usize;
        region.cells[row * region.columns + column] > 0
    }

    #[test]
    fn a_circle_is_one_loop_on_the_curve() {
        let circle = curve("x^2+y^2=25").trace(VIEW);
        assert_eq!(circle.branches.len(), 1);
        for [x, y] in points_of(&circle.branches[0]) {
            assert!((x.hypot(y) - 5.0).abs() < 1e-6, "{x} {y}");
        }
        assert_eq!(marks(&circle, MarkKind::Zero), [(-5.0, 0.0), (5.0, 0.0)]);
        assert_eq!(marks(&circle, MarkKind::Intercept), [(0.0, -5.0), (0.0, 5.0)]);
        assert_eq!(marks(&circle, MarkKind::Maximum), [(0.0, 5.0)]);
        assert_eq!(marks(&circle, MarkKind::Minimum), [(0.0, -5.0)]);
        assert!(!curve("x^2+y^2=25").is_function());
    }

    #[test]
    fn relations_linear_in_y_are_functions() {
        for (source, x, y) in [("x+y=3", 1.0, 2.0), ("2x-4y=6", 5.0, 1.0), ("x^2=y/2", 2.0, 8.0), ("y=x+1", 1.0, 2.0)] {
            assert!(curve(source).is_function() && (curve(source).at(x) - y).abs() < 1e-12, "{source}");
        }
        for source in ["xy=1", "x=2", "x=y^2", "xy=x", "y^2=x^2"] {
            assert!(!curve(source).is_function(), "{source}");
        }
    }

    #[test]
    fn poles_and_jumps_are_not_part_of_an_outline() {
        assert_eq!(curve("xy=1").trace(VIEW).branches.len(), 2);
        let pole = curve("y^2=1/x").trace(VIEW);
        assert!(pole.branches.iter().flat_map(|b| points_of(b)).all(|p| p[0] > 0.0));
        // x = 0 is lost if the equation is solved for y.
        let both = curve("xy=x").trace(VIEW);
        let points: Vec<[f64; 2]> = both.branches.iter().flat_map(|b| points_of(b)).collect();
        assert!(points.iter().all(|[x, y]| x.abs() < 1e-6 || (y - 1.0).abs() < 1e-6));
        assert!(points.iter().any(|p| p[1] < -9.0) && points.iter().any(|p| p[0] < -9.0));
        assert_eq!(curve("x=2").trace(VIEW).branches.len(), 1);
    }

    #[test]
    fn single_points() {
        assert_eq!(marks(&curve("x^2+y^2=0").trace(VIEW), MarkKind::Isolated), [(0.0, 0.0)]);
        assert_eq!(marks(&curve("(x-1.2345)^2+3(y+2)^2=0").trace(VIEW), MarkKind::Isolated), [(1.2345, -2.0)]);
        assert_eq!(marks(&curve("y^2=x^3-x^2").trace(VIEW), MarkKind::Isolated), [(0.0, 0.0)]);
        assert_eq!(marks(&curve("x^2+y^2<=0").trace(VIEW), MarkKind::Isolated), [(0.0, 0.0)]);
        for source in ["x^2+y^2=0.001", "x^2+y^2=25", "abs(x-y)=0", "x^2=y^2", "sin(x)+cos(y)=0"] {
            assert!(marks(&curve(source).trace(VIEW), MarkKind::Isolated).is_empty(), "{source}");
        }
    }

    #[test]
    fn a_curve_that_crosses_itself_has_no_vertex_there() {
        let cross = curve("y^2=x^2").trace(VIEW);
        assert!(marks(&cross, MarkKind::Maximum).is_empty() && marks(&cross, MarkKind::Minimum).is_empty());
    }

    #[test]
    fn a_square_equal_to_zero_draws_its_root() {
        for source in ["(x-y)^2=0", "x^2-2xy+y^2=0", "x^2+y^2=2xy", "(x-y)^4=0"] {
            let trace = curve(source).trace(VIEW);
            assert_eq!(trace.branches.len(), 1, "{source}");
            assert!(points_of(&trace.branches[0]).iter().all(|p| (p[0] - p[1]).abs() < 1e-6), "{source}");
        }
        let circle = curve("(x^2+y^2-25)^2=0").trace(VIEW);
        assert!(points_of(&circle.branches[0]).iter().all(|p| (p[0].hypot(p[1]) - 5.0).abs() < 1e-6));
        // The square of a relation adds nothing to the part that already changes sign.
        assert_eq!(curve("x(x-y)^2=0").trace(VIEW).branches.len(), curve("x(x-y)=0").trace(VIEW).branches.len());
    }

    #[test]
    fn operations_can_be_drawn() {
        for (source, x, y) in [("taylor(e^x;0;2)", 1.0, 2.5), ("tangent(x^2;1)", 3.0, 5.0)] {
            assert!((curve(source).at(x) - y).abs() < 1e-12, "{source}");
        }
        let determinant = curve(r"\begin{vmatrix}x&1\\1&x\end{vmatrix}");
        assert!((determinant.at(3.0) - 8.0).abs() < 1e-12);
    }

    #[test]
    fn other_letters_take_a_value() {
        let line = Curve::new("y=ax+b", AngleUnit::Radians, &[('a', -2.5), ('b', 3.0)]).unwrap();
        assert_eq!(line.at(2.0), -2.0);
        assert_eq!(line.latex(), "y=ax+b");
        assert_eq!(letters_with_values("ax+b").unwrap(), ["a", "b"]);
        assert_eq!(letters_with_values("x^2+y^2=r^2").unwrap(), ["r"]);
        assert_eq!(letters_with_values("sum(x^n;n;0;5)").unwrap(), [""; 0]);
        assert_eq!(letters_with_values("t^2").unwrap(), [""; 0]);
        assert_eq!(curve("a·x").at(3.0), 3.0);
    }

    #[test]
    fn regions() {
        assert!(shaded("y<x^2", 3.0, 0.0) && !shaded("y<x^2", 0.0, 3.0));
        assert!(shaded("x^2+y^2≤9", 1.0, 1.0) && !shaded("x^2+y^2≤9", 3.0, 3.0));
        assert!(shaded("1<x<3", 2.0, 7.0) && !shaded("1<x<3", 4.0, 7.0));
        assert!(!shaded("y>sqrt(x)", -2.0, 5.0));
        let strict = curve("y<x^2").trace(VIEW);
        assert!(strict.branches.is_empty() && !strict.dashed.is_empty());
        assert!(curve("y≤x^2").trace(VIEW).dashed.is_empty());
    }

    #[test]
    fn meeting_points() {
        assert_eq!(shared("x^2", "4"), [(-2.0, 4.0), (2.0, 4.0)]);
        assert_eq!(shared("x^2", "0"), [(0.0, 0.0)]);
        assert_eq!(shared("x^2+y^2=25", "y=x+1"), [(-4.0, -3.0), (3.0, 4.0)]);
        assert_eq!(shared("y=x+1", "x^2+y^2=25"), [(-4.0, -3.0), (3.0, 4.0)]);
        assert_eq!(shared("x^2+y^2=25", "x=3"), [(3.0, -4.0), (3.0, 4.0)]);
        assert_eq!(shared("x=3", "x=y^2-1"), [(3.0, -2.0), (3.0, 2.0)]);
        assert_eq!(shared("x^2+y^2=25", "xy=12"), [(-4.0, -3.0), (-3.0, -4.0), (3.0, 4.0), (4.0, 3.0)]);
        assert!(shared("sin(x)^2+cos(x)^2", "1").is_empty() && shared("1/x", "0").is_empty());
        assert_eq!(shared("cos(x)", "x"), [(0.739085, 0.739085)]);
    }

    #[test]
    fn waves_at_their_limit() {
        for source in ["sin(x+y)=1", "cos(x+y)=-1", "1=sin(x*y)", "sin(x)^2=1"] {
            let curve = Curve::new(source, AngleUnit::Radians, &[]).expect(source);
            assert!(!curve.trace(VIEW).branches.is_empty(), "{source}");
        }
    }

    #[test]
    fn what_holds_everywhere_is_shaded() {
        let shaded = |source: &str| {
            let region = curve(source).trace(VIEW).region;
            region.map_or(0.0, |region| {
                region.cells.iter().filter(|cell| **cell > 0).count() as f64 / region.cells.len() as f64
            })
        };
        for source in ["x=x", "x+y=y+x", "sin(x)^2+cos(x)^2=1", "sin(2x)=2sin(x)cos(x)", "(x+1)^2=x^2+2x+1"] {
            assert_eq!(shaded(source), 1.0, "{source}");
            assert!(curve(source).trace(VIEW).marks.is_empty(), "{source}");
        }
        for source in ["ln(x^2)=2ln(x)", "abs(x)=x", "abs(x)-x=0"] {
            assert!((shaded(source) - 0.5).abs() < 0.02, "{source}");
        }
        for source in ["x=x+1", "x^2=x", "sin(x)=x", "floor(x)=x", "x^2+y^2=4"] {
            assert_eq!(shaded(source), 0.0, "{source}");
        }
    }

    #[test]
    fn a_conic_is_drawn_from_its_request() {
        for source in ["conic(9x^2+4y^2=36)", "conic(x^2+y^2-4)"] {
            assert_eq!(parts(source, AngleUnit::Radians).expect(source), [source]);
            assert!(!curve(source).trace(VIEW).branches.is_empty(), "{source}");
        }
    }

    #[test]
    fn curves_that_only_touch() {
        assert_eq!(shared("x^2+y^2=4", "(x-3)^2+y^2=1"), [(2.0, 0.0)]);
        assert_eq!(shared("x^2+y^2=4", "x^2+(y-3)^2=1"), [(0.0, 2.0)]);
        assert!(shared("x^2+y^2=4", "(x-3.01)^2+y^2=1").is_empty());
        assert!(shared("x^2+y^2=4", "2x^2+2y^2=8").is_empty());
    }

    #[test]
    fn bars_and_roots_equal_to_zero() {
        for source in ["abs(x-y)=0", "sqrt(x-y)=0", "abs(y-x^2)=0"] {
            assert!(!curve(source).trace(VIEW).branches.is_empty(), "{source}");
        }
    }

    #[test]
    fn inputs_split_into_curves() {
        let split = |source: &str| parts(source, AngleUnit::Radians).map(|parts| parts.len()).unwrap_or(0);
        assert_eq!(split("x^2-4"), 1);
        assert_eq!(split("x^2=4"), 2);
        assert_eq!(split("cos(x)=x"), 2);
        assert_eq!(split("x=2"), 1);
        assert_eq!(split("x+y=3;x-y=1"), 2);
        assert_eq!(split("x^2<4"), 1);
        assert_eq!((curve("x^2").latex(), curve("y=2").latex()), ("y=x^{2}", "y=2"));
        assert_eq!((split("x≠2"), split("a x+b"), split("2=2")), (0, 1, 0));
        for part in parts("\\begin{cases} x^2+y^2=4 \\\\ y=\\frac{x}{2} \\end{cases}", AngleUnit::Radians).unwrap() {
            curve(&part);
        }
    }

    #[test]
    fn work_stays_bounded() {
        for source in ["sin(xy)=0", "tan(x)=tan(y)", "sin(x^2+y^2)=cos(xy)"] {
            let trace = Curve::new(source, AngleUnit::Radians, &[]).unwrap().trace(Viewport {
                left: -100.0,
                right: 100.0,
                ..VIEW
            });
            let vertices: usize = trace.branches.iter().map(|b| b.len() / 2).sum();
            assert!(vertices < 600_000, "{source}: {vertices}");
        }
    }
}
