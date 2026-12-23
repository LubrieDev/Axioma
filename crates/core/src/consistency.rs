// SPDX-License-Identifier: GPL-3.0-only
//! Random expressions whose symbolic results are compared with the function
//! as typed, evaluated in double precision.

use crate::algebra::substitute;
use crate::expr::{Expr, add, int, lower, mul};
use crate::limit::{self, Limit, Point};
use crate::num::Rational;
use crate::operate::{self, Outcome};
use crate::real::{Real, estimate, integrate};
use crate::solve::{Equation, Zeros};
use crate::syntax::{self, Node, Relation};

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn expression(&mut self, depth: usize) -> String {
        if depth == 0 || self.below(7) == 0 {
            return self.pick(&["x", "x", "x", "2", "3", "1/2", "5", "(-1)"]).into();
        }
        let a = self.expression(depth - 1);
        match self.below(9) {
            0 | 1 => format!("({a}+{})", self.expression(depth - 1)),
            2 => format!("({a}-{})", self.expression(depth - 1)),
            3 | 4 => format!("({a}·{})", self.expression(depth - 1)),
            5 => format!("({a}/{})", self.expression(depth - 1)),
            6 => format!("({a})^{}", self.pick(&["2", "3", "(1/2)", "(-1)"])),
            _ => format!("{}({a})", self.pick(&["sin", "cos", "ln", "exp", "sqrt", "abs", "arctan"])),
        }
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * (1.0 + a.abs().max(b.abs()))
}

/// The function as typed; `None` when a part without x, such as ln(−1), has no value.
fn curve(source: &str) -> Option<(Box<Node>, Real)> {
    let node = syntax::parse(source).unwrap();
    let real = Real::of_node(&node, 'x', false)?;
    Some((node, real))
}

fn report(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The canonical form may define more points, never other values.
#[test]
fn simplification_keeps_values() {
    let mut random = Random(11);
    let mut wrong = Vec::new();
    for _ in 0..1500 {
        let source = random.expression(3);
        let Some((node, before)) = curve(&source) else { continue };
        let Ok(value) = lower(&node, false) else { continue };
        for form in
            [Some(value.clone()), crate::algebra::factored(&value).ok(), Some(crate::algebra::simplified(&value))]
        {
            let Some(after) = form.and_then(|form| Real::of_expr(&form, 'x')) else { continue };
            for x in [-2.3, -0.7, 0.4, 1.7, 3.1] {
                let (a, b) = (before.at(x), after.at(x));
                if a.is_finite() && a.abs() < 1e8 && !near(a, b) {
                    wrong.push(format!("{source} at {x}: {a} became {b}"));
                }
            }
        }
    }
    report(wrong);
}

#[test]
fn definite_integrals_match_quadrature() {
    let mut random = Random(23);
    let mut wrong = Vec::new();
    for _ in 0..500 {
        let source = random.expression(2);
        let Some((_, f)) = curve(&source) else { continue };
        let node = syntax::parse(&format!("int({source};x;1/3;2)")).unwrap();
        let Ok(outcome) = operate::outcome(&node, false) else { continue };
        let found = match outcome {
            Outcome::Value(value) => estimate(&value),
            Outcome::Decimal(value) => value,
            other => panic!("{source}: {other:?}"),
        };
        if let Some(area) = integrate(&|x| f.at(x), 1.0 / 3.0, 2.0).filter(|area| !near(*area, found)) {
            wrong.push(format!("{source}: {found}, area {area}"));
        }
    }
    report(wrong);
}

#[test]
fn limits_match_nearby_values() {
    let mut random = Random(37);
    let mut wrong = Vec::new();
    for _ in 0..800 {
        let source = random.expression(3);
        let Some((node, f)) = curve(&source) else { continue };
        let Ok(value) = lower(&node, false) else { continue };
        let at = ["0", "1", "2"][random.below(3)];
        let point = int(at.parse().unwrap());
        let Ok(found) = limit::one_sided(&value, 'x', &Point::At(point.clone()), false) else { continue };
        let a = estimate(&point);
        let (far, close) = (f.at(a + 1e-3), f.at(a + 1e-5));
        if !(far.is_finite() && close.is_finite()) || close.abs() > 1e10 {
            continue;
        }
        let good = match &found {
            Limit::Value(c) => {
                let c = estimate(c);
                (close - c).abs() <= 1e-2 * (1.0 + c.abs()) || (close - c).abs() < 0.9 * (far - c).abs()
            }
            Limit::Infinite(negative) => close.abs() > far.abs() && (close < 0.0) == *negative,
            Limit::Bounded => true,
        };
        if !good {
            wrong.push(format!("{source} at {at}+: {found:?}, nearby {far} and {close}"));
        }
    }
    report(wrong);
}

#[test]
fn equations_miss_no_root() {
    let mut random = Random(41);
    let mut wrong = Vec::new();
    for _ in 0..900 {
        let source = format!("{}={}", random.expression(2), random.expression(1));
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(left, _, right) = &*node else { unreachable!() };
        let equation = Equation { left, right: Some(right), v: 'x', degrees: false };
        let (Ok(solution), Some(f)) = (equation.solve(), equation.curve()) else { continue };
        let Zeros::At(roots) = solution.zeros else { continue };
        let mut places = Vec::new();
        for root in &roots {
            let turns = if root.period.is_some() { -12..=12 } else { 0..=0 };
            for n in turns {
                let step = root.period.clone().unwrap_or(int(0));
                places.push(estimate(&add(vec![root.value.clone(), mul(vec![int(n), step]).unwrap()]).unwrap()));
            }
        }
        for i in 0..4000 {
            let x = -6.0 + f64::from(i) * 0.003 + 0.000_37;
            let (a, b) = (f.at(x), f.at(x + 0.003));
            // Zero itself is often outside the domain: x/x = 1 there.
            if x < 0.0 && x + 0.003 > 0.0 {
                continue;
            }
            let crosses = a.is_finite() && b.is_finite() && (a < 0.0) != (b < 0.0) && (a - b).abs() < 1.0;
            if crosses && !places.iter().any(|place| (place - x).abs() < 0.01) {
                wrong.push(format!("{source}: a root near {x}, found {places:?}"));
                break;
            }
        }
    }
    report(wrong);
}

#[test]
fn inequalities_match_samples() {
    let mut random = Random(53);
    let mut wrong = Vec::new();
    for round in 0..900 {
        let (relation, sign) = if round % 2 == 0 { (Relation::Less, "<") } else { (Relation::GreaterEqual, "≥") };
        let source = format!("{}{sign}{}", random.expression(2), random.expression(1));
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(left, _, right) = &*node else { unreachable!() };
        let equation = Equation { left, right: Some(right), v: 'x', degrees: false };
        let (Ok(found), Some(f)) = (equation.intervals(relation), equation.curve()) else { continue };
        let pieces = found.unrolled(-10.0, 10.0).unwrap();
        for i in 0..200 {
            let x = -7.9 + f64::from(i) * 0.0793;
            let y = f.at(x);
            if y.is_finite() && y.abs() < 1e-7 {
                continue;
            }
            let expected = !y.is_nan() && if relation == Relation::Less { y < 0.0 } else { y >= 0.0 };
            let place = |end: &Option<Expr>, other: f64| end.as_ref().map_or(other, estimate);
            let inside =
                pieces.iter().any(|p| x > place(&p.low, f64::NEG_INFINITY) && x < place(&p.high, f64::INFINITY));
            if inside != expected {
                wrong.push(format!("{source} at {x}: {expected}, found {pieces:?}"));
                break;
            }
        }
    }
    report(wrong);
}

#[test]
fn derivatives_match_differences() {
    let mut random = Random(67);
    let mut wrong = Vec::new();
    for _ in 0..1000 {
        let source = random.expression(3);
        let Some((node, f)) = curve(&source) else { continue };
        let Ok(slope) = lower(&node, false).and_then(|value| crate::calculus::derivative(&value, 'x')) else {
            continue;
        };
        for x in [-1.7, 0.6, 2.3] {
            let h = 1e-5;
            let expected = (f.at(x + h) - f.at(x - h)) / (2.0 * h);
            let at = Expr::Num(Rational::fraction((x * 10.0f64).round() as i64, 10));
            let Ok(found) = substitute(&slope, 'x', &at) else { continue };
            let found = estimate(&found);
            if expected.is_finite() && expected.abs() < 1e4 && (found - expected).abs() > 1e-3 * (1.0 + expected.abs())
            {
                wrong.push(format!("{source} at {x}: {found}, slope {expected}"));
            }
        }
    }
    report(wrong);
}

/// The certified digits against the function as typed, at a value of x.
#[test]
fn certified_values_match_double_precision() {
    let mut random = Random(79);
    let mut wrong = Vec::new();
    for _ in 0..1500 {
        let source = random.expression(3);
        let Some((_, f)) = curve(&source) else { continue };
        for (written, x) in [("(3/7)", 3.0 / 7.0), ("π", std::f64::consts::PI), ("(-1.3)", -1.3)] {
            // exp is the only name with an x in it.
            let at = source.replace("exp", "EXP").replace('x', written).replace("EXP", "exp");
            let Ok(found) = crate::calculate(&at, crate::Options::default()) else { continue };
            let Ok(found) = found.precise.parse::<f64>() else { continue };
            let expected = f.at(x);
            if expected.is_finite() && expected.abs() < 1e8 && !near(expected, found) {
                wrong.push(format!("{at}: {found}, expected {expected}"));
            }
        }
    }
    report(wrong);
}

#[test]
fn negative_fractional_powers_are_reciprocals() {
    for (source, expected) in [("1/√π", "0.5641895835"), ("1/√(ln(3))", "0.95406458"), ("cos(1)^(-1/2)", "1.3604468")]
    {
        let found = crate::calculate(source, crate::Options::default()).unwrap().precise;
        assert!(found.starts_with(expected), "{source}: {found}");
    }
}

/// Expressions whose sign or domain changes from one stretch to the next.
fn piecewise(random: &mut Random) -> String {
    const PARTS: [&str; 20] = [
        "x",
        "x+1",
        "x-2",
        "2x",
        "x^2-4",
        "abs(x)",
        "abs(x-1)",
        "abs(x+2)",
        "x*abs(x)",
        "√(x^2)",
        "√(x+3)",
        "√(x^2+2x+1)",
        "1/x",
        "1/(x-1)",
        "(x^2-1)/(x-1)",
        "x/(x-1)",
        "ln(x+4)",
        "arcsin(x/3)",
        "1",
        "3",
    ];
    let first = random.pick(&PARTS);
    let second = random.pick(&PARTS);
    let sign = random.pick(&["+", "-", "*"]);
    if random.pick(&["one", "two"]) == "one" { first.into() } else { format!("({first}){sign}({second})") }
}

#[test]
fn relations_hold_exactly_where_found() {
    let mut random = Random(67);
    let mut wrong = Vec::new();
    for _ in 0..2500 {
        let sign = random.pick(&["=", "=", "<", "≥"]);
        // Half of the equations compare an expression with itself.
        let left = piecewise(&mut random);
        let right = if random.pick(&["same", "other"]) == "same" { left.clone() } else { piecewise(&mut random) };
        let source = format!("{left}{sign}{right}");
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(left, relation, right) = &*node else { unreachable!() };
        let equation = Equation { left, right: Some(right), v: 'x', degrees: false };
        let Some(f) = equation.curve() else { continue };
        let pieces = if *relation == Relation::Equal {
            let Ok(solution) = equation.solve() else { continue };
            match (solution.pieces, solution.zeros) {
                (Some(found), _) => found.unrolled(-10.0, 10.0).unwrap(),
                (None, Zeros::At(_)) => Vec::new(),
                (None, _) => crate::solve::Stretches::everywhere().pieces,
            }
        } else {
            let Ok(found) = equation.intervals(*relation) else { continue };
            found.unrolled(-10.0, 10.0).unwrap()
        };
        for i in 0..160 {
            let x = -7.937_1 + f64::from(i) * 0.099_317;
            let y = f.at(x);
            let same = y.abs() < 1e-9;
            let expected = match relation {
                Relation::Equal => same,
                Relation::Less => !same && y < 0.0,
                _ => same || y > 0.0,
            };
            let place = |end: &Option<Expr>, other: f64| end.as_ref().map_or(other, estimate);
            let inside =
                pieces.iter().any(|p| x > place(&p.low, f64::NEG_INFINITY) && x < place(&p.high, f64::INFINITY));
            if inside != expected {
                wrong.push(format!("{source} at {x}: {expected}, found {pieces:?}"));
                break;
            }
        }
    }
    report(wrong);
}

/// Relations between waves, alone or within bounds, against samples.
#[test]
fn periodic_relations_match_samples() {
    let mut random = Random(97);
    let (mut wrong, mut answered) = (Vec::new(), 0);
    let wave = |random: &mut Random| {
        let inside = random.pick(&["x", "x", "2x", "x/2", "x+π/3", "π*x"]);
        random.pick(&["sin(#)", "cos(#)", "tan(#)", "|sin(#)|", "sin(#)^2", "2cos(#)+1"]).replace('#', inside)
    };
    let within = |pieces: &[crate::solve::Interval], x: f64| {
        let place = |end: &Option<Expr>, other: f64| end.as_ref().map_or(other, estimate);
        pieces.iter().any(|p| x > place(&p.low, f64::NEG_INFINITY) && x < place(&p.high, f64::INFINITY))
    };
    for round in 0..600 {
        let left = wave(&mut random);
        let right = random.pick(&["0", "1/2", "1", "-1", "√3/2", "1/3", "2", "sin(x)"]);
        let sign = random.pick(&["<", ">", "≤", "≥", "≠"]);
        let source = format!("{left}{sign}{right}");
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(a, relation, b) = &*node else { unreachable!() };
        let equation = Equation { left: a, right: Some(b), v: 'x', degrees: false };
        let (Ok(found), Some(f)) = (equation.intervals(*relation), equation.curve()) else { continue };
        answered += 1;
        let bounds = syntax::parse("x>-3").unwrap();
        let Node::Compare(a, Relation::Greater, b) = &*bounds else { unreachable!() };
        let above = Equation { left: a, right: Some(b), v: 'x', degrees: false }.intervals(Relation::Greater).unwrap();
        let bounds = syntax::parse("x<5").unwrap();
        let Node::Compare(a, Relation::Less, b) = &*bounds else { unreachable!() };
        let below = Equation { left: a, right: Some(b), v: 'x', degrees: false }.intervals(Relation::Less).unwrap();
        let bounded = round % 2 == 0;
        let pieces = if bounded {
            crate::solve::Stretches::intersection(&[above, found, below]).unwrap().pieces
        } else {
            found.unrolled(-10.0, 10.0).unwrap()
        };
        for i in 0..160 {
            let x = -7.937_1 + f64::from(i) * 0.099_317;
            let y = f.at(x);
            if y.abs() < 1e-9 {
                continue;
            }
            let holds = match relation {
                Relation::Less | Relation::LessEqual => y < 0.0,
                Relation::NotEqual => !y.is_nan(),
                _ => y > 0.0,
            };
            let expected = holds && (!bounded || (-3.0..5.0).contains(&x));
            if within(&pieces, x) != expected {
                wrong.push(format!("{source} at {x}: {expected}, found {pieces:?}"));
                break;
            }
        }
    }
    assert!(answered > 400, "only {answered} answered");
    report(wrong);
}
