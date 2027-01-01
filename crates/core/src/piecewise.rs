// SPDX-License-Identifier: GPL-3.0-only
//! `piecewise(x^2; x<0; x+1)`: values paired with the stretch of the line where
//! each one holds, and optionally a last value for everywhere else.

use crate::EvaluationError;
use crate::algebra::{simplified, sub, substitute};
use crate::answer::{self, Writer, result};
use crate::calculus;
use crate::expr::{Expr, lower};
use crate::limit::{self, Limit, Point};
use crate::real::estimate;
use crate::solve::{Equation, Interval, Root, Stretches, Zeros, both_hold};
use crate::syntax::{self, Bracket, Node, Operation, Relation, relation_latex};
use crate::{Calculation, Notice, eval, print};

type Result<T> = std::result::Result<T, EvaluationError>;

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub value: Expr,
    pub at: f64,
    /// Whether the end belongs to the stretch.
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub low: Option<Bound>,
    pub high: Option<Bound>,
}

pub struct Piece<'a> {
    pub body: &'a Node,
    pub range: Range,
}

/// Where a point is judged from: itself, or just to one side of it.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Here,
    Left,
    Right,
}

impl Range {
    const ALL: Range = Range { low: None, high: None };

    pub fn holds(&self, value: Option<&Expr>, at: f64, from: From) -> bool {
        let inside = |bound: &Bound, below: bool| {
            if value == Some(&bound.value) || at == bound.at {
                return match from {
                    From::Here => bound.closed,
                    From::Left => !below,
                    From::Right => below,
                };
            }
            if below { at > bound.at } else { at < bound.at }
        };
        self.low.as_ref().is_none_or(|bound| inside(bound, true))
            && self.high.as_ref().is_none_or(|bound| inside(bound, false))
    }
}

/// The body of the input when it is a function defined by pieces, or y equal to one.
pub fn arguments(node: &Node) -> Option<&[Node]> {
    match node.ungrouped() {
        Node::Compare(left, Relation::Equal, right) if *left.ungrouped() == Node::Variable('y') => arguments(right),
        Node::Call { operation: Operation::Piecewise, arguments, .. } => Some(arguments),
        _ => None,
    }
}

/// The letter the conditions speak of.
pub fn letter(arguments: &[Node]) -> Result<char> {
    let mut names: Vec<char> =
        arguments.iter().skip(1).step_by(2).filter(|node| is_condition(node)).flat_map(Node::free_variables).collect();
    names.dedup();
    match names.first() {
        Some(&name) if names.iter().all(|other| *other == name) => Ok(name),
        _ => Err(EvaluationError::NotSupported),
    }
}

fn is_condition(node: &Node) -> bool {
    matches!(node.ungrouped(), Node::Compare(..) | Node::Chain(..))
}

pub fn pieces(arguments: &[Node], degrees: bool) -> Result<Vec<Piece<'_>>> {
    let v = letter(arguments)?;
    let mut found = Vec::new();
    for pair in arguments.chunks(2) {
        match pair {
            [body, condition] if is_condition(condition) => {
                for range in ranges(condition, v, degrees)? {
                    found.push(Piece { body, range });
                }
            }
            // The value for everywhere else comes last.
            [body] => found.push(Piece { body, range: Range::ALL }),
            _ => return Err(EvaluationError::NotSupported),
        }
    }
    // Conditions on y or t beside values in x describe no function of either.
    let strays = |body: &Node| v != 'x' && body.free_variables().contains(&'x');
    if found.iter().any(|piece| is_condition(piece.body) || strays(piece.body)) {
        return Err(EvaluationError::NotSupported);
    }
    Ok(found)
}

fn ranges(condition: &Node, v: char, degrees: bool) -> Result<Vec<Range>> {
    let links: Vec<(&Node, Relation, &Node)> = match condition.ungrouped() {
        Node::Compare(left, relation, right) => vec![(left, *relation, right)],
        Node::Chain(first, rest) => {
            let mut left: &Node = first;
            rest.iter()
                .map(|(relation, right)| {
                    let link = (left, *relation, right);
                    left = right;
                    link
                })
                .collect()
        }
        _ => return Err(EvaluationError::NotSupported),
    };
    let alone = links.len() == 1;
    let mut range = Range::ALL;
    for (left, relation, right) in links {
        let is_letter = |node: &Node| *node.ungrouped() == Node::Variable(v);
        let (end, relation) = if is_letter(left) && right.free_variables().is_empty() {
            (right, relation)
        } else if is_letter(right) && left.free_variables().is_empty() {
            (left, mirrored(relation))
        } else {
            return Err(EvaluationError::NotSupported);
        };
        let value = lower(end.ungrouped(), degrees)?;
        let at = estimate(&value);
        if !at.is_finite() {
            return Err(EvaluationError::NotSupported);
        }
        let bound = |closed| Some(Bound { value: value.clone(), at, closed });
        match relation {
            Relation::Less => range.high = bound(false),
            Relation::LessEqual => range.high = bound(true),
            Relation::Greater => range.low = bound(false),
            Relation::GreaterEqual => range.low = bound(true),
            Relation::Equal if alone => range = Range { low: bound(true), high: bound(true) },
            Relation::NotEqual if alone => {
                return Ok(vec![Range { low: None, high: bound(false) }, Range { low: bound(false), high: None }]);
            }
            _ => return Err(EvaluationError::NotSupported),
        }
    }
    Ok(vec![range])
}

fn mirrored(relation: Relation) -> Relation {
    match relation {
        Relation::Less => Relation::Greater,
        Relation::LessEqual => Relation::GreaterEqual,
        Relation::Greater => Relation::Less,
        Relation::GreaterEqual => Relation::LessEqual,
        other => other,
    }
}

/// The expression that holds at a point, or beside it.
pub fn body_at<'a>(pieces: &[Piece<'a>], value: Option<&Expr>, at: f64, from: From) -> Result<&'a Node> {
    let found = pieces.iter().find(|piece| piece.range.holds(value, at, from));
    found.map(|piece| piece.body).ok_or(EvaluationError::Undefined)
}

/// The value of `body` where its letter is `point`.
pub fn value_at(body: &Node, v: char, point: &Expr, degrees: bool) -> Result<Expr> {
    // x²/x is x once simplified, but it has no value at 0.
    if let Ok(point) = syntax::parse(&print::text(point)) {
        let there = lower(&body.with_letter(v, &point), degrees);
        if let Err(error @ (EvaluationError::Undefined | EvaluationError::Indeterminate)) = there {
            return Err(error);
        }
    }
    substitute(&lower(body, degrees)?, v, point)
}

/// Whether two limits are the same finite value.
pub fn same(a: &Limit, b: &Limit) -> bool {
    match (a, b) {
        (Limit::Value(a), Limit::Value(b)) if a != b => {
            let apart = sub(a.clone(), b.clone()).map(|apart| simplified(&apart));
            apart.is_ok_and(|apart| apart.is_zero() || !apart.has_unknowns() && eval::vanishes(&apart) == Some(true))
        }
        _ => a == b,
    }
}

/// A stretch along which each of several functions follows one of its pieces.
pub struct Region<'a> {
    pub bodies: Vec<&'a Node>,
    pub range: Range,
}

impl Range {
    fn is_point(&self) -> bool {
        matches!((&self.low, &self.high), (Some(low), Some(high)) if low.at == high.at)
    }

    pub fn interval(&self) -> Interval {
        let value = |bound: &Option<Bound>| bound.as_ref().map(|bound| bound.value.clone());
        let closed = |bound: &Option<Bound>| bound.as_ref().is_some_and(|bound| bound.closed);
        Interval {
            low: value(&self.low),
            high: value(&self.high),
            low_closed: closed(&self.low),
            high_closed: closed(&self.high),
        }
    }

    /// As it would be typed or typeset, or nothing for the whole line.
    fn written(&self, v: char, typeset: bool) -> Option<String> {
        let name = if typeset { syntax::letter_latex(v) } else { syntax::letter_text(v) };
        let value = |bound: &Bound| if typeset { print::latex(&bound.value) } else { print::text(&bound.value) };
        let sign = |strict: Relation, closed: bool| {
            let (typed, relation) = match (strict, closed) {
                (Relation::Less, true) => ("<=", Relation::LessEqual),
                (Relation::Greater, true) => (">=", Relation::GreaterEqual),
                (Relation::Greater, false) => (">", Relation::Greater),
                _ => ("<", Relation::Less),
            };
            if typeset { relation_latex(relation) } else { typed }
        };
        match (&self.low, &self.high) {
            (None, None) => None,
            (Some(low), Some(_)) if self.is_point() => Some(format!("{name}={}", value(low))),
            (Some(low), None) => Some(format!("{name}{}{}", sign(Relation::Greater, low.closed), value(low))),
            (None, Some(high)) => Some(format!("{name}{}{}", sign(Relation::Less, high.closed), value(high))),
            (Some(low), Some(high)) => Some(format!(
                "{}{}{name}{}{}",
                value(low),
                sign(Relation::Less, low.closed),
                sign(Relation::Less, high.closed),
                value(high)
            )),
        }
    }

    pub fn latex(&self, v: char) -> String {
        self.written(v, true).unwrap_or_else(|| format!("{}\\in\\mathbb{{R}}", syntax::letter_latex(v)))
    }
}

/// The line cut where any of the functions changes its piece, from left to
/// right. Where one of them has no value there is no region.
pub fn regions<'a>(functions: &[Vec<Piece<'a>>]) -> Vec<Region<'a>> {
    let ends = functions.iter().flatten().flat_map(|piece| piece.range.low.iter().chain(&piece.range.high));
    let mut cuts: Vec<Bound> = ends.cloned().collect();
    cuts.sort_by(|a, b| a.at.total_cmp(&b.at));
    cuts.dedup_by(|a, b| a.at == b.at);
    let mut found: Vec<Region> = Vec::new();
    let mut joined = false;
    for index in 0..=2 * cuts.len() {
        // The cuts are the odd places, and the even ones lie between them.
        let end = |place: Option<usize>, closed: bool| {
            place.and_then(|place| cuts.get(place)).map(|cut| Bound { closed, ..cut.clone() })
        };
        let (range, value, at) = if index % 2 == 1 {
            let cut = &cuts[index / 2];
            (Range { low: end(Some(index / 2), true), high: end(Some(index / 2), true) }, Some(&cut.value), cut.at)
        } else {
            let range = Range { low: end((index / 2).checked_sub(1), false), high: end(Some(index / 2), false) };
            let at = match (&range.low, &range.high) {
                (Some(low), Some(high)) => (low.at + high.at) / 2.0,
                (Some(low), None) => low.at + 1.0,
                (None, Some(high)) => high.at - 1.0,
                (None, None) => 0.0,
            };
            (range, None, at)
        };
        let bodies: Option<Vec<&Node>> =
            functions.iter().map(|pieces| body_at(pieces, value, at, From::Here).ok()).collect();
        let Some(bodies) = bodies else {
            joined = false;
            continue;
        };
        match found.last_mut() {
            Some(last) if joined && last.bodies.iter().zip(&bodies).all(|(a, b)| std::ptr::eq(*a, *b)) => {
                last.range.high = range.high;
            }
            _ => found.push(Region { bodies, range }),
        }
        joined = true;
    }
    found
}

fn call(node: &Node) -> Option<&[Node]> {
    match node.ungrouped() {
        Node::Call { operation: Operation::Piecewise, arguments, .. } => Some(arguments),
        _ => None,
    }
}

fn mentions(node: &Node) -> bool {
    call(node).is_some() || node.children().into_iter().any(mentions)
}

/// The function that these stretches make, as it would be read.
fn joined(stretches: Vec<(Node, Range)>, v: char) -> Result<Node> {
    if let [(body, Range { low: None, high: None })] = &stretches[..] {
        return Ok(body.clone());
    }
    let mut arguments = Vec::new();
    for (body, range) in stretches {
        let condition = range.written(v, false).ok_or(EvaluationError::NotSupported)?;
        arguments.extend([body, *syntax::parse(&condition)?]);
    }
    if arguments.is_empty() {
        return Err(EvaluationError::Undefined);
    }
    Ok(Node::Call { operation: Operation::Piecewise, variable: None, side: syntax::Side::Both, arguments })
}

/// The input with every operation on functions by pieces carried into their
/// pieces, so that 2f + 1 and f′ are again functions by pieces. `None` when
/// there is nothing to carry.
pub fn gathered(node: &Node, degrees: bool) -> Result<Option<Node>> {
    if !mentions(node) || call(node).is_some() {
        return Ok(None);
    }
    let mut changed = false;
    let inside = node.rebuilt(&mut |_, child| {
        let found = gathered(child, degrees)?;
        changed |= found.is_some();
        Ok(found.unwrap_or_else(|| child.clone()))
    })?;
    let found = match &inside {
        Node::Call { operation: Operation::Derivative, variable, arguments, .. } if call(&arguments[0]).is_some() => {
            let order = match arguments.get(1) {
                None => 1,
                Some(order) => lower(order, degrees)?.as_num().and_then(|q| q.to_i64()).unwrap_or(0),
            };
            if !(1..=4).contains(&order) {
                return Err(EvaluationError::NotSupported);
            }
            let mut found = arguments[0].clone();
            for _ in 0..order {
                found = match call(&found) {
                    Some(parts) => slope(parts, *variable, degrees)?,
                    None => return Err(EvaluationError::NotSupported),
                };
            }
            Some(found)
        }
        Node::Negate(_)
        | Node::Plus(_)
        | Node::Add(..)
        | Node::Subtract(..)
        | Node::Multiply(..)
        | Node::Divide(..)
        | Node::Power(..)
        | Node::Apply(..)
        | Node::Log { .. }
        | Node::Root { .. } => carried(&inside, degrees)?,
        _ => None,
    };
    Ok(found.or(changed.then_some(inside)))
}

fn carried(node: &Node, degrees: bool) -> Result<Option<Node>> {
    let parts: Vec<&[Node]> = node.children().into_iter().filter_map(call).collect();
    let Some(first) = parts.first() else { return Ok(None) };
    let v = letter(first)?;
    for part in &parts {
        if letter(part)? != v {
            return Err(EvaluationError::NotSupported);
        }
    }
    let functions = parts.iter().map(|part| pieces(part, degrees)).collect::<Result<Vec<_>>>()?;
    let mut stretches = Vec::new();
    for Region { bodies, range } in regions(&functions) {
        let mut bodies = bodies.into_iter();
        let body = node.rebuilt(&mut |_, child| {
            Ok(match call(child).and_then(|_| bodies.next()) {
                Some(body) if stands_alone(node, body) => body.clone(),
                Some(body) => Node::Group(Box::new(body.clone()), Bracket::Round),
                None => child.clone(),
            })
        })?;
        stretches.push((body, range));
    }
    joined(stretches, v).map(Some)
}

/// Whether a piece needs no brackets where the function was.
fn stands_alone(around: &Node, body: &Node) -> bool {
    let sum = matches!(body, Node::Add(..) | Node::Subtract(..) | Node::Negate(_) | Node::Plus(_));
    match around {
        Node::Add(..) | Node::Subtract(..) => !sum,
        Node::Multiply(..) => matches!(body, Node::Variable(_) | Node::Power(..) | Node::Apply(..)),
        Node::Apply(..) | Node::Divide(_, _, syntax::Quotient::Fraction) => true,
        _ => matches!(body, Node::Variable(_)),
    }
}

/// What a function does on both sides of a cut and at it.
pub struct Joint {
    pub at: Bound,
    pub here: Option<Expr>,
    /// The values it tends to from the left and from the right.
    pub sides: [Limit; 2],
    /// Those of its slope, when it is continuous there.
    pub slopes: Option<[Limit; 2]>,
}

impl Joint {
    pub fn is_smooth(&self) -> bool {
        self.slopes.as_ref().is_some_and(|[left, right]| matches!(left, Limit::Value(_)) && same(left, right))
    }
}

/// The slope along each stretch, and what happens where two of them meet.
pub struct Slopes {
    pub stretches: Vec<(Expr, Expr, Range)>,
    pub joints: Vec<Joint>,
}

pub fn slopes(parts: &[Node], degrees: bool) -> Result<Slopes> {
    let v = letter(parts)?;
    let pieces = pieces(parts, degrees)?;
    let mut stretches = Vec::new();
    for Region { bodies, range } in regions(&[self::pieces(parts, degrees)?]) {
        if !range.is_point() {
            let body = lower(bodies[0], degrees)?;
            let slope = simplified(&calculus::derivative(&body, v)?);
            stretches.push((body, slope, range));
        }
    }
    let mut joints = Vec::new();
    for pair in stretches.windows(2) {
        let [(left, left_slope, before), (right, right_slope, after)] = pair else { continue };
        let (Some(end), Some(start)) = (&before.high, &after.low) else { continue };
        if end.at != start.at {
            continue;
        }
        let point = Point::At(end.value.clone());
        let beside = |f: &Expr, from_left: bool| limit::one_sided(f, v, &point, from_left);
        let here = match body_at(&pieces, Some(&end.value), end.at, From::Here) {
            Ok(body) => value_at(body, v, &end.value, degrees).ok(),
            Err(_) => None,
        };
        let sides = [beside(left, true)?, beside(right, false)?];
        let continuous =
            here.as_ref().is_some_and(|here| sides.iter().all(|side| same(side, &Limit::Value(here.clone()))));
        let slopes = if continuous { Some([beside(left_slope, true)?, beside(right_slope, false)?]) } else { None };
        // A slope without a limit may still have a value at the point itself.
        if slopes.as_ref().is_some_and(|sides| sides.contains(&Limit::Bounded)) {
            return Err(EvaluationError::NotSupported);
        }
        joints.push(Joint { at: end.clone(), here, sides, slopes });
    }
    Ok(Slopes { stretches, joints })
}

/// The derivative, which leaves out the points where there is none.
fn slope(parts: &[Node], variable: Option<char>, degrees: bool) -> Result<Node> {
    let v = letter(parts)?;
    if variable.is_some_and(|name| name != v) {
        return Err(EvaluationError::NotSupported);
    }
    let Slopes { stretches, joints } = slopes(parts, degrees)?;
    let mut found: Vec<(Expr, Range)> = Vec::new();
    for (_, slope, mut range) in stretches {
        for end in [&mut range.low, &mut range.high].into_iter().flatten() {
            end.closed = false;
        }
        let smooth =
            range.low.as_ref().is_some_and(|low| joints.iter().any(|joint| joint.at.at == low.at && joint.is_smooth()));
        match (found.last_mut(), &mut range.low) {
            (Some((before, last)), Some(_)) if smooth && *before == slope => {
                last.high = range.high;
                continue;
            }
            (_, Some(low)) => low.closed = smooth,
            _ => {}
        }
        found.push((slope, range));
    }
    let typed = |slope: Expr| -> Result<Node> {
        let slope = if degrees { crate::expr::in_degrees(&slope)? } else { slope };
        Ok(*syntax::parse(&print::text(&slope))?)
    };
    joined(found.into_iter().map(|(slope, range)| Ok((typed(slope)?, range))).collect::<Result<_>>()?, v)
}

/// A function by pieces that comes out of a calculation, each piece simplified.
pub fn shown(writer: &Writer, node: &Node) -> Result<Calculation> {
    let parts = arguments(node).ok_or(EvaluationError::NotSupported)?;
    let v = letter(parts)?;
    let mut rows: Vec<(Expr, Range)> = Vec::new();
    let mut without = Vec::new();
    for Region { bodies, range } in regions(&[pieces(parts, writer.degrees())?]) {
        let body = simplified(&lower(bodies[0], writer.degrees())?);
        let within = |x: f64| range.holds(None, x, From::Here);
        without.extend(answer::excluded_within(bodies[0], &body, writer.degrees(), &within));
        match rows.last_mut() {
            Some((before, last)) if *before == body && meets(last, &range) => last.high = range.high,
            _ => rows.push((body, range)),
        }
    }
    let either_side = match &rows[..] {
        [(a, before), (b, after)] if a == b && before.low.is_none() && after.high.is_none() => {
            before.high.as_ref().filter(|high| after.low.as_ref().is_some_and(|low| low.at == high.at)).cloned()
        }
        _ => None,
    };
    if either_side.is_some() {
        rows.truncate(1);
    }
    let (mut latex, mut text) = (Vec::new(), Vec::new());
    for (body, range) in &rows {
        let (condition, typed) = match &either_side {
            Some(cut) => (
                format!("{}\\ne {}", syntax::letter_latex(v), print::latex(&cut.value)),
                format!("{}≠{}", syntax::letter_text(v), print::text(&cut.value)),
            ),
            None => (range.latex(v), range.written(v, false).unwrap_or_default()),
        };
        latex.push(format!("{}&{condition}", writer.latex(body)?));
        text.push(format!("{};{typed}", writer.text(body)?));
    }
    let named = matches!(node.ungrouped(), Node::Compare(..));
    let mark = if named { "y=" } else { "" };
    let (latex, text) = match &rows[..] {
        [(body, Range { low: None, high: None })] => (writer.latex(body)?, writer.text(body)?),
        _ => {
            (format!("\\begin{{cases}}{}\\end{{cases}}", latex.join("\\\\")), format!("piecewise({})", text.join(";")))
        }
    };
    without.dedup();
    let latex = answer::with_conditions(format!("{mark}{latex}"), &without);
    Ok(result(latex, format!("{mark}{text}"), String::new(), true, Notice::None))
}

fn meets(before: &Range, after: &Range) -> bool {
    matches!((&before.high, &after.low), (Some(end), Some(start)) if end.at == start.at && (end.closed || start.closed))
}

pub enum Found {
    /// And whether they come from a search that may miss some.
    Roots(Vec<Root>, bool),
    Along(Vec<Interval>),
}

pub struct Solved<'a> {
    /// The body of each side there.
    pub bodies: Vec<&'a Node>,
    pub range: Range,
    pub found: Found,
}

/// What an equation or inequality gives on each stretch, or `None` when no side
/// is a function by pieces.
pub fn solved_by_stretches<'a>(
    (left, relation, right): (&'a Node, Relation, Option<&'a Node>),
    v: char,
    degrees: bool,
) -> Result<Option<Vec<Solved<'a>>>> {
    let sides: Vec<&Node> = std::iter::once(left).chain(right).collect();
    if !sides.iter().any(|side| call(side).is_some()) {
        return Ok(None);
    }
    if sides.iter().any(|side| side.free_variables().iter().any(|name| *name != v)) {
        return Err(EvaluationError::NotSupported);
    }
    let functions = sides.iter().map(|side| match call(side) {
        Some(parts) => pieces(parts, degrees),
        None => Ok(vec![Piece { body: side, range: Range::ALL }]),
    });
    let mut all = Vec::new();
    for Region { bodies, range } in regions(&functions.collect::<Result<Vec<_>>>()?) {
        let equation = Equation { left: bodies[0], right: bodies.get(1).copied(), v, degrees };
        let found = along(&equation, relation, &range)?;
        all.push(Solved { bodies, range, found });
    }
    Ok(Some(all))
}

fn along(equation: &Equation, relation: Relation, range: &Range) -> Result<Found> {
    let inside = [range.interval()];
    if !equation.difference()?.has(equation.v) {
        let kept = answer::holds(equation, relation)?;
        return Ok(Found::Along(if kept { inside.to_vec() } else { Vec::new() }));
    }
    let ends = || match (&range.low, &range.high) {
        (Some(low), Some(high)) => Ok((low.at, high.at)),
        _ => Err(EvaluationError::NotSupported),
    };
    let within = |stretches: &Stretches| -> Result<Found> {
        let pieces = match stretches.period {
            Some(_) => {
                let (low, high) = ends()?;
                stretches.unrolled(low, high)?
            }
            None => stretches.pieces.clone(),
        };
        Ok(Found::Along(both_hold(&pieces, &inside)))
    };
    if relation != Relation::Equal {
        return within(&equation.intervals(relation)?);
    }
    let solution = equation.solve()?;
    if let Some(stretches) = &solution.pieces {
        return within(stretches);
    }
    let roots = match solution.zeros {
        Zeros::At(roots) => roots,
        _ if solution.limits.is_empty() => return Ok(Found::Along(inside.to_vec())),
        _ => return Err(EvaluationError::NotSupported),
    };
    let mut kept = Vec::new();
    for root in roots {
        let values = match &root.period {
            None => vec![root.value.clone()],
            Some(step) => {
                let (low, high) = ends()?;
                crate::solve::members(&root.value, step, low, high)?
            }
        };
        let values = values.into_iter().filter(|value| range.holds(Some(value), estimate(value), From::Here));
        kept.extend(values.map(|value| Root { value, period: None, exact: root.exact }));
    }
    Ok(Found::Roots(kept, solution.searched))
}

pub fn solved(sides: (&Node, Relation, Option<&Node>), v: char, degrees: bool) -> Result<Option<Found>> {
    let Some(all) = solved_by_stretches(sides, v, degrees)? else { return Ok(None) };
    let (mut roots, mut pieces, mut searched) = (Vec::new(), Vec::new(), false);
    for Solved { found, .. } in all {
        match found {
            Found::Roots(found, sampled) => {
                roots.extend(found);
                searched |= sampled;
            }
            Found::Along(found) => pieces.extend(found),
        }
    }
    if pieces.is_empty() && sides.1 == Relation::Equal {
        return Ok(Some(Found::Roots(roots, searched)));
    }
    let point = |root: Root| Interval {
        low: Some(root.value.clone()),
        high: Some(root.value),
        low_closed: true,
        high_closed: true,
    };
    pieces.extend(roots.into_iter().map(point));
    let place = |end: &Option<Expr>, far: f64| end.as_ref().map_or(far, estimate);
    pieces.sort_by(|a, b| place(&a.low, f64::NEG_INFINITY).total_cmp(&place(&b.low, f64::NEG_INFINITY)));
    let mut merged: Vec<Interval> = Vec::new();
    for piece in pieces {
        match merged.last_mut() {
            Some(last)
                if last.high.is_some()
                    && place(&last.high, f64::INFINITY) == place(&piece.low, f64::NEG_INFINITY)
                    && (last.high_closed || piece.low_closed) =>
            {
                last.high = piece.high;
                last.high_closed = piece.high_closed;
            }
            _ => merged.push(piece),
        }
    }
    Ok(Some(Found::Along(merged)))
}
