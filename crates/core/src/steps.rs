// SPDX-License-Identifier: GPL-3.0-only
//! The working behind a result, line by line. Each line names the rule it
//! uses, which the interface says in its own language. Adapted from LMath's
//! `desarrollo`.

use crate::algebra::*;
use crate::answer::Writer;
use crate::calculus::{self, derivative, primitive};
use crate::expr::{Expr, Trig, add, int, lower, mul, neg, pow, split_coefficient};
use crate::limit::{self, Limit, Point};
use crate::matrix::{self, Matrix, is_matrix};
use crate::num::{Nat, Rational};
use crate::solve::{Equation, Zeros, zeros};
use crate::stored::Stored;
use crate::syntax::{self, Constant, Model, Node, Operation, Relation, Side, main_variable};
use crate::{
    AngleUnit, EvaluationError, Options, conic, eval, numbers, ode, piecewise, print, rewrite, stats, workings,
};

type Result<T> = std::result::Result<T, EvaluationError>;

pub(crate) const NONE: EvaluationError = EvaluationError::NotSupported;
const MAX_STEPS: usize = 40;
const MAX_ROUNDS: usize = 14;
const MAX_LATEX: usize = 6000;
/// Terms of a sum or product worth writing one by one.
pub(crate) const MAX_TERMS: i64 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Given,
    Result,
    NextDerivative,
    // Derivatives
    Linearity,
    PowerRule,
    KnownDerivative,
    ProductRule,
    QuotientRule,
    ChainRule,
    LogarithmicDerivative,
    // Integrals
    KnownIntegral,
    ChangeOfVariable,
    ByParts,
    PartialFractions,
    Antiderivative,
    Barrow,
    // Limits and series
    Simplify,
    DirectSubstitution,
    Indeterminate,
    LHopital,
    ValuesAtPoint,
    Terms,
    // Equations
    StandardForm,
    Isolate,
    InverseFunction,
    Coefficients,
    Discriminant,
    QuadraticFormula,
    ZeroProduct,
    CriticalPoints,
    NotAllowed,
    CompleteSquare,
    // Matrices
    AugmentedMatrix,
    RowOperations,
    Cofactors,
    CharacteristicPolynomial,
    // Numbers and data
    Division,
    Prime,
    RationalRoot,
    Mean,
    Deviations,
    Sums,
    NormalEquations,
    Linearise,
    LeastSquares,
    Centre,
    // Differential equations
    DirectIntegration,
    LinearEquation,
    IntegratingFactor,
    Separate,
    ConstantSolutions,
    Bernoulli,
    ExactEquation,
    Homogeneous,
    Substitution,
    CharacteristicEquation,
    HomogeneousSolution,
    ParticularSolution,
    /// One unknown of a system in terms of the other.
    Elimination,
    GeneralSolution,
    InitialConditions,
    // Triangles
    AngleSum,
    CosineRule,
    SineRule,
    Area,
    NoTriangle,
    // Chance and samples
    Formula,
    Standardise,
    NormalCurve,
    CriticalValue,
    Freedom,
    StandardError,
    Margin,
    Hypothesis,
    Statistic,
    PValue,
    InOrder,
    Median,
    LowerHalf,
    UpperHalf,
    // Vectors and curves
    PartialDerivative,
    Eigenvectors,
    GramSchmidt,
    JordanChains,
    /// Differentiates both sides of an equation.
    BothSides,
    // Functions by pieces
    EachPiece,
    Continuity,
    SlopesFromEachSide,
    FromEachSide,
    SplitIntegral,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub rule: Rule,
    pub latex: String,
}

#[derive(Default)]
pub(crate) struct Trail(pub Vec<Step>);

impl Trail {
    pub fn note(&mut self, rule: Rule, latex: impl Into<String>) {
        let latex = latex.into();
        if self.0.last().is_none_or(|last| last.latex != latex) {
            self.0.push(Step { rule, latex });
        }
    }
}

/// How the result of an input is reached, or `NotSupported` when there is
/// nothing to explain.
pub fn steps(source: &str, options: Options) -> Result<Vec<Step>> {
    steps_with(source, options, &[])
}

pub fn steps_with(source: &str, options: Options, stored: &[Stored]) -> Result<Vec<Step>> {
    let result = crate::calculate_with(source, options, stored)?;
    let node = crate::read_with(source, options, stored)?.node;
    let node = node.ungrouped();
    let degrees = options.angle == AngleUnit::Degrees;
    let mut trail = Trail::default();
    if ode::is_differential(node) {
        trail.note(Rule::Given, syntax::to_latex(node));
        for step in ode::trail(node, degrees)? {
            trail.note(step.rule, step.latex);
        }
        if trail.0.last().is_none_or(|last| !matches!(last.rule, Rule::GeneralSolution | Rule::InitialConditions)) {
            trail.note(Rule::Result, result.latex);
        }
    } else {
        match piecewise::gathered(node, degrees)? {
            Some(changed) if !differentiates(node) => {
                trail.note(Rule::Given, syntax::to_latex(node));
                trail.note(Rule::EachPiece, syntax::to_latex(&changed));
                if piecewise::arguments(&changed).is_none() {
                    let mut rest = Trail::default();
                    explain(&mut rest, &changed, degrees)?;
                    trail.0.extend(rest.0.into_iter().skip_while(|step| step.rule == Rule::Given));
                }
            }
            _ => explain(&mut trail, node, degrees)?,
        }
        if !result.latex.is_empty() {
            trail.note(Rule::Result, result.latex);
        }
    }
    for step in &mut trail.0 {
        step.latex = syntax::commands(&step.latex);
    }
    if trail.0.len() > MAX_STEPS || trail.0.iter().any(|step| step.latex.len() > MAX_LATEX) {
        return Err(EvaluationError::ResourceLimit);
    }
    Ok(trail.0)
}

/// The derivative of a function by pieces has a working of its own.
fn differentiates(node: &Node) -> bool {
    matches!(node, Node::Call { operation: Operation::Derivative, arguments, .. } if arguments.len() == 1)
}

fn explain(trail: &mut Trail, node: &Node, degrees: bool) -> Result<()> {
    let go = |node: &Node| lower(node, degrees);
    match node {
        _ if piecewise::arguments(node).is_some() => Err(NONE),
        Node::Compare(left, relation, right) => {
            trail.note(Rule::Given, syntax::to_latex(node));
            let v = main_variable(node);
            compared(trail, Equation { left, right: Some(right), v, degrees }, *relation, false)
        }
        Node::System(equations) => {
            trail.note(Rule::Given, syntax::to_latex(node));
            system(trail, equations, degrees)
        }
        Node::Power(base, exponent) if is_matrix(base) => {
            if go(exponent)?.as_num().and_then(Rational::to_i64) != Some(-1) {
                return Err(NONE);
            }
            inverse(trail, &matrix::evaluate(base, degrees)?.matrix)
        }
        _ if matrix::bars(node, degrees).is_some() => {
            let Node::Apply(_, inside) = node else { return Err(NONE) };
            determinant(trail, &matrix::evaluate(inside, degrees)?.matrix)
        }
        Node::Call { operation, variable, side, arguments } => {
            let v = variable.unwrap_or_else(|| main_variable(&arguments[0]));
            called(trail, node, (*operation, v, *side), arguments, degrees)
        }
        _ => Err(NONE),
    }
}

/// Whether a sine or its like takes an unknown, whose slope in degrees is
/// not the one that the rules give.
pub(crate) fn waves(value: &Expr) -> bool {
    match value {
        Expr::Trig(_, x) | Expr::Arc(_, x) => x.has_unknowns(),
        other => other.children().into_iter().any(waves),
    }
}

pub(crate) fn called(
    trail: &mut Trail,
    node: &Node,
    (operation, v, side): (Operation, char, Side),
    arguments: &[Node],
    degrees: bool,
) -> Result<()> {
    let go = |node: &Node| lower(node, degrees);
    let body = &arguments[0];
    let calculus = matches!(
        operation,
        Operation::Derivative | Operation::Integral | Operation::Limit | Operation::Taylor | Operation::Tangent
    );
    if calculus && (piecewise::arguments(body).is_some() || piecewise::gathered(body, degrees)?.is_some()) {
        return workings::explained(trail, node, (operation, v, side), arguments, degrees);
    }
    if degrees && calculus && waves(&go(body)?) {
        return Err(NONE);
    }
    let given = |trail: &mut Trail| trail.note(Rule::Given, syntax::to_latex(node));
    match operation {
        Operation::Derivative => {
            let order = arguments.get(1).map_or(Ok(int(1)), go)?;
            let order = order.as_num().and_then(Rational::to_i64).filter(|n| (1..=4).contains(n)).ok_or(NONE)?;
            given(trail);
            let mut f = go(body)?;
            for round in 0..order {
                f = derived(trail, &f, v, round > 0)?;
            }
            Ok(())
        }
        Operation::Integral => {
            given(trail);
            let f = go(body)?;
            let found = integrated(trail, &f, v, arguments.len() == 3)?;
            if let [_, from, to] = arguments {
                let (from, to) = (syntax::to_latex(from), syntax::to_latex(to));
                trail.note(Rule::Barrow, format!("\\left[{}\\right]_{{{from}}}^{{{to}}}", print::latex(&found)));
                if let (Ok(a), Ok(b)) = (go(&arguments[1]), go(&arguments[2])) {
                    if let (Ok(low), Ok(high)) = (substitute(&found, v, &a), substitute(&found, v, &b)) {
                        trail.note(Rule::Barrow, format!("{}-{}", print::latex(&high), wrapped(&low)));
                    }
                }
            }
            Ok(())
        }
        Operation::Limit => {
            given(trail);
            approached(trail, &go(body)?, v, &arguments[1], side, degrees)
        }
        Operation::Taylor | Operation::Tangent => {
            let at = go(&arguments[1])?;
            let degree = if operation == Operation::Tangent { int(1) } else { go(&arguments[2])? };
            let degree = degree.as_num().and_then(Rational::to_i64).filter(|n| (0..=8).contains(n)).ok_or(NONE)?;
            given(trail);
            let mut f = go(body)?;
            let (unknown, place) = (syntax::letter_latex(v), print::latex(&at));
            for order in 0..=degree {
                let name = match order {
                    0..=3 => format!("f{}", "'".repeat(order as usize)),
                    n => format!("f^{{({n})}}"),
                };
                let value = simplified(&substitute(&f, v, &at)?);
                let (f_latex, value) = (print::latex(&f), print::latex(&value));
                trail.note(
                    Rule::ValuesAtPoint,
                    format!("{name}({unknown})={f_latex},\\quad {name}\\!\\left({place}\\right)={value}"),
                );
                if order < degree {
                    f = simplified(&derivative(&f, v)?);
                }
            }
            let formula = if operation == Operation::Tangent {
                "y=f(a)+f'(a)\\,(x-a)"
            } else {
                "\\sum_{k=0}^{n}\\frac{f^{(k)}(a)}{k!}\\,(x-a)^{k}"
            };
            trail.note(Rule::Substitution, formula);
            Ok(())
        }
        Operation::Sum | Operation::Product => {
            let whole = |node: &Node| go(node).ok()?.as_num().filter(|q| q.is_integer())?.to_i64();
            let (from, to) = (whole(&arguments[1]).ok_or(NONE)?, whole(&arguments[2]).ok_or(NONE)?);
            if to < from || to - from >= MAX_TERMS {
                return Err(NONE);
            }
            given(trail);
            let f = go(body)?;
            let terms = (from..=to).map(|n| substitute(&f, v, &int(n))).collect::<Result<Vec<_>>>()?;
            let shown = if operation == Operation::Sum {
                joined(terms.iter().map(print::latex))
            } else {
                terms.iter().map(wrapped).collect::<Vec<_>>().join("\\cdot ")
            };
            trail.note(Rule::Terms, shown);
            Ok(())
        }
        Operation::Solve | Operation::ComplexSolve => {
            let complex = operation == Operation::ComplexSolve;
            match body.ungrouped() {
                Node::Compare(left, relation, right) if !complex || *relation == Relation::Equal => {
                    trail.note(Rule::Given, syntax::to_latex(body));
                    compared(trail, Equation { left, right: Some(right), v, degrees }, *relation, complex)
                }
                Node::System(equations) if !complex => {
                    trail.note(Rule::Given, syntax::to_latex(body));
                    system(trail, equations, degrees)
                }
                Node::Compare(..) | Node::Chain(..) | Node::System(_) => Err(NONE),
                left => {
                    trail.note(Rule::Given, format!("{}=0", syntax::to_latex(left)));
                    compared(trail, Equation { left, right: None, v, degrees }, Relation::Equal, complex)
                }
            }
        }
        Operation::Gcd => {
            let whole =
                |node: &Node| Ok(go(node)?.as_num().filter(|q| q.is_integer()).ok_or(NONE)?.numerator().clone());
            let values = arguments.iter().map(whole).collect::<Result<Vec<Nat>>>()?;
            given(trail);
            let mut total = values[0].clone();
            for next in &values[1..] {
                let (mut a, mut b) = if total < *next { (next.clone(), total) } else { (total, next.clone()) };
                while !b.is_zero() {
                    let (quotient, rest) = a.divmod(&b);
                    trail.note(Rule::Division, format!("{a}={b}\\cdot {quotient}+{rest}"));
                    (a, b) = (b, rest);
                    if trail.0.len() > MAX_STEPS {
                        return Err(EvaluationError::ResourceLimit);
                    }
                }
                total = a;
            }
            Ok(())
        }
        Operation::Factor => factorised(trail, node, &go(body)?),
        Operation::Apart => split(trail, node, body, v, degrees),
        Operation::Complete => squared(trail, node, &go(body)?),
        Operation::Determinant => determinant(trail, &matrix::evaluate(body, degrees)?.matrix),
        Operation::Rank | Operation::Reduced => {
            reduced(trail, &matrix::evaluate(body, degrees)?.matrix, None)?;
            Ok(())
        }
        Operation::Eigenvalues => {
            let matrix = matrix::evaluate(body, degrees)?.matrix;
            given(trail);
            characteristic(trail, &matrix)
        }
        Operation::Conic => conic_section(trail, body, degrees),
        Operation::Mean | Operation::Variance(_) | Operation::Deviation(_) => {
            spread(trail, operation, &stats::numbers(arguments, degrees)?)
        }
        Operation::Regression(model) => fitted(trail, model, arguments, degrees),
        _ => workings::explained(trail, node, (operation, v, side), arguments, degrees),
    }
}

/// The characteristic polynomial and then its factors.
pub(crate) fn characteristic(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    let characteristic = matrix.characteristic()?;
    let unknown = Expr::Var('λ');
    let wide = print::latex(&from_poly(&characteristic, &unknown)?);
    trail.note(Rule::CharacteristicPolynomial, format!("\\det(\\lambda I-A)={wide}=0"));
    trail.note(Rule::ZeroProduct, format!("{}=0", print::latex(&factored(&from_poly(&characteristic, &unknown)?)?)));
    Ok(())
}

/// A factor of a product, in brackets when it needs them.
pub(crate) fn wrapped(value: &Expr) -> String {
    let shown = print::latex(value);
    if matches!(value, Expr::Add(_)) || shown.starts_with('-') { bracketed(&shown) } else { shown }
}

pub(crate) fn bracketed(shown: &str) -> String {
    format!("\\left({shown}\\right)")
}

pub(crate) fn joined(terms: impl Iterator<Item = String>) -> String {
    let mut line = String::new();
    for term in terms {
        if !line.is_empty() && !term.starts_with('-') {
            line.push('+');
        }
        line.push_str(&term);
    }
    line
}

/// An expression with derivatives or integrals still to be worked out.
#[derive(Clone, Debug)]
enum Work {
    Done(Expr),
    Pending(Expr),
    Sum(Vec<Work>),
    Product(Vec<Work>),
    /// The top over an expression already known.
    Over(Box<Work>, Expr),
}

impl Work {
    /// Joins the parts that have nothing left to work out.
    fn settled(self) -> Result<Work> {
        let value = |items: &[Work]| {
            items
                .iter()
                .map(|item| if let Work::Done(e) = item { Some(e.clone()) } else { None })
                .collect::<Option<_>>()
        };
        Ok(match self {
            Work::Sum(items) => {
                let items = items.into_iter().map(Work::settled).collect::<Result<Vec<_>>>()?;
                if let Some(terms) = value(&items) {
                    return Ok(Work::Done(add(terms)?));
                }
                let zero = |item: &Work| matches!(item, Work::Done(e) if e.is_zero());
                let mut items: Vec<Work> = items.into_iter().filter(|item| !zero(item)).collect();
                if items.len() == 1 { items.remove(0) } else { Work::Sum(items) }
            }
            Work::Product(items) => {
                let mut flat = Vec::new();
                for item in items {
                    match item.settled()? {
                        Work::Product(inside) => flat.extend(inside),
                        other => flat.push(other),
                    }
                }
                if let Some(factors) = value(&flat) {
                    return Ok(Work::Done(mul(factors)?));
                }
                let (numbers, mut others): (Vec<_>, Vec<_>) =
                    flat.into_iter().partition(|item| matches!(item, Work::Done(Expr::Num(_))));
                let number = mul(value(&numbers).expect("only numbers"))?;
                if number.is_zero() {
                    return Ok(Work::Done(number));
                }
                if number != int(1) {
                    others.insert(0, Work::Done(number));
                }
                if others.len() == 1 { others.remove(0) } else { Work::Product(others) }
            }
            Work::Over(top, below) => match top.settled()? {
                Work::Done(top) => Work::Done(div(top, below)?),
                top => Work::Over(Box::new(top), below),
            },
            other => other,
        })
    }

    fn next(&self) -> Option<&Expr> {
        match self {
            Work::Done(_) => None,
            Work::Pending(e) => Some(e),
            Work::Sum(items) | Work::Product(items) => items.iter().find_map(Work::next),
            Work::Over(top, _) => top.next(),
        }
    }

    fn each(self, change: &mut dyn FnMut(Expr) -> Result<Work>) -> Result<Work> {
        let mut all = |items: Vec<Work>| items.into_iter().map(|item| item.each(change)).collect::<Result<Vec<_>>>();
        Ok(match self {
            Work::Done(e) => Work::Done(e),
            Work::Pending(e) => change(e)?,
            Work::Sum(items) => Work::Sum(all(items)?),
            Work::Product(items) => Work::Product(all(items)?),
            Work::Over(top, below) => Work::Over(Box::new(top.each(change)?), below),
        })
    }

    fn latex(&self, pending: &dyn Fn(&Expr) -> String) -> String {
        match self {
            Work::Done(e) => print::latex(e),
            Work::Pending(e) => pending(e),
            Work::Sum(items) => joined(items.iter().map(|item| item.latex(pending))),
            Work::Product(items) => {
                let mut line = String::new();
                for item in items {
                    let shown = match item {
                        Work::Done(e) if e.as_num().is_some_and(Rational::is_one) => continue,
                        Work::Done(e)
                            if line.is_empty() && e.as_num().is_some_and(|q| *q == Rational::from_i64(-1)) =>
                        {
                            line.push('-');
                            continue;
                        }
                        Work::Done(e) if line.is_empty() && !matches!(e, Expr::Add(_)) => print::latex(e),
                        Work::Done(e) => wrapped(e),
                        Work::Sum(_) => bracketed(&item.latex(pending)),
                        _ => item.latex(pending),
                    };
                    if !line.is_empty() && line != "-" {
                        line.push_str("\\cdot ");
                    }
                    line.push_str(&shown);
                }
                line
            }
            Work::Over(top, below) => format!("\\frac{{{}}}{{{}}}", top.latex(pending), print::latex(below)),
        }
    }
}

/// `(top, bottom)` of a product with negative powers of the unknown.
fn quotient(f: &Expr, v: char) -> Result<Option<(Expr, Expr)>> {
    let items = if let Expr::Mul(items) = f { items.clone() } else { vec![f.clone()] };
    let below = |item: &Expr| matches!(item, Expr::Pow(base, e) if base.has(v) && e.as_num().is_some_and(Rational::is_negative));
    let (bottom, top): (Vec<_>, Vec<_>) = items.into_iter().partition(below);
    if bottom.is_empty() {
        return Ok(None);
    }
    Ok(Some((mul(top)?, pow(mul(bottom)?, int(-1))?)))
}

/// One rule of derivation.
fn slope(f: &Expr, v: char) -> Result<(Rule, Work)> {
    let pending = |e: &Expr| if e.has(v) { Work::Pending(e.clone()) } else { Work::Done(int(0)) };
    if !f.has(v) {
        return Ok((Rule::Linearity, Work::Done(int(0))));
    }
    if let Expr::Var(_) = f {
        return Ok((Rule::PowerRule, Work::Done(int(1))));
    }
    if let Expr::Add(items) = f {
        let term = |item: &Expr| {
            let (c, rest) = split_coefficient(item);
            Work::Product(vec![Work::Done(Expr::Num(c)), pending(&rest)])
        };
        return Ok((Rule::Linearity, Work::Sum(items.iter().map(term).collect())));
    }
    if let Expr::Mul(items) = f {
        let (inside, outside): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|item| item.has(v));
        if !outside.is_empty() {
            return Ok((Rule::Linearity, Work::Product(vec![Work::Done(mul(outside)?), pending(&mul(inside)?)])));
        }
        if let Some((top, bottom)) = quotient(f, v)? {
            let first = Work::Product(vec![pending(&top), Work::Done(bottom.clone())]);
            let second = Work::Product(vec![Work::Done(int(-1)), Work::Done(top.clone()), pending(&bottom)]);
            let square = match bottom {
                Expr::Add(_) => Expr::Pow(Box::new(bottom), Box::new(int(2))),
                other => pow(other, int(2))?,
            };
            let terms = if top.has(v) { vec![first, second] } else { vec![second] };
            return Ok((Rule::QuotientRule, Work::Over(Box::new(Work::Sum(terms)), square)));
        }
        let terms = (0..inside.len()).map(|at| {
            let factor = |(i, item): (usize, &Expr)| if i == at { pending(item) } else { Work::Done(item.clone()) };
            Work::Product(inside.iter().enumerate().map(factor).collect())
        });
        return Ok((Rule::ProductRule, Work::Sum(terms.collect())));
    }
    if let Expr::Pow(base, exponent) = f {
        if base.has(v) && exponent.has(v) {
            let inside = mul(vec![(**exponent).clone(), crate::expr::ln((**base).clone())?])?;
            return Ok((Rule::LogarithmicDerivative, Work::Product(vec![Work::Done(f.clone()), pending(&inside)])));
        }
    }
    let (inside, power) = match f {
        Expr::Pow(base, exponent) if !exponent.has(v) => (base, true),
        Expr::Pow(_, inside) | Expr::Trig(_, inside) | Expr::Arc(_, inside) => (inside, false),
        Expr::Ln(inside) | Expr::Log(_, inside) | Expr::Abs(inside) => (inside, false),
        _ => return Err(NONE),
    };
    let known = if power { Rule::PowerRule } else { Rule::KnownDerivative };
    if matches!(**inside, Expr::Var(_)) {
        return Ok((known, Work::Done(derivative(f, v)?)));
    }
    let w = hidden(0);
    let outer =
        derivative(&map(f, &mut |child| Ok(if child == &**inside { Expr::Var(w) } else { child.clone() }))?, w)?;
    let outer = substitute(&outer, w, inside)?;
    Ok((Rule::ChainRule, Work::Product(vec![Work::Done(outer), pending(inside)])))
}

fn derived(trail: &mut Trail, f: &Expr, v: char, again: bool) -> Result<Expr> {
    let mark = |e: &Expr| format!("\\left({}\\right)'", print::latex(e));
    let mut work = Work::Pending(f.clone());
    if again {
        trail.note(Rule::NextDerivative, work.latex(&mark));
    }
    for _ in 0..MAX_ROUNDS {
        let Some(next) = work.next() else { break };
        let rule = slope(next, v)?.0;
        work = work
            .each(&mut |e| {
                let (own, found) = slope(&e, v)?;
                Ok(if own == rule { found } else { Work::Pending(e) })
            })?
            .settled()?;
        trail.note(rule, work.latex(&mark));
    }
    Ok(simplified(&derivative(f, v)?))
}

fn integrated(trail: &mut Trail, f: &Expr, v: char, bounded: bool) -> Result<Expr> {
    let whole = primitive(f, v).ok_or(NONE)?;
    let unknown = syntax::letter_latex(v);
    let mark = |e: &Expr| format!("\\int {}\\,d{unknown}", wrapped(e));
    let mut work = Work::Pending(f.clone());
    if bounded {
        trail.note(Rule::Antiderivative, work.latex(&mark));
    }
    for round in 0..MAX_ROUNDS {
        let Some(next) = work.next().cloned() else { break };
        let (rule, found, note) = if round + 1 == MAX_ROUNDS { known(&next, v)? } else { area(&next, v)? };
        if let Some(note) = note {
            trail.note(rule, note);
        }
        // The other integrals of the same kind go with it; those with a note of their own wait.
        let alone = !matches!(rule, Rule::KnownIntegral | Rule::Linearity);
        let mut first = Some(found);
        work = work
            .each(&mut |e| {
                if let Some(found) = first.take() {
                    return Ok(found);
                }
                if alone {
                    return Ok(Work::Pending(e));
                }
                let (own, found, _) = area(&e, v)?;
                Ok(if own == rule { found } else { Work::Pending(e) })
            })?
            .settled()?;
        trail.note(rule, work.latex(&mark));
    }
    Ok(whole)
}

fn known(f: &Expr, v: char) -> Result<(Rule, Work, Option<String>)> {
    Ok((Rule::KnownIntegral, Work::Done(primitive(f, v).ok_or(NONE)?), None))
}

/// One rule of integration, with the note that explains it when it needs one.
fn area(f: &Expr, v: char) -> Result<(Rule, Work, Option<String>)> {
    let solvable = |e: &Expr| primitive(e, v).is_some();
    let pending = |e: Expr| if e.has(v) { Ok(Work::Pending(e)) } else { Ok(Work::Done(mul(vec![e, Expr::Var(v)])?)) };
    let logarithm = matches!(f, Expr::Ln(_) | Expr::Log(..) | Expr::Arc(..));
    if !f.has(v) || !logarithm && calculus::listed(f, v) {
        return known(f, v);
    }
    if let Expr::Mul(items) = f {
        let (inside, outside): (Vec<_>, Vec<_>) = items.iter().cloned().partition(|item| item.has(v));
        if !outside.is_empty() {
            let work = Work::Product(vec![Work::Done(mul(outside)?), pending(mul(inside)?)?]);
            return Ok((Rule::Linearity, work, None));
        }
    }
    if let Expr::Add(items) = f {
        if items.iter().all(solvable) {
            let term = |item: &Expr| {
                let (c, rest) = split_coefficient(item);
                Ok(Work::Product(vec![Work::Done(Expr::Num(c)), pending(rest)?]))
            };
            return Ok((Rule::Linearity, Work::Sum(items.iter().map(term).collect::<Result<_>>()?), None));
        }
    }
    let unknown = syntax::letter_latex(v);
    if let Some((top, bottom)) = fraction(f, v) {
        let slope = bottom.derivative();
        // k·u′/u is k·ln|u|; splitting u′ into its terms would lead back here.
        if bottom.degree() > 1 && top.degree() == slope.degree() {
            if let Some(k) = top.lead().div(&slope.lead()).filter(|k| slope.scale(k) == top) {
                let letter = if v == 'u' || f.has('u') { 't' } else { 'u' };
                let inner = div(Expr::Num(k), Expr::Var(letter))?;
                let note = format!(
                    "{letter}={},\\quad d{letter}={}\\,d{unknown}\\\\[4pt]\\int {}\\,d{letter}={}",
                    print::latex(&from_poly(&bottom, &Expr::Var(v))?),
                    wrapped(&from_poly(&slope, &Expr::Var(v))?),
                    print::latex(&inner),
                    print::latex(&primitive(&inner, letter).ok_or(NONE)?),
                );
                let whole = primitive(f, v).ok_or(NONE)?;
                return Ok((Rule::ChangeOfVariable, Work::Done(whole), Some(rows(&note))));
            }
        }
        if bottom.degree() > 0 {
            // The terms of the primitive tell which fractions the quotient splits into.
            let items = if let Some(Expr::Add(items)) = primitive(f, v) { items } else { Vec::new() };
            let split = items.iter().map(|item| partial(&derivative(item, v)?, v)).collect::<Result<Vec<_>>>()?;
            let bare = |e: &Expr| split_coefficient(e).1;
            let whole = div(from_poly(&top, &Expr::Var(v))?, from_poly(&bottom, &Expr::Var(v))?)?;
            if split.len() > 1 && split.iter().all(|part| solvable(part) && bare(part) != bare(&whole)) {
                let terms = split.into_iter().map(pending).collect::<Result<_>>()?;
                return Ok((Rule::PartialFractions, Work::Sum(terms), None));
            }
            // A number over a quadratic is an arctangent, with no change of variable to show.
            if top.degree() == 0 && bottom.degree() == 2 {
                return known(f, v);
            }
        }
        let wide = expand(f)?;
        if wide != *f && solvable(&wide) {
            return Ok((Rule::Linearity, pending(wide)?, None));
        }
    }
    if let Some((u, inner, w)) = calculus::change(f, v) {
        let letter = if v == 'u' || f.has('u') { 't' } else { 'u' };
        let named = |e: &Expr| substitute(e, w, &Expr::Var(letter)).map(|e| print::latex(&e));
        let over = primitive(&inner, w).ok_or(NONE)?;
        let shown = print::latex(&u);
        let slope = simplified(&derivative(&u, v)?);
        let slope = if slope == int(1) { String::new() } else { format!("{}\\,", wrapped(&slope)) };
        let note = format!(
            "{letter}={shown},\\quad d{letter}={slope}d{unknown}\\\\[4pt]\\int {}\\,d{letter}={}",
            bracketed_sum(&named(&inner)?, &inner),
            named(&over)?,
        );
        return Ok((Rule::ChangeOfVariable, Work::Done(substitute(&over, w, &u)?), Some(rows(&note))));
    }
    if let Some((u, g, next)) = calculus::split_by_parts(f, v).filter(|(_, _, next)| solvable(next)) {
        let slope = simplified(&derivative(&u, v)?);
        let rest = simplified(&div(f.clone(), u.clone())?);
        let one = |e: &Expr| if *e == int(1) { String::new() } else { format!("{}\\,", wrapped(e)) };
        let note = format!(
            "u={},\\quad dv={}d{unknown}\\\\[4pt]du={}d{unknown},\\quad v={}",
            print::latex(&u),
            one(&rest),
            one(&slope),
            print::latex(&g),
        );
        let work =
            Work::Sum(vec![Work::Done(mul(vec![u, g])?), Work::Product(vec![Work::Done(int(-1)), pending(next)?])]);
        return Ok((Rule::ByParts, work, Some(rows(&note))));
    }
    let wide = expand(f)?;
    if wide != *f && matches!(wide, Expr::Add(_)) && solvable(&wide) {
        return Ok((Rule::Linearity, pending(wide)?, None));
    }
    known(f, v)
}

/// A quotient as 1/(2(x − 1)), with its number outside both polynomials.
fn partial(value: &Expr, v: char) -> Result<Expr> {
    let Some((top, bottom)) = fraction(value, v) else { return Ok(value.clone()) };
    let ((a, top), (b, bottom)) = (top.primitive(), bottom.primitive());
    let number = Expr::Num(a.div(&b).ok_or(NONE)?);
    let unknown = Expr::Var(v);
    mul(vec![number, from_poly(&top, &unknown)?, pow(from_poly(&bottom, &unknown)?, int(-1))?])
}

fn bracketed_sum(shown: &str, value: &Expr) -> String {
    if matches!(value, Expr::Add(_)) { bracketed(shown) } else { shown.to_owned() }
}

pub(crate) fn rows(lines: &str) -> String {
    format!("\\begin{{array}}{{@{{}}l@{{}}}}{lines}\\end{{array}}")
}

fn approached(trail: &mut Trail, f: &Expr, v: char, at: &Node, side: Side, degrees: bool) -> Result<()> {
    let point = crate::operate::point(at, degrees)?;
    let find = |f: &Expr| match side {
        Side::Both => limit::limit(f, v, &point),
        side => limit::one_sided(f, v, &point, side == Side::Left),
    };
    if let Point::At(at) = &point {
        if let Ok(value) = substitute(f, v, at) {
            if !value.has_unknowns() && eval::approximate_briefly(&value).is_ok() {
                trail.note(Rule::DirectSubstitution, print::latex(&value));
                return Ok(());
            }
        }
    }
    let expected = find(f)?;
    let mark = match side {
        Side::Both => "",
        Side::Left => "^{-}",
        Side::Right => "^{+}",
    };
    let name = format!("\\lim_{{{}\\to {}{mark}}}", syntax::letter_latex(v), syntax::to_latex(at));
    let mut now = f.clone();
    for round in 0..5 {
        let Some((top, bottom)) = quotient(&now, v)? else { break };
        let kind = match (find(&top), find(&bottom)) {
            (Ok(Limit::Value(a)), Ok(Limit::Value(b))) if a.is_zero() && b.is_zero() => "\\frac{0}{0}",
            (Ok(Limit::Infinite(_)), Ok(Limit::Infinite(_))) => "\\frac{\\infty}{\\infty}",
            _ if round == 0 => return Err(NONE),
            _ => break,
        };
        trail.note(Rule::Indeterminate, format!("{name}{}\\to {kind}", print::latex(&now)));
        let (up, down) = (simplified(&derivative(&top, v)?), simplified(&derivative(&bottom, v)?));
        now = simplified(&div(up.clone(), down.clone())?);
        if find(&now).ok().as_ref() != Some(&expected) {
            break;
        }
        if down != int(1) {
            trail.note(Rule::LHopital, format!("{name}\\frac{{{}}}{{{}}}", print::latex(&up), print::latex(&down)));
        }
        let rule = if down == int(1) { Rule::LHopital } else { Rule::Simplify };
        trail.note(rule, format!("{name}{}", wrapped(&now)));
    }
    if trail.0.len() < 2 { Err(NONE) } else { Ok(()) }
}

fn compared(trail: &mut Trail, equation: Equation, relation: Relation, complex: bool) -> Result<()> {
    let writer = Writer {
        options: Options {
            angle: if equation.degrees { AngleUnit::Degrees } else { AngleUnit::Radians },
            ..Options::default()
        },
    };
    if workings::equation(trail, &writer, (equation.left, relation, equation.right), equation.v)?.is_some() {
        return Ok(());
    }
    let v = equation.v;
    if relation == Relation::NotEqual {
        return Err(NONE);
    }
    let sign = syntax::relation_latex(relation);
    let f = equation.difference()?;
    if !f.has(v) {
        return Err(NONE);
    }
    let (top, bottom) = together(&f)?;
    let top = expand(&top)?;
    if bottom.has(v) {
        trail.note(Rule::NotAllowed, format!("{}\\ne 0", print::latex(&factored(&bottom).unwrap_or(bottom.clone()))));
    }
    if relation == Relation::Equal && matches!(zeros(&top, v, 0), Some(Zeros::Everywhere)) {
        return identity(trail, &equation, &f);
    }
    if relation != Relation::Equal {
        let whole = if bottom.has(v) { div(top.clone(), bottom.clone())? } else { f.clone() };
        let shown = factored(&whole).unwrap_or(whole);
        trail.note(Rule::StandardForm, format!("{}{sign}0", print::latex(&shown)));
        let Some(Zeros::At(mut found)) = zeros(&top, v, 0) else { return Err(NONE) };
        if bottom.has(v) {
            let Some(Zeros::At(more)) = zeros(&bottom, v, 0) else { return Err(NONE) };
            found.extend(more);
        }
        if found.iter().any(|root| root.period.is_some() || !root.exact) {
            return Err(NONE);
        }
        if !found.is_empty() {
            let shown = found.iter().map(|root| format!("{}={}", syntax::letter_latex(v), print::latex(&root.value)));
            trail.note(Rule::CriticalPoints, shown.collect::<Vec<_>>().join(",\\quad "));
        }
        return Ok(());
    }
    // sin 5x = sin 2x, as the product that the difference is.
    if let Ok(Some(product @ Expr::Mul(_))) = rewrite::product_of_waves(&top) {
        let turning = |item: &&Expr| matches!(item, Expr::Trig(..)) && item.has(v);
        if rewrite::factors_of(&product).iter().filter(turning).count() == 2 {
            trail.note(Rule::StandardForm, format!("{}=0", print::latex(&top)));
            trail.note(Rule::ZeroProduct, format!("{}=0", print::latex(&product)));
            return Ok(());
        }
    }
    algebraic(trail, &top, v, (complex, !equation.degrees), 0)
}

/// Both sides written in the same way, or their difference as nothing.
fn identity(trail: &mut Trail, equation: &Equation, f: &Expr) -> Result<()> {
    let right = equation.right.map_or(Ok(int(0)), |right| lower(right, equation.degrees))?;
    let left = lower(equation.left, equation.degrees)?;
    let flat = |side: &Expr| rewrite::waves(side, true);
    match (flat(&left), flat(&right)) {
        (Ok(one), Ok(other)) if one == other => {
            let side = print::latex(&one);
            trail.note(Rule::Simplify, format!("{side}={side}"));
        }
        _ => {
            trail.note(Rule::StandardForm, format!("{}=0", print::latex(f)));
            trail.note(Rule::Simplify, "0=0");
        }
    }
    Ok(())
}

/// `f = 0`, where `f` has no denominators.
fn algebraic(trail: &mut Trail, f: &Expr, v: char, (complex, turns): (bool, bool), depth: usize) -> Result<()> {
    let name = syntax::letter_latex(v);
    let unknown = Expr::Var(v);
    if let Some(parts) = coefficients(f, v) {
        let negative = |lead: &Expr| lead.as_num().is_some_and(Rational::is_negative);
        let parts = if parts.last().is_some_and(negative) {
            parts.into_iter().map(neg).collect::<Result<Vec<_>>>()?
        } else {
            parts
        };
        let shown = |parts: &[Expr]| -> Result<String> {
            let terms = parts.iter().enumerate().rev().filter(|(_, c)| !c.is_zero());
            let terms = terms.map(|(n, c)| mul(vec![c.clone(), pow(unknown.clone(), int(n as i64))?]));
            Ok(joined(terms.collect::<Result<Vec<_>>>()?.iter().map(print::latex)))
        };
        let standard = format!("{}=0", shown(&parts)?);
        return match &parts[..] {
            [b, a] => {
                let left = mul(vec![a.clone(), unknown])?;
                trail.note(Rule::Isolate, format!("{}={}", print::latex(&left), print::latex(&neg(b.clone())?)));
                Ok(())
            }
            [c, b, a] if b.is_zero() => {
                let square = simplified(&div(neg(c.clone())?, a.clone())?);
                trail.note(Rule::Isolate, format!("{name}^{{2}}={}", print::latex(&square)));
                Ok(())
            }
            [c, b, a] => {
                trail.note(Rule::StandardForm, standard);
                let [a_, b_, c_] = [a, b, c].map(print::latex);
                trail.note(Rule::Coefficients, format!("a={a_},\\quad b={b_},\\quad c={c_}"));
                let square = pow(b.clone(), int(2))?;
                let under = expand(&add(vec![square, mul(vec![int(-4), a.clone(), c.clone()])?])?)?;
                let [a_, b_, c_] = [a, b, c].map(wrapped);
                let under_ = print::latex(&under);
                trail.note(
                    Rule::Discriminant,
                    format!("\\Delta =b^{{2}}-4ac={}^{{2}}-4\\cdot {a_}\\cdot {c_}={under_}", b_),
                );
                let sign = if under.has_unknowns() { None } else { eval::sign(&under)? };
                if sign == Some(std::cmp::Ordering::Less) && !complex {
                    trail.note(Rule::Discriminant, "\\Delta <0");
                    return Ok(());
                }
                let minus = print::latex(&neg(b.clone())?);
                trail.note(
                    Rule::QuadraticFormula,
                    format!("{name}=\\frac{{-b\\pm \\sqrt{{\\Delta }}}}{{2a}}=\\frac{{{minus}\\pm \\sqrt{{{under_}}}}}{{2\\cdot {a_}}}"),
                );
                Ok(())
            }
            _ => {
                trail.note(Rule::StandardForm, standard);
                products(trail, f, v, turns)
            }
        };
    }
    // One function repeated: e^(2x) − 3e^x + 2 is a polynomial in e^x.
    let w = hidden(depth);
    for kernel in parts(f, v).into_iter().filter(|part| !matches!(part, Expr::Var(_)) && polynomial(part, v).is_none())
    {
        let Ok(inner) = replace_kernel(f, &kernel, &Expr::Var(w)) else { continue };
        if inner.has(v) || polynomial(&inner, w).is_none_or(|p| p.degree() == 0) {
            continue;
        }
        let Some(Zeros::At(found)) = zeros(&inner, w, depth + 1) else { continue };
        let shown = print::latex(&if turns { kernel.clone() } else { crate::expr::in_degrees(&kernel)? });
        if polynomial(&inner, w).is_some_and(|p| p.degree() > 1) {
            let letter = if v == 'u' { 't' } else { 'u' };
            trail.note(Rule::Substitution, format!("{letter}={shown}"));
            algebraic(trail, &substitute(&inner, w, &Expr::Var(letter))?, letter, (false, turns), depth + 1)?;
        }
        if found.is_empty() {
            return Ok(());
        }
        let values = found.iter().map(|root| format!("{shown}={}", print::latex(&root.value)));
        trail.note(Rule::Isolate, values.collect::<Vec<_>>().join(",\\quad "));
        let back: Vec<String> = found.iter().filter_map(|root| undone(&kernel, &root.value, turns)).collect();
        if back.len() == found.len() {
            trail.note(Rule::InverseFunction, back.join(",\\quad "));
        }
        return Ok(());
    }
    products(trail, f, v, turns)
}

/// g(w) = c turned into w = ….
fn undone(kernel: &Expr, value: &Expr, radians: bool) -> Option<String> {
    let c = print::latex(value);
    let sign = eval::sign(value).ok()??;
    let positive = sign == std::cmp::Ordering::Greater;
    Some(match kernel {
        Expr::Trig(function, inside) => {
            let beyond = sub(int(1), pow(value.clone(), int(2)).ok()?).ok()?;
            if *function != Trig::Tan && eval::sign(&beyond).ok()?? == std::cmp::Ordering::Less {
                return None;
            }
            let inside = if radians {
                (**inside).clone()
            } else {
                mul(vec![(**inside).clone(), int(180), pow(pi(), int(-1)).ok()?]).ok()?
            };
            let w = print::latex(&inside);
            let half = if radians { "\\pi " } else { "180^{\\circ}" };
            let turn = if radians { "2\\pi n" } else { "360^{\\circ}n" };
            let c = &print::latex(value);
            let back = |name: &str| syntax::applied(name, c);
            match function {
                Trig::Sin => format!("{w}={0}+{turn},\\quad {w}={half}-{0}+{turn}", back("\\arcsin")),
                Trig::Cos => format!("{w}=\\pm {}+{turn}", back("\\arccos")),
                Trig::Tan => format!("{w}={}+{half}n", back("\\arctan")),
            }
        }
        Expr::Ln(inside) => format!("{}=e^{{{c}}}", print::latex(inside)),
        Expr::Log(base, inside) => format!("{}={}^{{{c}}}", print::latex(inside), wrapped(base)),
        Expr::Abs(inside) if positive => format!("{}=\\pm {}", print::latex(inside), wrapped(value)),
        Expr::Pow(base, inside) if inside.has_unknowns() && !base.has_unknowns() && positive => {
            let name = if **base == Expr::Const(Constant::E) {
                "\\ln".into()
            } else {
                format!("\\log_{{{}}}", print::latex(base))
            };
            format!("{}={name}\\!\\left({c}\\right)", print::latex(inside))
        }
        Expr::Pow(inside, power) if *power.as_num()? == Rational::fraction(1, 2) && positive => {
            format!("{}={}^{{2}}", print::latex(inside), wrapped(value))
        }
        _ => return None,
    })
}

fn products(trail: &mut Trail, f: &Expr, v: char, radians: bool) -> Result<()> {
    let form = factored(f)?;
    let form = if radians { form } else { crate::expr::in_degrees(&form)? };
    let Expr::Mul(items) = &form else { return Err(NONE) };
    let each: Vec<String> = items
        .iter()
        .filter(|item| item.has(v))
        .map(|item| if let Expr::Pow(base, e) = item { if e.as_num().is_some() { base } else { item } } else { item })
        .map(|item| format!("{}=0", print::latex(item)))
        .collect();
    trail.note(Rule::ZeroProduct, format!("{}=0", print::latex(&form)));
    trail.note(Rule::ZeroProduct, each.join(",\\quad "));
    Ok(())
}

fn system(trail: &mut Trail, equations: &[Node], degrees: bool) -> Result<()> {
    let mut names: Vec<char> = equations.iter().flat_map(Node::variables).collect();
    names.sort_by_key(|name| crate::syntax::preference(*name));
    names.dedup();
    if names.len() > 6 {
        return Err(NONE);
    }
    let mut table = Vec::new();
    let mut differences = Vec::new();
    for equation in equations {
        let Node::Compare(left, Relation::Equal, right) = equation.ungrouped() else { return Err(NONE) };
        differences.push(expand(&Equation { left, right: Some(right), v: 'x', degrees }.difference()?)?);
    }
    let straight =
        |f: &Expr| names.iter().all(|name| f.has(*name) <= linear(f, *name).is_some_and(|(a, _)| !a.has_unknowns()));
    if !differences.iter().all(straight) {
        return replaced(trail, &differences, &names, !degrees);
    }
    for mut rest in differences {
        let mut row = Vec::new();
        for name in &names {
            let (a, b) = match coefficients(&rest, *name).as_deref() {
                Some([b]) => (int(0), b.clone()),
                Some([b, a]) if !a.has_unknowns() => (a.clone(), b.clone()),
                _ => return Err(NONE),
            };
            row.push(a);
            rest = b;
        }
        row.push(neg(rest)?);
        table.push(row);
    }
    reduced(trail, &Matrix { rows: table }, Some(names.len()))
}

/// Two equations of which one gives an unknown to put in the other.
fn replaced(trail: &mut Trail, equations: &[Expr], names: &[char], radians: bool) -> Result<()> {
    let ([first, second], [_, _]) = (equations, names) else { return Err(NONE) };
    for name in names.iter().rev() {
        for (one, other) in [(first, second), (second, first)] {
            let Some((a, b)) = linear(one, *name).filter(|(a, _)| !a.has_unknowns() && !a.is_zero()) else { continue };
            let value = expand(&div(neg(b)?, a)?)?;
            trail.note(Rule::Isolate, format!("{}={}", syntax::letter_latex(*name), print::latex(&value)));
            let left = map(other, &mut |child| Ok(child.clone()))?;
            let (top, _) = together(&substitute(&left, *name, &value)?)?;
            let rest = expand(&top)?;
            let v = *names.iter().find(|n| *n != name).ok_or(NONE)?;
            trail.note(Rule::Substitution, format!("{}=0", print::latex(&rest)));
            if !rest.has(v) {
                return Ok(());
            }
            return algebraic(trail, &rest, v, (false, radians), 0);
        }
    }
    Err(NONE)
}

/// A matrix with a line before the column `split`.
pub(crate) fn grid(rows: &[Vec<Expr>], split: Option<usize>) -> String {
    let width = rows.first().map_or(0, Vec::len);
    let left = split.unwrap_or(width);
    let bar = if split.is_some() { "|" } else { "" };
    let lines: Vec<String> =
        rows.iter().map(|row| row.iter().map(print::latex).collect::<Vec<_>>().join("&")).collect();
    let columns = format!("{}{bar}{}", "c".repeat(left), "c".repeat(width - left));
    format!("\\left[\\begin{{array}}{{{columns}}}{}\\end{{array}}\\right]", lines.join("\\\\"))
}

pub(crate) fn reduced(trail: &mut Trail, matrix: &Matrix, split: Option<usize>) -> Result<()> {
    trail.note(if split.is_some() { Rule::AugmentedMatrix } else { Rule::Given }, grid(&matrix.rows, split));
    for (operations, rows) in matrix.reduction()? {
        let shown = format!("{}\\\\[4pt]{}", operations.join(",\\;"), grid(&rows, split));
        trail.note(Rule::RowOperations, self::rows(&shown));
    }
    Ok(())
}

fn inverse(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    let side = matrix.width();
    if side != matrix.rows.len() || matrix.entries().any(Expr::has_unknowns) {
        return Err(NONE);
    }
    let mut rows = matrix.rows.clone();
    for (i, row) in rows.iter_mut().enumerate() {
        row.extend((0..side).map(|j| int(i64::from(i == j))));
    }
    reduced(trail, &Matrix { rows }, Some(side))
}

fn determinant(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    let written = |matrix: &Matrix| {
        let lines: Vec<String> =
            matrix.rows.iter().map(|row| row.iter().map(print::latex).collect::<Vec<_>>().join("&")).collect();
        format!("\\det\\begin{{bmatrix}}{}\\end{{bmatrix}}", lines.join("\\\\"))
    };
    let side = matrix.width();
    if side != matrix.rows.len() || side < 2 {
        return Err(NONE);
    }
    trail.note(Rule::Given, written(matrix));
    if let [first, second] = &matrix.rows[..] {
        let [a, b, c, d] = [&first[0], &first[1], &second[0], &second[1]].map(wrapped);
        trail.note(Rule::Cofactors, format!("{a}\\cdot {d}-{b}\\cdot {c}"));
        return Ok(());
    }
    let (mut wide, mut worked) = (Vec::new(), Vec::new());
    for (column, entry) in matrix.rows[0].iter().enumerate().filter(|(_, entry)| !entry.is_zero()) {
        let minor = matrix.without(0, column);
        let sign = if column % 2 == 0 { "" } else { "-" };
        wide.push(format!("{sign}{}\\cdot {}", wrapped(entry), written(&minor)));
        worked.push(format!("{sign}{}\\cdot {}", wrapped(entry), wrapped(&minor.determinant()?)));
    }
    trail.note(Rule::Cofactors, joined(wide.into_iter()));
    trail.note(Rule::Cofactors, joined(worked.into_iter()));
    Ok(())
}

/// The fractions with their numerators still unknown, and then their values.
fn split(trail: &mut Trail, node: &Node, body: &Node, v: char, degrees: bool) -> Result<()> {
    let value = lower(body, degrees)?;
    let found = rewrite::apart(&value, v, &rewrite::written_below(body, degrees))?.ok_or(NONE)?;
    let mut factors: Vec<(Expr, i64)> = Vec::new();
    for (_, factor, k) in &found.parts {
        match factors.iter_mut().find(|(other, _)| other == factor) {
            Some((_, most)) => *most = (*most).max(*k),
            None => factors.push((factor.clone(), *k)),
        }
    }
    trail.note(Rule::Given, syntax::to_latex(node));
    if !found.whole.is_zero() {
        let proper = simplified(&sub(value.clone(), found.whole.clone())?);
        trail.note(Rule::Division, format!("{}+{}", print::latex(&found.whole), print::latex(&proper)));
        if factors.is_empty() {
            return Ok(());
        }
    }
    let mut names = ('A'..='Z').filter(|name| !matches!(name, 'C' | 'D' | 'E' | 'I'));
    let (mut terms, mut values) = (Vec::new(), Vec::new());
    for (factor, most) in &factors {
        let degree = coefficients(factor, v).ok_or(NONE)?.len() - 1;
        for k in 1..=*most {
            let top = found.parts.iter().find(|(_, other, j)| other == factor && *j == k).map(|(top, ..)| top.clone());
            let parts = coefficients(&top.unwrap_or(int(0)), v).ok_or(NONE)?;
            let mut above = Vec::new();
            for power in (0..degree).rev() {
                let name = names.next().ok_or(NONE)?;
                above.push(format!("{name}{}", if power == 0 { String::new() } else { power_of(v, power) }));
                values.push(format!("{name}={}", print::latex(parts.get(power).unwrap_or(&int(0)))));
            }
            let below = if k == 1 { print::latex(factor) } else { format!("{}^{{{k}}}", wrapped(factor)) };
            terms.push(format!("\\frac{{{}}}{{{below}}}", above.join("+")));
        }
    }
    if values.len() < 2 {
        return Ok(());
    }
    trail.note(Rule::PartialFractions, terms.join("+"));
    trail.note(Rule::Coefficients, values.join(",\\;"));
    Ok(())
}

fn power_of(v: char, power: usize) -> String {
    let name = syntax::letter_latex(v);
    if power == 1 { name } else { format!("{name}^{{{power}}}") }
}

/// ax² + bx as a(x + h)² − ah², letter by letter.
fn squared(trail: &mut Trail, node: &Node, value: &Expr) -> Result<()> {
    trail.note(Rule::Given, syntax::to_latex(node));
    for (a, name, h) in rewrite::squares(value)?.squares {
        if h.is_zero() {
            continue;
        }
        let x = Expr::Var(name);
        let twice = simplified(&mul(vec![int(2), a.clone(), h.clone()])?);
        let left = add(vec![mul(vec![a.clone(), pow(x.clone(), int(2))?])?, mul(vec![twice, x.clone()])?])?;
        let square = Expr::Pow(Box::new(add(vec![x, h.clone()])?), Box::new(int(2)));
        let square = if a == int(1) { square } else { Expr::Mul(vec![a.clone(), square]) };
        let extra = simplified(&mul(vec![int(-1), a, h.clone(), h])?);
        trail.note(
            Rule::CompleteSquare,
            format!("{}={}", print::latex(&left), joined([square, extra].iter().map(print::latex))),
        );
    }
    Ok(())
}

fn factorised(trail: &mut Trail, node: &Node, value: &Expr) -> Result<()> {
    trail.note(Rule::Given, syntax::to_latex(node));
    if let Some(q) = value.as_num() {
        if !q.is_integer() || q.is_zero() {
            return Err(NONE);
        }
        let mut rest = q.numerator().clone();
        for (prime, count) in numbers::primes(&rest).ok_or(EvaluationError::ResourceLimit)? {
            for _ in 0..count {
                let next = rest.divmod(&prime).0;
                trail.note(Rule::Prime, format!("{rest}\\div {prime}={next}"));
                rest = next;
            }
        }
        return Ok(());
    }
    let v = *unknowns(value).first().ok_or(NONE)?;
    let p = polynomial(&expand(value)?, v).filter(|p| p.degree() > 1).ok_or(NONE)?;
    let mut rest = p.clone();
    let mut found = String::new();
    for (factor, count) in p.factor().1 {
        if factor.degree() != 1 {
            continue;
        }
        let root = factor.coefficient(0).neg().div(&factor.coefficient(1)).ok_or(NONE)?;
        for _ in 0..count {
            rest = rest.exact_div(&factor).ok_or(NONE)?;
        }
        let left = from_poly(&rest, &Expr::Var(v))?;
        let part = from_poly(&factor, &Expr::Var(v))?;
        let part = if count > 1 { Expr::Pow(Box::new(part), Box::new(int(count as i64))) } else { part };
        found.push_str(&wrapped(&part));
        if left == int(1) && trail.0.len() > 1 {
            break;
        }
        let left = if left == int(1) { String::new() } else { wrapped(&left) };
        trail.note(
            Rule::RationalRoot,
            format!(
                "p\\!\\left({}\\right)=0\\;\\Rightarrow \\;p({})={found}{left}",
                print::latex(&Expr::Num(root)),
                syntax::letter_latex(v),
            ),
        );
    }
    if trail.0.len() < 2 { Err(NONE) } else { Ok(()) }
}

fn conic_section(trail: &mut Trail, node: &Node, degrees: bool) -> Result<()> {
    trail.note(Rule::Given, syntax::to_latex(node));
    let found = conic::general(node, degrees)?;
    let shown: Vec<String> =
        "ABCDEF".chars().zip(&found).map(|(name, value)| format!("{name}={}", print::latex(value))).collect();
    trail.note(Rule::Coefficients, shown.join(",\\;"));
    let [a, b, c, d, e, _] = &found;
    let value = expand(&add(vec![pow(b.clone(), int(2))?, mul(vec![int(-4), a.clone(), c.clone()])?])?)?;
    let kind = match eval::sign(&value)? {
        Some(std::cmp::Ordering::Less) => "<0",
        Some(std::cmp::Ordering::Greater) => ">0",
        _ => "",
    };
    let sign =
        if kind.is_empty() { "B^{2}-4AC=0".into() } else { format!("B^{{2}}-4AC={}{kind}", print::latex(&value)) };
    trail.note(Rule::Discriminant, sign);
    if !kind.is_empty() {
        let line = |p: &Expr, q: &Expr, r: &Expr| -> Result<String> {
            let left =
                add(vec![mul(vec![p.clone(), Expr::Var('x')])?, mul(vec![q.clone(), Expr::Var('y')])?, r.clone()])?;
            Ok(format!("{}=0", print::separate_terms(&left).0))
        };
        let twice = |value: &Expr| mul(vec![int(2), value.clone()]);
        trail.note(Rule::Centre, format!("{},\\quad {}", line(&twice(a)?, b, d)?, line(b, &twice(c)?, e)?));
    }
    Ok(())
}

fn spread(trail: &mut Trail, operation: Operation, values: &[Expr]) -> Result<()> {
    if values.len() > 12 {
        return Err(NONE);
    }
    let count = int(values.len() as i64);
    let middle = div(add(values.to_vec())?, count.clone())?;
    let total = joined(values.iter().map(print::latex));
    trail.note(Rule::Mean, format!("\\bar{{x}}=\\frac{{{total}}}{{{}}}={}", values.len(), print::latex(&middle)));
    let (Operation::Variance(population) | Operation::Deviation(population)) = operation else { return Ok(()) };
    let squares = values.iter().map(|x| sub(x.clone(), middle.clone())).collect::<Result<Vec<_>>>()?;
    let sum = add(squares.iter().map(|x| pow(x.clone(), int(2))).collect::<Result<_>>()?)?;
    let shown = squares.iter().map(|x| format!("{}^{{2}}", bracketed(&print::latex(x))));
    trail.note(Rule::Deviations, format!("\\sum (x-\\bar{{x}})^{{2}}={}={}", joined(shown), print::latex(&sum)));
    let (name, below) = if population { ("\\sigma", "n") } else { ("s", "n-1") };
    let number = values.len() as i64 - i64::from(!population);
    trail.note(
        Rule::Substitution,
        format!(
            "{name}^{{2}}=\\frac{{\\sum (x-\\bar{{x}})^{{2}}}}{{{below}}}=\\frac{{{}}}{{{number}}}",
            print::latex(&sum)
        ),
    );
    Ok(())
}

fn fitted(trail: &mut Trail, model: Model, arguments: &[Node], degrees: bool) -> Result<()> {
    let degree = match model {
        Model::Linear => 1,
        Model::Quadratic => 2,
        Model::Cubic => 3,
        Model::Exponential => {
            trail.note(Rule::Linearise, "y=a\\,e^{bx}\\;\\Rightarrow \\;\\ln y=\\ln a+b\\,x");
            return Ok(());
        }
        Model::Power => {
            trail.note(Rule::Linearise, "y=a\\,x^{b}\\;\\Rightarrow \\;\\ln y=\\ln a+b\\,\\ln x");
            return Ok(());
        }
        Model::Logarithmic => {
            trail.note(Rule::Linearise, "y=a+b\\,\\ln x\\;\\Rightarrow \\;y=a+b\\,t,\\quad t=\\ln x");
            return Ok(());
        }
        Model::Sinusoidal => {
            trail.note(Rule::Formula, "y=a\\sin(bx+c)+d");
            trail.note(Rule::LeastSquares, "\\min \\sum \\left(y_{i}-a\\sin(bx_{i}+c)-d\\right)^{2}");
            return Ok(());
        }
        Model::Logistic => {
            trail.note(Rule::Formula, "y=\\frac{c}{1+a\\,e^{-bx}}");
            trail.note(Rule::LeastSquares, "\\min \\sum \\left(y_{i}-\\frac{c}{1+a\\,e^{-bx_{i}}}\\right)^{2}");
            return Ok(());
        }
    };
    let (points, _) = stats::points(arguments, degrees)?;
    let rows = stats::normal_equations(&points, degree);
    let number = |q: &Rational| print::latex(&Expr::Num(q.clone()));
    if rows.iter().flatten().any(|q| q.digits() > 12) {
        return Err(NONE);
    }
    let mut sums = vec![format!("n={}", points.len())];
    for power in 1..=2 * degree {
        let value = if power <= degree { &rows[0][power] } else { &rows[power - degree][degree] };
        let name = if power == 1 { "x".into() } else { format!("x^{{{power}}}") };
        sums.push(format!("\\sum {name}={}", number(value)));
    }
    for (power, row) in rows.iter().enumerate() {
        let name = match power {
            0 => "y".into(),
            1 => "xy".into(),
            n => format!("x^{{{n}}}y"),
        };
        sums.push(format!("\\sum {name}={}", number(&row[degree + 1])));
    }
    let pairs: Vec<String> = sums.chunks(2).map(|pair| pair.join(",\\quad ")).collect();
    trail.note(Rule::Sums, self::rows(&pairs.join("\\\\[4pt]")));
    let table = rows.into_iter().map(|row| row.into_iter().map(Expr::Num).collect()).collect();
    let table = Matrix { rows: table };
    trail.note(Rule::NormalEquations, grid(&table.rows, Some(degree + 1)));
    let last = table.reduction()?.pop().ok_or(NONE)?.1;
    trail.note(Rule::RowOperations, grid(&last, Some(degree + 1)));
    Ok(())
}
