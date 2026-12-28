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
mod answer;
mod calculus;
mod complex;
mod conic;
#[cfg(test)]
mod consistency;
mod error;
mod eval;
mod expr;
mod format;
mod limit;
mod matrix;
mod multi;
mod num;
mod numbers;
mod ode;
mod operate;
mod plot;
mod poly;
mod print;
mod real;
mod rewrite;
mod series;
mod solve;
mod stats;
mod steps;
mod syntax;
mod taylor;
mod trace;

pub use error::{EvaluationError, SyntaxIssue};
pub use plot::{Curve, crossings, letters_with_values, parts};
pub use steps::{Rule, Step, steps};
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
    let node = read(source)?;
    Ok(Formula { latex: syntax::to_latex(&node), number_literal: node.is_number_literal() })
}

/// LaTeX for input that may stop halfway, with a box where an operand is missing.
pub fn draft(source: &str) -> Result<String, EvaluationError> {
    if source.chars().count() > MAX_SOURCE_CHARS {
        return Err(EvaluationError::syntax(MAX_SOURCE_CHARS, SyntaxIssue::TooLong));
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

pub fn calculate(source: &str, options: Options) -> Result<Calculation, EvaluationError> {
    let node = read(source)?;
    if answer::applies(&node) {
        let mut found = answer::build(&node, options, source)?;
        found.latex = syntax::commands(&found.latex);
        return Ok(found);
    }
    let value = expr::lower(&node, options.angle == AngleUnit::Degrees)?;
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
        assert_eq!(fail("(1/3)!"), EvaluationError::NotSupported);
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
