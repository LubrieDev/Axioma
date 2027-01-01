// SPDX-License-Identifier: GPL-3.0-only
//! Axioma's mathematical engine, written without third-party mathematics.
//!
//! A calculation goes through four stages:
//! 1. [`syntax`] reads calculator text or LaTeX into a tree that keeps the
//!    user's notation, for the preview.
//! 2. [`expr`] lowers it to a canonical exact value. Domains, parity and
//!    special angles are decided there, on exact numbers.
//! 3. [`eval`] approximates that value with a proven error bound, adding
//!    digits until the shown digits are certain.
//! 4. [`print`] and [`format`] present the exact value and its decimals.
//!
//! Input with unknowns goes from stage 2 to [`calculus`], [`limit`], [`operate`]
//! or [`solve`], and [`answer`] writes what they find. [`trace`] samples a
//! function to draw it.

mod algebra;
mod angle;
mod answer;
mod calculus;
mod chance;
mod complex;
mod conic;
#[cfg(test)]
mod consistency;
mod decomposition;
mod error;
mod eval;
mod expr;
mod format;
mod inference;
mod limit;
mod matrix;
mod multi;
mod nonlinear;
mod num;
mod numbers;
mod ode;
mod operate;
mod piecewise;
mod plot;
mod poly;
mod print;
mod real;
mod rewrite;
mod series;
mod solve;
mod stats;
mod steps;
mod stored;
mod syntax;
mod taylor;
mod trace;
mod triangle;
mod workings;

pub use error::{EvaluationError, SyntaxIssue};
pub use plot::{Curve, crossings, letters_with_values, parts};
pub use steps::{Rule, Step, steps, steps_with};
pub use stored::Stored;
pub use trace::{Mark, MarkKind, Region, Trace, Viewport};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const MAX_SOURCE_CHARS: usize = 2048;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AngleUnit {
    #[default]
    Radians,
    Degrees,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResultFormat {
    #[default]
    Exact,
    Numerical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub angle: AngleUnit,
    pub format: ResultFormat,
    /// Significant digits of a decimal on the display, from 1 to 30.
    pub digits: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self { angle: AngleUnit::default(), format: ResultFormat::default(), digits: eval::DISPLAY_DIGITS }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Formula {
    pub latex: String,
    /// A bare number, possibly signed or bracketed, has nothing to calculate.
    pub number_literal: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calculation {
    /// The exact value in calculator syntax, or empty when too long to copy.
    pub exact: String,
    /// 40 significant digits.
    pub precise: String,
    /// As many significant digits as the options ask for.
    pub display: String,
    /// Text that continues the calculation with this value, or empty when it
    /// would not fit the input.
    pub continuation: String,
    /// What the display shows, as plain text.
    pub text: String,
    pub latex: String,
    /// Whether the shown value is the value itself rather than an approximation.
    pub exact_display: bool,
    pub notice: Notice,
    /// What the input asks to keep, as in `5→a`.
    pub kept: Option<Stored>,
    /// The letters read with the value they had.
    pub used: Vec<Stored>,
}

/// What the interface should say next to a result, in its own language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Notice {
    #[default]
    None,
    /// An area computed in double precision, without a proven error.
    Quadrature,
    /// Roots found by sampling from −100 to 100; others may exist.
    Searched,
    NoSolution,
    AllReals,
    /// A relation between numbers that is true, or false.
    Holds,
    Fails,
    /// The kind of a conic, or what is left of one.
    Circle,
    Ellipse,
    Parabola,
    Hyperbola,
    Point,
    Lines,
}

const MAX_EXACT_TEXT: usize = 4096;
const MAX_SHOWN_TEXT: usize = 256;
const MAX_SHOWN_LATEX: usize = 2048;
const MAX_SHOWN_INTEGER_DIGITS: usize = 100;
const MAX_SHOWN_FRACTION_DIGITS: usize = 30;
const MAX_SHOWN_SUM_DENOMINATOR_DIGITS: usize = 6;
const MAX_SHOWN_CONSTANT_EXPONENT_DIGITS: usize = 2;
const MAX_SHOWN_CLOSED_FORM: usize = 24;

fn read(source: &str) -> Result<Box<syntax::Node>, EvaluationError> {
    if source.chars().count() > MAX_SOURCE_CHARS {
        return Err(EvaluationError::syntax(MAX_SOURCE_CHARS, SyntaxIssue::TooLong));
    }
    syntax::parse(source)
}

pub fn parse(source: &str) -> Result<Formula, EvaluationError> {
    if let Some((inner, letter)) = stored::split(source) {
        return Ok(Formula { latex: stored_latex(&parse(inner)?.latex, letter), number_literal: false });
    }
    let node = read(source)?;
    Ok(Formula { latex: syntax::to_latex(&node), number_literal: node.is_number_literal() })
}

fn stored_latex(inner: &str, letter: char) -> String {
    format!("{inner}\\to {}", syntax::to_latex(&syntax::Node::Variable(letter)))
}

/// LaTeX for input that may stop halfway, with a box where an operand is missing.
pub fn draft(source: &str) -> Result<String, EvaluationError> {
    if source.chars().count() > MAX_SOURCE_CHARS {
        return Err(EvaluationError::syntax(MAX_SOURCE_CHARS, SyntaxIssue::TooLong));
    }
    if let Some((inner, letter)) = stored::split(source) {
        return Ok(stored_latex(&draft(inner)?, letter));
    }
    if let Some(inner) = source.trim_end().strip_suffix('→') {
        return Ok(format!("{}\\to \\square", draft(inner)?));
    }
    syntax::parse_draft(source).map(|node| syntax::to_latex(&node)).or_else(|error| syntax::pieces(source).ok_or(error))
}

/// Exact forms worth showing: numbers, roots, π and e in sums and products.
/// Logarithms, trigonometric values and powers of e with fractional or large
/// exponents are shown as decimals, and so are sums over a long common
/// denominator: 3.141592653589793 − π reads better as ≈ −2.4 × 10⁻¹⁶.
fn presentable(value: &expr::Expr) -> bool {
    use expr::Expr;
    match value {
        Expr::Num(q) if q.is_integer() => q.numerator().digits() <= MAX_SHOWN_INTEGER_DIGITS,
        Expr::Num(q) => {
            q.numerator().digits() <= MAX_SHOWN_FRACTION_DIGITS && q.denominator().digits() <= MAX_SHOWN_FRACTION_DIGITS
        }
        Expr::Const(_) => true,
        Expr::Mul(items) => items.iter().all(presentable),
        Expr::Add(items) => {
            items.iter().all(presentable) && common_denominator(items).digits() <= MAX_SHOWN_SUM_DENOMINATOR_DIGITS
        }
        Expr::Pow(base, exponent) => {
            let Some(q) = exponent.as_num() else { return false };
            match **base {
                Expr::Const(constant) => {
                    q.digits() <= MAX_SHOWN_CONSTANT_EXPONENT_DIGITS
                        && (constant != syntax::Constant::E || q.is_integer())
                }
                _ => q.digits() <= 8 && presentable(base),
            }
        }
        _ => false,
    }
}

fn common_denominator(terms: &[expr::Expr]) -> num::Nat {
    terms.iter().fold(num::Nat::one(), |acc, term| {
        let d = expr::split_coefficient(term).0.denominator().clone();
        let g = acc.gcd(&d);
        acc.mul(&d.divmod(&g).0)
    })
}

/// LaTeX without spacing and operator choices, to tell whether a result only
/// repeats the input.
fn normalized(latex: &str) -> String {
    let mut text = latex.to_owned();
    for noise in ["\\left", "\\right", "\\!", "\\,", "\\cdot", "\\times", " ", "{", "}"] {
        text = text.replace(noise, "");
    }
    text
}

fn continuation(exact: &str, value: &expr::Expr, source: &str) -> String {
    use expr::Expr;
    let operand = match value {
        Expr::Num(q) => q.is_integer() && !q.is_negative(),
        Expr::Const(_) | Expr::Trig(..) | Expr::Arc(..) | Expr::Ln(_) | Expr::Log(..) => true,
        _ => false,
    };
    let fits = |text: &str| text.chars().count() <= MAX_SOURCE_CHARS / 2 && syntax::parse(&format!("{text}+0")).is_ok();
    let candidate = if operand { exact.to_owned() } else { format!("({exact})") };
    if !exact.is_empty() && fits(&candidate) {
        return candidate;
    }
    let original = format!("({source})");
    if fits(&original) { original } else { String::new() }
}

/// The input without the letter it goes to and with the values of the others.
fn read_with(source: &str, options: Options, stored: &[Stored]) -> Result<Filled, EvaluationError> {
    let (inner, target) = stored::split(source).map_or((source, None), |(inner, letter)| (inner, Some(letter)));
    let node = read(inner)?;
    let (node, used) = stored::fill(&node, stored, options.angle == AngleUnit::Degrees)?;
    let source = if used.is_empty() { inner.to_owned() } else { syntax::to_latex(&node) };
    Ok(Filled { node, source, target, used })
}

struct Filled {
    node: syntax::Node,
    source: String,
    target: Option<char>,
    used: Vec<char>,
}

pub fn calculate(source: &str, options: Options) -> Result<Calculation, EvaluationError> {
    calculate_with(source, options, &[])
}

pub fn calculate_with(source: &str, options: Options, stored: &[Stored]) -> Result<Calculation, EvaluationError> {
    let filled = read_with(source, options, stored)?;
    let mut found = value(Box::new(filled.node.clone()), &filled.source, options)?;
    if let Some(letter) = filled.target {
        found.kept = Some(Stored { letter, value: stored::value(&filled.node, &found, options)? });
    }
    found.used = stored.iter().filter(|one| filled.used.contains(&one.letter)).cloned().collect();
    Ok(found)
}

fn value(node: Box<syntax::Node>, source: &str, options: Options) -> Result<Calculation, EvaluationError> {
    if let Some(angle) = angle::asked(&node) {
        return angle::shown(angle);
    }
    if let Some(angle) = angle::lone(&node).filter(|_| options.angle == AngleUnit::Degrees) {
        return angle::decimal(angle, options);
    }
    let gathered = piecewise::gathered(&node, options.angle == AngleUnit::Degrees)?;
    let changed = gathered.is_some();
    let node = gathered.map_or(node, Box::new);
    let decimal = |error| match operate::by_decimals(&node, options.angle == AngleUnit::Degrees) {
        Some(value) if error == EvaluationError::NotSupported => answer::decimal(value, options),
        _ => Err(error),
    };
    if answer::applies(&node) {
        let mut found = match piecewise::arguments(&node).filter(|_| changed) {
            Some(_) => piecewise::shown(&answer::Writer { options }, &node)?,
            None => answer::build(&node, options, source).or_else(decimal)?,
        };
        found.latex = syntax::commands(&found.latex);
        return Ok(found);
    }
    let value = match expr::lower(&node, options.angle == AngleUnit::Degrees) {
        Ok(value) => value,
        Err(error) => return decimal(error),
    };
    number(&node, &value, source, options, false)
}

/// A single number. The result of an operation such as an integral also shows
/// logarithms and angles in exact form, followed by their decimals.
fn number(
    node: &syntax::Node,
    value: &expr::Expr,
    source: &str,
    options: Options,
    operation: bool,
) -> Result<Calculation, EvaluationError> {
    let approximation = eval::approximate(value)?.shown_with(options.digits);
    let exact_text = match options.angle {
        AngleUnit::Radians => print::text(value),
        AngleUnit::Degrees => print::text(&expr::in_degrees(value)?),
    };
    let exact_latex = print::latex(value);
    let exact = if exact_text.len() <= MAX_EXACT_TEXT { exact_text } else { String::new() };
    let continuation = continuation(&exact, value, source);
    let precise = approximation.precise.text();
    let display = approximation.display.text();
    let repeats_input = normalized(&exact_latex) == normalized(&syntax::to_latex(node));
    let show_exact = options.format == ResultFormat::Exact
        && presentable(value)
        && !repeats_input
        && !exact.is_empty()
        && exact.chars().count() <= MAX_SHOWN_TEXT
        && exact_latex.len() <= MAX_SHOWN_LATEX;
    if show_exact {
        let latex = match value {
            expr::Expr::Num(q) if q.is_integer() => print::integer_block(q.is_negative(), &q.numerator().to_string()),
            _ => print::display_latex(value),
        };
        return Ok(Calculation {
            text: exact.clone(),
            latex,
            exact,
            precise,
            display,
            continuation,
            exact_display: true,
            notice: Notice::None,
            kept: None,
            used: Vec::new(),
        });
    }
    if operation
        && options.format == ResultFormat::Exact
        && !matches!(value, expr::Expr::Num(_))
        && !exact.is_empty()
        && print::visible_width(&exact_latex) <= MAX_SHOWN_CLOSED_FORM
    {
        let short = approximation.clone().shown_with(8).display;
        return Ok(Calculation {
            text: exact.clone(),
            latex: format!("{exact_latex}\\approx {}", short.latex()),
            exact,
            precise,
            display,
            continuation,
            exact_display: true,
            notice: Notice::None,
            kept: None,
            used: Vec::new(),
        });
    }
    // A terminating decimal shown in full is still the exact value.
    let decimal_is_exact = approximation.exact;
    let mut latex = approximation.display.latex();
    if options.format == ResultFormat::Exact && !decimal_is_exact {
        latex = format!("\\approx {latex}");
    }
    Ok(Calculation {
        text: display.clone(),
        latex,
        exact,
        precise,
        display,
        continuation,
        exact_display: decimal_is_exact,
        notice: Notice::None,
        kept: None,
        used: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> Calculation {
        calculate(source, Options::default()).unwrap_or_else(|error| panic!("{source}: {error}"))
    }

    fn degrees(source: &str) -> Calculation {
        calculate(source, Options { angle: AngleUnit::Degrees, ..Options::default() }).unwrap()
    }

    fn fail(source: &str) -> EvaluationError {
        calculate(source, Options::default()).unwrap_err()
    }

    #[test]
    fn degrees_minutes_and_seconds() {
        assert_eq!(run("89°59'60\"-48°34'23\"").text, "41°25′37″");
        assert_eq!(run("12°12'20″/4").text, "3°3′5″");
        assert_eq!(run("-10°30'+0°").text, "-10°30′0″");
        assert_eq!(run("dms(72.345687)").text, "72°20′44.4732″");
        assert_eq!(run("dms(1/3600*59.99999)").text, "0°1′0″");
        assert!(!run("dms(1/7)").exact_display);
        assert_eq!(run("sin(30°0')").exact, "1/2");
        assert_eq!(degrees("17°34'23\"").exact, "63263/3600");
        assert_eq!(degrees("-10°30'").text, "-10.5°");
        assert!(degrees("17°34'23\"").text.starts_with("17.5730555"));
        assert_eq!(run(&run("1°2'+0°0'3\"").latex).exact, "1241π/216000");
        assert_eq!(run("y'=2x").text, "y=x^2+C");
    }

    #[test]
    fn values_kept_in_letters() {
        let mut stored = Vec::new();
        let mut keep = |source: &str| {
            let kept = calculate_with(source, Options::default(), &stored).unwrap().kept.unwrap();
            stored.retain(|other: &Stored| other.letter != kept.letter);
            stored.push(kept);
        };
        ["5→a", "2a→a", "-1/2→b", "√2/2 \\to c", "3→t", "4→n"].into_iter().for_each(&mut keep);
        keep("\\begin{bmatrix}1&2\\\\3&4\\end{bmatrix}→p");
        let with = |source: &str| calculate_with(source, Options::default(), &stored).unwrap();
        for (source, wanted) in [
            ("2a", "20"),
            ("ab", "-5"),
            ("b^2", "1/4"),
            ("c^2", "1/2"),
            ("det(p)", "-2"),
            ("diff(ax^3)", "30x^2"),
            ("diff(a^2)", "2a"),
            ("a=3", "a=3"),
            ("a+x=3", "x=-7"),
            ("solve(a+b=3)", "a=7/2"),
            ("y'=t", "y=t^2/2+C"),
            ("seq(n^2;1;4)", "1, 4, 9, 16"),
            ("\\sum_{n=1}^{a}n", "55"),
        ] {
            assert_eq!(with(source).text, wanted, "{source}");
        }
        assert_eq!(with("a+x").used.iter().map(|one| one.letter).collect::<String>(), "a");
        assert_eq!(
            calculate("5→x", Options::default()).unwrap_err().to_string(),
            "x and y stay free for functions and equations (position 2)."
        );
        assert_eq!(fail("x^2→a"), EvaluationError::NotSupported);
        assert_eq!(run("x+3=5→a").kept.unwrap().value, "(2)");
        assert_eq!(fail("x^2=4→a"), EvaluationError::NotSupported);
        assert_eq!(calculate("1→p", Options::default()).unwrap().kept.unwrap().letter, 'p');
        assert_eq!(parse("5→a").unwrap().latex, "5\\to a");
        assert_eq!(draft("5→").unwrap(), "5\\to \\square");

        // A value is a number, the same in both units.
        let turned = Options { angle: AngleUnit::Degrees, ..Options::default() };
        let kept = calculate("asin(0.3)→k", turned).unwrap().kept.unwrap();
        let shown = |options| calculate_with("k", options, std::slice::from_ref(&kept)).unwrap().display;
        assert_eq!(shown(turned), shown(Options::default()));
        assert_eq!(calculate_with("sin(k)", turned, std::slice::from_ref(&kept)).unwrap().text, "3/10");
    }

    #[test]
    fn gamma_and_factorials_between_integers() {
        assert_eq!(run("gamma(5)").text, "24");
        assert_eq!(run("Γ(1/2)").text, "√π");
        assert_eq!(run("gamma(-3/2)").text, "4√π/3");
        assert_eq!(run("gamma(1/3)").text, "2.678938535");
        assert_eq!(fail("gamma(-2)"), EvaluationError::Undefined);
        assert_eq!(fail("gamma(400.3)"), EvaluationError::OutOfRange);
    }

    #[test]
    fn matrices_as_products() {
        let matrix = |rows: &str| format!("\\begin{{bmatrix}}{rows}\\end{{bmatrix}}");
        assert_eq!(run(&format!("lu({})", matrix("2&1\\\\4&5"))).text, "L=[1, 0; 2, 1], U=[2, 1; 0, 3]");
        assert!(run(&format!("lu({})", matrix("0&1\\\\2&3"))).text.starts_with("P=[0, 1; 1, 0]"));
        assert_eq!(run(&format!("qr({})", matrix("3&1\\\\4&2"))).text, "Q=[3/5, -4/5; 4/5, 3/5], R=[5, 11/5; 0, 2/5]");
        assert!(run(&format!("jordan({})", matrix("3&1\\\\-1&1"))).text.ends_with("J=[2, 1; 0, 2]"));
        assert_eq!(fail(&format!("jordan({})", matrix("0&-1\\\\1&0"))), EvaluationError::NotSupported);
        assert_eq!(fail("lu(x)"), EvaluationError::NotSupported);
    }

    #[test]
    fn systems_of_differential_equations() {
        assert_eq!(run("x'=x+2y;y'=3x+2y").text, "x=2C₁e^(4t)+C₂e^(-t); y=3C₁e^(4t)-C₂e^(-t)");
        assert_eq!(run("x'=x+2y;y'=3x+2y;x(0)=1;y(0)=4").text, "x=2e^(4t)-e^(-t); y=e^(-t)+3e^(4t)");
        assert_eq!(run("dx/dt=y;dy/dt=-x;x(0)=0;y(0)=1").text, "x=sin(t); y=cos(t)");
        assert_eq!(run("x'=2x;y'=3y").text, "x=C₁e^(2t); y=C₂e^(3t)");
        for source in ["x'=y", "x'=xy;y'=x", "x'=tx;y'=y", "x'=y;y'=x;x(0)=1"] {
            assert_eq!(fail(source), EvaluationError::NotSupported, "{source}");
        }
    }

    #[test]
    fn waves_and_growth_with_a_ceiling() {
        assert_eq!(degrees("sinreg(0;0;30;1;60;0;90;-1;120;0;150;1)").text, "y≈sin(3x); R²=1");
        assert!(
            run("logisticreg(0;5;1;9;2;16;3;26;4;38;5;50;6;60;7;67)").text.starts_with("y≈76.224317/(1+14.128863e")
        );
        assert_eq!(fail("logisticreg(0;1;1;2;2;4;3;8;4;16)"), EvaluationError::NotSupported);
        assert_eq!(fail("sinreg(0;1;1;2;2;1)"), EvaluationError::Undefined);
    }

    #[test]
    fn proportions_with_colons() {
        assert_eq!(run("2:3=4:x").text, "x=6");
        assert_eq!(run("2:3::4:x").text, "x=6");
        assert_eq!(run("6:4").exact, "3/2");
    }

    #[test]
    fn triangles_from_three_parts() {
        assert!(run("triangle(3;90°;4)").text.starts_with("a=3, b=4, c=5, A≈36.8699°"));
        assert_eq!(run("triangle(30°;60°;5)").text, "a=5, b=5√3, c=10, A=30°, B=60°, C=90°, S=25√3/2");
        assert_eq!(run("triangle(7;10;30°)").text.matches("a=7").count(), 2);
        assert_eq!(run("triangle(30°;10;7)").text.matches("a=7").count(), 2);
        assert!(run("triangle(5;23°48'56\";90°)").text.contains("C=66°11′4″"));
        assert_eq!(run("triangle(1;2;5)").notice, Notice::NoSolution);
        assert_eq!(run("triangle(100°;100°;5)").notice, Notice::NoSolution);
        assert_eq!(fail("triangle(-3;4;5)"), EvaluationError::Undefined);
    }

    #[test]
    fn probabilities_and_quartiles() {
        assert_eq!(run("binompdf(10;0.3;3)").text, "0.266828");
        assert_eq!(run("binomcdf(10;0.3;3)").text, "0.649611");
        assert_eq!(run("binompdf(3;0;0)").text, "1");
        assert_eq!(run("normalcdf(-1;1)").text, "0.682689");
        assert_eq!(run("normalcdf(60;80;70;5)").text, "0.9545");
        assert_eq!(run("invnorm(0.975)").text, "1.95996");
        assert_eq!(run("invnorm(0.9;100;15)").text, "119.223");
        assert_eq!(run("quartiles(2;4;4;5;7;9;11)").text, "Q1=4, Q2=5, Q3=9, Q3−Q1=5");
        assert_eq!(fail("invnorm(2)"), EvaluationError::Undefined);
    }

    #[test]
    fn vectors_and_diagonalization() {
        let matrix = |rows: &str| format!("\\begin{{bmatrix}}{rows}\\end{{bmatrix}}");
        let (u, v) = (matrix("1\\\\2\\\\3"), matrix("4\\\\5\\\\6"));
        assert_eq!(run(&format!("dot({u};{v})")).text, "32");
        assert_eq!(run(&format!("cross({u};{v})")).text, "[-3; 6; -3]");
        assert_eq!(run(&format!("norm({v})")).text, "√77");
        let symmetric = matrix("2&1\\\\1&2");
        assert_eq!(run(&format!("charpoly({symmetric})")).text, "λ^2-4λ+3");
        assert_eq!(run(&format!("diag({symmetric})")).text, "P=[1, 1; 1, -1], D=[3, 0; 0, 1]");
        assert_eq!(run(&format!("diag({})", matrix("2&1\\\\0&2"))).text, "∄P");
        assert_eq!(run(&format!("nullspace({})", matrix("1&2&3\\\\2&4&6"))).text, "[2; -1; 0], [3; 0; -1]");
    }

    #[test]
    fn gradients_lengths_and_sequences() {
        assert_eq!(run("grad(x^2y+y^3)").text, "[2xy; x^2+3y^2]");
        assert_eq!(run("∂/∂y(x^2y^3)").text, "3x^2y^2");
        assert_eq!(run("arclength(x^(3/2);0;4)").text, "(80√10-8)/27");
        assert_eq!(run("arclength(cos(t);sin(t);0;2π)").text, "2π");
        assert_eq!(degrees("arclength(cos(t);sin(t);0;π)").text, "π");
        assert_eq!(run("seq(n^2;1;6)").text, "1, 4, 9, 16, 25, 36");
        assert_eq!(fail("seq(n;1;1000)"), EvaluationError::ResourceLimit);
    }

    #[test]
    fn findings_of_the_review() {
        // The terms tend to 1, so the sums do not settle.
        assert!(calculate("sum((-1)^n*(1+1/√n);n;1;∞)", Options::default()).is_err());
        assert!(calculate("sum((-1)^n*e^(1/n);n;1;∞)", Options::default()).is_err());
        assert_eq!(run("sum((-1)^n*x^n/n;n;1;∞)").text, "-ln(x+1), -1<x≤1");
        assert_eq!(fail("seq(n^2;3;1)"), EvaluationError::Undefined);
        assert_eq!(run("arclength(x;3;0)").text, "3√2");
        assert_eq!(run("invt(0.5;4)").text, "0");
        assert_eq!(run("invnorm(0.5)").text, "0");
        assert!(run("triangle(sin(1);1;1)").text.starts_with("a≈0.841471"));
        assert_eq!(run("y=piecewise(x^2;x<0;x+1)").notice, Notice::None);
        assert_eq!(fail("piecewise(x;y<0;1)"), EvaluationError::NotSupported);
        let view = Viewport { left: -5.0, right: 5.0, bottom: -5.0, top: 5.0, width: 500.0, height: 500.0 };
        let ends = |source: &str| {
            let marks = Curve::new(source, AngleUnit::Radians, &[]).unwrap().trace(view).marks;
            let ends = marks.into_iter().filter(|mark| mark.x == 0.0).map(|mark| (mark.kind, mark.y));
            ends.collect::<Vec<_>>()
        };
        assert_eq!(ends("piecewise(2x;x<0;x+1)"), [(MarkKind::Included, 1.0), (MarkKind::Excluded, 0.0)]);
        assert_eq!(ends("piecewise(3;x=0;x)"), [(MarkKind::Included, 3.0), (MarkKind::Excluded, 0.0)]);
        assert!(ends("piecewise(-x+1;x<0;x+1)").iter().all(|(kind, _)| *kind != MarkKind::Included));
        for circle in ["r=2", "r^2=4"] {
            let curve = Curve::new(circle, AngleUnit::Radians, &[]).unwrap();
            assert!(!curve.is_function(), "{circle}");
            let view = Viewport { left: -3.0, right: 3.0, bottom: -3.0, top: 3.0, width: 600.0, height: 600.0 };
            let trace = curve.trace(view);
            let points = trace.branches.iter().flat_map(|branch| branch.chunks(2));
            assert!(points.map(|p| p[0].hypot(p[1])).all(|r| (r - 2.0).abs() < 1e-9), "{circle}");
        }
    }

    #[test]
    fn intervals_and_tests() {
        assert_eq!(run("zinterval(50;10;100;0.95)").text, "μ∈(48.04, 51.96), E≈1.95996, z≈1.95996");
        assert_eq!(run("tinterval(50;10;16;0.95)").text, "μ∈(44.6714, 55.3286), E≈5.32862, t≈2.13145");
        assert_eq!(run("propinterval(52;100;0.95)").text, "p∈(0.42208, 0.61792), E≈0.0979198, z≈1.95996");
        assert_eq!(run("ttest(52;50;5;16)").text, "t≈1.6, P(≠)≈0.130445, P(>)≈0.0652225, P(<)≈0.934777");
        assert_eq!(run("proptest(60;100;0.5)").text, "z≈2, P(≠)≈0.0455003, P(>)≈0.0227501, P(<)≈0.97725");
        assert_eq!(run("invt(0.975;10)").text, "2.22814");
        assert_eq!(run("tcdf(-∞;0;7)").text, "0.5");
        assert_eq!(fail("ttest(52;50;5;1)"), EvaluationError::Undefined);
    }

    #[test]
    fn functions_by_pieces() {
        let f = "piecewise(x^2;x<0;x+1)";
        assert_eq!(run(&format!("eval({f};-2)")).text, "4");
        assert_eq!(run(&format!("eval({f};0)")).text, "1");
        assert_eq!(run(&format!("lim({f};0-)")).text, "0");
        assert_eq!(run(&format!("lim({f};0+)")).text, "1");
        assert_eq!(fail(&format!("lim({f};0)")), EvaluationError::Undefined);
        assert_eq!(run(&format!("int({f};-1;2)")).text, "13/3");
        assert_eq!(run(&format!("int({f};x;2;-1)")).text, "-13/3");
        assert_eq!(run("lim(piecewise((x^2-1)/(x-1);x≠1;5;x=1);1)").text, "2");
        assert_eq!(run("eval(piecewise(x^2;x<0;3;0≤x<2;x;x≥2);1)").text, "3");
        assert_eq!(run("eval(x^2+1;3)").text, "10");
        assert_eq!(fail("eval(piecewise(x;x<0);1)"), EvaluationError::Undefined);
        let view = Viewport { left: -3.0, right: 3.0, bottom: -5.0, top: 5.0, width: 600.0, height: 600.0 };
        let curve = Curve::new(f, AngleUnit::Radians, &[]).unwrap();
        assert!(curve.is_function());
        assert_eq!((curve.at(-2.0), curve.at(2.0)), (4.0, 3.0));
        // The jump at 0 stays open: no branch crosses it.
        let drawn = curve.trace(view).branches;
        assert!(drawn.iter().all(|b| b.iter().step_by(2).all(|x| *x <= 0.0) || b.iter().step_by(2).all(|x| *x >= 0.0)));
    }

    #[test]
    fn third_order_equations() {
        assert_eq!(run("y'''-6y''+11y'-6y=0").text, "y=C₁e^x+C₂e^(3x)+C₃e^(2x)");
        assert_eq!(run("y'''-3y''+3y'-y=0").text, "y=C₃x^2e^x+C₂xe^x+C₁e^x");
        assert_eq!(run("y'''+y'=0").text, "y=C₁+C₂cos(x)+C₃sin(x)");
        assert_eq!(run("y'''-2y''-y'+2y=4").text, "y=C₁e^x+C₂e^(2x)+C₃e^(-x)+2");
        assert_eq!(run("dsolve(y'''-y'=0;y(0)=3;y'(0)=-1;y''(0)=1)").text, "y=e^(-x)+2");
    }

    #[test]
    fn harder_integrals_and_series() {
        assert_eq!(run("int(1/(2+sin(x));0;2π)").text, "2π√3/3");
        assert_eq!(run("int(3/(5-4cos(x));x)").text, "2arctan(3tan(x/2))+C");
        assert_eq!(run("int(sin(x)/x;0;∞)").text, "π/2");
        assert_eq!(run("int(sin(x)^2/x^2;-∞;∞)").text, "π");
        assert_eq!(run("sum(x^n;n;0;∞)").text, "1/(1-x), |x|<1");
        assert_eq!(run("sum(n x^n;n;1;∞)").text, "x/((x-1)^2), |x|<1");
        assert_eq!(run("sum(x^n/n;n;1;∞)").text, "-ln(1-x), -1≤x<1");
        assert_eq!(run("sum((-1)^n x^n;n;0;∞)").text, "1/(x+1), |x|<1");
        assert_eq!(run("sum((-1)^n/√n;n;1;∞)").text, "-0.6048986434");
    }

    #[test]
    fn polar_and_parametric_curves() {
        let view = Viewport { left: -3.0, right: 3.0, bottom: -3.0, top: 3.0, width: 600.0, height: 600.0 };
        let trace = |source: &str| Curve::new(source, AngleUnit::Radians, &[]).unwrap().trace(view);
        for source in ["curve(cos(t);sin(t))", "r=1+cos(θ)", "curve(t;t^2;-1;1)", "curve(a cos(t);sin(t))"] {
            assert_eq!(parts(source, AngleUnit::Radians).unwrap(), [source]);
            assert!(!trace(source).branches.is_empty(), "{source}");
        }
        let circle = trace("curve(cos(t);sin(t))");
        assert!(circle.branches[0].chunks(2).all(|p| (p[0].hypot(p[1]) - 1.0).abs() < 1e-9));
        assert_eq!(letters_with_values("curve(a cos(t);sin(t))").unwrap(), ["a"]);
        assert!(letters_with_values("r=1+cos(θ)").unwrap().is_empty());
    }

    #[test]
    fn letters_and_hyperbolic_reciprocals() {
        assert_eq!(run("expand((a+b)^3)").text, "a^3+3a^2b+3ab^2+b^3");
        assert_eq!(run("sech(ln(2))").exact, "4/5");
        assert_eq!(run("csch(ln(2))").exact, "4/3");
        assert_eq!(run("coth^{-1}(2)").text, run("artanh(1/2)").text);
    }

    #[test]
    fn limits_say_what_other_letters_must_avoid() {
        for source in ["lim(x/y;x;0)", "lim((x^2-y^2)/(x^2+y^2);x;0)", "lim(x/(x+y);x;0)"] {
            assert!(run(source).latex.contains("y\\ne 0"), "{source}");
        }
        assert!(!run("lim(sin(x)/x;0)").latex.contains("\\ne"));
        assert!(!run("lim((x^2-a^2)/(x-a);x;a)").latex.contains("\\ne"));
    }

    #[test]
    fn exact_arithmetic() {
        assert_eq!(run("1/2+1/3").exact, "5/6");
        assert_eq!(run("-2^2").exact, "-4");
        assert_eq!(run("2^3^2").exact, "512");
        assert_eq!(run("0.1+0.2").exact, "3/10");
        assert_eq!(run("50%").exact, "1/2");
        assert_eq!(run("2^200").latex.matches("\\\\").count(), 2);
    }

    #[test]
    fn radicals_and_constants() {
        assert_eq!(run("sqrt(8)+sqrt(18)").exact, "5√2");
        assert_eq!(run("1/sqrt(2)").exact, "√2/2");
        assert_eq!(run("(1+sqrt(2))^2").exact, "3+2√2");
        assert_eq!(run("1/(1+sqrt(2))").exact, "√2-1");
        assert_eq!(run("\\sqrt[3]{27}").exact, "3");
        assert_eq!(run("(-8)^(1/3)").exact, "-2");
        assert_eq!(degrees("πsin(30)").latex, "\\frac{\\pi}{2}");
        assert_eq!(run("esin(π/6)").exact, "e/2");
        assert_eq!(run("1/(sqrt(5)-sqrt(3))").exact, "(√3+√5)/2");
        assert_eq!(run("1/(1+sqrt(2)+sqrt(3))").exact, "(2+√2-√6)/4");
        assert_eq!(run("sqrt(2+sqrt(3))").exact, "(√2+√6)/2");
        assert_eq!(run("sqrt(3+2sqrt(2))").exact, "1+√2");
        assert_eq!(run("(π+1)/(π-1)").exact, "(1+π)/(π-1)");
        assert_eq!(run("1/(π+1)").latex, "\\frac{1}{1+\\pi}");
        assert_eq!(run("(e+1)(e-1)").exact, "e^2-1");
    }

    #[test]
    fn wide_sums_break_into_lines() {
        let latex = run("(1+sqrt(2)+sqrt(3)+sqrt(5))^3").latex;
        assert!(latex.starts_with("\\begin{array}{@{}r@{}}31+"));
        assert!(latex.contains("\\\\{}+"));
    }

    #[test]
    fn special_angles_and_logarithms() {
        assert_eq!(degrees("sin(15)").exact, "(√6-√2)/4");
        assert_eq!(degrees("tan(75)").exact, "2+√3");
        assert_eq!(degrees("cos(120)").exact, "-1/2");
        assert_eq!(fail("tan(π/2)"), EvaluationError::Undefined);
        assert_eq!(run("log(1000)").exact, "3");
        assert_eq!(run("log(8;4)").exact, "3/2");
        assert_eq!(run("ln(e^3)").exact, "3");
    }

    #[test]
    fn known_issues_are_closed() {
        // K2: the shift by π/2 is an identity, not a rounded subtraction.
        assert_eq!(run("tan(π/2+1E-4950)").display, "-1E4950");
        // K3: parity and domain come from the exact exponent.
        assert_eq!(fail("(-1)^(1+1E-100)"), EvaluationError::NotReal);
        assert_eq!(run("(-1)^(10^80+1)").exact, "-1");
        // K4: a base next to 1 is still a valid base.
        assert!(run("log(2;1+1E-100)").display.starts_with("6.93147180559945309417232121458"));
        // K5: a lower-case e is the constant.
        assert_eq!(run("2e+3").exact, "3+2e");
        assert_eq!(run("ln(1+1E-100)").display, "1E-100");
    }

    #[test]
    fn decimals_are_certain() {
        let calculation = calculate("2/3", Options { format: ResultFormat::Numerical, ..Options::default() }).unwrap();
        assert_eq!(calculation.latex, "0.666\\,666\\,666\\,666\\,666\\,666\\,666\\,666\\,666\\,667");
        assert_eq!(run("sin(1)").precise, "0.8414709848078965066525023216302989996226");
        assert_eq!(run("e^π-π").display, "19.9990999791894757672664429847");
        assert_eq!(run("exp(1E-60)-1").display, "1E-60");
    }

    #[test]
    fn shorter_displays_round_without_losing_whole_digits() {
        let six = |source: &str| {
            calculate(source, Options { format: ResultFormat::Numerical, digits: 6, ..Options::default() }).unwrap()
        };
        assert_eq!(six("2/3").display, "0.666667");
        assert_eq!(six("2/3").precise.len(), 42);
        assert_eq!(six("1/8").display, "0.125");
        assert_eq!(six("123456789+1/3").display, "123456789");
        assert_eq!(six("2^100").display, "1.26765E30");
        assert_eq!(six("0").display, "0");
        let exact = calculate("1234567+0.25", Options { digits: 6, ..Options::default() }).unwrap();
        assert_eq!(exact.exact, "4938269/4");
        assert!(run("ln(2)").latex.starts_with("\\approx"));
    }

    #[test]
    fn diagnostics() {
        assert_eq!(fail("1/0"), EvaluationError::Undefined);
        assert_eq!(fail("0/0"), EvaluationError::Indeterminate);
        assert_eq!(fail("sqrt(-1)"), EvaluationError::NotReal);
        assert_eq!(fail("ln(0)"), EvaluationError::Undefined);
        assert_eq!(fail("10^100000"), EvaluationError::OutOfRange);
        assert!(matches!(fail("2+"), EvaluationError::Syntax { position: 2, .. }));
    }

    #[test]
    fn absolute_values_take_the_exact_sign() {
        assert_eq!(run("|sqrt(2)-2|").exact, "2-√2");
        assert_eq!(run("abs(1-π)").exact, "π-1");
        assert_eq!(run("||-2|-5|").exact, "3");
        assert_eq!(run("|(2|-3|)|").exact, "6");
        assert_eq!(run("2|-3|+1").exact, "7");
        assert_eq!(run("\\left|\\frac{1}{2}-1\\right|").exact, "1/2");
        assert!(matches!(fail("|3"), EvaluationError::Syntax { position: 2, .. }));
    }

    #[test]
    fn factorials_are_exact_integers() {
        assert_eq!(run("5!").exact, "120");
        assert_eq!(run("2^3!").exact, "64");
        assert_eq!(run("-3!").exact, "-6");
        assert_eq!(run("5!!").exact, "15");
        assert_eq!(run("(3!)!").exact, "720");
        assert_eq!(run("100!/98!").exact, "9900");
        assert_eq!(fail("(-1)!"), EvaluationError::Undefined);
        assert_eq!(run("(1/2)!").exact, "√π/2");
        assert_eq!(run("(1/3)!").text, "0.8929795116");
        assert!(run("3248!").display.ends_with("E9997"));
        assert_eq!(fail("3249!"), EvaluationError::OutOfRange);
        assert_eq!(fail("5983!!"), EvaluationError::OutOfRange);
    }

    #[test]
    fn typed_indexed_roots() {
        assert_eq!(run("root(48;4)").exact, "2×3^(1/4)");
        assert_eq!(run("root(-8;3)").exact, "-2");
        assert_eq!(run("∜16").exact, "2");
        assert_eq!(fail("root(-16;4)"), EvaluationError::NotReal);
        assert!(matches!(fail("root(8)"), EvaluationError::Syntax { .. }));
    }

    #[test]
    fn inverse_trigonometry() {
        assert_eq!(degrees("arcsin(1/2)").exact, "30");
        assert_eq!(degrees("sin⁻¹(√2/2)").exact, "45");
        assert_eq!(degrees("\\cos^{-1}(-1/2)").exact, "120");
        assert_eq!(degrees("arcsin(sin(160))").exact, "20");
        assert_eq!(degrees("arccos(-cos(20))").exact, "160");
        assert_eq!(degrees("arctan(tan(200))").exact, "20");
        assert_eq!(run("arctan(2-√3)").exact, "π/12");
        assert_eq!(run("arccos(0)").latex, "\\frac{\\pi}{2}");
        assert_eq!(run("sin(arccos(3/5))").exact, "4/5");
        assert_eq!(run("tan(arcsin(3/5))").exact, "3/4");
        assert_eq!(run("cos(arctan(1))").exact, "√2/2");
        assert_eq!(run("arcsin(0.3)").precise, "0.3046926540153975079720029612275291669546");
        assert_eq!(run("arccos(0.3)").precise, "1.266103672779499111259318730412222275144");
        assert_eq!(run("arctan(1E100)").precise, "1.570796326794896619231321691639751442099");
        assert_eq!(run("arctan(1E-60)").display, "1E-60");
        assert_eq!(fail("arcsin(2)"), EvaluationError::NotReal);
        assert_eq!(fail("arccos(-1.01)"), EvaluationError::NotReal);
        assert_eq!(fail("0×arcsin(π)"), EvaluationError::NotReal);
    }

    #[test]
    fn hyperbolic_functions() {
        assert_eq!(run("sinh(ln(2))").exact, "3/4");
        assert_eq!(run("cosh(0)").exact, "1");
        assert_eq!(run("tanh(ln(3))").exact, "4/5");
        assert_eq!(run("cosh(1)^2-sinh(1)^2").exact, "1");
        for (source, value) in [("tanh(3000)", "1"), ("tanh(500000)", "1"), ("tanh(1E9)", "1"), ("tanh(-1E9)", "-1")] {
            let result = run(source);
            assert_eq!((result.display.as_str(), result.exact_display), (value, false), "{source}");
        }
        assert_eq!(run("1+e^(-1E7)").display, "1");
        for source in ["sinh(1E7)", "e^(1E7)", "e^(-1E7)", "-e^(-1E7)"] {
            assert_eq!(fail(source), EvaluationError::OutOfRange, "{source}");
        }
        assert_eq!(run("sinh(1)").precise, "1.175201193643801456882381850595600815156");
    }

    #[test]
    fn results_in_degrees_continue_in_degrees() {
        for source in ["sin(20)", "1+cos(π)", "arcsin(0.3)", "2arctan(3)+tan(5)", "sin(arcsin(0.3)/7)"] {
            let first = degrees(source);
            assert_eq!(degrees(&first.continuation).precise, first.precise, "{source}: {}", first.continuation);
        }
        assert_eq!(degrees("sin(20)").exact, "sin(20)");
    }
}
