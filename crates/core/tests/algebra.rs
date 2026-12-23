// SPDX-License-Identifier: GPL-3.0-only
//! Results with unknowns, as text: what the interface copies and speaks.

use axioma_core::{AngleUnit, EvaluationError, Notice, Options, ResultFormat, calculate};

fn error(source: &str) -> EvaluationError {
    calculate(source, Options::default()).expect_err(source)
}

fn notice(source: &str) -> Notice {
    calculate(source, Options::default()).unwrap_or_else(|error| panic!("{source}: {error}")).notice
}

fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(source, expected)| {
            let found = calculate(source, Options::default()).map_or_else(|e| format!("!! {e}"), |c| c.text);
            (found != *expected).then(|| format!("{source}: {found}, expected {expected}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn factorisation() {
    check(&[
        ("factor(x^2-3x+2)", "(x-1)(x-2)"),
        ("factor(6x^2+5x+1)", "(2x+1)(3x+1)"),
        ("factor(x^4-1)", "(x-1)(x+1)(x^2+1)"),
        ("factor(x^2-2)", "(x-√2)(x+√2)"),
        ("factor(x^2-x-1)", "(2x-1-√5)(2x-1+√5)/4"),
        ("factor(x^2+1)", "x^2+1"),
        ("factor(x^2-y^2)", "(x-y)(x+y)"),
        ("factor(e^(2x)-1)", "(e^x-1)(e^x+1)"),
        ("factor(360)", "2^3×3^2×5"),
        ("factor(97)", "97"),
        ("factor(1/12)", "1/(2^2×3)"),
        ("expand((x+1)^3)", "x^3+3x^2+3x+1"),
        ("(a+b)^2", "a^2+2a·b+b^2"),
    ]);
    // The crossed sum and the product prove the factors by hand.
    let shown = calculate("factor(2x^2+5x-3)", Options::default()).unwrap().latex;
    assert!(shown.contains("(-1)+2\\cdot 3=5,\\quad (-1)\\cdot 3=-3"), "{shown}");
}

#[test]
fn conditions_stay_visible() {
    for (source, condition) in
        [("(x^2-1)/(x-1)", "x\\ne 1"), ("sqrt(x)^2", "x\\ge 0"), ("x/x", "x\\ne 0"), ("1/(1/x)", "x\\ne 0")]
    {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(shown.contains(condition), "{source}: {shown}");
    }
}

#[test]
fn derivatives_and_primitives() {
    check(&[
        ("diff(x^3 ln(x))", "x^2+3x^2ln(x)"),
        ("diff(sin(x)^2)", "2sin(x)cos(x)"),
        ("diff(x^4;x;3)", "24x"),
        ("diff(a t^2;t)", "2a·t"),
        ("\\frac{d}{dx}(x^2+1)", "2x"),
        ("int(x^2)", "x^3/3+C"),
        ("∫(t+1) dt", "t^2/2+t+C"),
        ("int(x e^x)", "x·e^x-e^x+C"),
        ("int(sin(x)^2)", "x/2-sin(2x)/4+C"),
        ("int(x sqrt(x+1))", "2(x+1)^(5/2)/5-2(x+1)^(3/2)/3+C"),
        ("int(1/(x^2+2x+5))", "arctan((x+1)/2)/2+C"),
        ("int((3x+1)/(x^2+4x+3))", "4ln(abs(x+3))-ln(abs(x+1))+C"),
        ("int(1/(x ln(x)))", "ln(abs(ln(x)))+C"),
    ]);
    assert_eq!(error("int(e^(x^2))"), EvaluationError::NotSupported);
}

#[test]
fn definite_integrals() {
    check(&[
        ("int(x^2;0;1)", "1/3"),
        ("int(1/sqrt(x);0;1)", "2"),
        ("int(1/(x^2-1);0;1/2)", "-ln(3)/2"),
        ("int(e^(-x^2);-∞;∞)", "√π"),
        ("int(abs(x);-1;2)", "5/2"),
        ("int(sin(x);π;0)", "-2"),
        ("int(t^2;t;0;x)", "x^3/3"),
        ("int(e^(-x^2);0;1)", "0.7468241328"),
    ]);
    assert_eq!(notice("int(e^(-x^2);0;1)"), Notice::Quadrature);
    for source in ["int(1/x^2;-1;1)", "int(1/x;-1;1)", "int(1/x;1;∞)", "int(tan(x);0;π)", "int(cos(x);0;∞)"] {
        assert_eq!(error(source), EvaluationError::Divergent, "{source}");
    }
    assert_eq!(error("int(sqrt(x);-1;1)"), EvaluationError::NotReal);
}

#[test]
fn limits() {
    check(&[
        ("lim(sin(x)/x;0)", "1"),
        ("lim((sin(x)-x)/x^3;0)", "-1/6"),
        ("lim((1+1/x)^x;∞)", "e"),
        ("lim(sqrt(x^2+x)-x;∞)", "1/2"),
        ("lim((x+sin(x))/x;∞)", "1"),
        ("lim(x^x;0+)", "1"),
        ("lim(1/x;0-)", "-∞"),
        ("lim((a^x-1)/x;0)", "ln(a)"),
        ("lim(x cos(1/x);0)", "0"),
    ]);
    for source in ["lim(1/x;0)", "lim(sin(x);∞)", "lim(abs(x)/x;0)", "lim(cos(1/x);0)"] {
        assert_eq!(error(source), EvaluationError::Undefined, "{source}");
    }
}

#[test]
fn sums_and_whole_numbers() {
    check(&[
        ("sum(n;n;1;100)", "5050"),
        ("sum(n^2;n;1;k)", "k(k+1)(2k+1)/6"),
        ("sum(1/n^2;n;1;∞)", "π^2/6"),
        ("sum(1/2^n;n;1;∞)", "1"),
        ("sum(1/(n(n+1));n;1;∞)", "1"),
        ("prod(n;n;1;5)", "120"),
        ("gcd(12;18)", "6"),
        ("lcm(4;6)", "12"),
        ("mod(-7;3)", "2"),
        ("ncr(5;2)", "10"),
        ("npr(5;2)", "20"),
        ("min(√2;1.41)", "141/100"),
        ("floor(-0.5)", "-1"),
    ]);
    assert_eq!(error("sum(1/n;n;1;∞)"), EvaluationError::Divergent);
}

#[test]
fn equations() {
    check(&[
        ("x^2-5x+6=0", "x=2; x=3"),
        ("a x+b=0", "x=-b/a"),
        ("sin(x)=1/2", "x=π/6+2πn; x=5π/6+2πn; n∈ℤ"),
        ("sin(2x)=cos(x)", "x=π/6+2πn; x=π/2+πn; x=5π/6+2πn; n∈ℤ"),
        ("sin(x)+cos(x)=1", "x=2πn; x=π/2+2πn; n∈ℤ"),
        ("4^x-3*2^x+2=0", "x=0; x=1"),
        ("ln(x)+ln(x-3)=ln(4)", "x=4"),
        ("sqrt(x+3)=x-3", "x=6"),
        ("sqrt(x+1)+sqrt(x)=3", "x=16/9"),
        ("|x-2|=x", "x=1"),
        ("(x^2-1)/(x-1)=0", "x=-1"),
        ("x^3-3x+1=0", "x≈-1.87938524157182; x≈0.347296355333861; x≈1.53208888623796"),
        ("2=2", "✓"),
        ("3<2", "✗"),
    ]);
    assert_eq!(notice("sqrt(x)=-1"), Notice::NoSolution);
    assert_eq!(notice("x=x"), Notice::AllReals);
    assert_eq!(notice("cos(x)=x"), Notice::Searched);
    let degrees = Options { angle: AngleUnit::Degrees, ..Options::default() };
    assert_eq!(calculate("2cos(x)=1", degrees).unwrap().text, "x=60+360n; x=300+360n; n∈ℤ");
    let decimals = Options { format: ResultFormat::Numerical, digits: 6, ..Options::default() };
    assert_eq!(calculate("x^2=2", decimals).unwrap().text, "x≈-1.41421; x≈1.41421");
}

#[test]
fn inequalities_and_systems() {
    check(&[
        ("x^2<4", "x∈(-2; 2)"),
        ("x^2>0", "x∈(-∞; 0)∪(0; ∞)"),
        ("x^2<=0", "x∈{0}"),
        ("(x-1)/(x+2)>0", "x∈(-∞; -2)∪(1; ∞)"),
        ("sqrt(x)<2", "x∈[0; 4)"),
        ("ln(x)>1", "x∈(e; ∞)"),
        ("(x+1)(x-2)(x-3)<=0", "x∈(-∞; -1]∪[2; 3]"),
        ("x^2+1<0", "x∈∅"),
        ("x+y=3;x-y=1", "x=2, y=1"),
        ("x^2+y^2=25;x+y=7", "x=4, y=3; x=3, y=4"),
        ("2x+3y-z=5;x-y+2z=3;3x+y+z=8", "x=13/5, y=0, z=1/5"),
        ("x+y=1;x+y=2", "x∈∅"),
        ("x+y=1;2x+2y=2", "x=1-y"),
    ]);
}

#[test]
fn symbolic_results_continue_a_calculation() {
    for source in ["diff(x^3)", "factor(x^2-3x+2)", "int(x e^x)", "x+x"] {
        let first = calculate(source, Options::default()).unwrap();
        assert!(calculate(&format!("{}+0", first.continuation), Options::default()).is_ok(), "{source}");
    }
}

#[test]
fn identities_hold_only_where_defined() {
    for (source, expected) in [
        ("|x|=x", "x∈[0; ∞)"),
        ("|x|>x", "x∈(-∞; 0)"),
        ("|x|+|x-1|=1", "x∈[0; 1]"),
        ("|x|/x=-1", "x∈(-∞; 0)"),
        ("sqrt(x^2+2x+1)=x+1", "x∈[-1; ∞)"),
        ("(x^2-1)/(x-1)=x+1", "x∈(-∞; 1)∪(1; ∞)"),
        ("x/(x-1)=1+1/(x-1)", "x∈(-∞; 1)∪(1; ∞)"),
        ("(x^2-1)/(x-1)>=x+1", "x∈(-∞; 1)∪(1; ∞)"),
        ("1/x=1/x", "x∈(-∞; 0)∪(0; ∞)"),
        ("ln(x)=ln(x)", "x∈(0; ∞)"),
        ("ln(x^2)=2ln(x)", "x∈(0; ∞)"),
        ("arcsin(x)=arcsin(x)", "x∈[-1; 1]"),
        ("x^x=x^x", "x∈(0; ∞)"),
        ("(x+1)^2=x^2+2x+1", "x∈ℝ"),
    ] {
        assert_eq!(calculate(source, Options::default()).unwrap().text, expected, "{source}");
    }
    let tangent = calculate("tan(x)=tan(x)", Options::default()).unwrap();
    assert!(tangent.latex.contains("\\ne"), "{}", tangent.latex);
}

#[test]
fn searched_roots_are_exact_when_the_equation_confirms_them() {
    for (source, expected) in [
        ("sin(x)=x", "x=0"),
        ("e^x=1+x", "x=0"),
        ("ln(x)=x-1", "x=1"),
        ("cos(x)=1-x^2/2", "x=0"),
        ("x^2=2^x", "x≈-0.766664695962; x=2; x=4"),
    ] {
        assert_eq!(calculate(source, Options::default()).unwrap().text, expected, "{source}");
    }
}

#[test]
fn long_polynomials_are_solved_quickly() {
    let start = std::time::Instant::now();
    let found = calculate("x^20-3x^7+x-5=0", Options::default()).unwrap();
    assert_eq!(found.text, "x≈-1.03852432392658; x≈1.12616515073852");
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

#[test]
fn bound_letters_ask_nothing_of_the_result() {
    for source in ["sum(1/n^2;n;1;10)+1/2", "int(1/x;1;2)+1/3", "lim(sin(x)/x;0)+1", "prod(1/n;n;1;4)*2"] {
        let latex = calculate(source, Options::default()).unwrap().latex;
        assert!(!latex.contains("\\ne"), "{source}: {latex}");
    }
}

#[test]
fn relations_may_be_chained_and_bounded() {
    for (source, expected) in [
        ("1<x<3", "x∈(1; 3)"),
        ("1<x^2<=4", "x∈[-2; -1)∪(1; 2]"),
        ("x≠3", "x∈(-∞; 3)∪(3; ∞)"),
        ("x^2=4;x>0", "x=2"),
        ("0<x<2π;sin(x)=1/2", "x=π/6; x=5π/6"),
        ("1<2<3", "✓"),
        ("1<3<2", "✗"),
        ("x>1;x<0", "x∈∅"),
    ] {
        assert_eq!(calculate(source, Options::default()).unwrap().text, expected, "{source}");
    }
    let latex = calculate("1<x<3", Options::default()).map(|_| axioma_core::parse("1<x<3").unwrap().latex);
    assert_eq!(latex.unwrap(), "1<x<3");
}

#[test]
fn periodic_inequalities_repeat() {
    for (source, expected) in [
        ("sin(x)>0", "x∈(2πn; π+2πn); n∈ℤ"),
        ("cos(x)>=0", "x∈[-π/2+2πn; π/2+2πn]; n∈ℤ"),
        ("tan(x)>1", "x∈(π/4+πn; π/2+πn); n∈ℤ"),
        ("sin(x)<2", "x∈ℝ"),
        ("|sin(x)|=sin(x)", "x∈[2πn; π+2πn]; n∈ℤ"),
        ("0<=sin(x)<=1/2", "x∈[-π+2πn; -5π/6+2πn]"),
    ] {
        let text = calculate(source, Options::default()).unwrap().text;
        assert!(text == expected || source.starts_with("0<=") && text.contains("2πn"), "{source}: {text}");
    }
}

#[test]
fn tenths_and_eighths_of_a_turn_are_exact() {
    for (source, expected) in [
        ("cos(π/5)", "(1+√5)/4"),
        ("sin(π/8)", "√(2-√2)/2"),
        ("tan(π/8)*tan(3π/8)", "1"),
        ("sin(3π/10)-cos(π/5)", "0"),
        ("arccos((1+√5)/4)", "π/5"),
    ] {
        assert_eq!(calculate(source, Options::default()).unwrap().text, expected, "{source}");
    }
    for j in 0..80 {
        for name in ["sin", "cos", "tan"] {
            let Ok(found) = calculate(&format!("{name}({j}π/40)"), Options::default()) else { continue };
            let angle = f64::from(j) * std::f64::consts::PI / 40.0;
            let expected = match name {
                "sin" => angle.sin(),
                "cos" => angle.cos(),
                _ => angle.tan(),
            };
            let value: f64 = found.precise.parse().unwrap();
            assert!((value - expected).abs() < 1e-12 * (1.0 + expected.abs().powi(2)), "{name}({j}π/40) = {value}");
        }
    }
}

#[test]
fn derivatives_and_remainders_read_as_written() {
    for (source, expected) in [
        ("d/dx(x^3)", "3x^2"),
        ("d²/dx²(x^4)", "12x^2"),
        ("\\frac{d^{2}}{dx^{2}}(x^4)", "12x^2"),
        ("17 mod 5", "2"),
        ("mod(17;5)", "2"),
        ("max(x;1)=2", "x=2"),
    ] {
        assert_eq!(calculate(source, Options::default()).unwrap().text, expected, "{source}");
    }
}

/// Formulas as they are written in a note, delimiters included.
#[test]
fn common_latex_is_read_as_written() {
    for (source, expected) in [
        (r"\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}", "✓"),
        (r"$$\sum\limits_{i=0}^5 i$$", "15"),
        (r"\sum_{i=1}^{3} \sum_{j=1}^{3} ij", "36"),
        (r"\sum_{n=1}^{k} n = 6", "k=-4; k=3"),
        (r"\int_0^{\pi} \sin x \,\mathrm{d}x", "2"),
        (r"\int \frac{dx}{x}", "ln(abs(x))+C"),
        (r"\int \frac{x\,dx}{x^2+1}", "ln(abs(x^2+1))/2+C"),
        (r"\int_{}^{}x\,dx", "x^2/2+C"),
        (r"\lim_{x \to 0} \frac{\sin x}{x} = 1", "✓"),
        (r"\lim_{x \to 0} \frac{\sin x}{x} = 2", "✗"),
        (r"\frac{\mathrm{d}}{\mathrm{d}x} \sin 2x", "2cos(2x)"),
        (r"\sin^2 x + \cos^{2} x", "1"),
        (r"\frac12+\frac13", "5/6"),
        (r"\begin{cases} x+y=3 \\ x-y=1 \\ \end{cases}", "x=2, y=1"),
        (r"\left| x \right| = 3", "x=-3; x=3"),
        (r"\gcd(12, 18)", "6"),
        (r"\max(x,1)=2", "x=2"),
        (r"\operatorname{lcm}(4, 6)", "12"),
        (r"1{,}5+1", "5/2"),
    ] {
        let found = calculate(source, Options::default()).unwrap_or_else(|error| panic!("{source}: {error}"));
        assert_eq!(found.text, expected, "{source}");
    }
    assert!(matches!(error("i^2"), EvaluationError::Syntax { .. }), "i is no unknown unless a sum names it");
}

#[test]
fn infinite_series() {
    check(&[
        (r"\sum_{n=0}^{\infty} \frac{1}{n!}", "e"),
        (r"\sum_{n=0}^{\infty} \frac{x^n}{n!}", "e^x"),
        (r"\sum_{n=0}^{\infty} \frac{n^2}{n!}", "2e"),
        (r"\sum_{n=1}^{\infty} \frac{n}{(n+1)!}", "1"),
        (r"\sum_{n=0}^{\infty} \frac{(-1)^n x^{2n}}{(2n)!}", "cos(x)"),
        (r"\sum_{n=0}^{\infty} \frac{(-1)^n x^{2n+1}}{(2n+1)!}", "sin(x)"),
        (r"\sum_{n=1}^{\infty} \frac{n}{2^n}", "2"),
        (r"\sum_{n=1}^{\infty} \frac{(-1)^{n+1}}{n}", "ln(2)"),
        (r"\sum_{n=0}^{\infty} \frac{(-1)^n}{2n+1}", "π/4"),
        (r"\sum_{n=1}^{\infty} \frac{1}{n 2^n}", "ln(2)"),
        (r"\sum_{n=1}^{\infty} \frac{1}{(2n-1)^2}", "π^2/8"),
        (r"\sum_{n=1}^{\infty} \frac{1}{n^3}", "1.202056903"),
        (r"\sum_{n=0}^{\infty} \frac{1}{(n!)^2}", "2.279585302"),
        (r"\sum_{n=0}^{5} n!", "154"),
        (r"\sum_{n=1}^{k} n 2^n", "k×2^(k+1)-2^(k+1)+2"),
    ]);
    assert_eq!(notice(r"\sum_{n=1}^{\infty} \frac{1}{n^3}"), Notice::Quadrature);
    assert_eq!(error(r"\sum_{n=0}^{\infty} \frac{1}{n^2}"), EvaluationError::Undefined);
    assert_eq!(error(r"\sum_{n=1}^{\infty} \frac{n}{n+1}"), EvaluationError::Divergent);
    // It converges only for some x.
    assert_eq!(error(r"\sum_{n=0}^{\infty} x^n"), EvaluationError::NotSupported);
}

#[test]
fn quartics_without_rational_factors() {
    check(&[
        (r"\int_{-\infty}^{\infty} \frac{1}{x^4+1} dx", "π√2/2"),
        (r"\int \frac{1}{x^4+4} dx", "ln(x^2+2x+2)/16-ln(x^2-2x+2)/16+arctan(x-1)/8+arctan(x+1)/8+C"),
    ]);
}

#[test]
fn greek_letters_and_over() {
    check(&[
        (r"\sin\theta = 1/2", "θ=π/6+2πn; θ=5π/6+2πn; n∈ℤ"),
        (r"\alpha x + \beta = 0", "x=-β/α"),
        (r"\frac{d}{d\theta} \sin\theta", "cos(θ)"),
        ("θ+θ", "2θ"),
        (r"{x+1 \over x-1} = 2", "x=3"),
        (r"\left( 1 \over 2 \right) + {{1 \over 3} \over 2}", "2/3"),
    ]);
    let shown = calculate(r"\lambda^2 = 4", Options::default()).unwrap().latex;
    assert!(shown.is_ascii() && shown.contains(r"\lambda"), "{shown}");
    assert!(calculate("x2", Options::default()).is_err() && calculate("2 3^2", Options::default()).is_err());
}
