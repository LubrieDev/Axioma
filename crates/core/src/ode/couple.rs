// SPDX-License-Identifier: GPL-3.0-only
//! Two linear equations for x(t) and y(t) with constant coefficients. One of
//! them is eliminated, which leaves an equation of second order for the other.

use super::*;
use crate::num::Nat;
use crate::syntax::ACROSS;

const T: char = 't';
const NAMES: [char; 2] = ['x', 'y'];

/// x′ = a·x + b·y + f, or y′ = c·x + d·y + g.
struct Row {
    x: Expr,
    y: Expr,
    free: Expr,
}

struct Condition {
    /// 0 for x and 1 for y.
    of: usize,
    place: Expr,
    value: Expr,
}

pub struct Couple {
    /// x(t) and y(t).
    found: [Expr; 2],
    pub trail: Vec<Step>,
    settled: bool,
}

pub fn is_couple(node: &Node) -> bool {
    node.variables().contains(&ACROSS)
}

/// `x(0) = 1`, which reads as a product.
fn condition(node: &Node, degrees: bool) -> Option<Condition> {
    let Node::Compare(left, Relation::Equal, right) = node.ungrouped() else { return None };
    let Node::Multiply(name, place, _) = left.ungrouped() else { return None };
    let Node::Variable(name) = **name else { return None };
    let of = NAMES.iter().position(|other| *other == name)?;
    if !matches!(**place, Node::Group(..)) || !place.variables().is_empty() || !right.variables().is_empty() {
        return None;
    }
    Some(Condition { of, place: lower(place, degrees).ok()?, value: lower(right, degrees).ok()? })
}

fn read(node: &Node, degrees: bool) -> Result<([Row; 2], Vec<Condition>)> {
    let mut wholes = Vec::new();
    let mut conditions = Vec::new();
    for part in parts(node) {
        if let Some(found) = condition(part, degrees) {
            conditions.push(found);
            continue;
        }
        let Node::Compare(left, Relation::Equal, right) = part.ungrouped() else { return Err(FAILED) };
        wholes.push(sub(lower(left, degrees)?, lower(right, degrees)?)?);
    }
    let [one, two] = &wholes[..] else { return Err(FAILED) };
    if !matches!(conditions.len(), 0 | 2) || wholes.iter().any(|whole| whole.has(SECOND) || whole.has(THIRD)) {
        return Err(FAILED);
    }
    // Both equations as p·x′ + q·y′ + a·x + b·y + f = 0.
    let split = |whole: &Expr| -> Result<[Expr; 5]> {
        let (p, rest) = split_linear(whole, ACROSS)?;
        let (q, rest) = split_linear(&rest, FIRST)?;
        let (a, rest) = split_linear(&rest, 'x')?;
        let (b, free) = split_linear(&rest, 'y')?;
        let all = [p, q, a, b, free];
        let fixed = all[..4].iter().all(|c| !c.has(T)) && all.iter().all(|c| !mixes(c));
        if fixed { Ok(all) } else { Err(FAILED) }
    };
    let (one, two) = (split(one)?, split(two)?);
    let cross = |a: &Expr, d: &Expr, b: &Expr, c: &Expr| {
        sub(mul(vec![a.clone(), d.clone()])?, mul(vec![b.clone(), c.clone()])?).map(|value| simplified(&value))
    };
    let whole = cross(&one[0], &two[1], &one[1], &two[0])?;
    if whole.is_zero() || whole.has_unknowns() {
        return Err(FAILED);
    }
    let row = |up: bool| -> Result<Row> {
        let entry = |k: usize| {
            let top = if up {
                cross(&one[1], &two[k], &two[1], &one[k])?
            } else {
                cross(&one[k], &two[0], &two[k], &one[0])?
            };
            Ok::<_, EvaluationError>(simplified(&expand(&div(top, whole.clone())?)?))
        };
        Ok(Row { x: entry(2)?, y: entry(3)?, free: entry(4)? })
    };
    Ok(([row(true)?, row(false)?], conditions))
}

fn mixes(value: &Expr) -> bool {
    [ACROSS, FIRST, 'x', 'y'].iter().any(|name| value.has(*name))
}

/// The solver writes y for its unknown.
fn renamed(latex: &str) -> String {
    let mut in_command = false;
    let turn = |c: char| {
        in_command = c == '\\' || in_command && c.is_ascii_alphabetic();
        if c == 'y' && !in_command { 'x' } else { c }
    };
    latex.chars().map(turn).collect()
}

/// Multiples of the constants that take the fractions out of both solutions, and a leading minus.
fn whole_constants(mut found: [Expr; 2]) -> Result<[Expr; 2]> {
    for name in [ONE, TWO] {
        let mut common = Nat::one();
        for value in &found {
            let items = match expand(&split_linear(&expand(value)?, name)?.0)? {
                Expr::Add(items) => items,
                other => vec![other],
            };
            for item in &items {
                let bottom = split_coefficient(item).0.denominator().clone();
                let shared = common.gcd(&bottom);
                common = common.mul(&bottom.divmod(&shared).0);
            }
        }
        let leads = |value: &Expr| -> Result<Option<bool>> {
            let by = expand(&split_linear(&expand(value)?, name)?.0)?;
            let first = if let Expr::Add(items) = &by { &items[0] } else { &by };
            Ok((!by.is_zero()).then(|| split_coefficient(first).0.is_negative()))
        };
        let negative = leads(&found[0])?.or(leads(&found[1])?).unwrap_or(false);
        if negative || common != Nat::one() {
            let scaled = mul(vec![Expr::Num(Rational::integer(negative, common)), Expr::Var(name)])?;
            found = [substitute(&found[0], name, &scaled)?, substitute(&found[1], name, &scaled)?];
        }
    }
    Ok(found)
}

/// C₁(…) + C₂(…) + …
fn gathered(value: &Expr) -> Result<Expr> {
    let open = expand(value)?;
    let (one, rest) = split_linear(&open, ONE)?;
    let (two, rest) = split_linear(&rest, TWO)?;
    let part = |constant: char, by: &Expr| -> Result<Expr> {
        let first = match by {
            Expr::Add(items) => items[0].clone(),
            other => other.clone(),
        };
        let moving = match split_coefficient(&first).1 {
            Expr::Mul(items) => mul(items.iter().filter(|item| item.has(T)).cloned().collect())?,
            other if other.has(T) => other,
            _ => int(1),
        };
        // (√2 − 1)·e^t rather than √2·e^t − e^t.
        let share = simplified(&expand(&div(by.clone(), moving.clone())?)?);
        let by = if share.has(T) { neat(by) } else { mul(vec![share, moving])? };
        mul(vec![Expr::Var(constant), by])
    };
    add(vec![part(ONE, &one)?, part(TWO, &two)?, rest])
}

fn eliminated(solver: &mut Solver, rows: &[Row; 2]) -> Result<[Expr; 2]> {
    let [across, up] = rows;
    // Whichever appears in the equation of the other one can go.
    let first = !across.y.is_zero();
    if !first && up.x.is_zero() {
        let mut alone = |row: &Row, own: &Expr, constant: char, x: bool| -> Result<Expr> {
            let mut inner = Solver { x: T, trail: Vec::new() };
            let family = inner.linear_first(own, &row.free)?;
            let steps = inner.trail.into_iter();
            let shown = |latex: String| if x { renamed(&latex) } else { latex };
            solver.trail.extend(steps.map(|step| Step { latex: shown(step.latex), ..step }));
            let [(value, None)] = &family.explicit[..] else { return Err(FAILED) };
            substitute(value, CONSTANT, &Expr::Var(constant))
        };
        return Ok([alone(across, &across.x, ONE, true)?, alone(up, &up.y, TWO, false)?]);
    }
    // For the one that stays, u′ = own·u + by·v + f, and v′ = back·u + other·v + g.
    let (own, by, f, back, other, g) = if first {
        (&across.x, &across.y, &across.free, &up.x, &up.y, &up.free)
    } else {
        (&up.y, &up.x, &up.free, &across.y, &across.x, &across.free)
    };
    let (u, v) = if first { ("x", "y") } else { ("y", "x") };
    let trace = simplified(&add(vec![own.clone(), other.clone()])?);
    let product = |a: &Expr, b: &Expr| mul(vec![a.clone(), b.clone()]);
    let determinant = simplified(&sub(product(own, other)?, product(by, back)?)?);
    let forced = add(vec![derivative(f, T)?, neg(product(other, f)?)?, product(by, g)?])?;
    let forced = simplified(&expand(&forced)?);
    let left = add(vec![Expr::Var(SECOND), neg(product(&trace, &Expr::Var(FIRST))?)?, product(&determinant, &y())?])?;
    let isolated = {
        let kept = sub(sub(Expr::Var(FIRST), product(own, &y())?)?, f.clone())?;
        let shown = print::latex(&simplified(&div(kept, by.clone())?));
        if first { renamed(&shown) } else { shown }
    };
    let equation = format!("{}={}", ordered(&left), print::latex(&forced));
    let equation = if first { renamed(&equation) } else { equation };
    solver.note(Rule::Elimination, format!("{v}={isolated}"));
    solver.note(Rule::Elimination, equation);
    let mut inner = Solver { x: T, trail: Vec::new() };
    let family = inner.second(&sub(left, forced)?)?;
    let shown = |latex: String| if first { renamed(&latex) } else { latex };
    solver.trail.extend(inner.trail.into_iter().map(|step| Step { latex: shown(step.latex), ..step }));
    let slope = derivative(&family, T)?;
    solver.note(Rule::Substitution, format!("{u}'={},\\quad {v}={isolated}", print::latex(&gathered(&slope)?)));
    let rest = sub(sub(slope, product(own, &family)?)?, f.clone())?;
    let second = expand(&div(rest, by.clone())?)?;
    Ok(if first { [family, second] } else { [second, family] })
}

fn holds(rows: &[Row; 2], found: &[Expr; 2]) -> Result<bool> {
    for (row, value) in rows.iter().zip(found) {
        let mut terms = vec![derivative(value, T)?];
        for (by, other) in [(&row.x, &found[0]), (&row.y, &found[1])] {
            terms.push(neg(mul(vec![by.clone(), other.clone()])?)?);
        }
        terms.push(neg(row.free.clone())?);
        let open = expand(&add(terms.clone())?).unwrap_or_else(|_| int(1));
        if !open.is_zero() && !vanishes_along(&terms, T) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn settled(found: &[Expr; 2], conditions: &[Condition]) -> Result<[Expr; 2]> {
    let rows = conditions.iter().map(|condition| {
        let there = expand(&substitute(&found[condition.of], T, &condition.place)?)?;
        let (a, rest) = split_linear(&there, ONE)?;
        let (b, rest) = split_linear(&rest, TWO)?;
        Ok((a, b, sub(condition.value.clone(), rest)?))
    });
    let rows: Vec<(Expr, Expr, Expr)> = rows.collect::<Result<_>>()?;
    let [(a, b, p), (c, d, q)] = &rows[..] else { return Err(FAILED) };
    let cross = |a: &Expr, d: &Expr, b: &Expr, c: &Expr| {
        sub(mul(vec![a.clone(), d.clone()])?, mul(vec![b.clone(), c.clone()])?).map(|value| simplified(&value))
    };
    let whole = cross(a, d, b, c)?;
    if whole.is_zero() || eval::vanishes(&whole) != Some(false) {
        return Err(FAILED);
    }
    let one = simplified(&div(cross(p, d, b, q)?, whole.clone())?);
    let two = simplified(&div(cross(a, q, p, c)?, whole)?);
    let put = |family: &Expr| Ok(neat(&expand(&substitute(&substitute(family, ONE, &one)?, TWO, &two)?)?));
    Ok([put(&found[0])?, put(&found[1])?])
}

pub fn solve(node: &Node, degrees: bool) -> Result<Couple> {
    let (rows, conditions) = read(node, degrees)?;
    let mut solver = Solver { x: T, trail: Vec::new() };
    let found = whole_constants(eliminated(&mut solver, &rows)?)?;
    let found = [gathered(&found[0])?, gathered(&found[1])?];
    if !holds(&rows, &found)? {
        return Err(FAILED);
    }
    solver.note(Rule::GeneralSolution, lines(&written(&found).0, 'l'));
    if conditions.is_empty() {
        return Ok(Couple { found, trail: solver.trail, settled: false });
    }
    let found = settled(&found, &conditions)?;
    if !holds(&rows, &found)? {
        return Err(FAILED);
    }
    solver.note(Rule::InitialConditions, lines(&written(&found).0, 'l'));
    Ok(Couple { found, trail: solver.trail, settled: true })
}

fn written(found: &[Expr; 2]) -> (Vec<String>, Vec<String>) {
    let each = |(name, value): (char, &Expr)| {
        let (latex, text) = print::separate_terms(value);
        (format!("{name}={latex}"), format!("{name}={text}"))
    };
    NAMES.into_iter().zip(found).map(each).unzip()
}

pub fn build(node: &Node, degrees: bool) -> Result<Calculation> {
    let Couple { found, settled, .. } = solve(node, degrees)?;
    debug_assert!(!settled || !found.iter().any(has_constant));
    let (latex, text) = written(&found);
    Ok(result(lines(&latex, 'l'), text.join("; "), String::new(), true, Notice::None))
}
