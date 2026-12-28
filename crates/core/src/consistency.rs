// SPDX-License-Identifier: GPL-3.0-only
//! Random expressions whose symbolic results are compared with the function
//! as typed, evaluated in double precision.

use crate::algebra::substitute;
use crate::expr::{Expr, add, int, lower, mul};
use crate::limit::{self, Limit, Point};
use crate::num::Rational;
use crate::operate::{self, Outcome};
use crate::real::{Real, estimate, integrate};
use crate::solve::{Condition, Equation, Root, Tried, Zeros, system_asks, system_with_letters};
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
/// A sum of sines and cosines of several angles, some multiplied.
fn waves(random: &mut Random) -> String {
    let wave = |random: &mut Random| {
        let inside = random.pick(&["x", "x", "2x", "2x", "3x", "4x", "x+π/3"]);
        random.pick(&["sin(#)", "cos(#)", "sin(#)", "cos(#)", "sin(#)^2", "tan(#)"]).replace('#', inside)
    };
    let (a, b, c) = (wave(random), wave(random), wave(random));
    let (k, m) = (random.pick(&["", "2", "√3", "(-1)"]), random.pick(&["1", "1/2", "2"]));
    let (a, b) = (format!("{k}{a}"), format!("{m}*{b}"));
    match random.below(4) {
        0 => format!("{a}+{b}"),
        1 => format!("{a}-{b}"),
        2 => format!("{a}*{b}+{c}"),
        _ => format!("{a}+{b}-{c}"),
    }
}

#[test]
fn equations_of_waves_have_exactly_the_roots_found() {
    let mut random = Random(271);
    let (mut wrong, mut answered) = (Vec::new(), 0);
    for _ in 0..700 {
        let source = format!("{}={}", waves(&mut random), random.pick(&["0", "0", "1", "1/2", "cos(x)", "sin(2x)"]));
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(left, _, right) = &*node else { unreachable!() };
        let equation = Equation { left, right: Some(right), v: 'x', degrees: false };
        let (Ok(solution), Some(f)) = (equation.solve(), equation.curve()) else { continue };
        let samples = (0..2600).map(|i| 0.000_37 + f64::from(i) * 0.0025);
        let Zeros::At(roots) = solution.zeros else {
            if samples.clone().map(|x| f.at(x)).any(|y| y.abs() > 1e-6) {
                wrong.push(format!("{source} is not an identity"));
            }
            continue;
        };
        if roots.iter().any(|root| root.period.is_none()) {
            continue;
        }
        answered += 1;
        let mut places = Vec::new();
        for root in &roots {
            let (start, step) = (estimate(&root.value), estimate(root.period.as_ref().unwrap()));
            for n in -60..=60 {
                let place = start + f64::from(n) * step;
                if (-0.01..6.6).contains(&place) {
                    places.push(place);
                    if f.at(place).abs() > 1e-4 {
                        wrong.push(format!("{source}: {place} gives {}", f.at(place)));
                    }
                }
            }
        }
        for x in samples {
            let (a, b) = (f.at(x), f.at(x + 0.0025));
            let crosses = a.is_finite() && b.is_finite() && (a < 0.0) != (b < 0.0) && (a - b).abs() < 1.0;
            // A tangent has its poles at multiples of π/24, where cos x·tan x is no zero.
            let turns = x / (std::f64::consts::PI / 24.0);
            if source.contains("tan") && (turns - turns.round()).abs() < 0.03 {
                continue;
            }
            if crosses && !places.iter().any(|place| (place - x).abs() < 0.01) {
                wrong.push(format!("{source}: a root near {x}, found {places:?}"));
                break;
            }
        }
    }
    assert!(answered > 350, "only {answered} answered");
    report(wrong);
}

#[test]
fn rewriting_keeps_values() {
    let mut random = Random(613);
    let (mut wrong, mut answered) = (Vec::new(), 0);
    let line = |random: &mut Random| random.pick(&["x", "(x-1)", "(x+2)", "(2x-3)", "(x^2+1)", "(x-1)", "(x^2+x+3)"]);
    for round in 0..900 {
        let (name, body) = match round % 8 {
            0 | 1 => {
                let below = format!("{}*{}*{}", line(&mut random), line(&mut random), line(&mut random));
                (["apart", "together"][round % 2], format!("({}+{})/({below})", line(&mut random), line(&mut random)))
            }
            2 => (
                "complete",
                format!(
                    "{}*{}+{}x",
                    random.pick(&["2", "(-3)", "1/2"]),
                    "(x-1)*(x+2)",
                    random.pick(&["5", "1", "(1/3)"])
                ),
            ),
            3 => ("logsplit", format!("ln({}^2*{}/{})", line(&mut random), line(&mut random), line(&mut random))),
            4 => ("logjoin", format!("2ln({})-ln({})/2+{}", line(&mut random), line(&mut random), line(&mut random))),
            5 => ("texpand", waves(&mut random)),
            6 => ("tcollect", waves(&mut random)),
            _ => ("tfactor", waves(&mut random)),
        };
        let node = syntax::parse(&format!("{name}({body})")).unwrap();
        let Some((_, before)) = curve(&body) else { continue };
        let value = match operate::outcome(&node, false) {
            Ok(Outcome::Shown(value) | Outcome::Value(value)) => value,
            _ => continue,
        };
        let Some(after) = Real::of_expr(&value, 'x') else { continue };
        answered += 1;
        for x in [-2.3, -0.7, 0.4, 1.7, 3.1] {
            let (a, b) = (before.at(x), after.at(x));
            if a.is_finite() && a.abs() < 1e8 && !near(a, b) {
                wrong.push(format!("{name}({body}) at {x}: {a} became {b}"));
            }
        }
    }
    assert!(answered > 700, "only {answered} answered");
    report(wrong);
}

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

fn with_letters(random: &mut Random, depth: usize) -> String {
    if depth == 0 {
        return random.pick(&["x", "x", "x", "a", "b", "1", "2"]).into();
    }
    let a = with_letters(random, depth - 1);
    let b = with_letters(random, depth - 1);
    match random.below(10) {
        0 | 1 => format!("({a}+{b})"),
        2 | 3 => format!("({a}-{b})"),
        4 | 5 => format!("({a})*({b})"),
        6 => format!("({a})/({b})"),
        7 => format!("({a})^2"),
        8 => format!("sqrt({a})"),
        _ => format!("abs({a})"),
    }
}

/// Whether what a root asks holds, with a way to give the letters their values.
fn allowed((conditions, tried): &(Vec<Condition>, Tried), place: &dyn Fn(&Expr) -> f64) -> bool {
    let within = match tried {
        Tried::Holds => true,
        Tried::Fails => false,
        Tried::Within(ranges) => ranges.iter().all(|(about, pieces)| {
            let at = place(about);
            let end = |end: &Option<Expr>, other: f64| end.as_ref().map_or(other, place);
            pieces.iter().any(|p| {
                let (low, high) = (end(&p.low, f64::NEG_INFINITY), end(&p.high, f64::INFINITY));
                let above = at > low + 1e-9 || p.low_closed && at > low - 1e-9;
                above && (at < high - 1e-9 || p.high_closed && at < high + 1e-9)
            })
        }),
    };
    within
        && conditions.iter().all(|condition| {
            let y = place(condition.value());
            match condition {
                Condition::NotZero(_) => y.abs() > 1e-9,
                Condition::NotNegative(_) => y > -1e-9,
                Condition::Positive(_) => y > 1e-9,
            }
        })
}

/// Solving with letters and then giving them values finds the same as giving
/// them values first.
#[test]
fn letters_can_take_their_values_before_or_after() {
    let mut random = Random(131);
    let (mut wrong, mut compared) = (Vec::new(), 0);
    for _ in 0..1500 {
        let source = format!("{}={}", with_letters(&mut random, 2), with_letters(&mut random, 1));
        if !source.contains('x') {
            continue;
        }
        let node = syntax::parse(&source).unwrap();
        let Node::Compare(left, _, right) = &*node else { unreachable!() };
        let equation = Equation { left, right: Some(right), v: 'x', degrees: false };
        let Ok((solution, specials)) = equation.solve_with_letters() else { continue };
        let Zeros::At(roots) = solution.zeros else { continue };
        if solution.searched || solution.pieces.is_some() {
            continue;
        }
        let Ok(asked) = roots.iter().map(|root| equation.asks(root)).collect::<Result<Vec<_>, _>>() else { continue };
        for _ in 0..4 {
            let values = [
                random.pick(&["0", "1", "2", "3", "(-1)", "(-2)", "1/2"]),
                random.pick(&["0", "1", "3", "(-3)", "2/3"]),
            ];
            let number = |text: &str| lower(&syntax::parse(text).unwrap(), false).unwrap();
            let given = |value: &Expr| {
                let value = substitute(value, 'a', &number(values[0])).ok()?;
                substitute(&value, 'b', &number(values[1])).ok()
            };
            let place = |value: &Expr| given(value).map_or(f64::NAN, |value| estimate(&value));
            let kept = |(root, asks): (&Root, &(Vec<Condition>, Tried))| {
                let x = place(&root.value);
                (allowed(asks, &place) && x.is_finite()).then_some(x)
            };
            let matches =
                |at: &[(char, Expr)]| at.iter().all(|(name, value)| near(place(&Expr::Var(*name)), place(value)));
            let apart = specials.iter().filter(|one| matches(&one.at)).max_by_key(|one| one.at.len());
            if apart.is_some_and(|one| !one.known) {
                continue;
            }
            let found: Vec<f64> = match apart.map(|one| (&one.solution, &one.demands)) {
                None => roots.iter().zip(&asked).filter_map(kept).collect(),
                Some((there, demands)) => match &there.zeros {
                    Zeros::At(own) if there.pieces.is_none() => own.iter().zip(demands).filter_map(kept).collect(),
                    _ => vec![f64::INFINITY],
                },
            };
            let node = |text: &str| syntax::parse(text).unwrap();
            let fixed = |side: &Node| side.with_letter('a', &node(values[0])).with_letter('b', &node(values[1]));
            let (left, right) = (fixed(left), fixed(right));
            let there = Equation { left: &left, right: Some(&right), v: 'x', degrees: false };
            let Ok(direct) = there.solve() else { continue };
            compared += 1;
            let (Zeros::At(own), None) = (&direct.zeros, &direct.pieces) else {
                if found != [f64::INFINITY] {
                    wrong.push(format!("{source} with a={}, b={}: {found:?}, but not only", values[0], values[1]));
                }
                continue;
            };
            if direct.searched {
                continue;
            }
            let own: Vec<f64> = own.iter().map(|root| estimate(&root.value)).collect();
            let among = |x: &f64, all: &[f64]| all.iter().any(|y| near(*x, *y));
            if !own.iter().all(|x| among(x, &found)) || !found.iter().all(|x| among(x, &own)) {
                wrong.push(format!("{source} with a={}, b={}: {found:?}, but {own:?}", values[0], values[1]));
            }
        }
    }
    assert!(compared > 500, "only {compared} compared");
    report(wrong);
}
/// The same with systems: at given letters, each value found solves it, and
/// what solves it on a grid is found.
#[test]
fn systems_with_letters_match_their_values() {
    let mut random = Random(271);
    let (mut wrong, mut compared) = (Vec::new(), 0);
    for _ in 0..300 {
        let side = |random: &mut Random| {
            let c = |random: &mut Random| random.pick(&["a", "b", "a", "1", "2", "(-1)", "0"]);
            let kind = random.below(9);
            let (p, q, r) = (c(random), c(random), c(random));
            match kind {
                0 => format!("abs(x)+{q}*y={r}"),
                1 => format!("sqrt(x)+{q}*y={r}"),
                2 => format!("x*y={r}"),
                _ => format!("{p}*x+{q}*y={r}"),
            }
        };
        let sources = [side(&mut random), side(&mut random)];
        let nodes: Vec<Node> = sources.iter().map(|source| *syntax::parse(source).unwrap()).collect();
        let Ok(solved) = system_with_letters(&nodes, false) else { continue };
        let mut options = Vec::new();
        for found in &solved.found {
            options.push((Vec::new(), found, system_asks(&nodes, found, false)));
        }
        for case in &solved.cases {
            options.push((case.at.clone(), &case.found, system_asks(&case.equations, &case.found, false)));
        }
        if options.iter().any(|(_, _, asks)| asks.is_err()) {
            continue;
        }
        let difference = |node: &Node| {
            let Node::Compare(left, _, right) = node else { unreachable!() };
            Equation { left, right: Some(right), v: 'x', degrees: false }.difference().unwrap()
        };
        let functions: Vec<Expr> = nodes.iter().map(difference).collect();
        for (a, b) in [(1, 1), (2, 3), (0, 1), (1, 0), (0, 0), (2, 1), (-1, 1), (2, 2), (-1, -1), (3, -2)] {
            let given = |value: &Expr| {
                let value = substitute(value, 'a', &int(a)).and_then(|value| substitute(&value, 'b', &int(b)));
                value.ok().and_then(|value| Real::of_letters(&value, ('x', Some('y'))))
            };
            let at = |value: &Expr, x: f64, y: f64| given(value).map_or(f64::NAN, |value| value.at_point(x, y));
            let sides = |all: &[(char, Expr)]| -> Vec<_> {
                all.iter().map(|(name, value)| (given(&Expr::Var(*name)), given(value))).collect()
            };
            let equal = |sides: &[(Option<Real>, Option<Real>)], x: f64, y: f64| {
                sides.iter().all(|pair| match pair {
                    (Some(left), Some(right)) => near(left.at_point(x, y), right.at_point(x, y)),
                    _ => false,
                })
            };
            let functions: Vec<Real> = functions.iter().filter_map(given).collect();
            let here: Vec<_> = options
                .iter()
                .map(|(at, found, asks)| {
                    let (more, at): (Vec<_>, Vec<_>) = at.iter().cloned().partition(|(name, _)| "xy".contains(*name));
                    (at, sides(&[more, found.to_vec()].concat()), asks.as_ref().unwrap())
                })
                .filter(|(at, _, _)| equal(&sides(at), 0.0, 0.0))
                .map(|(at, found, asks)| (!at.is_empty(), found, asks))
                .collect();
            // Only what is not known there, which the answer says with ≠.
            let excluded = solved.special.iter().any(|one| equal(&sides(std::slice::from_ref(one)), 0.0, 0.0));
            let unknown = excluded && !here.iter().any(|(apart, _, _)| *apart);
            for (x, y) in (-4..=4).flat_map(|x| (-4..=4).map(move |y| (f64::from(x), f64::from(y)))) {
                let solves = functions.iter().all(|f| f.at_point(x, y).abs() < 1e-9);
                let place = |value: &Expr| at(value, x, y);
                let found = here
                    .iter()
                    .any(|(_, found, asks)| equal(found, x, y) && asks.iter().all(|one| allowed(one, &place)));
                compared += usize::from(solves);
                if found != solves && (found || !unknown) {
                    wrong.push(format!("{sources:?} at a={a}, b={b}, x={x}, y={y}: {solves}, found {found}"));
                }
            }
        }
    }
    wrong.dedup_by_key(|line| line.split(" at ").next().unwrap().to_string());
    assert!(compared > 1000, "only {compared} compared");
    report(wrong);
}
