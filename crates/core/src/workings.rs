// SPDX-License-Identifier: GPL-3.0-only
//! The working behind triangles, probabilities, tests, vectors, curves and
//! functions by pieces, line by line as [`crate::steps`] shows it.

use crate::algebra::{div, simplified, sub, substitute};
use crate::answer::{self, Writer, decimal_of};
use crate::calculus::primitive;
use crate::decomposition::{self, Straight};
use crate::expr::{Expr, add, int, lower, mul, neg, pow};
use crate::format::Decimal;
use crate::limit::{self, Limit, Point};
use crate::matrix::{self, Matrix};
use crate::num::Rational;
use crate::piecewise::{self, Bound, Found, From, Range};
use crate::real::estimate;
use crate::solve::Stretches;
use crate::steps::{MAX_TERMS, NONE, Rule, Trail, bracketed, called, characteristic, grid, joined, reduced, wrapped};
use crate::syntax::{self, Node, Operation, Relation, Side, letter_latex, relation_latex, to_latex};
use crate::triangle::{self, Case, Triangle};
use crate::{EvaluationError, angle, chance, eval, inference, operate, print, stats};

type Result<T> = std::result::Result<T, EvaluationError>;

const DIGITS: usize = 6;

fn near(value: f64) -> String {
    if value.is_infinite() {
        return if value > 0.0 { "\\infty".into() } else { "-\\infty".into() };
    }
    Decimal::of_rational(&decimal_of(value), DIGITS).latex()
}

/// A number short enough to follow by hand, and whether it is the exact one.
fn size(value: &Expr) -> Result<(String, bool)> {
    let rounded = || Ok::<_, EvaluationError>(eval::approximate(value)?.shown_with(DIGITS).display);
    if value.has_unknowns() {
        return Ok((print::latex(value), true));
    }
    match value {
        Expr::Num(q) => {
            let shown = rounded()?;
            if shown.to_rational() == *q {
                Ok((shown.latex(), true))
            } else if q.digits() < 8 {
                Ok((print::latex(value), true))
            } else {
                Ok((shown.latex(), false))
            }
        }
        _ if triangle::unevaluated(value) => Ok((rounded()?.latex(), false)),
        _ => Ok((print::latex(value), true)),
    }
}

fn shown(value: &Expr) -> Result<String> {
    Ok(size(value)?.0)
}

fn equals((latex, exact): (String, bool)) -> String {
    format!("{}{latex}", if exact { "=" } else { "\\approx " })
}

fn factor(value: &Expr) -> Result<String> {
    let latex = shown(value)?;
    let sum = matches!(value, Expr::Add(_)) && !triangle::unevaluated(value);
    Ok(if sum || latex.starts_with('-') { bracketed(&latex) } else { latex })
}

fn squared(value: &Expr) -> Result<String> {
    let latex = shown(value)?;
    let digits = latex.replace("\\,", "").chars().all(|c| c.is_ascii_digit() || c == '.');
    Ok(format!("{}^{{2}}", if digits { latex } else { bracketed(&latex) }))
}

pub fn explained(
    trail: &mut Trail,
    node: &Node,
    (operation, v, side): (Operation, char, Side),
    arguments: &[Node],
    degrees: bool,
) -> Result<()> {
    if operation != Operation::NullSpace {
        trail.note(Rule::Given, to_latex(node));
    }
    match operation {
        Operation::Triangle => solved_triangle(trail, arguments, degrees),
        Operation::BinomialChance(cumulative) => binomial(trail, arguments, cumulative, degrees),
        Operation::NormalArea | Operation::NormalPoint => normal(trail, operation, arguments, degrees),
        Operation::Quartiles | Operation::Median => medians(trail, operation, arguments, degrees),
        Operation::ZInterval | Operation::TInterval | Operation::ProportionInterval => {
            interval(trail, operation, arguments, degrees)
        }
        Operation::ZTest | Operation::TTest | Operation::ProportionTest => test(trail, operation, arguments, degrees),
        Operation::Dot | Operation::Cross | Operation::Norm => vectors(trail, operation, arguments, degrees),
        Operation::CharacteristicPolynomial | Operation::Diagonalize => {
            let matrix = matrix::evaluate(&arguments[0], degrees)?.matrix;
            shifted_determinant(trail, &matrix)?;
            if operation == Operation::Diagonalize {
                eigenvectors(trail, &matrix)?;
            }
            Ok(())
        }
        Operation::Triangular => {
            let matrix = matrix::evaluate(&arguments[0], degrees)?.matrix;
            for (operations, rows) in decomposition::triangular(&matrix)?.trail {
                let shown = format!("{}\\\\[4pt]{}", operations.join(",\\;"), grid(&rows, None));
                trail.note(Rule::RowOperations, crate::steps::rows(&shown));
            }
            Ok(())
        }
        Operation::Orthogonal => straightened(trail, &matrix::evaluate(&arguments[0], degrees)?.matrix),
        Operation::Jordan => {
            let matrix = matrix::evaluate(&arguments[0], degrees)?.matrix;
            shifted_determinant(trail, &matrix)?;
            eigenvectors(trail, &matrix)?;
            chained(trail, &matrix)
        }
        Operation::Gamma => gamma(trail, &lower(&arguments[0], degrees)?),
        Operation::NullSpace => reduced(trail, &matrix::evaluate(&arguments[0], degrees)?.matrix, None),
        Operation::Gradient => {
            if degrees {
                return Err(NONE);
            }
            let f = lower(&arguments[0], degrees)?;
            for (name, slope) in matrix::partials(arguments, degrees)? {
                let by = format!("\\frac{{\\partial}}{{\\partial {}}}", letter_latex(name));
                trail.note(
                    Rule::PartialDerivative,
                    format!("{by}{}={}", bracketed(&print::latex(&f)), print::latex(&slope)),
                );
            }
            Ok(())
        }
        Operation::ArcLength => arc_length(trail, arguments),
        Operation::Implicit => implicit(trail, arguments, degrees),
        Operation::Derivative | Operation::Integral | Operation::Limit | Operation::ValueAt => {
            let gathered = piecewise::gathered(&arguments[0], degrees)?;
            if let Some(body) = &gathered {
                trail.note(Rule::EachPiece, to_latex(body));
            }
            let parts = piecewise::arguments(gathered.as_ref().unwrap_or(&arguments[0])).ok_or(NONE)?;
            match operation {
                Operation::Derivative => {
                    let order = arguments.get(1).map_or(Ok(int(1)), |order| lower(order, degrees))?;
                    if order != int(1) || degrees {
                        return Err(NONE);
                    }
                    slope(trail, parts)
                }
                Operation::Integral if arguments.len() == 3 => split_integral(trail, parts, &arguments[1..], degrees),
                Operation::Limit => sides(trail, parts, (v, side), &arguments[1], degrees),
                Operation::ValueAt => value(trail, parts, &arguments[1], degrees),
                _ => Err(NONE),
            }
        }
        _ => Err(NONE),
    }
}

// Triangles

const SIDES: [&str; 3] = ["a", "b", "c"];
const ANGLES: [&str; 3] = ["A", "B", "C"];

/// How a triangle's angles are written: as decimals, or in minutes and seconds.
#[derive(Clone, Copy)]
struct Protractor {
    sexagesimal: bool,
}

impl Protractor {
    fn read(self, degrees: &Expr) -> Result<(String, bool)> {
        if self.sexagesimal {
            let (latex, _, whole) = angle::written(degrees)?;
            return Ok((latex, whole));
        }
        let shown = eval::approximate(degrees)?.shown_with(DIGITS).display;
        let exact = degrees.as_num().is_some_and(|q| shown.to_rational() == *q);
        Ok((format!("{}^{{\\circ}}", shown.latex()), exact))
    }

    fn sine(self, degrees: &Expr) -> Result<String> {
        Ok(format!("\\sin {}", self.read(degrees)?.0))
    }

    /// The third angle from the other two.
    fn sum(self, trail: &mut Trail, angles: &[Expr; 3], missing: usize) -> Result<()> {
        let [first, second] = others(missing);
        trail.note(
            Rule::AngleSum,
            format!(
                "{}=180^{{\\circ}}-{}-{}{}",
                ANGLES[missing],
                self.read(&angles[first])?.0,
                self.read(&angles[second])?.0,
                equals(self.read(&angles[missing])?)
            ),
        );
        Ok(())
    }

    /// An angle from the three sides.
    fn cosine_rule(self, trail: &mut Trail, triangle: &Triangle, place: usize) -> Result<()> {
        let [first, second] = others(place);
        let (a, b, c) = (SIDES[place], SIDES[first], SIDES[second]);
        let name = ANGLES[place];
        let [x, y, z] = [place, first, second].map(|i| &triangle.sides[i]);
        trail.note(Rule::CosineRule, format!("\\cos {name}=\\frac{{{b}^{{2}}+{c}^{{2}}-{a}^{{2}}}}{{2{b}{c}}}"));
        let square = |x: &Expr| pow(x.clone(), int(2));
        let top = sub(add(vec![square(y)?, square(z)?])?, square(x)?)?;
        let ratio = simplified(&div(top, mul(vec![int(2), y.clone(), z.clone()])?)?);
        trail.note(
            Rule::Substitution,
            format!(
                "\\cos {name}=\\frac{{{}+{}-{}}}{{2\\cdot {}\\cdot {}}}{}",
                squared(y)?,
                squared(z)?,
                squared(x)?,
                factor(y)?,
                factor(z)?,
                equals(size(&ratio)?)
            ),
        );
        trail.note(Rule::InverseFunction, format!("{name}{}", equals(self.read(&triangle.angles[place])?)));
        Ok(())
    }

    /// A side from another one and the angles that both face.
    fn sine_rule(self, trail: &mut Trail, triangle: &Triangle, wanted: usize, known: usize) -> Result<()> {
        trail.note(
            Rule::Substitution,
            format!(
                "{}=\\frac{{{}\\cdot {}}}{{{}}}{}",
                SIDES[wanted],
                factor(&triangle.sides[known])?,
                self.sine(&triangle.angles[wanted])?,
                self.sine(&triangle.angles[known])?,
                equals(size(&triangle.sides[wanted])?)
            ),
        );
        Ok(())
    }

    fn area(self, trail: &mut Trail, triangle: &Triangle) -> Result<()> {
        let [a, b, _] = &triangle.sides;
        trail.note(
            Rule::Area,
            format!(
                "S=\\frac{{1}}{{2}}ab\\sin C=\\frac{{1}}{{2}}\\cdot {}\\cdot {}\\cdot {}{}",
                factor(a)?,
                factor(b)?,
                self.sine(&triangle.angles[2])?,
                equals(size(&triangle.area()?)?)
            ),
        );
        Ok(())
    }
}

fn others(place: usize) -> [usize; 2] {
    match place {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}

fn solved_triangle(trail: &mut Trail, arguments: &[Node], degrees: bool) -> Result<()> {
    let case = triangle::case(arguments, degrees)?;
    let found = case.solve()?;
    let by = Protractor { sexagesimal: arguments.iter().any(angle::written_so) };
    let too_wide = |a: &Expr, b: &Expr| -> Result<String> {
        let sum = add(vec![a.clone(), b.clone()])?;
        Ok(format!("A+B{}\\ge 180^{{\\circ}}", equals(by.read(&sum)?)))
    };
    match &case {
        Case::Sides(sides) => {
            let Some(triangle) = found.first() else {
                let mut order = sides.clone();
                order.sort_by(|x, y| estimate(x).total_cmp(&estimate(y)));
                let [x, y, z] = &order;
                trail.note(Rule::NoTriangle, format!("{}+{}\\le {}", shown(x)?, shown(y)?, shown(z)?));
                return Ok(());
            };
            by.cosine_rule(trail, triangle, 0)?;
            by.cosine_rule(trail, triangle, 1)?;
            by.sum(trail, &triangle.angles, 2)?;
        }
        Case::Between(a, angle, b) => {
            let triangle = found.first().ok_or(NONE)?;
            trail.note(Rule::CosineRule, "c^{2}=a^{2}+b^{2}-2ab\\cos C");
            let (x, y) = (factor(a)?, factor(b)?);
            trail.note(
                Rule::Substitution,
                format!(
                    "c=\\sqrt{{{}+{}-2\\cdot {x}\\cdot {y}\\cdot \\cos {}}}{}",
                    squared(a)?,
                    squared(b)?,
                    by.read(angle)?.0,
                    equals(size(&triangle.sides[2])?)
                ),
            );
            by.cosine_rule(trail, triangle, 0)?;
            by.sum(trail, &triangle.angles, 1)?;
        }
        Case::Adjacent(a, b, angle) => {
            trail.note(Rule::SineRule, "\\frac{\\sin B}{b}=\\frac{\\sin A}{a}");
            let ratio = div(mul(vec![b.clone(), triangle::sine(angle)?])?, a.clone())?;
            let sine = format!("\\frac{{{}\\cdot {}}}{{{}}}", factor(b)?, by.sine(angle)?, shown(a)?);
            trail.note(Rule::Substitution, format!("\\sin B={sine}{}", equals(size(&ratio)?)));
            let acute = match found.first() {
                None if estimate(&ratio) > 1.0 => {
                    trail.note(Rule::NoTriangle, "\\sin B>1");
                    return Ok(());
                }
                None => triangle::arcsine(&ratio)?,
                Some(first) => first.angles[1].clone(),
            };
            let obtuse = sub(int(180), acute.clone())?;
            if acute == obtuse {
                trail.note(Rule::InverseFunction, format!("B{}", equals(by.read(&acute)?)));
            } else {
                trail.note(
                    Rule::InverseFunction,
                    format!("B_{{1}}{},\\quad B_{{2}}{}", equals(by.read(&acute)?), equals(by.read(&obtuse)?)),
                );
                if found.is_empty() {
                    trail.note(Rule::NoTriangle, too_wide(angle, &acute)?.replace("+B", "+B_{1}"));
                } else if found.len() == 1 {
                    trail.note(Rule::NotAllowed, too_wide(angle, &obtuse)?.replace("+B", "+B_{2}"));
                }
            }
            for triangle in &found {
                by.sum(trail, &triangle.angles, 2)?;
                by.sine_rule(trail, triangle, 2, 0)?;
                by.area(trail, triangle)?;
            }
        }
        Case::Angles { a, b, place, .. } => {
            let Some(triangle) = found.first() else {
                trail.note(Rule::NoTriangle, too_wide(a, b)?);
                return Ok(());
            };
            by.sum(trail, &triangle.angles, 2)?;
            trail.note(Rule::SineRule, "\\frac{a}{\\sin A}=\\frac{b}{\\sin B}=\\frac{c}{\\sin C}");
            for wanted in others(*place) {
                by.sine_rule(trail, triangle, wanted, *place)?;
            }
        }
    }
    if let ([triangle], false) = (&found[..], matches!(case, Case::Adjacent(..))) {
        by.area(trail, triangle)?;
    }
    Ok(())
}

// Chance and samples

fn binomial(trail: &mut Trail, arguments: &[Node], cumulative: bool, degrees: bool) -> Result<()> {
    let [n, p, k] = &stats::numbers(arguments, degrees)?[..] else { return Err(NONE) };
    let whole = |value: &Expr| value.as_num().and_then(Rational::to_i64).ok_or(NONE);
    let (trials, successes) = (whole(n)?, whole(k)?);
    if !(0..=trials).contains(&successes) {
        return Err(NONE);
    }
    let fails = sub(int(1), p.clone())?;
    let term = |i: i64| -> Result<String> {
        let (p, q) = (factor(p)?, factor(&fails)?);
        Ok(format!("\\binom{{{trials}}}{{{i}}}\\cdot {p}^{{{i}}}\\cdot {q}^{{{}}}", trials - i))
    };
    if !cumulative {
        trail.note(Rule::Formula, "P(X=k)=\\binom{n}{k}p^{k}(1-p)^{n-k}");
        trail.note(Rule::Substitution, format!("P(X={successes})={}", term(successes)?));
        return Ok(());
    }
    trail.note(Rule::Formula, "P(X\\le k)=\\sum_{i=0}^{k}\\binom{n}{i}p^{i}(1-p)^{n-i}");
    if successes < MAX_TERMS {
        for i in 0..=successes {
            let one = [int(trials), p.clone(), int(i)];
            let chance = chance::successes(&one, false)?;
            trail.note(Rule::Terms, format!("P(X={i})={}{}", term(i)?, equals(size(&chance)?)));
        }
    }
    Ok(())
}

fn normal(trail: &mut Trail, operation: Operation, arguments: &[Node], degrees: bool) -> Result<()> {
    let area = operation == Operation::NormalArea;
    let taken = if area { 2 } else { 1 };
    let (mean, deviation) = chance::scale(arguments, taken, degrees)?;
    let scaled = arguments.len() > taken;
    if !area {
        let p = chance::number(&arguments[0], degrees)?;
        let z = chance::inverse_normal(p);
        trail.note(Rule::CriticalValue, format!("\\Phi(z)={}\\;\\Rightarrow\\;z\\approx {}", near(p), near(z)));
        if scaled {
            trail.note(Rule::Formula, "x=\\mu+z\\sigma");
            let z = if z < 0.0 { bracketed(&near(z)) } else { near(z) };
            trail.note(Rule::Substitution, format!("x\\approx {}+{z}\\cdot {}", near(mean), near(deviation)));
        }
        return Ok(());
    }
    let ends = [chance::number(&arguments[0], degrees)?, chance::number(&arguments[1], degrees)?];
    let standard = ends.map(|end| (end - mean) / deviation);
    if scaled {
        trail.note(Rule::Standardise, "z=\\frac{x-\\mu}{\\sigma}");
        for (place, (end, z)) in ends.into_iter().zip(standard).enumerate().filter(|(_, (end, _))| end.is_finite()) {
            let gap = format!(
                "{}{}",
                near(end),
                if mean < 0.0 { format!("+{}", near(-mean)) } else { format!("-{}", near(mean)) }
            );
            let top = format!("z_{{{}}}=\\frac{{{gap}}}{{{}}}", place + 1, near(deviation));
            trail.note(Rule::Substitution, format!("{top}{}", rounded(z)));
        }
    }
    let [low, high] = standard;
    let below = |z: f64| format!("\\Phi\\left({}\\right)", near(z));
    let value = |z: f64| near(chance::between(f64::NEG_INFINITY, z));
    let (names, values) = match (low.is_finite(), high.is_finite()) {
        (true, true) => (format!("{}-{}", below(high), below(low)), format!("{}-{}", value(high), value(low))),
        (true, false) => (format!("1-{}", below(low)), format!("1-{}", value(low))),
        (false, true) => (below(high), value(high)),
        (false, false) => return Err(NONE),
    };
    trail.note(Rule::NormalCurve, format!("P={names}\\approx {values}"));
    Ok(())
}

/// The sign and the value: = when six digits are all of it.
fn rounded(value: f64) -> String {
    let latex = near(value);
    let whole = (value * 1000.0).fract() == 0.0 && value.abs() < 1000.0;
    equals((latex, whole))
}

fn medians(trail: &mut Trail, operation: Operation, arguments: &[Node], degrees: bool) -> Result<()> {
    let values = stats::sorted(stats::numbers(arguments, degrees)?)?;
    if values.len() < 2 {
        return Err(NONE);
    }
    let list =
        |values: &[Expr]| Ok::<_, EvaluationError>(values.iter().map(shown).collect::<Result<Vec<_>>>()?.join(",\\;"));
    trail.note(Rule::InOrder, list(&values)?);
    let half = values.len() / 2;
    let middle = |values: &[Expr]| -> Result<String> {
        let half = values.len() / 2;
        Ok(match values.len() % 2 {
            1 => shown(&values[half])?,
            _ => format!("\\frac{{{}+{}}}{{2}}", shown(&values[half - 1])?, wrapped(&values[half])),
        })
    };
    if operation == Operation::Median {
        trail.note(Rule::Median, middle(&values)?);
        return Ok(());
    }
    trail.note(Rule::Median, format!("Q_{{2}}={}", middle(&values)?));
    for (rule, name, part) in
        [(Rule::LowerHalf, "Q_{1}", &values[..half]), (Rule::UpperHalf, "Q_{3}", &values[values.len() - half..])]
    {
        trail.note(rule, format!("{}\\;\\Rightarrow\\;{name}={}", list(part)?, middle(part)?));
    }
    Ok(())
}

fn interval(trail: &mut Trail, operation: Operation, arguments: &[Node], degrees: bool) -> Result<()> {
    let found = inference::interval(operation, arguments, degrees)?;
    let numbers = arguments.iter().map(|node| chance::number(node, degrees)).collect::<Result<Vec<_>>>()?;
    let level = numbers.last().copied().unwrap_or_default();
    let (name, critical) = found.critical;
    let error = found.margin / critical;
    if operation == Operation::ProportionInterval {
        let [x, n, _] = numbers[..] else { return Err(NONE) };
        let share = near(found.centre);
        trail.note(
            Rule::Mean,
            format!("\\hat{{p}}=\\frac{{x}}{{n}}=\\frac{{{}}}{{{}}}{}", near(x), near(n), rounded(found.centre)),
        );
        trail.note(
            Rule::StandardError,
            format!(
                "\\sqrt{{\\frac{{\\hat{{p}}(1-\\hat{{p}})}}{{n}}}}=\\sqrt{{\\frac{{{share}\\cdot {}}}{{{}}}}}{}",
                near(1.0 - found.centre),
                near(n),
                rounded(error)
            ),
        );
    } else {
        let [_, deviation, n, _] = numbers[..] else { return Err(NONE) };
        let letter = if name == "t" { "s" } else { "\\sigma" };
        trail.note(Rule::StandardError, spread_of_the_mean(letter, deviation, n, error));
        if name == "t" {
            trail.note(Rule::Freedom, format!("\\nu=n-1={}", near(n - 1.0)));
        }
    }
    let area = near((1.0 + level) / 2.0);
    trail.note(
        Rule::CriticalValue,
        format!("\\frac{{1+{}}}{{2}}={area}\\;\\Rightarrow\\;{name}\\approx {}", near(level), near(critical)),
    );
    trail.note(Rule::Margin, format!("E={}\\cdot {}{}", near(critical), near(error), rounded(found.margin)));
    let centre = near(found.centre);
    let margin = near(found.margin);
    trail.note(Rule::Substitution, format!("\\left({centre}-{margin},\\;{centre}+{margin}\\right)"));
    Ok(())
}

fn spread_of_the_mean(letter: &str, deviation: f64, n: f64, error: f64) -> String {
    format!(
        "\\frac{{{letter}}}{{\\sqrt{{n}}}}=\\frac{{{}}}{{\\sqrt{{{}}}}}{}",
        near(deviation),
        near(n),
        rounded(error)
    )
}

fn test(trail: &mut Trail, operation: Operation, arguments: &[Node], degrees: bool) -> Result<()> {
    let (name, statistic, [both, upper, lower]) = inference::test(operation, arguments, degrees)?;
    let numbers = arguments.iter().map(|node| chance::number(node, degrees)).collect::<Result<Vec<_>>>()?;
    let minus = |value: f64| if value < 0.0 { bracketed(&near(value)) } else { near(value) };
    let (centre, expected, error, formula) = if operation == Operation::ProportionTest {
        let [x, n, p] = numbers[..] else { return Err(NONE) };
        let error = (p * (1.0 - p) / n).sqrt();
        trail.note(Rule::Hypothesis, format!("H_{{0}}:\\;p={}", near(p)));
        trail.note(
            Rule::Mean,
            format!("\\hat{{p}}=\\frac{{x}}{{n}}=\\frac{{{}}}{{{}}}{}", near(x), near(n), rounded(x / n)),
        );
        trail.note(
            Rule::StandardError,
            format!(
                "\\sqrt{{\\frac{{p_{{0}}(1-p_{{0}})}}{{n}}}}=\\sqrt{{\\frac{{{}\\cdot {}}}{{{}}}}}{}",
                near(p),
                near(1.0 - p),
                near(n),
                rounded(error)
            ),
        );
        (x / n, p, error, "\\frac{\\hat{p}-p_{0}}{\\sqrt{p_{0}(1-p_{0})/n}}")
    } else {
        let [mean, expected, deviation, n] = numbers[..] else { return Err(NONE) };
        let error = deviation / n.sqrt();
        let letter = if name == "t" { "s" } else { "\\sigma" };
        trail.note(Rule::Hypothesis, format!("H_{{0}}:\\;\\mu={}", near(expected)));
        trail.note(Rule::StandardError, spread_of_the_mean(letter, deviation, n, error));
        if name == "t" {
            trail.note(Rule::Freedom, format!("\\nu=n-1={}", near(n - 1.0)));
        }
        let formula = if name == "t" {
            "\\frac{\\bar{x}-\\mu_{0}}{s/\\sqrt{n}}"
        } else {
            "\\frac{\\bar{x}-\\mu_{0}}{\\sigma/\\sqrt{n}}"
        };
        (mean, expected, error, formula)
    };
    trail.note(
        Rule::Statistic,
        format!(
            "{name}={formula}=\\frac{{{}-{}}}{{{}}}{}",
            near(centre),
            minus(expected),
            near(error),
            rounded(statistic)
        ),
    );
    let capital = name.to_uppercase();
    let (size, value) = (near(statistic.abs()), near(statistic));
    trail.note(Rule::PValue, format!("P_{{\\ne}}=2\\,P({capital}>{size})\\approx {}", near(both)));
    trail.note(Rule::PValue, format!("P_{{>}}=P({capital}>{value})\\approx {}", near(upper)));
    trail.note(Rule::PValue, format!("P_{{<}}=P({capital}<{value})\\approx {}", near(lower)));
    Ok(())
}

// Vectors and matrices

fn vectors(trail: &mut Trail, operation: Operation, arguments: &[Node], degrees: bool) -> Result<()> {
    let entries =
        |node: &Node| -> Result<Vec<Expr>> { Ok(matrix::evaluate(node, degrees)?.matrix.entries().cloned().collect()) };
    let a = entries(&arguments[0])?;
    if operation == Operation::Norm {
        let squares = a.iter().map(|entry| {
            let latex = wrapped(entry);
            let simple = latex.len() == 1 || entry.as_num().is_some_and(|q| q.is_integer());
            format!("{}^{{2}}", if simple || latex.starts_with("\\left(") { latex } else { bracketed(&latex) })
        });
        trail.note(Rule::Formula, format!("\\sqrt{{{}}}", joined(squares)));
        return Ok(());
    }
    let b = entries(&arguments[1])?;
    let product = |i: usize, j: usize| format!("{}\\cdot {}", wrapped(&a[i]), wrapped(&b[j]));
    if operation == Operation::Dot {
        trail.note(Rule::Terms, joined((0..a.len()).map(|i| product(i, i))));
        return Ok(());
    }
    let row = |row: &[Expr]| row.iter().map(print::latex).collect::<Vec<_>>().join("&");
    trail.note(
        Rule::Formula,
        format!(
            "\\det\\begin{{bmatrix}}\\mathbf{{i}}&\\mathbf{{j}}&\\mathbf{{k}}\\\\{}\\\\{}\\end{{bmatrix}}",
            row(&a),
            row(&b)
        ),
    );
    let each = [(1, 2), (2, 0), (0, 1)].map(|(i, j)| format!("{}-{}", product(i, j), product(j, i)));
    trail.note(Rule::Cofactors, format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", each.join("\\\\")));
    Ok(())
}

/// det(λI − A) as it is written before working it out.
fn shifted_determinant(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    let side = matrix.width();
    let entry = |i: usize, j: usize| {
        let entry = matrix.rows[i][j].clone();
        if i == j { sub(Expr::Var('λ'), entry) } else { neg(entry) }
    };
    let rows: Vec<Vec<Expr>> =
        (0..side).map(|i| (0..side).map(|j| entry(i, j)).collect::<Result<_>>()).collect::<Result<_>>()?;
    let written: Vec<String> =
        rows.iter().map(|row| row.iter().map(print::latex).collect::<Vec<_>>().join("&")).collect();
    trail.note(
        Rule::CharacteristicPolynomial,
        format!("\\det(\\lambda I-A)=\\det\\begin{{bmatrix}}{}\\end{{bmatrix}}", written.join("\\\\")),
    );
    if let [first, second] = &rows[..] {
        let [a, b, c, d] = [&first[0], &first[1], &second[0], &second[1]].map(wrapped);
        let crossed = if first[1].is_zero() || second[0].is_zero() { String::new() } else { format!("-{b}\\cdot {c}") };
        trail.note(Rule::Cofactors, format!("{a}\\cdot {d}{crossed}"));
    }
    Ok(())
}

fn column(vector: &[Expr]) -> String {
    let entries: Vec<String> = vector.iter().map(print::latex).collect();
    format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", entries.join("\\\\"))
}

/// The generalised eigenvectors that an eigenvalue with too few of its own needs.
fn chained(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    for chain in decomposition::chains(matrix)?.iter().filter(|chain| chain.vectors.len() > 1) {
        let named = |(k, vector): (usize, &Vec<Expr>)| format!("\\mathbf{{v}}_{{{}}}={}", k + 1, column(vector));
        let vectors: Vec<String> = chain.vectors.iter().enumerate().map(named).collect();
        let value = print::latex(&chain.value);
        trail.note(
            Rule::JordanChains,
            format!(
                "\\lambda={value}:\\quad (A-\\lambda I)\\,\\mathbf{{v}}_{{k+1}}=\\mathbf{{v}}_{{k}}\\;\\Rightarrow\\;{}",
                vectors.join(",\\;")
            ),
        );
    }
    Ok(())
}

fn straightened(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    let straight = decomposition::orthogonal(matrix)?.straight;
    if straight.len() > 1 {
        let along =
            "\\frac{\\mathbf{a}_{k}\\cdot \\mathbf{u}_{i}}{\\mathbf{u}_{i}\\cdot \\mathbf{u}_{i}}\\,\\mathbf{u}_{i}";
        trail.note(Rule::Formula, format!("\\mathbf{{u}}_{{k}}=\\mathbf{{a}}_{{k}}-\\sum_{{i<k}}{along}"));
    }
    for (k, Straight { from, shares, vector, length }) in straight.iter().enumerate() {
        let mut terms = vec![format!("\\mathbf{{a}}_{{{}}}", from + 1)];
        for (i, share) in shares.iter().enumerate().filter(|(_, share)| !share.is_zero()) {
            let size = matrix::coefficient(&neg(share.clone())?);
            terms.push(format!("{size}\\,\\mathbf{{u}}_{{{}}}", i + 1));
        }
        let name = format!("\\mathbf{{u}}_{{{}}}", k + 1);
        let sum = joined(terms.into_iter());
        let size = print::latex(length);
        trail.note(
            Rule::GramSchmidt,
            format!("{name}={sum}={},\\quad \\left\\|{name}\\right\\|={size}", column(vector)),
        );
    }
    trail.note(
        Rule::Formula,
        "\\mathbf{q}_{k}=\\frac{\\mathbf{u}_{k}}{\\left\\|\\mathbf{u}_{k}\\right\\|},\\quad R=Q^{T}A",
    );
    Ok(())
}

/// Down to Γ(1) or Γ(1/2), one factor at a time.
fn gamma(trail: &mut Trail, value: &Expr) -> Result<()> {
    const MAX_FACTORS: i64 = 8;
    let twice = value.as_num().and_then(|q| q.mul(&Rational::from_i64(2)).to_i64());
    let name = format!("\\Gamma\\left({}\\right)", print::latex(value));
    match twice {
        Some(twice) if twice > 0 && twice % 2 == 0 => {
            trail.note(Rule::Formula, "\\Gamma(n)=(n-1)!");
            trail.note(Rule::Substitution, format!("{name}={}!", twice / 2 - 1));
        }
        Some(twice) if twice % 2 != 0 && twice.abs() <= 2 * MAX_FACTORS => {
            trail.note(
                Rule::Formula,
                "\\Gamma(x+1)=x\\,\\Gamma(x),\\quad \\Gamma\\left(\\tfrac{1}{2}\\right)=\\sqrt{\\pi}",
            );
            let half = |n: i64| {
                if n < 0 { format!("\\left(-\\frac{{{}}}{{2}}\\right)", -n) } else { format!("\\frac{{{n}}}{{2}}") }
            };
            let line = |from: i64, to: i64| {
                (0..(from - to) / 2).map(|k| half(from - 2 - 2 * k)).collect::<Vec<_>>().join("\\cdot ")
            };
            match twice {
                1 => {}
                2.. => trail.note(Rule::Substitution, format!("{name}={}\\cdot \\sqrt{{\\pi}}", line(twice, 1))),
                _ => trail.note(Rule::Substitution, format!("{name}=\\frac{{\\sqrt{{\\pi}}}}{{{}}}", line(1, twice))),
            }
        }
        _ => trail.note(Rule::Formula, "\\Gamma(x)=\\int_{0}^{\\infty}t^{x-1}e^{-t}\\,dt"),
    }
    Ok(())
}

fn eigenvectors(trail: &mut Trail, matrix: &Matrix) -> Result<()> {
    characteristic(trail, matrix)?;
    for one in matrix.eigenvalues()?.found {
        let vectors: Vec<String> = one.vectors.iter().map(|vector| column(vector)).collect();
        trail.note(
            Rule::Eigenvectors,
            format!(
                "\\lambda={}:\\quad (A-\\lambda I)\\,\\mathbf{{v}}=\\mathbf{{0}}\\;\\Rightarrow\\;{}",
                print::latex(&one.value),
                vectors.join(",\\;")
            ),
        );
    }
    Ok(())
}

// Curves

fn arc_length(trail: &mut Trail, arguments: &[Node]) -> Result<()> {
    let (v, slopes, integral) = operate::length_integral(arguments)?;
    let letter = letter_latex(v);
    let [from, to] = [&arguments[arguments.len() - 2], &arguments[arguments.len() - 1]].map(to_latex);
    let along =
        if slopes.len() == 1 { "\\sqrt{1+(y')^{2}}".to_owned() } else { "\\sqrt{(x')^{2}+(y')^{2}}".to_owned() };
    trail.note(Rule::Formula, format!("L=\\int_{{{from}}}^{{{to}}}{along}\\,d{letter}"));
    let names: &[&str] = if slopes.len() == 1 { &["y'"] } else { &["x'", "y'"] };
    let each: Vec<String> =
        names.iter().zip(&slopes).map(|(name, slope)| format!("{name}={}", print::latex(slope))).collect();
    trail.note(Rule::KnownDerivative, each.join(",\\quad "));
    trail.note(Rule::Substitution, to_latex(&integral));
    let Node::Call { arguments, .. } = &integral else { return Err(NONE) };
    let before = trail.0.len();
    if called(trail, &integral, (Operation::Integral, v, Side::Both), arguments, false).is_err() {
        trail.0.truncate(before);
    }
    Ok(())
}

fn implicit(trail: &mut Trail, arguments: &[Node], degrees: bool) -> Result<()> {
    let [f, by_x, by_y] = operate::implicit_parts(&arguments[0], degrees)?;
    if degrees && crate::steps::waves(&f) {
        return Err(NONE);
    }
    trail.note(Rule::StandardForm, format!("{}=0", print::latex(&f)));
    let share = if by_y == int(1) { "y'".to_owned() } else { format!("{}\\,y'", wrapped(&by_y)) };
    let whole = if by_x.is_zero() { share } else { joined([print::latex(&by_x), share].into_iter()) };
    trail.note(Rule::BothSides, format!("{whole}=0"));
    let ratio = |x: &Expr, y: &Expr| format!("y'=-\\frac{{{}}}{{{}}}", print::latex(x), print::latex(y));
    trail.note(Rule::Isolate, ratio(&by_x, &by_y));
    if let [_, x, y] = arguments {
        let (x, y) = (lower(x, degrees)?, lower(y, degrees)?);
        let at = |value: &Expr| substitute(&substitute(value, 'x', &x)?, 'y', &y).map(|value| simplified(&value));
        let point = format!("x={},\\;y={}", print::latex(&x), print::latex(&y));
        trail.note(Rule::Substitution, format!("{point}:\\quad {}", ratio(&at(&by_x)?, &at(&by_y)?)));
    }
    Ok(())
}

// Functions by pieces

fn slope(trail: &mut Trail, parts: &[Node]) -> Result<()> {
    let v = piecewise::letter(parts)?;
    let found = piecewise::slopes(parts, false)?;
    for (body, slope, range) in &found.stretches {
        let mut open = range.clone();
        [&mut open.low, &mut open.high].into_iter().flatten().for_each(|end| end.closed = false);
        trail.note(
            Rule::EachPiece,
            format!("{}:\\quad {}'={}", open.latex(v), bracketed(&print::latex(body)), print::latex(slope)),
        );
    }
    let tends = |limit: &Limit| match limit {
        Limit::Value(value) => print::latex(value),
        Limit::Infinite(negative) => if *negative { "-\\infty" } else { "\\infty" }.to_owned(),
        _ => "\\nexists".to_owned(),
    };
    for joint in &found.joints {
        let at = print::latex(&joint.at.value);
        let [left, right] = joint.sides.each_ref().map(tends);
        let here = joint.here.as_ref().map_or("\\nexists".to_owned(), print::latex);
        trail.note(
            Rule::Continuity,
            format!("f\\!\\left({at}^{{-}}\\right)={left},\\quad f\\!\\left({at}\\right)={here},\\quad f\\!\\left({at}^{{+}}\\right)={right}"),
        );
        if let Some(slopes) = &joint.slopes {
            let [left, right] = slopes.each_ref().map(tends);
            trail.note(
                Rule::SlopesFromEachSide,
                format!("f'\\!\\left({at}^{{-}}\\right)={left},\\quad f'\\!\\left({at}^{{+}}\\right)={right}"),
            );
        }
    }
    Ok(())
}

fn split_integral(trail: &mut Trail, parts: &[Node], ends: &[Node], degrees: bool) -> Result<()> {
    let v = piecewise::letter(parts)?;
    let place = |node: &Node| chance::number(node, degrees);
    let (from, to) = (place(&ends[0])?, place(&ends[1])?);
    if from >= to {
        return Err(NONE);
    }
    let functions = [piecewise::pieces(parts, degrees)?];
    let mut whole = Vec::new();
    let mut each = Vec::new();
    for region in piecewise::regions(&functions) {
        let position = |end: &Option<Bound>, far: f64| end.as_ref().map_or(far, |end| end.at);
        let (low, high) = (position(&region.range.low, f64::NEG_INFINITY), position(&region.range.high, f64::INFINITY));
        if low.max(from) >= high.min(to) {
            continue;
        }
        let written = |inner: bool, end: &Option<Bound>, node: &Node| match end {
            Some(end) if inner => print::latex(&end.value),
            _ => to_latex(node),
        };
        let a = written(low > from, &region.range.low, &ends[0]);
        let b = written(high < to, &region.range.high, &ends[1]);
        let body = lower(region.bodies[0], degrees)?;
        let integral = format!("\\int_{{{a}}}^{{{b}}}{}\\,d{}", wrapped(&body), letter_latex(v));
        let found = primitive(&body, v).ok_or(NONE)?;
        each.push(format!("{integral}=\\left[{}\\right]_{{{a}}}^{{{b}}}", print::latex(&found)));
        whole.push(integral);
    }
    trail.note(Rule::SplitIntegral, whole.join("+"));
    each.into_iter().for_each(|line| trail.note(Rule::Barrow, line));
    Ok(())
}

fn sides(trail: &mut Trail, parts: &[Node], (_, side): (char, Side), at: &Node, degrees: bool) -> Result<()> {
    let v = piecewise::letter(parts)?;
    let Point::At(value) = operate::point(at, degrees)? else { return Err(NONE) };
    let pieces = piecewise::pieces(parts, degrees)?;
    let place = Point::At(value.clone());
    let wanted: &[From] = match side {
        Side::Left => &[From::Left],
        Side::Right => &[From::Right],
        Side::Both => &[From::Left, From::Right],
    };
    for &from in wanted {
        let body = lower(piecewise::body_at(&pieces, Some(&value), estimate(&value), from)?, degrees)?;
        let Limit::Value(found) = limit::one_sided(&body, v, &place, from == From::Left)? else { return Err(NONE) };
        let mark = if from == From::Left { "-" } else { "+" };
        trail.note(
            Rule::FromEachSide,
            format!(
                "\\lim_{{{}\\to {}^{{{mark}}}}}{}={}",
                letter_latex(v),
                print::latex(&value),
                wrapped(&body),
                print::latex(&found)
            ),
        );
    }
    Ok(())
}

fn value(trail: &mut Trail, parts: &[Node], at: &Node, degrees: bool) -> Result<()> {
    let v = piecewise::letter(parts)?;
    let Point::At(value) = operate::point(at, degrees)? else { return Err(NONE) };
    let functions = [piecewise::pieces(parts, degrees)?];
    let place = estimate(&value);
    let regions = piecewise::regions(&functions);
    let region = regions.iter().find(|region| region.range.holds(Some(&value), place, From::Here)).ok_or(NONE)?;
    trail.note(Rule::EachPiece, format!("{}:\\quad {}", region.range.latex(v), to_latex(region.bodies[0])));
    let body = region.bodies[0].with_letter(v, &*syntax::parse(&print::text(&value))?);
    trail.note(Rule::Substitution, to_latex(&body));
    Ok(())
}

/// An equation solved on each stretch, or `None` when it has no pieces.
pub fn equation(
    trail: &mut Trail,
    writer: &Writer,
    (left, relation, right): (&Node, Relation, Option<&Node>),
    v: char,
) -> Result<Option<()>> {
    let Some(all) = piecewise::solved_by_stretches((left, relation, right), v, writer.degrees())? else {
        return Ok(None);
    };
    for solved in all {
        let bodies = &solved.bodies;
        let other = bodies.get(1).map_or("0".to_owned(), |body| to_latex(body));
        let range: &Range = &solved.range;
        let found = match solved.found {
            Found::Roots(roots, _) if roots.is_empty() => "\\varnothing".to_owned(),
            Found::Roots(roots, _) => {
                let each = roots.iter().map(|root| {
                    let (latex, _, whole) = writer.value(&root.value, root.exact)?;
                    Ok(format!("{}{}", letter_latex(v), equals((latex, whole))))
                });
                each.collect::<Result<Vec<_>>>()?.join(",\\;")
            }
            Found::Along(pieces) => answer::stretches(writer, v, 'n', &Stretches { pieces, period: None })?.latex,
        };
        trail.note(
            Rule::EachPiece,
            format!(
                "{}:\\quad {}{}{other}\\;\\Rightarrow\\;{found}",
                range.latex(v),
                to_latex(bodies[0]),
                relation_latex(relation)
            ),
        );
    }
    Ok(Some(()))
}
