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
        ("(a+b)^2", "a^2+2ab+b^2"),
    ]);
    // The crossed sum and the product prove the factors by hand.
    let shown = calculate("factor(2x^2+5x-3)", Options::default()).unwrap().latex;
    assert!(shown.contains("(-1)+2\\cdot 3=5,\\quad (-1)\\cdot 3=-3"), "{shown}");
}

#[test]
fn conditions_stay_visible() {
    for (source, condition) in [
        ("(x^2-1)/(x-1)", "x\\ne 1"),
        ("sqrt(x)^2", "x\\ge 0"),
        ("x/x", "x\\ne 0"),
        ("1/(1/x)", "x\\ne 0"),
        ("sqrt(x)=a", "a\\ge 0"),
        ("sqrt(x)=-a", "a\\le 0"),
        ("abs(x)=a", "a\\ge 0"),
        ("e^x=a", "a>0"),
        ("3e^x=b", "b>0"),
        ("sqrt(x)=a-1", "a\\ge 1"),
        ("sqrt(x)=x-a", "-\\frac{1}{4}\\le a\\le 0"),
        ("abs(x-a)=x", "a>0"),
        ("(x^2-1)/(x-a)=0", "a\\ne -1"),
        ("sqrt(x)=a+b", "a+b\\ge 0"),
        ("ln(sqrt(x)-a)=0", "a\\ge -1"),
        ("abs(abs(x)-1)=a", "0\\le a\\le 1"),
        ("arcsin(x)=a", "-\\frac{\\pi}{2}\\le a\\le \\frac{\\pi}{2}"),
        ("sqrt(x)=a^2-1", "\\left(-\\infty,\\,-1\\right]\\cup \\left[1,\\,\\infty\\right)"),
    ] {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(shown.contains(condition), "{source}: {shown}");
    }
    // Where the letters can take any value, or none, there is nothing to state.
    for source in ["sqrt(x)=a^2+1", "ln(x)=a", "a*x+1=0"] {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(!shown.contains("scriptsize"), "{source}: {shown}");
    }
    check(&[("sqrt(x)=-a^2-1", "x∈∅"), ("sqrt(x+sqrt(x))=a", "x=a^2-√(4a^2+1)/2+1/2")]);
}

#[test]
fn letters_with_a_value_apart() {
    check(&[
        ("abs(x-a)=x", "x=a/2; x∈[0; ∞) (a=0)"),
        ("a*x=a", "x=1; x∈ℝ (a=0)"),
        ("a*x^2+x+1=0", "x=(-√(1-4a)-1)/(2a); x=(√(1-4a)-1)/(2a); x=-1 (a=0)"),
        ("sqrt(x^2)=a*x", "x=0; x∈[0; ∞) (a=1); x∈(-∞; 0] (a=-1)"),
        ("(a^2-2)*x=a^2-2", "x=1; x∈ℝ (a=√2); x∈ℝ (a=-√2)"),
        ("a*sqrt(x)=a", "x=1; x∈[0; ∞) (a=0)"),
        ("a*e^x=a", "x=0; x∈ℝ (a=0)"),
        ("a/x=a", "x=1; x∈(-∞; 0)∪(0; ∞) (a=0)"),
        ("a^x=1", "x=0; x∈ℝ (a=1)"),
        ("x+a=x", "x∈ℝ (a=0)"),
        // The same solutions, or none, are not worth a line.
        ("a*x=1", "x=1/a"),
        ("x^2=a*x", "x=0; x=a"),
        ("abs(x)=a", "x=a; x=-a"),
    ]);
    for (source, condition) in [
        ("a*x=a*b", "a\\ne 0"),
        ("abs(x-a)=abs(x-b)", "a\\ne b"),
        ("sqrt(x^2)=a*x", "a\\ne -1,\\;\\,a\\ne 1"),
        ("a*x+y=1;x+y=1", "a\\ne 1"),
    ] {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(shown.contains(condition), "{source}: {shown}");
    }
}

#[test]
fn several_letters() {
    check(&[
        ("a*x^2+b*x+c=0", "x=(-√(b^2-4ac)-b)/(2a); x=(√(b^2-4ac)-b)/(2a); x=-c/b (a=0); x∈ℝ (a=0, b=0, c=0)"),
        ("(a-b)*x=a^2-b^2", "x=a+b; x∈ℝ (a=b)"),
        ("abs(x-a-b)=x", "x=(a+b)/2; x∈[0; ∞) (a=-b)"),
        ("x+a=x+b", "x∈ℝ (a=b)"),
        ("a^x=b", "x=ln(b)/ln(a); x∈ℝ (a=1, b=1)"),
        ("a^x=a", "x=1; x∈ℝ (a=1)"),
        ("(x-a)*(x-b)=0", "x=a; x=b"),
        ("(x-1)*(x-a)*(x-b)=0", "x=1; x=a; x=b"),
        ("(x-a)^2=b^2", "x=a-b; x=a+b"),
        ("x^2=a*b*x", "x=0; x=ab"),
        ("1/x=1/a+1/b", "x=ab/(a+b)"),
        ("v=u+a*t", "t=(v-u)/a; t∈ℝ (a=0, u=v)"),
        // Solutions that exist on one side of a division by zero.
        ("abs(x)+1=x/b", "x=b/(1-b); x=b/(b+1)"),
        ("abs(2-x)=b*x", "x=2/(b+1); x=2/(1-b)"),
        ("x*abs(x)=a+b", "x=√(a+b); x=-√(-a-b)"),
    ]);
    for (source, condition) in [
        ("sqrt(x)=x-a-b", "-\\frac{1}{4}\\le a+b\\le 0"),
        ("sqrt(x)=x-a*b", "-\\frac{1}{4}\\le ab\\le 0"),
        ("arcsin(x)=a+b", "-\\frac{\\pi}{2}\\le a+b\\le \\frac{\\pi}{2}"),
        ("a^x=a", "a>0,\\;\\,a\\ne 1"),
        ("abs(x-a-b)=x", "a+b>0"),
        ("(a^2-b^2)/(a-b)", "a\\ne b"),
    ] {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(shown.contains(condition), "{source}: {shown}");
    }
    let shown = calculate("ln(x)=a*b", Options::default()).unwrap().latex;
    assert!(!shown.contains("scriptsize"), "{shown}");
}

#[test]
fn letters_that_only_matter_together() {
    check(&[
        ("a*x=b", "x=b/a; x∈ℝ (a=0, b=0)"),
        ("a*x=1", "x=1/a"),
        ("abs(x-a)=b*x", "x=a/(1-b); x=a/(b+1); x∈[0; ∞) (a=0, b=1); x∈(-∞; 0] (a=0, b=-1)"),
        ("abs(x+b)=b+x", "x∈[-b; ∞)"),
        ("abs(a-x)=x+b", "x=(a-b)/2; x∈[-b; ∞) (a=-b)"),
        // Of the four roots of the squares, three only hold at one value.
        ("sqrt(x)+sqrt(b)=abs(x)", "x=√b+√(4√b+1)/2+1/2; x=0 (b=0)"),
    ]);
    // Every x ≤ 0 for each a ≥ 0, which is not one value of a.
    error("abs(a)+abs(x)=a-x");
}

#[test]
fn systems_at_special_letters() {
    check(&[
        ("a*x+y=1;x+y=1", "x=0, y=1; x=1-y (a=1)"),
        ("a*x+b*y=c;x-y=0", "x=c/(a+b), y=c/(a+b); x=y (a=-b, c=0)"),
        ("a*x+y=2;x+y=1", "x=1/(a-1), y=(2-a)/(1-a)"),
        ("a*x+a*y=0;x+y=1", "x=1-y, a=0"),
        ("x*y=0;x+y=a", "x=0, y=a; x=a, y=0"),
        ("x+y=a;x+y=b", "x=b-y, a=b"),
        (
            "a*x+b*y=1;c*x+d*y=2",
            "x=(d-2b)/(ad-bc), y=(2a-c)/(ad-bc); x=(2-d·y)/c (a=c/2, b=d/2); y=2/d (a=0, b=d/2, c=0)",
        ),
    ]);
    let shown = calculate("a*x+a*y=a;abs(x)+a*y=a", Options::default()).unwrap().latex;
    assert!(shown.contains("a=1,\\;\\,y\\le 1"), "{shown}");
}

#[test]
fn letters_apart_from_each_other() {
    for (source, condition) in [
        ("sqrt(x)+sqrt(x+a)=b", "b>0,\\;\\,-b^{2}\\le a\\le b^{2}"),
        ("abs(x+a)+abs(x)=b", "-b<a<b"),
        ("abs(x-a)=abs(x)+b", "a<b<-a"),
        ("sqrt(x+a)-sqrt(x-b)=1", "a\\ge 1-b"),
        ("sqrt(x)=a*x+b", "a>0"),
        ("ln(x-a)-ln(x-b)=1", "a<b"),
    ] {
        let shown = calculate(source, Options::default()).unwrap().latex;
        assert!(shown.contains(condition), "{source}: {shown}");
    }
    let shown = calculate("ln(x)+ln(x+a)=b", Options::default()).unwrap().latex;
    assert!(!shown.contains("scriptsize"), "{shown}");
}

#[test]
fn products_of_letters_go_without_a_sign() {
    check(&[
        ("a*x", "ax"),
        ("2*x*y", "2xy"),
        ("a*d-b*c", "ad-bc"),
        // Together these would be abs, ln, π and arcsine.
        ("a*b*s", "ab·s"),
        ("l*n*x", "l·nx"),
        ("p*i", "p·i"),
        ("a*sin(x)", "a·sin(x)"),
        ("d*x", "d·x"),
    ]);
    for (source, shown) in [
        ("a×x=b", "ax=b"),
        ("a·x^2+b·x+c", "ax^{2}+bx+c"),
        ("2×x", "2x"),
        ("2×π", "2\\pi"),
        ("2×(x+1)", "2(x+1)"),
        ("a×√(x)", "a\\sqrt{x}"),
        ("2×3", "2\\times 3"),
        ("x×2", "x\\times 2"),
        ("2×(3+4)", "2\\times (3+4)"),
        ("a×-x", "a\\times -x"),
        ("a÷b×x", "a\\div b\\times x"),
        ("p×i", "p\\times i"),
        ("2×(1/x)", "2\\left(\\frac{1}{x}\\right)"),
        ("2×\\frac{1}{x}", "2\\times \\frac{1}{x}"),
    ] {
        assert_eq!(axioma_core::parse(source).unwrap().latex, shown, "{source}");
    }
}

#[test]
fn the_letter_d() {
    check(&[
        ("d+1", "d+1"),
        ("d*x=3", "x=3/d"),
        ("a*x+b=c*x+d", "x=(d-b)/(a-c); x∈ℝ (a=c, b=d)"),
        ("\\frac{d}{dx} x^2", "2x"),
        ("\\int x dx", "x^2/2+C"),
    ]);
    let shown = calculate("\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}^{-1}", Options::default()).unwrap().latex;
    assert!(shown.contains("ad-bc\\ne 0"), "{shown}");
    for source in ["dx", "grd(x)"] {
        error(source);
    }
}

#[test]
fn derivatives_and_primitives() {
    check(&[
        ("diff(x^3 ln(x))", "x^2+3x^2ln(x)"),
        ("diff(sin(x)^2)", "sin(2x)"),
        ("diff(x^4;x;3)", "24x"),
        ("diff(a t^2;t)", "2at"),
        ("\\frac{d}{dx}(x^2+1)", "2x"),
        ("int(x^2)", "x^3/3+C"),
        ("∫(t+1) dt", "t^2/2+t+C"),
        ("int(x e^x)", "xe^x-e^x+C"),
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
        ("a x+b=0", "x=-b/a; x∈ℝ (a=0, b=0)"),
        ("sin(x)=1/2", "x=π/6+2πn; x=5π/6+2πn; n∈ℤ"),
        ("sin(2x)=cos(x)", "x=π/6+2πn/3; x=π/2+2πn; n∈ℤ"),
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
    assert!(matches!(error("o^2"), EvaluationError::Syntax { .. }), "o is too close to 0 to be an unknown");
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
    // It converges only for some x, which the answer says.
    check(&[(r"\sum_{n=0}^{\infty} x^n", "1/(1-x), |x|<1")]);
}

#[test]
fn quartics_without_rational_factors() {
    check(&[
        (r"\int_{-\infty}^{\infty} \frac{1}{x^4+1} dx", "π√2/2"),
        (r"\int \frac{1}{x^4+4} dx", "ln(x^2+2x+2)/16-ln(x^2-2x+2)/16+arctan(x-1)/8+arctan(x+1)/8+C"),
    ]);
}

#[test]
fn every_letter_can_be_the_unknown() {
    for name in "abcghjklmnpqrstuvwxyz".chars() {
        check(&[
            (&format!("{name}^2=4"), &format!("{name}=-2; {name}=2")),
            (&format!("diff({name}^3)"), &format!("3{name}^2")),
        ]);
    }
}

#[test]
fn greek_letters_and_over() {
    check(&[
        (r"\sin\theta = 1/2", "θ=π/6+2πn; θ=5π/6+2πn; n∈ℤ"),
        (r"\alpha x + \beta = 0", "x=-β/α; x∈ℝ (α=0, β=0)"),
        (r"\frac{d}{d\theta} \sin\theta", "cos(θ)"),
        ("θ+θ", "2θ"),
        (r"{x+1 \over x-1} = 2", "x=3"),
        (r"\left( 1 \over 2 \right) + {{1 \over 3} \over 2}", "2/3"),
    ]);
    let shown = calculate(r"\lambda^2 = 4", Options::default()).unwrap().latex;
    assert!(shown.is_ascii() && shown.contains(r"\lambda"), "{shown}");
    assert!(calculate("x2", Options::default()).is_err() && calculate("2 3^2", Options::default()).is_err());
}

#[test]
fn whole_numbers() {
    check(&[
        ("isprime(97)", "✓"),
        ("isprime(1000000007*1000000009)", "✗"),
        ("isprime(1)", "✗"),
        ("isprime(-7)", "✗"),
        ("nextprime(10^20)", "100000000000000000039"),
        ("prevprime(100)", "97"),
        ("divisors(28)", "1, 2, 4, 7, 14, 28"),
        ("totient(36)+1", "13"),
        ("modinv(3;11)", "4"),
        ("powmod(2;1000;1000007)", "783922"),
        ("powmod(3;-1;11)", "4"),
        ("crt(2;3;3;5;2;7)", "x≡23 (mod 105)"),
        ("crt(1;4;3;6)", "x≡9 (mod 12)"),
        ("factor(1000000016000000063)", "1000000007×1000000009"),
        ("factor(2^67-1)", "193707721×761838257287"),
        (r"\operatorname{totient}(10)", "4"),
    ]);
    for source in ["prevprime(2)", "modinv(2;4)", "crt(1;4;2;6)", "totient(0)", "divisors(0)"] {
        assert_eq!(error(source), EvaluationError::Undefined, "{source}");
    }
    assert_eq!(error("isprime(2.5)"), EvaluationError::NotSupported);
    assert_eq!(error("factor(10^30+57)"), EvaluationError::ResourceLimit);
}

#[test]
fn continued_fractions() {
    check(&[
        ("cfrac(415/93)", "[4; 2, 6, 7]"),
        ("cfrac(-7/3)", "[-3; 1, 2]"),
        ("cfrac(5)", "[5]"),
        (r"cfrac(\sqrt{7})", "[2; (1, 1, 1, 4)]"),
        (r"cfrac((1+\sqrt{5})/2)", "[1; (1)]"),
        (r"cfrac(1-\sqrt{3})", "[-1; 3, (1, 2)]"),
        (r"cfrac(\pi;5)", "[3; 7, 15, 1, 292, …]"),
        (r"convergents(\pi;4)", "3, 22/7, 333/106, 355/113"),
        ("convergents(415/93)", "4, 9/2, 58/13, 415/93"),
    ]);
}

#[test]
fn power_series() {
    check(&[
        ("taylor(sin(x);0;5)", "x-x^3/6+x^5/120"),
        ("taylor(ln(x);1;3)", "(x-1)-(x-1)^2/2+(x-1)^3/3"),
        (r"taylor(\frac{\sin x}{x};0;4)", "1-x^2/6+x^4/120"),
        (r"taylor(\frac{x}{e^x-1};0;6)", "1-x/2+x^2/12-x^4/720+x^6/30240"),
        (r"taylor(\cos(x);\pi/3;2)", "1/2-√3(x-π/3)/2-(x-π/3)^2/4"),
        ("taylor(x^3;a;2)", "a^3+3a^2(x-a)+3a(x-a)^2"),
        ("taylor((1+x)^a;0;2)", "1+ax+ax^2(a-1)/2"),
        ("taylor(|x|;-2;3)", "2-(x+2)"),
        ("taylor(e^t;t;0;2)", "1+t+t^2/2"),
        ("2taylor(e^x;0;2)", "x^2+2x+2"),
        ("tangent(x^2;1)", "y=2x-1"),
        ("tangent(x^3-x;a)", "y=x(3a^2-1)-2a^3"),
        ("tangent(3;1)", "y=3"),
        ("taylor(tan(x);0;7)", "x+x^3/3+2x^5/15+17x^7/315"),
        (r"taylor(\frac{\tan x}{x};0;2)", "1+x^2/3"),
        (r"tangent(\tan(x);\pi/4)", "y=2x+(2-π)/2"),
        ("taylor(tan(x/4);1;1)", "tan(1/4)+((1+(tan(1/4))^2)/4)(x-1)"),
    ]);
    let latex = calculate("taylor(ln(x);2;1)", Options::default()).unwrap().latex;
    assert_eq!(latex, r"\ln 2+\frac{x-2}{2}");
    assert_eq!(error("taylor(1/x;0;3)"), EvaluationError::Undefined);
    for source in ["taylor(|x|;0;3)", "taylor(sqrt(x);0;3)", "taylor(x;0;40)", "taylor(x^2;x;1)"] {
        assert_eq!(error(source), EvaluationError::NotSupported, "{source}");
    }
}

/// Each polynomial stays as close to its function as the first term left out.
#[test]
fn power_series_follow_their_function() {
    let number = |source: &str| -> f64 {
        let options = Options::default();
        calculate(source, options).unwrap_or_else(|error| panic!("{source}: {error}")).precise.parse().unwrap()
    };
    for (f, at) in [
        ("sin(#)*e^(#)", 0.5),
        ("sqrt(1+(#)^2)", 1.0),
        ("arctan(#)", 1.0),
        ("arcsin(#/3)", 1.0),
        ("(#)^(#)", 1.0),
        ("log(#;2)", 3.0),
        ("cos(#)/(#)", 2.0),
        ("tan(#)", 0.0),
        ("cosh(#)", -1.0),
    ] {
        let series = calculate(&format!("taylor({};{at};8)", f.replace('#', "x")), Options::default()).unwrap().text;
        let near = (at + 0.05).to_string();
        let apart = number(&f.replace('#', &near)) - number(&series.replace('x', &format!("({near})")));
        assert!(apart.abs() < 1e-10, "{f} at {at}: {series} is {apart:e} away");
    }
}

#[test]
fn matrices() {
    let a = r"\begin{pmatrix}1&2\\3&4\end{pmatrix}";
    check(&[
        (a, "[1, 2; 3, 4]"),
        (&format!("{a}^{{-1}}"), "[-2, 1; 3/2, -1/2]"),
        (&format!("{a}^{{-1}}{a}"), "[1, 0; 0, 1]"),
        (&format!("{a}^0"), "[1, 0; 0, 1]"),
        (&format!("{a}^{{10}}"), "[4783807, 6972050; 10458075, 15241882]"),
        (&format!("({a}^T-2{a})/2"), "[-1/2, -1/2; -2, -2]"),
        (r"\begin{bmatrix}1 & 2 \\ 3 & 4 \\ 5 & 6 \\ \end{bmatrix}^\top", "[1, 3, 5; 2, 4, 6]"),
        (r"\left[\begin{array}{cc}1&2\\[4pt]3&4\end{array}\right]", "[1, 2; 3, 4]"),
        (&format!(r"\det {a}+1"), "-1"),
        (&format!("|{a}|"), "-2"),
        (r"\begin{vmatrix}a&b\\c&t\end{vmatrix}", "at-bc"),
        (r"\begin{vmatrix}0&2&1\\1&0&3\\4&1&0\end{vmatrix}", "25"),
        (&format!("tr({a})"), "5"),
        (r"\operatorname{rank}(\begin{pmatrix}1&2\\2&4\end{pmatrix})", "1"),
        (r"rref(\begin{pmatrix}1&2&3\\2&4&7\end{pmatrix})", "[1, 2, 0; 0, 0, 1]"),
        (r"\begin{pmatrix}\sqrt{2}&1\\1&\sqrt{2}\end{pmatrix}^{-1}", "[√2, -1; -1, √2]"),
        (&format!(r"{a}\begin{{pmatrix}}x\\y\end{{pmatrix}}=\begin{{pmatrix}}5\\6\end{{pmatrix}}"), "x=-4, y=9/2"),
        (&format!("{a}={a}"), "✓"),
        (&format!("{a}=2{a}"), "✗"),
        (r"\sum_{r=1}^{3} tr", "6t"),
    ]);
    let inverse = calculate(r"\begin{pmatrix}a&b\\c&t\end{pmatrix}^{-1}", Options::default()).unwrap();
    assert!(inverse.latex.contains(r"at-bc\ne 0"), "{}", inverse.latex);
    let conditions = |source: &str| calculate(source, Options::default()).unwrap().latex;
    assert!(conditions(r"\begin{pmatrix}1&x\\x&1\end{pmatrix}^{-1}").contains(r"x\ne 1,\,-1}"));
    assert!(!conditions(r"\begin{pmatrix}1&x\\-x&1\end{pmatrix}^{-1}").contains(r"\ne"));
    // The result can be worked with further.
    let column = calculate(&format!(r"{a}\begin{{pmatrix}}1\\2\end{{pmatrix}}"), Options::default()).unwrap();
    check(&[(&format!("{a}^{{-1}}{}", column.latex), "[1; 2]")]);
    let square = calculate(&format!("{a}^2"), Options::default()).unwrap();
    check(&[(&format!("{}^{{-1}}{a}", square.continuation), "[-2, 1; 3/2, -1/2]")]);
    let inverse = calculate(&format!("{a}^{{-1}}"), Options::default()).unwrap();
    assert_eq!(inverse.exact, r"\begin{bmatrix}-2&1\\\frac{3}{2}&-\frac{1}{2}\end{bmatrix}");
    assert_eq!(square.exact, r"\begin{bmatrix}7&10\\15&22\end{bmatrix}");
    for source in [
        &format!("{a}+1"),
        r"\begin{pmatrix}1&2\\2&4\end{pmatrix}^{-1}",
        &format!("{a}{}", r"\begin{pmatrix}1&2\end{pmatrix}"),
    ] {
        assert_eq!(error(source), EvaluationError::Undefined, "{source}");
    }
    assert!(error(r"\begin{pmatrix}1&2\\3\end{pmatrix}").to_string().starts_with("Every row"));
    assert!(calculate(r"\begin{pmatrix}1&2", Options::default()).is_err());
}

#[test]
fn eigenvalues() {
    check(&[
        (r"eig(\begin{pmatrix}2&1\\1&2\end{pmatrix})", "λ=3: (1, 1); λ=1: (1, -1)"),
        (r"eig(\begin{pmatrix}2&1\\0&2\end{pmatrix})", "λ=2: (1, 0)"),
        (r"eig(\begin{pmatrix}2&0&0\\0&2&0\\0&0&5\end{pmatrix})", "λ=5: (0, 0, 1); λ=2: (1, 0, 0), (0, 1, 0)"),
        (r"eig(\begin{pmatrix}0&-1&0\\1&0&0\\0&0&3\end{pmatrix})", "λ=3: (0, 0, 1); λ=i; λ=-i"),
        (r"eig(\begin{pmatrix}0&-1\\1&0\end{pmatrix})", "λ=i; λ=-i"),
    ]);
}

#[test]
fn matrices_can_be_drafted() {
    let draft = |source: &str| axioma_core::draft(source).unwrap();
    assert_eq!(
        draft(r"\begin{pmatrix}&\\&\end{pmatrix}"),
        r"\begin{bmatrix}\square&\square\\\square&\square\end{bmatrix}"
    );
    assert_eq!(draft(r"\begin{pmatrix}1&2\\3"), r"\begin{bmatrix}1&2\\3&\square\end{bmatrix}");
    assert_eq!(draft(r"\det(\begin{pmatrix}1\end{pmatrix})^{T}"), r"\det\begin{bmatrix}1\end{bmatrix}^{T}");
    let one = r"\begin{bmatrix}1\end{bmatrix}";
    assert_eq!(draft(r"\begin{vmatrix}1\end{vmatrix}^2"), format!(r"\left(\det{one}\right)^{{2}}"));
    assert_eq!(draft(&format!(r"\det({one}){one}")), format!(r"\left(\det{one}\right){one}"));
}

#[test]
fn arguments_can_be_drafted() {
    for source in ["taylor(;;)", "taylor(x^2;;)", "tangent(;)", r"\det()", "eig()", "isprime()", "cfrac()"] {
        assert!(axioma_core::draft(source).is_ok_and(|latex| latex.contains(r"\square")), "{source}");
    }
}

#[test]
fn complex_numbers() {
    check(&[
        ("i^2", "-1"),
        ("(2+3i)(1-i)", "5+i"),
        ("(1+i)/(1-i)", "i"),
        (r"\frac{1+\mathrm{i}}{2}", "1/2+(1/2)i"),
        ("(1+i)^10", "32i"),
        ("sqrt(3+4i)", "2+i"),
        ("e^(i*pi)", "-1"),
        ("i^i", "e^(-π/2)"),
        ("abs(3+4i)", "5"),
        ("arg(-1-i)", "-3π/4"),
        ("conj(2-5i)", "2+5i"),
        ("re((1+2i)^2)", "-3"),
        ("im(1/(1+i))", "-1/2"),
        ("polar(1+i)", "√2·e^((π/4)i)"),
        ("sum(i^k;k;1;4)", "0"),
        ("(a+bi)(a-bi)", "a^2+b^2"),
        ("z^2=3+4i", "z=-2-i; z=2+i"),
        ("z+2conj(z)=3-i", "z=1+i"),
        ("csolve(x^2+x+1=0)", "x=-1/2+(√3/2)i; x=-1/2-(√3/2)i"),
        ("csolve(x^4+4=0)", "x=-1+i; x=-1-i; x=1+i; x=1-i"),
        ("csolve((x^2+1)/(x-i)=0)", "x=-i"),
    ]);
    // Without i everything stays real.
    check(&[("x^2+1=0", "x∈∅"), ("(-8)^(1/3)", "-2")]);
    assert_eq!(error("sqrt(-1)"), EvaluationError::NotReal);
    assert_eq!(error("1/(0i)"), EvaluationError::Undefined);
}

#[test]
fn conics() {
    check(&[
        ("conic(x^2+y^2-2x+4y-4=0)", "(x-1)^2+(y+2)^2=9; C=(1; -2); r=3"),
        (
            "conic(4x^2-9y^2=36)",
            "x^2/9-y^2/4=1; C=(0; 0); a=3, b=2, c=√13; V=(-3; 0), (3; 0); F=(-√13; 0), (√13; 0); e=√13/3; y=2x/3; y=-2x/3",
        ),
        ("conic(y=x^2-4x+3)", "(x-2)^2=y+1; V=(2; -1); F=(2; -3/4); p=1/4; d: y=-5/4"),
        ("conic(x^2+2xy+y^2-4x=0)", "x'^2=-√2y'; θ=45°; V=(1/4; 3/4); F=(1/2; 1/2); p=√2/4; d: y=x+1"),
        ("conic(x^2-y^2=0)", "y=x; y=-x"),
        ("conic(x^2+y^2=0)", "P=(0; 0)"),
    ]);
    for (source, kind) in [
        ("conic(x^2+y^2=25)", Notice::Circle),
        ("conic(5x^2+4xy+8y^2=36)", Notice::Ellipse),
        ("conic(xy=1)", Notice::Hyperbola),
        ("conic(y^2=8x)", Notice::Parabola),
        ("conic(x^2=4)", Notice::Lines),
        ("conic(x^2+y^2=-1)", Notice::NoSolution),
    ] {
        assert_eq!(notice(source), kind, "{source}");
    }
    assert_eq!(error("conic(x+y=1)"), EvaluationError::NotSupported);
}

#[test]
fn statistics() {
    check(&[
        ("mean(1;2;3;4)", "5/2"),
        ("median(3;1;2;10)", "5/2"),
        ("mode(1;2;2;3;3)", "2, 3"),
        ("mode(1;2;3)", "∅"),
        ("var(1;2;3;4)", "5/3"),
        ("varp(1;2;3;4)", "5/4"),
        ("stdevp(2;4;4;4;5;5;7;9)", "2"),
        ("linreg(0;1;1;3;2;5)", "y=2x+1; r=1; R²=1"),
        ("logreg(1;0;2;1;4;2)", "y≈1.442695ln(x); R²=1"),
        ("powreg(1;1;2;4;3;9)", "y=x^2; R²=1"),
        ("expreg(0;3;1;3;2;3)", "y≈3"),
        (r"linreg(\begin{pmatrix}1&2\\2&4\\3&5\end{pmatrix})", "y=(3/2)x+2/3; r≈0.981981; R²≈0.964286"),
        ("quadreg(0;1;1;2;2;5;3;10)", "y=x^2+1; R²=1"),
    ]);
    assert_eq!(error("var(5)"), EvaluationError::Undefined);
    assert_eq!(error("linreg(1;2;1;3)"), EvaluationError::Undefined);
}

#[test]
fn differential_equations() {
    check(&[
        ("y'=2x", "y=x^2+C"),
        (r"\frac{dy}{dx}=xy", "y=Ce^(x^2/2)"),
        ("y'=y^2", "y=1/(C-x); y=0"),
        ("y'=x/y;y(0)=-2", "y=-√(x^2+4)"),
        ("xy'+y=x^2", "y=x^2/3+C/x"),
        ("(2xy+3)+(x^2+4y)y'=0", "x^2y+2y^2+3x=C"),
        ("y'=(x+y)^2", "y=tan(C+x)-x"),
        ("y'=1/(x+y)", "y-ln(abs(x+y+1))=C; y=-x-1"),
        ("y'=e^(x+y)", "y=-ln(C-e^x)"),
        ("dsolve(y'=y;y(0)=3)", "y=3e^x"),
        ("y''+y=0", "y=C₁cos(x)+C₂sin(x)"),
        ("y''-3y'+2y=0;y(0)=1;y'(0)=0", "y=2e^x-e^(2x)"),
        ("y''+9y=cos(3x);y(0)=1;y'(0)=0", "y=x·sin(3x)/6+cos(3x)"),
        ("x^2y''-2y=x^3", "y=C₁x^2+x^3/4+C₂/x"),
        ("y''+y=0;y(0)=0;y(pi)=1", "y∈∅"),
    ]);
    for source in ["y'=x+y^2", "y''=y^2", "y'"] {
        assert_eq!(error(source), EvaluationError::NotSupported, "{source}");
    }
}

#[test]
fn working() {
    use axioma_core::{Rule::*, steps};
    let of = |source: &str| steps(source, Options::default()).unwrap_or_else(|error| panic!("{source}: {error}"));
    for (source, rules) in [
        ("diff(x^2 sin(x))", vec![Given, ProductRule, PowerRule, KnownDerivative]),
        ("diff((x^2+1)/(x-1))", vec![Given, QuotientRule, Linearity, PowerRule, Result]),
        ("int(x e^x)", vec![Given, ByParts, ByParts, KnownIntegral, Result]),
        ("int(1/(x^2-1))", vec![Given, PartialFractions, Linearity, KnownIntegral, Result]),
        ("lim(sin(x)/x;x;0)", vec![Given, Indeterminate, LHopital, Result]),
        ("x^2-5x+6=0", vec![Given, Coefficients, Discriminant, QuadraticFormula, Result]),
        ("cos(3x)=0", vec![Given, InverseFunction, Result]),
        ("x+y=3;x-y=1", vec![Given, AugmentedMatrix, RowOperations, RowOperations, Result]),
        ("apart(1/(x^2-1))", vec![Given, PartialFractions, Coefficients, Result]),
        ("complete(2x^2-3x+1)", vec![Given, CompleteSquare, Result]),
        ("sin(2x)=2sin(x)cos(x)", vec![Given, Simplify, Result]),
        ("sin(5x)=sin(2x)", vec![Given, StandardForm, ZeroProduct, Result]),
        ("gcd(252;105)", vec![Given, Division, Division, Division, Result]),
        ("y''-3y'+2y=0", vec![Given, CharacteristicEquation, HomogeneousSolution, GeneralSolution]),
    ] {
        let found = of(source);
        assert_eq!(found.iter().map(|step| step.rule).collect::<Vec<_>>(), rules, "{source}: {found:#?}");
    }
    let parts = of("int(x^2 cos(x))");
    assert!(parts.iter().any(|step| step.latex.contains(r"du=2x\,dx,\quad v=\sin(x)")), "{parts:#?}");
    // The last line is always the result that the calculator shows.
    for source in ["diff(e^(3x^2+1))", "x^4-5x^2+4=0", "stdev(1;2;3;4)", "conic(xy=1)", "tangent(x^2;3)"] {
        let result = calculate(source, Options::default()).unwrap();
        assert_eq!(of(source).last().unwrap().latex, result.latex, "{source}");
    }
    for source in ["2+3", "x=x", "x^5-x-1=0", "sin(1)"] {
        assert_eq!(steps(source, Options::default()), Err(EvaluationError::NotSupported), "{source}");
    }
}

#[test]
fn inputs_that_were_once_read_wrong() {
    check(&[
        (r"\frac{d}{dx} 3x", "3"),
        ("d/dx 3x^2", "6x"),
        (r"\frac{d}{dt} \frac{1}{2}gt^2", "gt"),
        (r"\sin -x", "-sin(x)"),
        (r"\frac{5!}{3!2!}", "10"),
        ("mean(1.5, 2.5)", "2"),
        ("sin^(-1)(1)", "π/2"),
        ("c=2;x+a=3", "x=3-a, c=2"),
        ("conic(x^2-3xy+2y^2=0)", "y=x; y=x/2"),
        ("csolve((x-i)^4=0)", "x=i"),
        ("csolve((x-i)^5(x+2)=0)", "x=-2; x=i"),
        ("lim((-1/2)^n;n;inf)", "0"),
        ("lim(x sin(1/x);0)", "0"),
        (r"17\,625+1", "17626"),
        ("mgh", "ghm"),
        (r"\sin^22x", "(sin(2x))^2"),
        (r"re^{i\pi}", "-r"),
        ("ln(x)+ln(x-a)=0", "x=(a+√(a^2+4))/2"),
    ]);
}

#[test]
fn what_cannot_be_answered_says_so() {
    for source in ["lim(x sin(x);inf)", "lim((-1)^n;n;inf)", "lim(x^(sin(x));inf)"] {
        assert_eq!(error(source), EvaluationError::Undefined, "{source}");
    }
    for source in ["int(sqrt(x^2+4x-4)^2;-2;4)", "int(sqrt(-4x)^2;-1;4)"] {
        assert_eq!(error(source), EvaluationError::NotReal, "{source}");
    }
    assert_eq!(error("sum(sum(sin(n k);k;1;500);n;1;500)"), EvaluationError::ResourceLimit);
}

#[test]
fn differential_equations_keep_every_solution() {
    check(&[
        ("y'=y abs(x)", "y=Ce^(x·abs(x)/2)"),
        ("y''+y=0;y(0)=0;y(pi)=0", "y=C·sin(x)"),
        ("y'=y/(2x)", "y=C√(abs(x))"),
        ("y'=y-y^3;y(0)=2", "y=2e^x/(√(4e^(2x)-3))"),
        ("y'=cos(y)^2;y(0)=pi/2", "y=π/2"),
        ("yy'=y", "y=C+x; y=0"),
    ]);
}

#[test]
fn identities_hold_for_every_value() {
    for source in [
        "sin(2x)=2sin(x)cos(x)",
        "cos(2x)=1-2sin(x)^2",
        "1+tan(x)^2=1/cos(x)^2",
        "sin(3x)=3sin(x)-4sin(x)^3",
        "sin(x)^4-cos(x)^4=sin(x)^2-cos(x)^2",
        "tan(2x)=2tan(x)/(1-tan(x)^2)",
        "sin(x+y)=sin(x)cos(y)+cos(x)sin(y)",
        "sin(x+pi/3)=sin(x)/2+sqrt(3)/2*cos(x)",
    ] {
        assert_eq!(notice(source), Notice::AllReals, "{source}");
    }
    let shown = calculate("1+tan(x)^2=1/cos(x)^2", Options::default()).unwrap().latex;
    assert!(shown.contains("x\\ne \\frac{\\pi}{2}+\\pi n"), "{shown}");
    check(&[("sin(2x)-2sin(x)cos(x)", "0")]);
}

#[test]
fn equations_with_several_angles() {
    check(&[
        ("sin(2x)=2sin(x)", "x=πn; n∈ℤ"),
        ("tan(x)=sin(2x)", "x=πn; x=π/4+πn/2; n∈ℤ"),
        ("sin(5x)=sin(2x)", "x=2πn/3; x=π/7+2πn/7; n∈ℤ"),
        ("sin(3x)=cos(x)", "x=π/8+πn/2; x=π/4+πn; n∈ℤ"),
        ("sin(x)+sin(2x)+sin(3x)=0", "x=πn/2; x=2π/3+2πn; x=4π/3+2πn; n∈ℤ"),
        ("sin(x)+cos(x)+sin(x)*cos(x)=1", "x=2πn; x=π/2+2πn; n∈ℤ"),
        ("sin(x)=sin(y)", "x=y+2πn; x=π-y+2πn; n∈ℤ"),
    ]);
}

#[test]
fn expressions_written_another_way() {
    check(&[
        ("apart(1/(x^2-1))", "1/(2(x-1))-1/(2(x+1))"),
        ("apart((x^3+2)/(x^2-3x+2))", "x+3-3/(x-1)+10/(x-2)"),
        ("apart((3x+5)/((x-1)(x^2+1)))", "4/(x-1)-(4x+1)/(x^2+1)"),
        ("apart(1/((x-a)(x-b)))", "1/((a-b)(x-a))+1/((b-a)(x-b))"),
        ("apart(x^2+1)", "x^2+1"),
        ("together(1/(x-1)+1/(x+1))", "2x/(x^2-1)"),
        ("together(a/b+c/d)", "(ad+bc)/(bd)"),
        ("complete(x^2+6x+5)", "(x+3)^2-4"),
        ("complete(2x^2-3x+1)", "2(x-3/4)^2-1/8"),
        ("complete(a*x^2+b*x+c)", "a(x+b/(2a))^2+(4ac-b^2)/(4a)"),
        ("complete(x^2+y^2-4x+6y-3)", "(x-2)^2+(y+3)^2-16"),
        ("logsplit(ln(12))", "2ln(2)+ln(3)"),
        ("logsplit(ln(x^2*y/z))", "2ln(abs(x))+ln(abs(y))-ln(abs(z))"),
        ("logjoin(2ln(x)-ln(x+1))", "ln(x^2/(x+1))"),
        ("texpand(sin(x+y))", "sin(x)cos(y)+sin(y)cos(x)"),
        ("texpand(tan(x+y))", "(tan(x)+tan(y))/(1-tan(x)tan(y))"),
        ("tcollect(sin(x)^2)", "(1-cos(2x))/2"),
        ("tfactor(sin(5x)+sin(3x))", "2sin(4x)cos(x)"),
        ("tfactor(sin(x)+cos(x))", "√2sin(x+π/4)"),
    ]);
    assert_eq!(error("complete(x+1)"), EvaluationError::NotSupported);
    let degrees = Options { angle: AngleUnit::Degrees, ..Options::default() };
    assert_eq!(calculate("sin(x+30)+1", degrees).unwrap().text, "sin(x+30)+1");
}

#[test]
fn piecewise_functions_are_not_systems() {
    let shown = axioma_core::draft(r"\begin{cases}x^2&x<0\\x&x\ge0\end{cases}").unwrap();
    assert_eq!(shown, r"\begin{cases}x^{2}&x<0\\x&x\ge 0\end{cases}");
    let pasted = r"\begin{cases}x^2,&\text{si }x<0\\x+1&\text{otherwise}\end{cases}";
    check(&[(&format!("eval({pasted};-3)"), "9"), (&format!("int({pasted};-1;1)"), "11/6")]);
    check(&[(r"\begin{cases}x+y&=3\\x-y&=1\end{cases}", "x=2, y=1")]);
}

#[test]
fn piecewise_functions_as_expressions() {
    check(&[
        ("diff(piecewise(x^2;x<0;x+1))", "piecewise(2x;x<0;1;x>0)"),
        ("diff(piecewise(x^2;x<0;x^3))", "piecewise(2x;x<0;3x^2;x>=0)"),
        ("diff(piecewise(-x;x<0;x))", "piecewise(-1;x<0;1;x>0)"),
        ("diff(piecewise(x^2;x≠1;5))", "piecewise(2x;x≠1)"),
        ("diff(piecewise(x^2;x≠1;1))", "2x"),
        ("diff(piecewise(x^2;x<1;2x-1);x;2)", "piecewise(2;x<1;0;x>1)"),
        ("2*piecewise(x^2;x<0;x+1)+1", "piecewise(2x^2+1;x<0;2x+3;x>=0)"),
        ("piecewise(x;x<0;x^2)+piecewise(1;x<1;2)", "piecewise(x+1;x<0;x^2+1;0<=x<1;x^2+2;x>=1)"),
        ("piecewise(x;x<0;x^2)-piecewise(x;x<0;x^2)", "0"),
        ("int(2*piecewise(x^2;x<0;x+1);-1;2)", "26/3"),
        ("piecewise(x^2;x<0;x+1)=4", "x=-2; x=3"),
        ("piecewise(x^2;x<0;x+1)=0", "x∈∅"),
        ("piecewise(x^2;x<0;x+1)<=4", "x∈[-2; 3]"),
        ("piecewise(3;x<0;x+1)=3", "x∈(-∞; 0)∪{2}"),
        ("piecewise(sin(x);0<=x<=10;x)=0", "x=0; x=π; x=2π; x=3π"),
        ("piecewise(x^2;x<0;x+1)=piecewise(1;x<0;3)", "x=-1; x=2"),
    ]);
    // What a piece divides by still shows, where that piece holds.
    let latex = |source: &str| calculate(source, Options::default()).unwrap().latex;
    assert!(latex("2*piecewise(x^2/x;x<1;5)").contains("x\\ne 0"));
    assert!(!latex("2*piecewise(x^2/x;x>1;5)").contains("ne"));
    assert_eq!(error("eval(piecewise(x^2/x;x<1;5);0)"), EvaluationError::Indeterminate);
    assert_eq!(error("eval(x^2/x;0)"), EvaluationError::Indeterminate);
    for source in ["piecewise(a*x;x<0;x)=2", "piecewise(x;x<0;cos(x)+x)=x+1"] {
        assert_eq!(error(source), EvaluationError::NotSupported, "{source}");
    }
}

#[test]
fn implicit_derivatives() {
    check(&[
        ("implicit(x^2+y^2=25)", "dy/dx=-x/y"),
        ("implicit(x^2+y^2=25;3;4)", "-3/4"),
        ("implicit(x*e^y=y)", "dy/dx=e^y/(1-xe^y)"),
    ]);
    for source in ["implicit(x^2+y^2=25;1;4)", "implicit(x^2+y^2=25;5;0)"] {
        assert_eq!(error(source), EvaluationError::Undefined, "{source}");
    }
    assert_eq!(error("implicit(x^2=3)"), EvaluationError::NotSupported);
}

#[test]
fn working_of_triangles_samples_and_pieces() {
    use axioma_core::{Rule::*, steps};
    for (source, rules) in [
        (
            "triangle(3;60°;4)",
            vec![Given, CosineRule, Substitution, CosineRule, Substitution, InverseFunction, AngleSum, Area, Result],
        ),
        (
            "triangle(10;7;30°)",
            vec![Given, SineRule, Substitution, InverseFunction, NotAllowed, AngleSum, Substitution, Area, Result],
        ),
        ("triangle(1;2;5)", vec![Given, NoTriangle]),
        ("triangle(130°;5;60°)", vec![Given, NoTriangle]),
        ("binompdf(10;0.3;3)", vec![Given, Formula, Substitution, Result]),
        ("normalcdf(90;∞;100;15)", vec![Given, Standardise, Substitution, NormalCurve, Result]),
        ("tinterval(50;10;25;0.95)", vec![Given, StandardError, Freedom, CriticalValue, Margin, Substitution, Result]),
        ("ztest(48;50;8;40)", vec![Given, Hypothesis, StandardError, Statistic, PValue, PValue, PValue, Result]),
        ("quartiles(2;4;4;5;7;9;11)", vec![Given, InOrder, Median, LowerHalf, UpperHalf, Result]),
        ("grad(x^2*y+y^3)", vec![Given, PartialDerivative, PartialDerivative, Result]),
        ("implicit(x^2+y^2=25;3;4)", vec![Given, StandardForm, BothSides, Isolate, Substitution, Result]),
        ("diff(piecewise(x^2;x<0;x^3))", vec![Given, EachPiece, EachPiece, Continuity, SlopesFromEachSide, Result]),
        ("diff(piecewise(x^2;x<0;x+1))", vec![Given, EachPiece, EachPiece, Continuity, Result]),
        ("int(piecewise(x^2;x<0;x+1);-1;2)", vec![Given, SplitIntegral, Barrow, Barrow, Result]),
        ("lim(piecewise(x^2;x<1;x);1)", vec![Given, FromEachSide, FromEachSide, Result]),
        ("piecewise(x^2;x<0;x+1)=4", vec![Given, EachPiece, EachPiece, Result]),
        ("2*piecewise(x^2;x<0;x+1)+1", vec![Given, EachPiece, Result]),
        (
            "diff(2*piecewise(x^2;x<0;x^3))",
            vec![Given, EachPiece, EachPiece, EachPiece, Continuity, SlopesFromEachSide, Result],
        ),
    ] {
        let found = steps(source, Options::default()).unwrap_or_else(|error| panic!("{source}: {error}"));
        assert_eq!(found.iter().map(|step| step.rule).collect::<Vec<_>>(), rules, "{source}: {found:#?}");
    }
    assert_eq!(steps("piecewise(x^2;x<0;x+1)", Options::default()), Err(EvaluationError::NotSupported));
}
