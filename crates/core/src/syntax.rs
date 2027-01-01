// SPDX-License-Identifier: GPL-3.0-only
//! Input as written: calculator text and a LaTeX subset become a tree that
//! keeps the user's notation, so the preview shows what was typed.

use crate::{EvaluationError, SyntaxIssue};

const MAX_NODES: usize = 256;
const MAX_DEPTH: usize = 48;

type Result<T> = std::result::Result<T, EvaluationError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Constant {
    Pi,
    E,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Sin,
    Cos,
    Tan,
    Ln,
    Exp,
    Sqrt,
    Abs,
    Arcsin,
    Arccos,
    Arctan,
    Sinh,
    Cosh,
    Tanh,
    Cot,
    Sec,
    Csc,
    Arccot,
    Arcsec,
    Arccsc,
    Arsinh,
    Arcosh,
    Artanh,
    Coth,
    Sech,
    Csch,
    Arcoth,
    Arsech,
    Arcsch,
    Floor,
    Ceil,
    Round,
    Sign,
}

/// Operations on whole expressions, written as `name(argument;…)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Derivative,
    Integral,
    Limit,
    Sum,
    Product,
    Factor,
    Expand,
    /// Partial fractions.
    Apart,
    /// A single fraction.
    Together,
    /// Completes the square.
    Complete,
    SplitLogarithms,
    JoinLogarithms,
    /// sin(x + y) with the sines and cosines of x and y.
    OpenAngles,
    /// Products of sines and cosines as a sum.
    JoinWaves,
    /// A sum of two sines or cosines as a product.
    ProductOfWaves,
    Solve,
    Gcd,
    Lcm,
    Mod,
    Binomial,
    Permutations,
    Min,
    Max,
    IsPrime,
    NextPrime,
    PreviousPrime,
    Divisors,
    Totient,
    Inverse,
    PowerModulo,
    Congruences,
    Continued,
    Convergents,
    Taylor,
    Tangent,
    Determinant,
    Trace,
    Rank,
    Reduced,
    Eigenvalues,
    Dot,
    Cross,
    Norm,
    CharacteristicPolynomial,
    NullSpace,
    Diagonalize,
    /// PA = LU, A = QR and A = PJP⁻¹.
    Triangular,
    Orthogonal,
    Jordan,
    /// Γ(x), which is (x − 1)! for whole numbers.
    Gamma,
    /// dy/dx of the curve that an equation in x and y draws.
    Implicit,
    /// The partial derivatives, as a column.
    Gradient,
    /// Of y = f(x), or of the path (x(t); y(t)).
    ArcLength,
    /// The terms from one value of the letter to another.
    Sequence,
    /// A path (x(t); y(t)) to draw.
    Path,
    Conjugate,
    RealPart,
    ImaginaryPart,
    Argument,
    Polar,
    /// An angle in degrees, minutes and seconds.
    Sexagesimal,
    ComplexSolve,
    Conic,
    /// The rest of a triangle from three of its parts.
    Triangle,
    /// Of exactly k successes, or of at most k when `true`.
    BinomialChance(bool),
    NormalArea,
    /// The value with a given area of the normal curve to its left.
    NormalPoint,
    Quartiles,
    Piecewise,
    ValueAt,
    StudentArea,
    StudentPoint,
    ZInterval,
    TInterval,
    ProportionInterval,
    ZTest,
    TTest,
    ProportionTest,
    Mean,
    Median,
    Mode,
    /// Of a sample, or of a whole population when `true`.
    Variance(bool),
    Deviation(bool),
    Regression(Model),
    DifferentialSolve,
}

/// The curve that a regression fits to its points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Linear,
    Quadratic,
    Cubic,
    Exponential,
    Logarithmic,
    Power,
    /// a·sin(bx + c) + d
    Sinusoidal,
    /// c/(1 + a·e^(−bx))
    Logistic,
}

/// More data than the nodes of an input allow.
const MAX_DATA: usize = 256;

impl Operation {
    fn takes_matrix(self) -> bool {
        use Operation::*;
        matches!(self, Determinant | Trace | Rank | Reduced | Eigenvalues | Dot | Cross | Norm)
            || matches!(self, CharacteristicPolynomial | NullSpace | Diagonalize | Triangular | Orthogonal | Jordan)
            || self.takes_data()
    }

    /// Whether it writes an expression in another way.
    pub fn rewrites(self) -> bool {
        use Operation::*;
        matches!(self, Factor | Expand | Apart | Together | Complete | SplitLogarithms | JoinLogarithms)
            || matches!(self, OpenAngles | JoinWaves | ProductOfWaves)
    }

    /// Whether it works on a list of numbers.
    pub fn takes_data(self) -> bool {
        use Operation::{Deviation, Mean, Median, Mode, Quartiles, Regression, Variance};
        matches!(self, Mean | Median | Mode | Quartiles | Variance(_) | Deviation(_) | Regression(_))
    }

    /// Whether an argument may be an equation.
    fn takes_relation(self) -> bool {
        use Operation::{ComplexSolve, Conic, DifferentialSolve, Solve};
        matches!(self, Solve | ComplexSolve | Conic | DifferentialSolve | Operation::Piecewise | Operation::Implicit)
    }

    /// The fewest and most arguments, without the optional variable.
    fn arity(self) -> (usize, usize) {
        match self {
            Operation::Derivative => (1, 2),
            Operation::Integral => (1, 3),
            Operation::Limit => (2, 2),
            Operation::Sum | Operation::Product => (3, 3),
            Operation::Factor | Operation::Expand | Operation::Solve => (1, 1),
            Operation::Apart | Operation::Together | Operation::Complete => (1, 1),
            Operation::SplitLogarithms | Operation::JoinLogarithms => (1, 1),
            Operation::OpenAngles | Operation::JoinWaves | Operation::ProductOfWaves => (1, 1),
            Operation::Mod | Operation::Binomial | Operation::Permutations => (2, 2),
            Operation::Gcd | Operation::Lcm | Operation::Min | Operation::Max => (2, 32),
            Operation::IsPrime | Operation::NextPrime | Operation::PreviousPrime => (1, 1),
            Operation::Divisors | Operation::Totient => (1, 1),
            Operation::Inverse | Operation::Tangent => (2, 2),
            Operation::PowerModulo | Operation::Taylor => (3, 3),
            Operation::Congruences => (2, 32),
            Operation::Continued | Operation::Convergents => (1, 2),
            Operation::Determinant | Operation::Trace | Operation::Rank => (1, 1),
            Operation::Reduced | Operation::Eigenvalues | Operation::Norm => (1, 1),
            Operation::CharacteristicPolynomial | Operation::NullSpace | Operation::Diagonalize => (1, 1),
            Operation::Triangular | Operation::Orthogonal | Operation::Jordan | Operation::Gamma => (1, 1),
            Operation::Dot | Operation::Cross => (2, 2),
            Operation::Implicit | Operation::Gradient => (1, 3),
            Operation::ArcLength => (3, 4),
            Operation::Sequence => (3, 3),
            Operation::Path => (2, 4),
            Operation::Conjugate | Operation::RealPart | Operation::ImaginaryPart => (1, 1),
            Operation::Argument | Operation::Polar | Operation::ComplexSolve | Operation::Conic => (1, 1),
            Operation::Sexagesimal => (1, 1),
            Operation::Triangle | Operation::BinomialChance(_) => (3, 3),
            Operation::NormalArea => (2, 4),
            Operation::NormalPoint => (1, 3),
            Operation::Quartiles => (1, MAX_DATA),
            Operation::Piecewise => (2, 16),
            Operation::ValueAt => (2, 2),
            Operation::StudentPoint => (2, 2),
            Operation::StudentArea | Operation::ProportionInterval | Operation::ProportionTest => (3, 3),
            Operation::ZInterval | Operation::TInterval | Operation::ZTest | Operation::TTest => (4, 4),
            Operation::DifferentialSolve => (1, 4),
            Operation::Mean | Operation::Median | Operation::Mode => (1, MAX_DATA),
            Operation::Variance(_) | Operation::Deviation(_) | Operation::Regression(_) => (1, MAX_DATA),
        }
    }

    pub fn binds_variable(self) -> bool {
        matches!(
            self,
            Operation::Derivative
                | Operation::Integral
                | Operation::Limit
                | Operation::Sum
                | Operation::Product
                | Operation::Solve
                | Operation::Taylor
                | Operation::Tangent
                | Operation::ComplexSolve
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Operation::Derivative => "diff",
            Operation::Integral => "int",
            Operation::Limit => "lim",
            Operation::Sum => "sum",
            Operation::Product => "prod",
            Operation::Factor => "factor",
            Operation::Expand => "expand",
            Operation::Apart => "apart",
            Operation::Together => "together",
            Operation::Complete => "complete",
            Operation::SplitLogarithms => "logsplit",
            Operation::JoinLogarithms => "logjoin",
            Operation::OpenAngles => "texpand",
            Operation::JoinWaves => "tcollect",
            Operation::ProductOfWaves => "tfactor",
            Operation::Solve => "solve",
            Operation::Gcd => "gcd",
            Operation::Lcm => "lcm",
            Operation::Mod => "mod",
            Operation::Binomial => "ncr",
            Operation::Permutations => "npr",
            Operation::Min => "min",
            Operation::Max => "max",
            Operation::IsPrime => "isprime",
            Operation::NextPrime => "nextprime",
            Operation::PreviousPrime => "prevprime",
            Operation::Divisors => "divisors",
            Operation::Totient => "totient",
            Operation::Inverse => "modinv",
            Operation::PowerModulo => "powmod",
            Operation::Congruences => "crt",
            Operation::Continued => "cfrac",
            Operation::Convergents => "convergents",
            Operation::Taylor => "taylor",
            Operation::Tangent => "tangent",
            Operation::Determinant => "det",
            Operation::Trace => "tr",
            Operation::Rank => "rank",
            Operation::Reduced => "rref",
            Operation::Eigenvalues => "eig",
            Operation::Dot => "dot",
            Operation::Cross => "cross",
            Operation::Norm => "norm",
            Operation::CharacteristicPolynomial => "charpoly",
            Operation::NullSpace => "nullspace",
            Operation::Diagonalize => "diag",
            Operation::Triangular => "lu",
            Operation::Orthogonal => "qr",
            Operation::Jordan => "jordan",
            Operation::Gamma => "gamma",
            Operation::Implicit => "implicit",
            Operation::Gradient => "grad",
            Operation::ArcLength => "arclength",
            Operation::Sequence => "seq",
            Operation::Path => "curve",
            Operation::Conjugate => "conj",
            Operation::RealPart => "re",
            Operation::ImaginaryPart => "im",
            Operation::Argument => "arg",
            Operation::Polar => "polar",
            Operation::Sexagesimal => "dms",
            Operation::ComplexSolve => "csolve",
            Operation::Triangle => "triangle",
            Operation::BinomialChance(false) => "binompdf",
            Operation::BinomialChance(true) => "binomcdf",
            Operation::NormalArea => "normalcdf",
            Operation::NormalPoint => "invnorm",
            Operation::Quartiles => "quartiles",
            Operation::Piecewise => "piecewise",
            Operation::ValueAt => "eval",
            Operation::StudentArea => "tcdf",
            Operation::StudentPoint => "invt",
            Operation::ZInterval => "zinterval",
            Operation::TInterval => "tinterval",
            Operation::ProportionInterval => "propinterval",
            Operation::ZTest => "ztest",
            Operation::TTest => "ttest",
            Operation::ProportionTest => "proptest",
            Operation::Conic => "conic",
            Operation::Mean => "mean",
            Operation::Median => "median",
            Operation::Mode => "mode",
            Operation::Variance(false) => "var",
            Operation::Variance(true) => "varp",
            Operation::Deviation(false) => "stdev",
            Operation::Deviation(true) => "stdevp",
            Operation::Regression(Model::Linear) => "linreg",
            Operation::Regression(Model::Quadratic) => "quadreg",
            Operation::Regression(Model::Cubic) => "cubicreg",
            Operation::Regression(Model::Exponential) => "expreg",
            Operation::Regression(Model::Logarithmic) => "logreg",
            Operation::Regression(Model::Power) => "powreg",
            Operation::Regression(Model::Sinusoidal) => "sinreg",
            Operation::Regression(Model::Logistic) => "logisticreg",
            Operation::DifferentialSolve => "dsolve",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Equal,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    NotEqual,
}

/// The direction a limit is taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Both,
    Left,
    Right,
}

/// Letters that stand for unknowns. `e` is the constant, `d` marks differentials
/// and `i` is the imaginary unit.
const VARIABLES: &str = "abcknptuvxyz";
/// Letters that are unknowns only in runs of up to two, as in `mx` or `gt`: in
/// longer ones they are more often part of a misspelt name.
const SPARSE: &str = "ghjlmqrsw";

/// y′ and y″ in a differential equation, each a letter of its own.
pub const FIRST: char = 'ẏ';
pub const SECOND: char = 'ÿ';
pub const THIRD: char = 'ỳ';
/// x′, by t, in a system with y′.
pub const ACROSS: char = 'ẋ';
/// The constants of a general solution, which no input can name.
/// They sort before every letter, so they are written first.
pub const ONE: char = '\u{1}';
pub const TWO: char = '\u{2}';
pub const THREE: char = '\u{3}';

/// Greek letters that stand for unknowns, with their LaTeX names.
const GREEK: &[(char, &str)] = &[
    ('θ', "theta"),
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ε', "epsilon"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ρ', "rho"),
    ('σ', "sigma"),
    ('τ', "tau"),
    ('φ', "phi"),
    ('ω', "omega"),
];

/// How LaTeX writes an unknown.
pub fn letter_latex(letter: char) -> String {
    match letter {
        FIRST | SECOND | THIRD | ACROSS => return letter_text(letter),
        ONE => return "C_{1}".into(),
        TWO => return "C_{2}".into(),
        THREE => return "C_{3}".into(),
        _ => {}
    }
    match GREEK.iter().find(|(greek, _)| *greek == letter) {
        Some((_, name)) => format!("\\{name}"),
        None => letter.to_string(),
    }
}

pub fn letter_text(letter: char) -> String {
    match letter {
        FIRST => "y'".into(),
        ACROSS => "x'".into(),
        SECOND => "y''".into(),
        THIRD => "y'''".into(),
        ONE => "C₁".into(),
        TWO => "C₂".into(),
        THREE => "C₃".into(),
        _ => letter.to_string(),
    }
}

/// Greek letters written into LaTeX as they are, as commands.
pub fn commands(latex: &str) -> String {
    let mut out = String::with_capacity(latex.len());
    for c in latex.chars() {
        out.push_str(&letter_latex(c));
        if !c.is_ascii() && letter_latex(c).starts_with('\\') {
            out.push(' ');
        }
    }
    out
}

/// Whether a command shows as one letter.
pub fn names_letter(command: &str) -> bool {
    GREEK.iter().any(|(_, name)| *name == command)
}

impl Function {
    /// What `sin⁻¹` means: the inverse function, not 1/sin.
    fn inverse(self) -> Option<Function> {
        match self {
            Function::Sin => Some(Function::Arcsin),
            Function::Cos => Some(Function::Arccos),
            Function::Tan => Some(Function::Arctan),
            Function::Cot => Some(Function::Arccot),
            Function::Sec => Some(Function::Arcsec),
            Function::Csc => Some(Function::Arccsc),
            Function::Sinh => Some(Function::Arsinh),
            Function::Cosh => Some(Function::Arcosh),
            Function::Tanh => Some(Function::Artanh),
            Function::Coth => Some(Function::Arcoth),
            Function::Sech => Some(Function::Arsech),
            Function::Csch => Some(Function::Arcsch),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bracket {
    Round,
    Square,
    Brace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Times,
    Dot,
    Implicit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quotient {
    Slash,
    Obelus,
    /// The colon of a ratio, as in 2:3 = 4:x.
    Colon,
    Fraction,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Number {
    pub integer: String,
    pub fraction: String,
    pub comma: bool,
    pub point: bool,
    pub exponent: Option<i64>,
}

impl Number {
    fn integer(digits: &str) -> Number {
        Number { integer: digits.into(), fraction: String::new(), comma: false, point: false, exponent: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Number(Number),
    Constant(Constant),
    Variable(char),
    Imaginary,
    Infinity,
    /// An angle in degrees whatever the unit in use.
    Degrees(Box<Node>),
    /// 17°34'23".
    Sexagesimal {
        degrees: Number,
        minutes: Option<Number>,
        seconds: Option<Number>,
    },
    Call {
        operation: Operation,
        variable: Option<char>,
        side: Side,
        arguments: Vec<Node>,
    },
    Compare(Box<Node>, Relation, Box<Node>),
    /// `1 < x < 3`: every relation holds with its neighbours.
    Chain(Box<Node>, Vec<(Relation, Node)>),
    System(Vec<Node>),
    Group(Box<Node>, Bracket),
    /// A bracket still open at the end of a draft.
    Open(Box<Node>, Bracket),
    /// An operand still to be written, in a draft.
    Hole,
    Negate(Box<Node>),
    Plus(Box<Node>),
    Add(Box<Node>, Box<Node>),
    Subtract(Box<Node>, Box<Node>),
    Multiply(Box<Node>, Box<Node>, Product),
    Divide(Box<Node>, Box<Node>, Quotient),
    Power(Box<Node>, Box<Node>),
    Percent(Box<Node>),
    Factorial(Box<Node>),
    /// `n!!`, the product n(n − 2)(n − 4)…, as usual; `(n!)!` needs brackets.
    DoubleFactorial(Box<Node>),
    Apply(Function, Box<Node>),
    Log {
        base: Option<Box<Node>>,
        argument: Box<Node>,
    },
    Root {
        index: Box<Node>,
        radicand: Box<Node>,
    },
    /// The entries row by row.
    Matrix {
        rows: usize,
        cells: Vec<Node>,
    },
    Transpose(Box<Node>),
}

impl Node {
    pub fn children(&self) -> Vec<&Node> {
        match self {
            Node::Number(_) | Node::Constant(_) | Node::Variable(_) | Node::Imaginary => Vec::new(),
            Node::Infinity | Node::Hole | Node::Sexagesimal { .. } => Vec::new(),
            Node::Degrees(a)
            | Node::Group(a, _)
            | Node::Open(a, _)
            | Node::Negate(a)
            | Node::Plus(a)
            | Node::Percent(a)
            | Node::Factorial(a)
            | Node::DoubleFactorial(a)
            | Node::Transpose(a)
            | Node::Apply(_, a) => vec![a],
            Node::Add(a, b)
            | Node::Subtract(a, b)
            | Node::Multiply(a, b, _)
            | Node::Divide(a, b, _)
            | Node::Power(a, b)
            | Node::Compare(a, _, b) => vec![a, b],
            Node::Log { base, argument } => base.iter().chain([argument]).map(|n| &**n).collect(),
            Node::Root { index, radicand } => vec![index, radicand],
            Node::Call { arguments: items, .. } | Node::System(items) | Node::Matrix { cells: items, .. } => {
                items.iter().collect()
            }
            Node::Chain(first, rest) => std::iter::once(&**first).chain(rest.iter().map(|(_, node)| node)).collect(),
        }
    }

    /// The letters used, in alphabetical order.
    pub fn variables(&self) -> Vec<char> {
        let mut found = Vec::new();
        let mut pending = vec![self];
        while let Some(node) = pending.pop() {
            if let Node::Variable(name) = node {
                found.push(*name);
            }
            pending.extend(node.children());
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The letters that stand for something still to be given: the n of a sum
    /// and the x of an area or a limit are not among them.
    /// A whole number as it would be typed inside brackets.
    pub fn whole(value: i64) -> Node {
        let number = Node::Number(Number { integer: value.unsigned_abs().to_string(), ..Number::default() });
        if value < 0 { Node::Negate(Box::new(number)) } else { number }
    }

    /// The same node with each child changed, told apart by its place.
    pub fn rebuilt(&self, change: &mut dyn FnMut(usize, &Node) -> Result<Node>) -> Result<Node> {
        let mut place = 0;
        let mut go = |node: &Node| {
            place += 1;
            change(place - 1, node)
        };
        let mut boxed = |node: &Node| go(node).map(Box::new);
        Ok(match self {
            Node::Degrees(a) => Node::Degrees(boxed(a)?),
            Node::Group(a, bracket) => Node::Group(boxed(a)?, *bracket),
            Node::Negate(a) => Node::Negate(boxed(a)?),
            Node::Plus(a) => Node::Plus(boxed(a)?),
            Node::Percent(a) => Node::Percent(boxed(a)?),
            Node::Factorial(a) => Node::Factorial(boxed(a)?),
            Node::DoubleFactorial(a) => Node::DoubleFactorial(boxed(a)?),
            Node::Transpose(a) => Node::Transpose(boxed(a)?),
            Node::Apply(function, a) => Node::Apply(*function, boxed(a)?),
            Node::Add(a, b) => Node::Add(boxed(a)?, boxed(b)?),
            Node::Subtract(a, b) => Node::Subtract(boxed(a)?, boxed(b)?),
            Node::Multiply(a, b, style) => Node::Multiply(boxed(a)?, boxed(b)?, *style),
            Node::Divide(a, b, style) => Node::Divide(boxed(a)?, boxed(b)?, *style),
            Node::Power(a, b) => Node::Power(boxed(a)?, boxed(b)?),
            Node::Compare(a, relation, b) => Node::Compare(boxed(a)?, *relation, boxed(b)?),
            Node::Chain(first, rest) => {
                let first = boxed(first)?;
                let rest = rest.iter().map(|(relation, node)| Ok((*relation, *boxed(node)?)));
                Node::Chain(first, rest.collect::<Result<_>>()?)
            }
            Node::System(items) => Node::System(items.iter().map(go).collect::<Result<_>>()?),
            Node::Matrix { rows, cells } => {
                Node::Matrix { rows: *rows, cells: cells.iter().map(go).collect::<Result<_>>()? }
            }
            Node::Log { base, argument } => {
                Node::Log { base: base.as_ref().map(|base| boxed(base)).transpose()?, argument: boxed(argument)? }
            }
            Node::Root { index, radicand } => Node::Root { index: boxed(index)?, radicand: boxed(radicand)? },
            Node::Call { operation, variable, side, arguments } => Node::Call {
                operation: *operation,
                variable: *variable,
                side: *side,
                arguments: arguments.iter().map(go).collect::<Result<_>>()?,
            },
            other => other.clone(),
        })
    }

    /// The same input with something in place of a letter that is not bound.
    pub fn with_letter(&self, name: char, value: &Node) -> Node {
        if *self == Node::Variable(name) {
            return Node::Group(Box::new(value.clone()), Bracket::Round);
        }
        // The limits of a sum are outside the reach of its letter.
        let bound = matches!(self, Node::Call { variable, .. } if *variable == Some(name));
        let changed = self.rebuilt(&mut |place, node| {
            Ok(if bound && place == 0 { node.clone() } else { node.with_letter(name, value) })
        });
        changed.expect("no change fails")
    }

    pub fn free_variables(&self) -> Vec<char> {
        let bound = match self {
            Node::Call { operation, variable, arguments, .. }
                if matches!(
                    operation,
                    Operation::Sum | Operation::Product | Operation::Limit | Operation::Sequence
                ) || *operation == Operation::Integral && arguments.len() > 1 =>
            {
                Some(variable.unwrap_or_else(|| main_variable(&arguments[0])))
            }
            _ => None,
        };
        let mut found = match self {
            Node::Variable(name) => vec![*name],
            _ => Vec::new(),
        };
        for (index, child) in self.children().into_iter().enumerate() {
            found.extend(child.free_variables().into_iter().filter(|name| index > 0 || Some(*name) != bound));
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The node inside any brackets.
    pub fn ungrouped(&self) -> &Node {
        match self {
            Node::Group(inner, _) => inner.ungrouped(),
            _ => self,
        }
    }

    /// A literal number, possibly signed or in brackets.
    pub fn is_number_literal(&self) -> bool {
        match self {
            Node::Number(_) => true,
            Node::Group(inner, _) | Node::Negate(inner) | Node::Plus(inner) => inner.is_number_literal(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(Number),
    Constant(Constant),
    Variable(char),
    Imaginary,
    Infinity,
    Degree,
    /// The `34'` and `23"` of 17°34'23".
    Minutes(Number),
    Seconds(Number),
    Function(Function),
    Operation(Operation),
    Relation(Relation),
    /// The `d` of a derivative or an integral.
    Differential,
    /// `→` or `\to`, inside a limit.
    Arrow,
    /// `⌊` and `⌈`, and the matching closing marks.
    OpenStep(Function),
    CloseStep(Function),
    Binomial,
    Log,
    Root,
    Sqrt,
    /// `∛` or `∜`, with its index.
    RadicalSign(u32),
    Fraction,
    Over,
    Plus,
    Minus,
    Times(Product),
    Divide(Quotient),
    Caret,
    Percent,
    Bang,
    DoubleBang,
    /// An absolute-value bar; whether it opens or closes depends on position.
    Bar,
    Underscore,
    Semicolon,
    /// `&` between the entries of a matrix.
    Cell,
    /// A matrix, or its determinant when it stands between bars.
    OpenMatrix {
        bars: bool,
    },
    CloseMatrix,
    /// The T of a transpose.
    Transpose,
    Open(Bracket),
    Close(Bracket),
    End,
}

#[derive(Clone, Debug)]
struct Lexeme {
    token: Token,
    position: usize,
    /// Plain function names need parentheses; LaTeX commands do not.
    command: bool,
}

static NAMES: [(&str, Token); 157] = [
    ("sin", Token::Function(Function::Sin)),
    ("cos", Token::Function(Function::Cos)),
    ("tan", Token::Function(Function::Tan)),
    ("cot", Token::Function(Function::Cot)),
    ("sec", Token::Function(Function::Sec)),
    ("csc", Token::Function(Function::Csc)),
    ("arcsin", Token::Function(Function::Arcsin)),
    ("arccos", Token::Function(Function::Arccos)),
    ("arctan", Token::Function(Function::Arctan)),
    ("arccot", Token::Function(Function::Arccot)),
    ("arcsec", Token::Function(Function::Arcsec)),
    ("arccsc", Token::Function(Function::Arccsc)),
    ("asin", Token::Function(Function::Arcsin)),
    ("acos", Token::Function(Function::Arccos)),
    ("atan", Token::Function(Function::Arctan)),
    ("acot", Token::Function(Function::Arccot)),
    ("asec", Token::Function(Function::Arcsec)),
    ("acsc", Token::Function(Function::Arccsc)),
    ("sinh", Token::Function(Function::Sinh)),
    ("cosh", Token::Function(Function::Cosh)),
    ("tanh", Token::Function(Function::Tanh)),
    ("arcsinh", Token::Function(Function::Arsinh)),
    ("arccosh", Token::Function(Function::Arcosh)),
    ("arctanh", Token::Function(Function::Artanh)),
    ("arsinh", Token::Function(Function::Arsinh)),
    ("arcosh", Token::Function(Function::Arcosh)),
    ("artanh", Token::Function(Function::Artanh)),
    ("asinh", Token::Function(Function::Arsinh)),
    ("acosh", Token::Function(Function::Arcosh)),
    ("atanh", Token::Function(Function::Artanh)),
    ("coth", Token::Function(Function::Coth)),
    ("sech", Token::Function(Function::Sech)),
    ("csch", Token::Function(Function::Csch)),
    ("arccoth", Token::Function(Function::Arcoth)),
    ("arcsech", Token::Function(Function::Arsech)),
    ("arccsch", Token::Function(Function::Arcsch)),
    ("arcoth", Token::Function(Function::Arcoth)),
    ("arsech", Token::Function(Function::Arsech)),
    ("arcsch", Token::Function(Function::Arcsch)),
    ("acoth", Token::Function(Function::Arcoth)),
    ("asech", Token::Function(Function::Arsech)),
    ("acsch", Token::Function(Function::Arcsch)),
    ("sqrt", Token::Function(Function::Sqrt)),
    ("abs", Token::Function(Function::Abs)),
    ("exp", Token::Function(Function::Exp)),
    ("ln", Token::Function(Function::Ln)),
    ("floor", Token::Function(Function::Floor)),
    ("ceil", Token::Function(Function::Ceil)),
    ("round", Token::Function(Function::Round)),
    ("sign", Token::Function(Function::Sign)),
    ("sgn", Token::Function(Function::Sign)),
    ("diff", Token::Operation(Operation::Derivative)),
    ("int", Token::Operation(Operation::Integral)),
    ("lim", Token::Operation(Operation::Limit)),
    ("sum", Token::Operation(Operation::Sum)),
    ("prod", Token::Operation(Operation::Product)),
    ("factor", Token::Operation(Operation::Factor)),
    ("expand", Token::Operation(Operation::Expand)),
    ("apart", Token::Operation(Operation::Apart)),
    ("together", Token::Operation(Operation::Together)),
    ("complete", Token::Operation(Operation::Complete)),
    ("logsplit", Token::Operation(Operation::SplitLogarithms)),
    ("logjoin", Token::Operation(Operation::JoinLogarithms)),
    ("texpand", Token::Operation(Operation::OpenAngles)),
    ("tcollect", Token::Operation(Operation::JoinWaves)),
    ("tfactor", Token::Operation(Operation::ProductOfWaves)),
    ("solve", Token::Operation(Operation::Solve)),
    ("gcd", Token::Operation(Operation::Gcd)),
    ("lcm", Token::Operation(Operation::Lcm)),
    ("mod", Token::Operation(Operation::Mod)),
    ("ncr", Token::Operation(Operation::Binomial)),
    ("npr", Token::Operation(Operation::Permutations)),
    ("min", Token::Operation(Operation::Min)),
    ("max", Token::Operation(Operation::Max)),
    ("isprime", Token::Operation(Operation::IsPrime)),
    ("nextprime", Token::Operation(Operation::NextPrime)),
    ("prevprime", Token::Operation(Operation::PreviousPrime)),
    ("divisors", Token::Operation(Operation::Divisors)),
    ("totient", Token::Operation(Operation::Totient)),
    ("modinv", Token::Operation(Operation::Inverse)),
    ("powmod", Token::Operation(Operation::PowerModulo)),
    ("crt", Token::Operation(Operation::Congruences)),
    ("cfrac", Token::Operation(Operation::Continued)),
    ("convergents", Token::Operation(Operation::Convergents)),
    ("taylor", Token::Operation(Operation::Taylor)),
    ("tangent", Token::Operation(Operation::Tangent)),
    ("det", Token::Operation(Operation::Determinant)),
    ("tr", Token::Operation(Operation::Trace)),
    ("rank", Token::Operation(Operation::Rank)),
    ("rref", Token::Operation(Operation::Reduced)),
    ("eig", Token::Operation(Operation::Eigenvalues)),
    ("dot", Token::Operation(Operation::Dot)),
    ("cross", Token::Operation(Operation::Cross)),
    ("norm", Token::Operation(Operation::Norm)),
    ("charpoly", Token::Operation(Operation::CharacteristicPolynomial)),
    ("nullspace", Token::Operation(Operation::NullSpace)),
    ("diag", Token::Operation(Operation::Diagonalize)),
    ("lu", Token::Operation(Operation::Triangular)),
    ("qr", Token::Operation(Operation::Orthogonal)),
    ("jordan", Token::Operation(Operation::Jordan)),
    ("gamma", Token::Operation(Operation::Gamma)),
    ("implicit", Token::Operation(Operation::Implicit)),
    ("grad", Token::Operation(Operation::Gradient)),
    ("arclength", Token::Operation(Operation::ArcLength)),
    ("seq", Token::Operation(Operation::Sequence)),
    ("curve", Token::Operation(Operation::Path)),
    ("trace", Token::Operation(Operation::Trace)),
    ("conj", Token::Operation(Operation::Conjugate)),
    ("re", Token::Operation(Operation::RealPart)),
    ("im", Token::Operation(Operation::ImaginaryPart)),
    ("arg", Token::Operation(Operation::Argument)),
    ("polar", Token::Operation(Operation::Polar)),
    ("dms", Token::Operation(Operation::Sexagesimal)),
    ("csolve", Token::Operation(Operation::ComplexSolve)),
    ("croots", Token::Operation(Operation::ComplexSolve)),
    ("conic", Token::Operation(Operation::Conic)),
    ("triangle", Token::Operation(Operation::Triangle)),
    ("triangulo", Token::Operation(Operation::Triangle)),
    ("binompdf", Token::Operation(Operation::BinomialChance(false))),
    ("binomcdf", Token::Operation(Operation::BinomialChance(true))),
    ("normalcdf", Token::Operation(Operation::NormalArea)),
    ("invnorm", Token::Operation(Operation::NormalPoint)),
    ("quartiles", Token::Operation(Operation::Quartiles)),
    ("cuartiles", Token::Operation(Operation::Quartiles)),
    ("piecewise", Token::Operation(Operation::Piecewise)),
    ("trozos", Token::Operation(Operation::Piecewise)),
    ("eval", Token::Operation(Operation::ValueAt)),
    ("evaluar", Token::Operation(Operation::ValueAt)),
    ("tcdf", Token::Operation(Operation::StudentArea)),
    ("invt", Token::Operation(Operation::StudentPoint)),
    ("zinterval", Token::Operation(Operation::ZInterval)),
    ("tinterval", Token::Operation(Operation::TInterval)),
    ("propinterval", Token::Operation(Operation::ProportionInterval)),
    ("ztest", Token::Operation(Operation::ZTest)),
    ("ttest", Token::Operation(Operation::TTest)),
    ("proptest", Token::Operation(Operation::ProportionTest)),
    ("mean", Token::Operation(Operation::Mean)),
    ("median", Token::Operation(Operation::Median)),
    ("mode", Token::Operation(Operation::Mode)),
    ("var", Token::Operation(Operation::Variance(false))),
    ("varp", Token::Operation(Operation::Variance(true))),
    ("stdev", Token::Operation(Operation::Deviation(false))),
    ("stdevp", Token::Operation(Operation::Deviation(true))),
    ("linreg", Token::Operation(Operation::Regression(Model::Linear))),
    ("quadreg", Token::Operation(Operation::Regression(Model::Quadratic))),
    ("cubicreg", Token::Operation(Operation::Regression(Model::Cubic))),
    ("expreg", Token::Operation(Operation::Regression(Model::Exponential))),
    ("logreg", Token::Operation(Operation::Regression(Model::Logarithmic))),
    ("powreg", Token::Operation(Operation::Regression(Model::Power))),
    ("sinreg", Token::Operation(Operation::Regression(Model::Sinusoidal))),
    ("logisticreg", Token::Operation(Operation::Regression(Model::Logistic))),
    ("dsolve", Token::Operation(Operation::DifferentialSolve)),
    ("root", Token::Root),
    ("log", Token::Log),
    ("pi", Token::Constant(Constant::Pi)),
    ("inf", Token::Infinity),
    ("e", Token::Constant(Constant::E)),
];

/// The digits from `i`, with the `\,` that LaTeX puts between groups of three.
fn grouped_digits(chars: &[char], i: &mut usize, digits: &mut String) {
    let digit = |at: usize| chars.get(at).is_some_and(char::is_ascii_digit);
    loop {
        while digit(*i) {
            digits.push(chars[*i]);
            *i += 1;
        }
        let group = chars[*i..].starts_with(&['\\', ',']) && (*i + 2..*i + 5).all(digit) && !digit(*i + 5);
        if digits.is_empty() || !group {
            return;
        }
        *i += 2;
    }
}

/// Whether the rows of `cases` are values with their conditions, `x^2 & x<0`,
/// and not the equations of a system, which `&` only aligns: `x &= 3`.
fn is_piecewise(chars: &[char]) -> bool {
    let text: String = chars.iter().collect();
    let body = text.split("\\end{cases}").next().unwrap_or_default();
    let relates = |cell: &str| {
        let compares = |c| matches!(c, '=' | '<' | '>' | '≤' | '≥' | '≠');
        let commands = ["\\le", "\\ge", "\\lt", "\\gt", "\\ne"];
        let at = commands.iter().filter_map(|name| cell.replace("\\left", "").find(name));
        cell.find(compares).into_iter().chain(at).min()
    };
    body.split("\\\\").any(|row| {
        row.split_once('&').is_some_and(|(value, condition)| {
            relates(value).is_none() && !value.trim().is_empty() && relates(condition.trim()).is_some_and(|at| at > 0)
        })
    })
}

/// The rows of a pasted `cases` as `piecewise(…)`, and how many characters they
/// took. Words such as "if" and "otherwise" are left out.
fn piecewise_call(chars: &[char]) -> Option<(String, usize)> {
    const END: &str = "\\end{cases}";
    let text: String = chars.iter().collect();
    let body = &text[..text.find(END)?];
    let mut parts = Vec::new();
    for row in body.split("\\\\").filter(|row| !row.trim().is_empty()) {
        let (value, condition) = row.split_once('&').unwrap_or((row, ""));
        parts.push(value.trim().trim_end_matches(',').to_owned());
        let condition = without_words(condition)?;
        if !condition.is_empty() {
            parts.push(condition);
        }
    }
    Some((format!("piecewise({})", parts.join(";")), body.chars().count() + END.len()))
}

fn without_words(cell: &str) -> Option<String> {
    let mut left = cell.to_owned();
    for command in ["\\text{", "\\mbox{", "\\textrm{"] {
        while let Some(at) = left.find(command) {
            let end = at + left[at..].find('}')?;
            left.replace_range(at..=end, " ");
        }
    }
    Some(left.trim().trim_end_matches([',', '.']).trim().to_owned())
}

/// A function given in pieces, to show it as written although it has no answer.
pub fn pieces(source: &str) -> Option<String> {
    let body = source.trim().strip_prefix("\\begin{cases}")?;
    let body = body.split("\\end{cases}").next()?.trim().trim_end_matches("\\\\");
    let cell = |cell: &str| parse_draft(cell).map(|node| to_latex(&node)).ok();
    let row = |row: &str| Some(row.split('&').map(cell).collect::<Option<Vec<_>>>()?.join(" & "));
    let rows: Option<Vec<_>> = body.split("\\\\").map(row).collect();
    Some(format!("\\begin{{cases}}{}\\end{{cases}}", rows?.join("\\\\")))
}

/// r in `rcos t`: a letter right before a function.
fn scales_a_function(rest: &str, bound: &[char]) -> bool {
    let mut letters = rest.chars();
    letters.next().is_some_and(|first| SPARSE.contains(first))
        && matches!(leading_name(letters.as_str(), false, bound), Some((_, Token::Function(_))))
}

fn superscript(c: char) -> Option<char> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|s| s == c).and_then(|n| char::from_digit(n as u32, 10))
}

/// The longest name that a run of letters starts with. A bound r keeps `tr` and `re` products,
/// and `lu` and `qr` are products unless a bracket follows.
fn leading_name(run: &str, called: bool, bound: &[char]) -> Option<&'static (&'static str, Token)> {
    let fits = |name: &str| {
        run.starts_with(name)
            && !(matches!(name, "tr" | "re") && bound.contains(&'r'))
            && (!matches!(name, "lu" | "qr") || called && run == name)
    };
    NAMES.iter().filter(|(name, _)| fits(name)).max_by_key(|(name, _)| name.len())
}

/// Whether a run of letters splits completely into names and unknowns, so that
/// a misspelt name is reported instead of becoming a product of letters.
fn known_letters(run: &str, short: bool, called: bool, bound: &[char]) -> bool {
    let mut rest = run;
    while let Some(first) = rest.chars().next() {
        let name = leading_name(rest, called, bound).map(|(name, _)| name.len());
        let differential = first == 'd' && (rest.len() <= 2 || !called);
        rest = match name {
            Some(length) => &rest[length..],
            None if VARIABLES.contains(first) || first == 'i' || bound.contains(&first) || differential => &rest[1..],
            None if SPARSE.contains(first) && (short || scales_a_function(rest, bound)) => &rest[1..],
            None => return false,
        };
    }
    true
}

/// Letters that a sum, product or limit names, as `i` in `\sum_{i=1}`: they are
/// unknowns there even if they are not elsewhere.
fn bound_letters(chars: &[char]) -> Vec<char> {
    let mut found = Vec::new();
    for start in (0..chars.len()).filter(|i| chars[*i] == '_') {
        let mut rest = chars[start + 1..].iter().copied().filter(|c| !c.is_whitespace() && *c != '{');
        let (Some(letter), Some(mark)) = (rest.next(), rest.next()) else { continue };
        if letter.is_ascii_lowercase() && !matches!(letter, 'd' | 'e') && matches!(mark, '=' | '\\' | '→') {
            found.push(letter);
        }
    }
    found
}

/// The text of a `{…}` group without groups inside, and where it ends.
fn plain_group(chars: &[char], start: usize) -> Option<(String, usize)> {
    let open = start + chars[start..].iter().take_while(|c| c.is_whitespace()).count();
    if chars.get(open) != Some(&'{') {
        return None;
    }
    let length =
        chars[open + 1..].iter().position(|c| matches!(c, '{' | '}')).filter(|n| chars[open + 1 + n] == '}')?;
    let text: String = chars[open + 1..open + 1 + length].iter().collect();
    Some((text.trim().to_string(), open + length + 2))
}

/// The length of the alignment of an array's columns, such as `{cc|c}` or `{@{}c@{}}`.
fn column_format(rest: &[char]) -> usize {
    let mut depth = 0;
    for (at, c) in rest.iter().enumerate() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return if *c == '}' { at + 1 } else { 0 };
        }
    }
    0
}

/// The length of the `[4pt]` that LaTeX takes after `\\\\` for more room between rows.
fn row_gap(rest: &[char]) -> usize {
    let Some(end) = rest.iter().position(|c| *c == ']').filter(|_| rest[0] == '[') else { return 0 };
    let inside: String = rest[1..end].iter().collect();
    let number = inside.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    if number.len() + 2 == inside.len() && number.parse::<f64>().is_ok() { end + 1 } else { 0 }
}

/// Whether the tokens so far end in an operand, so that a comma separates.
fn ends_operand(tokens: &[Lexeme]) -> bool {
    matches!(
        tokens.last().map(|lexeme| &lexeme.token),
        Some(
            Token::Number(_)
                | Token::Constant(_)
                | Token::Variable(_)
                | Token::Imaginary
                | Token::Infinity
                | Token::Degree
                | Token::Percent
                | Token::Bang
                | Token::DoubleBang
                | Token::Bar
                | Token::CloseStep(_)
                | Token::Close(_)
                | Token::CloseMatrix
                | Token::Transpose
        )
    )
}

fn tokenize(source: &str) -> Result<Vec<Lexeme>> {
    let chars: Vec<char> = source.chars().collect();
    let bound = bound_letters(&chars);
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut matrices = 0;
    let push = |tokens: &mut Vec<Lexeme>, token, position| tokens.push(Lexeme { token, position, command: false });
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        // Inside a matrix `&` and a comma go to the next entry.
        if matrices > 0 && (c == '&' || c == ',' && ends_operand(&tokens)) {
            push(&mut tokens, Token::Cell, start);
            i += 1;
            continue;
        }
        // `$` marks a formula in a note and `&` aligns it: neither means anything here.
        if c.is_whitespace() || matches!(c, '$' | '&' | '~') {
            i += 1;
            continue;
        }
        // `\max(x, 1)`: a comma that cannot be a decimal mark separates.
        if c == ',' && ends_operand(&tokens) {
            push(&mut tokens, Token::Semicolon, start);
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || (matches!(c, '.' | ',') && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let mut number =
                Number { integer: String::new(), fraction: String::new(), comma: false, point: false, exponent: None };
            grouped_digits(&chars, &mut i, &mut number.integer);
            let spaced = chars[i..].starts_with(&['{', ',', '}']) && chars.get(i + 3).is_some_and(char::is_ascii_digit);
            let separates = chars.get(i) == Some(&',')
                && chars.get(i + 1).is_some_and(|c| c.is_whitespace() || c.is_ascii_alphabetic() || *c == '\\');
            if spaced || i < chars.len() && matches!(chars[i], '.' | ',') && !separates {
                number.point = true;
                number.comma = spaced || chars[i] == ',';
                i += if spaced { 3 } else { 1 };
                grouped_digits(&chars, &mut i, &mut number.fraction);
                // `mean(1.5, 2.5)`: after a point, a comma goes to the next number.
                let next: String = chars[i..].iter().skip(1).take_while(|c| c.is_ascii_digit()).collect();
                let separates = chars.get(i) == Some(&',')
                    && (chars.get(i + 1).is_some_and(|c| c.is_whitespace())
                        || !number.comma && chars.get(i + 1 + next.len()) == Some(&'.'));
                if i < chars.len() && matches!(chars[i], '.' | ',') && !separates {
                    return Err(EvaluationError::syntax(i, SyntaxIssue::RepeatedDecimalMark));
                }
            }
            // Only an upper-case E starts scientific notation: a lower-case e
            // is always the constant, so `2e+3` means 2·e + 3.
            if chars.get(i) == Some(&'E') {
                let mut j = i + 1;
                let negative = matches!(chars.get(j), Some('-' | '−'));
                if matches!(chars.get(j), Some('+' | '-' | '−')) {
                    j += 1;
                }
                let digits_start = j;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                if j == digits_start {
                    return Err(EvaluationError::syntax(i, SyntaxIssue::MissingExponent));
                }
                let digits: String = chars[digits_start..j].iter().collect();
                let value: i64 = digits
                    .parse()
                    .ok()
                    .filter(|value| *value <= 99_999)
                    .ok_or_else(|| EvaluationError::syntax(i, SyntaxIssue::NumberRange))?;
                number.exponent = Some(if negative { -value } else { value });
                i = j;
            }
            push(&mut tokens, Token::Number(number), start);
            continue;
        }
        if c == '\\' {
            i += 1;
            let mut name = String::new();
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                name.push(chars[i]);
                i += 1;
            }
            if name.is_empty() {
                let symbol = chars.get(i).copied();
                i += 1;
                match symbol {
                    Some('%') => push(&mut tokens, Token::Percent, start),
                    Some(',' | ';' | ':' | '!' | ' ' | '(' | ')' | '[' | ']') => {}
                    Some('\\') => {
                        push(&mut tokens, Token::Semicolon, start);
                        i += row_gap(&chars[i..]);
                    }
                    Some('{') => push(&mut tokens, Token::Open(Bracket::Brace), start),
                    Some('}') => push(&mut tokens, Token::Close(Bracket::Brace), start),
                    _ => return Err(EvaluationError::syntax(start, SyntaxIssue::IncompleteCommand)),
                }
                continue;
            }
            let token = match name.as_str() {
                "left" | "right" | "mathopen" | "mathclose" | "displaystyle" | "textstyle" | "limits" | "nolimits"
                | "quad" | "qquad" | "big" | "Big" | "bigl" | "bigr" | "Bigl" | "Bigr" => {
                    let next = i + chars[i..].iter().take_while(|c| c.is_whitespace()).count();
                    let side = matches!(name.as_str(), "left" | "right" | "bigl" | "bigr" | "Bigl" | "Bigr");
                    match chars.get(next) {
                        // A `\left.` delimiter is invisible.
                        Some('.') if side => i = next + 1,
                        Some('|') if side => {
                            let token = if name.ends_with(['t', 'l']) && name != "right" {
                                Token::OpenStep(Function::Abs)
                            } else {
                                Token::CloseStep(Function::Abs)
                            };
                            push(&mut tokens, token, start);
                            i = next + 1;
                        }
                        _ => {}
                    }
                    continue;
                }
                "begin" | "end" => {
                    let known = ["cases", "aligned", "align", "align*", "gathered"];
                    let grids = ["matrix", "pmatrix", "bmatrix", "vmatrix", "smallmatrix", "array"];
                    let group = plain_group(&chars, i)
                        .filter(|(text, _)| known.contains(&text.as_str()) || grids.contains(&text.as_str()));
                    let Some((text, end)) = group else {
                        return Err(EvaluationError::about(
                            start,
                            SyntaxIssue::UnsupportedCommand,
                            format!("\\{name}"),
                        ));
                    };
                    i = end;
                    if name == "begin" && text == "cases" && is_piecewise(&chars[i..]) {
                        let (call, used) = piecewise_call(&chars[i..]).ok_or_else(|| {
                            EvaluationError::about(start, SyntaxIssue::UnsupportedCommand, "\\begin{cases}")
                        })?;
                        let inner = tokenize(&call)?;
                        let inner = inner.into_iter().filter(|lexeme| lexeme.token != Token::End);
                        tokens.extend(inner.map(|lexeme| Lexeme { position: start, ..lexeme }));
                        i += used;
                    }
                    // The last line may end like the others.
                    if name == "end" && tokens.last().is_some_and(|last| last.token == Token::Semicolon) {
                        tokens.pop();
                    }
                    if grids.contains(&text.as_str()) {
                        let begins = name == "begin";
                        if begins && text == "array" {
                            i += column_format(&chars[i..]);
                        }
                        matrices = if begins { matrices + 1 } else { i32::max(matrices - 1, 0) };
                        let token =
                            if begins { Token::OpenMatrix { bars: text == "vmatrix" } } else { Token::CloseMatrix };
                        push(&mut tokens, token, start);
                    }
                    continue;
                }
                "mathrm" | "operatorname" | "text" | "mathit" | "rm" => {
                    let Some((text, end)) = plain_group(&chars, i) else {
                        return Err(EvaluationError::syntax(i, SyntaxIssue::MissingBraces));
                    };
                    i = end;
                    let lower = text.to_ascii_lowercase();
                    let mut letters = text.chars();
                    match (NAMES.iter().find(|(name, _)| *name == lower), letters.next(), letters.next()) {
                        (Some((_, token)), ..) => token.clone(),
                        (_, Some('d'), None) => Token::Differential,
                        (_, Some('i'), None) if !bound.contains(&'i') => Token::Imaginary,
                        (_, Some(letter), None)
                            if VARIABLES.contains(letter) || SPARSE.contains(letter) || bound.contains(&letter) =>
                        {
                            Token::Variable(letter)
                        }
                        _ => return Err(EvaluationError::about(start, SyntaxIssue::UnsupportedName, text)),
                    }
                }
                "imath" => Token::Imaginary,
                "Re" => Token::Operation(Operation::RealPart),
                "Im" => Token::Operation(Operation::ImaginaryPart),
                "arg" => Token::Operation(Operation::Argument),
                "prime" => {
                    // y^{\prime}: the caret and its brace go with the mark.
                    let braced = tokens.last().is_some_and(|last| last.token == Token::Open(Bracket::Brace));
                    if braced {
                        tokens.pop();
                    }
                    let raised = tokens.last().is_some_and(|last| last.token == Token::Caret);
                    if raised {
                        tokens.pop();
                    }
                    let mut marks = 1;
                    while chars[i..].starts_with(&['\\', 'p', 'r', 'i', 'm', 'e']) {
                        marks += 1;
                        i += 6;
                    }
                    if braced {
                        if chars.get(i) != Some(&'}') {
                            return Err(EvaluationError::about(i, SyntaxIssue::Expected, '}'));
                        }
                        i += 1;
                    }
                    if !(raised && prime(&mut tokens, marks)) {
                        return Err(EvaluationError::about(start, SyntaxIssue::UnsupportedSymbol, '′'));
                    }
                    continue;
                }
                "to" | "rightarrow" => Token::Arrow,
                "infty" => Token::Infinity,
                "det" => Token::Operation(Operation::Determinant),
                "partial" => Token::Differential,
                "top" | "intercal" => Token::Transpose,
                "circ" | "degree" => Token::Degree,
                "le" | "leq" | "leqslant" => Token::Relation(Relation::LessEqual),
                "ge" | "geq" | "geqslant" => Token::Relation(Relation::GreaterEqual),
                "ne" | "neq" => Token::Relation(Relation::NotEqual),
                "bmod" | "mod" => Token::Operation(Operation::Mod),
                "lt" => Token::Relation(Relation::Less),
                "gt" => Token::Relation(Relation::Greater),
                "int" => Token::Operation(Operation::Integral),
                "sum" => Token::Operation(Operation::Sum),
                "Gamma" => Token::Operation(Operation::Gamma),
                "prod" => Token::Operation(Operation::Product),
                "lim" => Token::Operation(Operation::Limit),
                "gcd" => Token::Operation(Operation::Gcd),
                "min" => Token::Operation(Operation::Min),
                "max" => Token::Operation(Operation::Max),
                "binom" | "dbinom" | "tbinom" => Token::Binomial,
                "lfloor" => Token::OpenStep(Function::Floor),
                "rfloor" => Token::CloseStep(Function::Floor),
                "lceil" => Token::OpenStep(Function::Ceil),
                "rceil" => Token::CloseStep(Function::Ceil),
                "cot" => Token::Function(Function::Cot),
                "sec" => Token::Function(Function::Sec),
                "csc" => Token::Function(Function::Csc),
                "cdot" | "ast" => Token::Times(Product::Dot),
                "times" => Token::Times(Product::Times),
                "div" => Token::Divide(Quotient::Obelus),
                "frac" | "dfrac" | "tfrac" => Token::Fraction,
                "sqrt" => Token::Sqrt,
                "vert" => Token::Bar,
                "lvert" => Token::OpenStep(Function::Abs),
                "rvert" => Token::CloseStep(Function::Abs),
                "pi" => Token::Constant(Constant::Pi),
                "sin" => Token::Function(Function::Sin),
                "cos" => Token::Function(Function::Cos),
                "tan" => Token::Function(Function::Tan),
                "arcsin" => Token::Function(Function::Arcsin),
                "arccos" => Token::Function(Function::Arccos),
                "arctan" => Token::Function(Function::Arctan),
                "sinh" => Token::Function(Function::Sinh),
                "cosh" => Token::Function(Function::Cosh),
                "tanh" => Token::Function(Function::Tanh),
                "coth" => Token::Function(Function::Coth),
                "sech" => Token::Function(Function::Sech),
                "csch" => Token::Function(Function::Csch),
                "ln" => Token::Function(Function::Ln),
                "exp" => Token::Function(Function::Exp),
                "log" => Token::Log,
                "approx" => return Err(EvaluationError::syntax(start, SyntaxIssue::ApproximationSign)),
                "over" => Token::Over,
                _ => match GREEK.iter().find(|(_, greek)| *greek == name.strip_prefix("var").unwrap_or(&name)) {
                    Some((letter, _)) => Token::Variable(*letter),
                    None => {
                        return Err(EvaluationError::about(
                            start,
                            SyntaxIssue::UnsupportedCommand,
                            format!("\\{name}"),
                        ));
                    }
                },
            };
            tokens.push(Lexeme { token, position: start, command: true });
            continue;
        }
        if c == 'T' && !chars.get(i + 1).is_some_and(char::is_ascii_alphabetic) {
            let mut before = tokens.iter().rev().map(|lexeme| &lexeme.token);
            let last = before.next();
            let last = if last == Some(&Token::Open(Bracket::Brace)) { before.next() } else { last };
            if last == Some(&Token::Caret) {
                push(&mut tokens, Token::Transpose, start);
                i += 1;
                continue;
            }
        }
        if c.is_ascii_alphabetic() {
            let mut end = i;
            while end < chars.len() && chars[end].is_ascii_alphabetic() {
                end += 1;
            }
            // `tg(30)` is a name that does not exist, not t·g·30, but `mgh` is a product.
            let called = matches!(chars.get(end), Some('(' | '{' | '['));
            let short = end - i == 1 || end - i <= 3 && !called;
            // Split a run of letters into known names, longest first, so that
            // `esin` reads as e·sin and `pie` as π·e.
            while i < end {
                let rest: String = chars[i..end].iter().collect::<String>().to_ascii_lowercase();
                let Some((name, token)) = leading_name(&rest, called, &bound) else {
                    let sparse = SPARSE.contains(chars[i]) && (short || scales_a_function(&rest, &bound));
                    let letter = VARIABLES.contains(chars[i]) || sparse;
                    if (letter || bound.contains(&chars[i])) && known_letters(&rest, short, called, &bound) {
                        push(&mut tokens, Token::Variable(chars[i]), i);
                        i += 1;
                        continue;
                    }
                    if chars[i] == 'i' && known_letters(&rest, short, called, &bound) {
                        push(&mut tokens, Token::Imaginary, i);
                        i += 1;
                        continue;
                    }
                    // The differential of \frac{d}{dx} or \int … dx.
                    if chars[i] == 'd' && (end - i <= 2 || known_letters(&rest, short, called, &bound)) {
                        push(&mut tokens, Token::Differential, i);
                        i += 1;
                        continue;
                    }
                    let unknown: String = chars[i..end].iter().collect();
                    return Err(EvaluationError::about(i, SyntaxIssue::UnsupportedName, unknown));
                };
                // re^{iθ} is r times e, not a real part.
                if rest == "re" && chars.get(end) == Some(&'^') {
                    push(&mut tokens, Token::Variable('r'), i);
                    i += 1;
                    continue;
                }
                if *name == "e" && chars[i] == 'E' {
                    return Err(EvaluationError::syntax(i, SyntaxIssue::UppercaseE));
                }
                push(&mut tokens, token.clone(), i);
                i += name.len();
            }
            continue;
        }
        if matches!(c, '\'' | '’' | '′' | '″' | '"' | '”') {
            let double = matches!(c, '″' | '"' | '”') || c == '\'' && chars.get(i + 1) == Some(&'\'');
            if let Some(used) = sexagesimal(&mut tokens, double) {
                i += if used && c == '\'' { 2 } else { 1 };
                continue;
            }
            if matches!(c, '"' | '”') {
                return Err(EvaluationError::about(start, SyntaxIssue::UnsupportedSymbol, c));
            }
            let marks = if c == '″' { 2 } else { 1 };
            if !prime(&mut tokens, marks) {
                return Err(EvaluationError::about(start, SyntaxIssue::UnsupportedSymbol, c));
            }
            i += 1;
            continue;
        }
        if c == '⁻' && chars.get(i + 1) == Some(&'¹') {
            push(&mut tokens, Token::Caret, start);
            push(&mut tokens, Token::Minus, start);
            push(&mut tokens, Token::Number(Number::integer("1")), start);
            i += 2;
            continue;
        }
        if let Some(digit) = superscript(c) {
            let mut digits = String::from(digit);
            while let Some(next) = chars.get(i + 1).copied().and_then(superscript) {
                digits.push(next);
                i += 1;
            }
            i += 1;
            push(&mut tokens, Token::Caret, start);
            push(&mut tokens, Token::Number(Number::integer(&digits)), start);
            continue;
        }
        let token = match c {
            '=' => Token::Relation(Relation::Equal),
            '<' | '>' if chars.get(i + 1) == Some(&'=') => {
                let relation = if c == '<' { Relation::LessEqual } else { Relation::GreaterEqual };
                push(&mut tokens, Token::Relation(relation), start);
                i += 2;
                continue;
            }
            '<' => Token::Relation(Relation::Less),
            '>' => Token::Relation(Relation::Greater),
            '≠' => Token::Relation(Relation::NotEqual),
            '≤' => Token::Relation(Relation::LessEqual),
            '≥' => Token::Relation(Relation::GreaterEqual),
            '∞' => Token::Infinity,
            '°' => Token::Degree,
            '∂' => Token::Differential,
            '→' => Token::Arrow,
            '⌊' => Token::OpenStep(Function::Floor),
            '⌋' => Token::CloseStep(Function::Floor),
            '⌈' => Token::OpenStep(Function::Ceil),
            '⌉' => Token::CloseStep(Function::Ceil),
            '∫' => Token::Operation(Operation::Integral),
            '∑' | 'Σ' => Token::Operation(Operation::Sum),
            '∏' => Token::Operation(Operation::Product),
            'Γ' => Token::Operation(Operation::Gamma),
            '+' => Token::Plus,
            '-' | '−' | '–' => Token::Minus,
            '*' | '·' | '⋅' => Token::Times(Product::Dot),
            '×' => Token::Times(Product::Times),
            '/' => Token::Divide(Quotient::Slash),
            '÷' => Token::Divide(Quotient::Obelus),
            // 2:3 :: 4:6 states a proportion.
            ':' | '∷' if c == '∷' || chars.get(i + 1) == Some(&':') => {
                push(&mut tokens, Token::Relation(Relation::Equal), start);
                i += if c == '∷' { 1 } else { 2 };
                continue;
            }
            ':' | '∶' => Token::Divide(Quotient::Colon),
            '^' => Token::Caret,
            '%' => Token::Percent,
            '!' if chars.get(i + 1) == Some(&'!') => {
                push(&mut tokens, Token::DoubleBang, start);
                i += 2;
                continue;
            }
            '!' => Token::Bang,
            '|' => Token::Bar,
            '_' => Token::Underscore,
            ';' => Token::Semicolon,
            '(' => Token::Open(Bracket::Round),
            '[' => Token::Open(Bracket::Square),
            '{' => Token::Open(Bracket::Brace),
            ')' => Token::Close(Bracket::Round),
            ']' => Token::Close(Bracket::Square),
            '}' => Token::Close(Bracket::Brace),
            'π' => Token::Constant(Constant::Pi),
            _ if GREEK.iter().any(|(greek, _)| *greek == c) => Token::Variable(c),
            '√' => Token::Sqrt,
            '∛' => Token::RadicalSign(3),
            '∜' => Token::RadicalSign(4),
            _ => return Err(EvaluationError::about(i, SyntaxIssue::UnsupportedSymbol, c)),
        };
        push(&mut tokens, token, start);
        i += 1;
    }
    push(&mut tokens, Token::End, chars.len());
    while let Some(place) = tokens.iter().position(|lexeme| lexeme.token == Token::Over) {
        as_fraction(&mut tokens, place);
    }
    leibniz_primes(&mut tokens);
    letter_d(&mut tokens, &chars);
    Ok(tokens)
}

/// Turns the number just read into the minutes or seconds of an angle, when it
/// follows its degrees. Returns whether the mark was the double one.
fn sexagesimal(tokens: &mut [Lexeme], double: bool) -> Option<bool> {
    let [before @ .., last] = tokens else { return None };
    let Token::Number(number) = &last.token else { return None };
    let mut before = before.iter().rev().map(|lexeme| &lexeme.token);
    let mut previous = before.next();
    // 17^{\circ}34'
    if previous == Some(&Token::Close(Bracket::Brace)) {
        previous = before.next();
    }
    let follows = match previous {
        Some(Token::Degree) => true,
        Some(Token::Minutes(_)) => double,
        _ => false,
    };
    if !follows {
        return None;
    }
    let number = number.clone();
    last.token = if double { Token::Seconds(number) } else { Token::Minutes(number) };
    Some(double)
}

/// Turns the y just read into y′, y′ into y″ and y″ into y‴, and x into x′.
fn prime(tokens: &mut [Lexeme], marks: usize) -> bool {
    let Some(Lexeme { token: Token::Variable(letter), .. }) = tokens.last_mut() else { return false };
    if *letter == 'x' && marks == 1 {
        *letter = ACROSS;
        return true;
    }
    let orders = ['y', FIRST, SECOND, THIRD];
    let Some(order) = orders.iter().position(|other| other == letter) else { return false };
    let Some(raised) = orders.get(order + marks) else { return false };
    *letter = *raised;
    true
}

/// `\frac{dy}{dx}`, `\frac{d^2y}{dx^2}` and `dy/dx` as y′ and y″.
fn leibniz_primes(tokens: &mut Vec<Lexeme>) {
    let (open, close) = (Token::Open(Bracket::Brace), Token::Close(Bracket::Brace));
    let two = Token::Number(Number::integer("2"));
    let mut start = 0;
    while start < tokens.len() {
        let typeset = tokens[start].token == Token::Fraction;
        let mut at = start;
        let token = |at: usize| tokens.get(at).map(|lexeme| &lexeme.token);
        let mut skip = |wanted: &Token| (token(at) == Some(wanted)).then(|| at += 1).is_some();
        let squared = |skip: &mut dyn FnMut(&Token) -> bool| {
            skip(&Token::Caret) && {
                let braced = skip(&open);
                skip(&two) && (!braced || skip(&close))
            }
        };
        let read = 'read: {
            if typeset && !(skip(&Token::Fraction) && skip(&open)) || !skip(&Token::Differential) {
                break 'read None;
            }
            let above = squared(&mut skip);
            let divides =
                [Token::Divide(Quotient::Slash), Token::Divide(Quotient::Obelus), Token::Divide(Quotient::Colon)];
            let across = !above && skip(&Token::Variable('x'));
            if !across && !skip(&Token::Variable('y')) {
                break 'read None;
            }
            let apart = if typeset { skip(&close) && skip(&open) } else { divides.iter().any(&mut skip) };
            if !apart
                || !skip(&Token::Differential)
                || !(!across && skip(&Token::Variable('x')) || skip(&Token::Variable('t')))
            {
                break 'read None;
            }
            let below = squared(&mut skip);
            let letter = if across {
                ACROSS
            } else if above {
                SECOND
            } else {
                FIRST
            };
            (above == below && (!typeset || skip(&close))).then_some(letter)
        };
        if let Some(letter) = read {
            let position = tokens[start].position;
            tokens.splice(start..at, [Lexeme { token: Token::Variable(letter), position, command: false }]);
        }
        start += 1;
    }
}

/// Reads `\frac{d}{dx}`, `\frac{d^2}{dx^2}`, `d/dx` or `d^2/dx^2` from `start`.
fn leibniz(tokens: &[Lexeme], start: usize) -> Option<Leibniz> {
    let mut at = start;
    let token = |at: usize| tokens.get(at).map(|lexeme| &lexeme.token);
    let skip = |at: &mut usize, wanted: &Token| (token(*at) == Some(wanted)).then(|| *at += 1);
    let (open, close) = (Token::Open(Bracket::Brace), Token::Close(Bracket::Brace));
    let order = |at: &mut usize| -> Option<Option<Number>> {
        if skip(at, &Token::Caret).is_none() {
            return Some(None);
        }
        let braced = skip(at, &open).is_some();
        let Some(Token::Number(order)) = token(*at) else { return None };
        *at += 1;
        if braced {
            skip(at, &close)?;
        }
        Some(Some(order.clone()))
    };
    let typeset = skip(&mut at, &Token::Fraction).is_some();
    if typeset {
        skip(&mut at, &open)?;
    }
    skip(&mut at, &Token::Differential)?;
    let above = order(&mut at)?;
    if typeset {
        skip(&mut at, &close)?;
        skip(&mut at, &open)?;
    } else {
        matches!(token(at), Some(Token::Divide(_))).then(|| at += 1)?;
    }
    skip(&mut at, &Token::Differential)?;
    let Some(Token::Variable(variable)) = token(at) else { return None };
    at += 1;
    let below = order(&mut at)?;
    if typeset {
        skip(&mut at, &close)?;
    }
    (above == below).then_some(Leibniz { variable: *variable, order: above, end: at })
}

/// Every `d` that is not part of a derivative or an integral is a letter, as in ad − bc.
/// `dx` alone stays a differential, and so does the end of a name such as `grad(`.
fn letter_d(tokens: &mut [Lexeme], chars: &[char]) {
    if tokens.iter().any(|lexeme| lexeme.token == Token::Operation(Operation::Integral)) {
        return;
    }
    let mut at = 0;
    while at < tokens.len() {
        if let Some(mark) = leibniz(tokens, at) {
            at = mark.end;
            continue;
        }
        if tokens[at].token == Token::Differential {
            let place = tokens[at].position;
            let next = chars.get(place + 1);
            let named = place > 0 && chars[place - 1].is_ascii_alphabetic() && matches!(next, Some('(' | '{' | '['));
            if !named && !matches!(next, Some('x' | 'y' | 't')) {
                tokens[at].token = Token::Variable('d');
            }
        }
        at += 1;
    }
}

/// `a \over b`, which takes all of its group, as `\frac{a}{b}`.
fn as_fraction(tokens: &mut Vec<Lexeme>, place: usize) {
    let opens = |token: &Token| matches!(token, Token::Open(_) | Token::OpenStep(_) | Token::OpenMatrix { .. });
    let closes = |token: &Token| matches!(token, Token::Close(_) | Token::CloseStep(_) | Token::CloseMatrix);
    let mut depth = 0;
    let start = tokens[..place].iter().rposition(|lexeme| {
        depth += i32::from(closes(&lexeme.token)) - i32::from(opens(&lexeme.token));
        depth < 0
    });
    let start = start.map_or(0, |open| open + 1);
    depth = 0;
    let end = tokens[place..].iter().position(|lexeme| {
        depth += i32::from(opens(&lexeme.token)) - i32::from(closes(&lexeme.token));
        depth < 0 || lexeme.token == Token::End
    });
    let end = place + end.expect("the end token");
    let position = tokens[place].position;
    let lexeme = |token| Lexeme { token, position, command: true };
    tokens.insert(end, lexeme(Token::Close(Bracket::Brace)));
    tokens.splice(place..=place, [lexeme(Token::Close(Bracket::Brace)), lexeme(Token::Open(Bracket::Brace))]);
    tokens.splice(start..start, [lexeme(Token::Fraction), lexeme(Token::Open(Bracket::Brace))]);
}

/// The `d/dx` in front of what it differentiates.
struct Leibniz {
    variable: char,
    order: Option<Number>,
    end: usize,
}

struct Parser {
    tokens: Vec<Lexeme>,
    index: usize,
    nodes: usize,
    depth: usize,
    /// Absolute-value bars still open: a bar where an operator may stand
    /// closes the innermost one instead of starting a new one.
    bars: usize,
    /// Reading the point of a limit, where a final sign gives the side: `0+`.
    approach: bool,
    /// Accept missing operands and closing brackets, to show input being typed.
    draft: bool,
}

fn closing(bracket: Bracket) -> char {
    match bracket {
        Bracket::Round => ')',
        Bracket::Square => ']',
        Bracket::Brace => '}',
    }
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.index].token
    }

    fn position(&self) -> usize {
        self.tokens[self.index].position
    }

    fn advance(&mut self) -> Lexeme {
        let lexeme = self.tokens[self.index].clone();
        if lexeme.token != Token::End {
            self.index += 1;
        }
        lexeme
    }

    fn node(&mut self, node: Node) -> Result<Box<Node>> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            return Err(EvaluationError::syntax(self.position(), SyntaxIssue::TooManyNodes));
        }
        Ok(Box::new(node))
    }

    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(EvaluationError::syntax(self.position(), SyntaxIssue::TooDeep));
        }
        Ok(())
    }

    /// Whether this is a draft with nothing left to read.
    fn draft_ended(&self) -> bool {
        self.draft && *self.peek() == Token::End
    }

    fn expect_close(&mut self, bracket: Bracket) -> Result<()> {
        if *self.peek() == Token::Close(bracket) {
            self.advance();
            Ok(())
        } else if self.draft_ended() {
            Ok(())
        } else {
            Err(EvaluationError::about(self.position(), SyntaxIssue::Expected, closing(bracket)))
        }
    }

    /// A bracketed sum: bars outside the brackets cannot close inside them.
    fn inner(&mut self) -> Result<Box<Node>> {
        let open = std::mem::take(&mut self.bars);
        let result = self.sum();
        self.bars = open;
        result
    }

    /// Whether a sign ends the point of a limit instead of adding to it.
    fn at_side(&self) -> bool {
        self.approach
            && matches!(
                self.tokens.get(self.index + 1).map(|lexeme| &lexeme.token),
                Some(Token::Close(_) | Token::Semicolon | Token::End)
            )
    }

    /// Relations separated by semicolons: an equation or a system.
    fn statement(&mut self) -> Result<Box<Node>> {
        let first = self.comparison()?;
        if !matches!(*first, Node::Compare(..) | Node::Chain(..)) || *self.peek() != Token::Semicolon {
            return Ok(first);
        }
        let mut relations = vec![*first];
        while *self.peek() == Token::Semicolon {
            self.advance();
            if self.draft_ended() {
                break;
            }
            relations.push(*self.comparison()?);
        }
        self.node(Node::System(relations))
    }

    fn comparison(&mut self) -> Result<Box<Node>> {
        let left = self.sum()?;
        let Token::Relation(relation) = *self.peek() else { return Ok(left) };
        self.advance();
        let right = self.sum()?;
        if !matches!(self.peek(), Token::Relation(_)) {
            return self.node(Node::Compare(left, relation, right));
        }
        let mut rest = vec![(relation, *right)];
        while let Token::Relation(relation) = *self.peek() {
            self.advance();
            rest.push((relation, *self.sum()?));
        }
        self.node(Node::Chain(left, rest))
    }

    /// Whether `mod` stands between two operands, and not before `(a;b)`.
    fn infix_mod(&self) -> bool {
        let mut level = 0;
        for lexeme in &self.tokens[self.index + 1..] {
            match lexeme.token {
                Token::Open(_) => level += 1,
                Token::Close(_) => level -= 1,
                Token::Semicolon if level == 1 => return false,
                Token::End => return level == 0,
                _ => {}
            }
            if level <= 0 {
                break;
            }
        }
        true
    }

    fn sum(&mut self) -> Result<Box<Node>> {
        let mut left = self.product()?;
        loop {
            match self.peek() {
                Token::Plus | Token::Minus if self.at_side() => return Ok(left),
                Token::Plus => {
                    self.advance();
                    let right = self.product()?;
                    left = self.node(Node::Add(left, right))?;
                }
                Token::Minus => {
                    self.advance();
                    let right = self.product()?;
                    left = self.node(Node::Subtract(left, right))?;
                }
                _ => return Ok(left),
            }
        }
    }

    fn product(&mut self) -> Result<Box<Node>> {
        let mut left = self.unary()?;
        loop {
            match self.peek().clone() {
                Token::Times(style) => {
                    self.advance();
                    let right = self.unary()?;
                    left = self.node(Node::Multiply(left, right, style))?;
                }
                Token::Divide(style) => {
                    self.advance();
                    let right = self.unary()?;
                    left = self.node(Node::Divide(left, right, style))?;
                }
                // `n 2^n`: the power tells it from a slip such as `x2`.
                Token::Number(_)
                    if self.tokens[self.index + 1].token == Token::Caret
                        && !matches!(self.tokens[self.index - 1].token, Token::Number(_))
                        || matches!(self.tokens[self.index - 1].token, Token::Bang | Token::DoubleBang) =>
                {
                    let right = self.unary()?;
                    left = self.node(Node::Multiply(left, right, Product::Implicit))?;
                }
                Token::Number(_) => {
                    return Err(EvaluationError::syntax(self.position(), SyntaxIssue::MissingOperator));
                }
                Token::Operation(Operation::Mod) if self.infix_mod() => {
                    self.advance();
                    let right = self.unary()?;
                    left = self.call(Operation::Mod, None, Side::Both, vec![*left, *right])?;
                }
                Token::Differential if self.leibniz(self.index).is_some() => {
                    let right = self.power()?;
                    left = self.node(Node::Multiply(left, right, Product::Implicit))?;
                }
                Token::Bar if self.bars > 0 => return Ok(left),
                Token::Constant(_)
                | Token::Variable(_)
                | Token::Imaginary
                | Token::Infinity
                | Token::Operation(_)
                | Token::OpenStep(_)
                | Token::OpenMatrix { .. }
                | Token::Binomial
                | Token::Function(_)
                | Token::Log
                | Token::Root
                | Token::Sqrt
                | Token::RadicalSign(_)
                | Token::Fraction
                | Token::Bar
                | Token::Open(_) => {
                    let right = self.power()?;
                    left = self.node(Node::Multiply(left, right, Product::Implicit))?;
                }
                _ => return Ok(left),
            }
        }
    }

    fn unary(&mut self) -> Result<Box<Node>> {
        self.enter()?;
        let node = match self.peek() {
            Token::Minus => {
                self.advance();
                let operand = self.unary()?;
                self.node(Node::Negate(operand))?
            }
            Token::Plus => {
                self.advance();
                let operand = self.unary()?;
                self.node(Node::Plus(operand))?
            }
            _ => self.power()?,
        };
        self.depth -= 1;
        Ok(node)
    }

    fn power(&mut self) -> Result<Box<Node>> {
        let base = self.postfix()?;
        if *self.peek() != Token::Caret {
            return Ok(base);
        }
        self.advance();
        // 30^\circ is how LaTeX writes degrees.
        let next = self.index + 1;
        if *self.peek() == Token::Open(Bracket::Brace)
            && matches!(self.tokens.get(next).map(|t| &t.token), Some(Token::Degree))
        {
            self.index += 2;
            self.expect_close(Bracket::Brace)?;
            return self.angle(base);
        }
        if *self.peek() == Token::Degree {
            self.advance();
            return self.angle(base);
        }
        let braced = *self.peek() == Token::Open(Bracket::Brace);
        if self.tokens[self.index + usize::from(braced)].token == Token::Transpose {
            self.index += 1 + usize::from(braced);
            if braced {
                self.expect_close(Bracket::Brace)?;
            }
            return self.node(Node::Transpose(base));
        }
        let exponent = if *self.peek() == Token::Open(Bracket::Brace) {
            self.advance();
            let inner = self.inner()?;
            self.expect_close(Bracket::Brace)?;
            inner
        } else {
            self.unary()?
        };
        self.node(Node::Power(base, exponent))
    }

    /// Percent and factorial bind tighter than powers: 2^3! is 2^6.
    fn postfix(&mut self) -> Result<Box<Node>> {
        let mut node = self.primary()?;
        loop {
            node = match self.peek() {
                Token::Percent => {
                    self.advance();
                    self.node(Node::Percent(node))?
                }
                Token::Degree => {
                    self.advance();
                    self.angle(node)?
                }
                Token::Bang => {
                    self.advance();
                    self.node(Node::Factorial(node))?
                }
                Token::DoubleBang => {
                    self.advance();
                    self.node(Node::DoubleFactorial(node))?
                }
                _ => return Ok(node),
            };
        }
    }

    /// What follows a degree sign: minutes and seconds, or nothing.
    fn angle(&mut self, degrees: Box<Node>) -> Result<Box<Node>> {
        let position = self.position();
        let mut part = |wanted: fn(&Token) -> Option<&Number>| {
            let found = wanted(self.peek()).cloned();
            if found.is_some() {
                self.advance();
            }
            found
        };
        let minutes = part(|token| if let Token::Minutes(n) = token { Some(n) } else { None });
        let seconds = part(|token| if let Token::Seconds(n) = token { Some(n) } else { None });
        if minutes.is_none() && seconds.is_none() {
            return self.node(Node::Degrees(degrees));
        }
        let Node::Number(degrees) = *degrees else {
            return Err(EvaluationError::about(position, SyntaxIssue::UnsupportedSymbol, '′'));
        };
        self.node(Node::Sexagesimal { degrees, minutes, seconds })
    }

    fn integer(&mut self, value: u32) -> Result<Box<Node>> {
        self.node(Node::Number(Number::integer(&value.to_string())))
    }

    /// Contents of a required `{…}` group, as in `\frac{a}{b}`.
    fn braced(&mut self) -> Result<Box<Node>> {
        if self.draft_ended() {
            return self.node(Node::Hole);
        }
        match self.peek().clone() {
            Token::Open(Bracket::Brace) => {}
            // \frac12 takes one digit for each place.
            Token::Number(number) if !number.point && number.exponent.is_none() => {
                let (first, rest) = number.integer.split_at(1);
                if rest.is_empty() {
                    self.index += 1;
                } else {
                    self.tokens[self.index].token = Token::Number(Number::integer(rest));
                    self.tokens[self.index].position += 1;
                }
                return self.node(Node::Number(Number::integer(first)));
            }
            Token::Variable(_) | Token::Imaginary | Token::Constant(_) | Token::Infinity => return self.primary(),
            _ => return Err(EvaluationError::syntax(self.position(), SyntaxIssue::MissingBraces)),
        }
        self.advance();
        let inner = self.inner()?;
        self.expect_close(Bracket::Brace)?;
        Ok(inner)
    }

    /// The `⁻¹` between a function name and its argument, in any spelling:
    /// `sin⁻¹(x)`, `sin^-1(x)`, `sin^(-1)(x)` or `\sin^{-1}(x)`.
    fn skip_inverse_mark(&mut self) -> bool {
        let one = Token::Number(Number::integer("1"));
        let bare = [Token::Caret, Token::Minus, one.clone()];
        let braced = [Token::Caret, Token::Open(Bracket::Brace), Token::Minus, one, Token::Close(Bracket::Brace)];
        let round = [Token::Caret, Token::Open(Bracket::Round), Token::Minus, Token::Number(Number::integer("1"))];
        let round = [&round[..], &[Token::Close(Bracket::Round)]].concat();
        for mark in [&bare[..], &braced[..], &round[..]] {
            let next = self.tokens[self.index..].iter().map(|lexeme| &lexeme.token);
            if next.take(mark.len()).eq(mark.iter()) {
                self.index += mark.len();
                return true;
            }
        }
        false
    }

    /// A function argument: brackets belong to the function. LaTeX commands
    /// such as `\sin 2` also accept a single operand.
    fn argument(&mut self, command: bool) -> Result<Box<Node>> {
        if let Token::Open(bracket) = *self.peek() {
            self.advance();
            self.enter()?;
            let inner = self.inner()?;
            self.depth -= 1;
            self.expect_close(bracket)?;
            return Ok(inner);
        }
        if command && *self.peek() != Token::End {
            return self.bare_argument();
        }
        if self.draft_ended() {
            return self.node(Node::Hole);
        }
        Err(EvaluationError::syntax(self.position(), SyntaxIssue::MissingArgument))
    }

    /// What `\sin` takes without brackets: `2x` and `\frac{1}{2}x` whole, but
    /// only the x of `x e^x` and `x \cos x`.
    fn bare_argument(&mut self) -> Result<Box<Node>> {
        if *self.peek() == Token::Minus {
            self.advance();
            self.enter()?;
            let argument = self.bare_argument()?;
            self.depth -= 1;
            return self.node(Node::Negate(argument));
        }
        let continues = |parser: &Parser| match parser.peek() {
            Token::Variable(_) | Token::Imaginary | Token::Constant(Constant::Pi) => true,
            Token::Constant(Constant::E) => parser.tokens[parser.index + 1].token != Token::Caret,
            _ => false,
        };
        let leads = continues(self) || matches!(self.peek(), Token::Number(_) | Token::Fraction);
        let mut argument = self.power()?;
        while leads && continues(self) {
            let next = self.power()?;
            argument = self.node(Node::Multiply(argument, next, Product::Implicit))?;
        }
        Ok(argument)
    }

    /// In LaTeX `\sin^22x` is sin²(2x): without braces the exponent is one digit.
    fn one_digit_exponent(&mut self) {
        let next = self.index + 1;
        let Some(Token::Number(number)) = self.tokens.get(next).map(|lexeme| &lexeme.token) else { return };
        if *self.peek() != Token::Caret || number.point || number.exponent.is_some() || number.integer.len() < 2 {
            return;
        }
        let (first, rest) = number.integer.split_at(1);
        let (first, rest) = (Number::integer(first), Number::integer(rest));
        let position = self.tokens[next].position;
        self.tokens[next].token = Token::Number(rest);
        let lexeme = |token| Lexeme { token, position, command: false };
        let braced = [Token::Open(Bracket::Brace), Token::Number(first), Token::Close(Bracket::Brace)];
        self.tokens.splice(next..next, braced.map(lexeme));
    }

    /// The exponent of `\sin^2 x`, which raises the result.
    fn raised(&mut self) -> Result<Option<Box<Node>>> {
        if *self.peek() != Token::Caret {
            return Ok(None);
        }
        self.advance();
        if *self.peek() == Token::Open(Bracket::Brace) { self.braced() } else { self.primary() }.map(Some)
    }

    /// Moves the differential of `\int \frac{dx}{x}` behind the fraction.
    fn free_differential(&mut self) {
        if *self.peek() != Token::Fraction || self.leibniz(self.index).is_some() {
            return;
        }
        let end_of = |start: usize| {
            let mut level = 0;
            (start..self.tokens.len()).find(|at| {
                match self.tokens[*at].token {
                    Token::Open(_) => level += 1,
                    Token::Close(_) => level -= 1,
                    _ => {}
                }
                level == 0
            })
        };
        let top = self.index + 1;
        let Some(top_end) = end_of(top) else { return };
        let Some(bottom_end) = end_of(top_end + 1) else { return };
        let inside = top_end.saturating_sub(2);
        if inside <= top
            || self.tokens[inside].token != Token::Differential
            || !matches!(self.tokens[inside + 1].token, Token::Variable(_))
        {
            return;
        }
        let differential: Vec<Lexeme> = self.tokens[inside..top_end].to_vec();
        self.tokens.splice(bottom_end + 1..bottom_end + 1, differential.iter().cloned());
        let one = Lexeme { token: Token::Number(Number::integer("1")), ..differential[0].clone() };
        self.tokens.splice(inside..top_end, (inside == top + 1).then_some(one));
    }

    fn leibniz(&self, start: usize) -> Option<Leibniz> {
        leibniz(&self.tokens, start)
    }

    fn call(
        &mut self,
        operation: Operation,
        variable: Option<char>,
        side: Side,
        arguments: Vec<Node>,
    ) -> Result<Box<Node>> {
        self.node(Node::Call { operation, variable, side, arguments })
    }

    /// The sign after the point of a limit, plain (`0+`) or raised (`0^{+}`).
    fn side(&mut self) -> Side {
        let side = match self.peek() {
            Token::Plus => Side::Right,
            Token::Minus => Side::Left,
            _ => return Side::Both,
        };
        self.advance();
        side
    }

    fn operation(&mut self, operation: Operation, position: usize) -> Result<Box<Node>> {
        if matches!(self.peek(), Token::Underscore) || operation == Operation::Integral && !self.integral_call() {
            return self.typeset_operation(operation);
        }
        if self.draft_ended() {
            return self.call(operation, None, Side::Both, vec![Node::Hole]);
        }
        if matches!(self.peek(), Token::OpenMatrix { .. }) {
            let matrix = self.primary()?;
            return self.call(operation, None, Side::Both, vec![*matrix]);
        }
        let Token::Open(bracket) = *self.peek() else {
            return Err(EvaluationError::syntax(self.position(), SyntaxIssue::MissingArgument));
        };
        self.advance();
        let bars = std::mem::take(&mut self.bars);
        let approach = std::mem::take(&mut self.approach);
        let (mut arguments, mut variable, mut side) = (Vec::new(), None, Side::Both);
        loop {
            self.approach = operation == Operation::Limit && !arguments.is_empty();
            let argument = if operation.takes_relation() { self.comparison()? } else { self.sum()? };
            if self.approach {
                side = self.side();
            }
            match *argument {
                // diff(f;x) and sum(f;n;1;10) may name the variable.
                Node::Variable(name)
                    if operation.binds_variable()
                        && arguments.len() == 1
                        && variable.is_none()
                        && (*self.peek() == Token::Semicolon
                            || matches!(
                                operation,
                                Operation::Derivative
                                    | Operation::Integral
                                    | Operation::Solve
                                    | Operation::ComplexSolve
                            )) =>
                {
                    variable = Some(name);
                }
                other => arguments.push(other),
            }
            if *self.peek() != Token::Semicolon {
                break;
            }
            self.advance();
        }
        self.approach = approach;
        self.bars = bars;
        self.expect_close(bracket)?;
        let (fewest, most) = operation.arity();
        // In taylor(x^3;a;2) the a is the point, not the variable.
        if operation == Operation::Taylor && arguments.len() + 1 == fewest {
            arguments.splice(1..1, variable.take().map(Node::Variable));
        }
        let unbounded = operation == Operation::Integral && arguments.len() == 2;
        if !self.draft && (arguments.len() < fewest || arguments.len() > most || unbounded) {
            return Err(EvaluationError::about(position, SyntaxIssue::ArgumentCount, operation.name()));
        }
        self.call(operation, variable, side, arguments)
    }

    /// Tells `int(f;0;1)` from `∫(t + 1) dt`, which also opens with a bracket.
    fn integral_call(&self) -> bool {
        if !matches!(self.peek(), Token::Open(_)) {
            return self.draft_ended();
        }
        let mut level = 0;
        let mut closed = false;
        for lexeme in &self.tokens[self.index..] {
            match lexeme.token {
                Token::Open(_) => level += 1,
                Token::Close(_) => {
                    level -= 1;
                    closed = true;
                }
                Token::Semicolon if level == 1 && !closed => return true,
                Token::Differential if level == 0 => return false,
                _ => {}
            }
            if level < 0 {
                break;
            }
        }
        true
    }

    /// `\int_{a}^{b} f\,dx`, `\sum_{n=1}^{10} f` and `\lim_{x\to 0} f`.
    fn typeset_operation(&mut self, operation: Operation) -> Result<Box<Node>> {
        let (mut variable, mut side) = (None, Side::Both);
        let (mut lower, mut upper) = (None, None);
        // `\int_{}^{}` has places for bounds that were left empty.
        let nothing = [Token::Open(Bracket::Brace), Token::Close(Bracket::Brace)];
        let blank = |parser: &Parser| {
            let next = parser.tokens[parser.index + 1..].iter().map(|lexeme| &lexeme.token);
            !parser.draft && operation == Operation::Integral && next.take(2).eq(nothing.iter())
        };
        let mut blanks = 0;
        for _ in 0..2 {
            match self.peek() {
                Token::Underscore | Token::Caret if blank(self) => {
                    self.index += 3;
                    blanks += 1;
                }
                Token::Underscore if lower.is_none() => {
                    self.advance();
                    let braced = *self.peek() == Token::Open(Bracket::Brace);
                    if braced {
                        self.advance();
                    }
                    if let (Token::Variable(name), Some(Token::Arrow | Token::Relation(Relation::Equal))) =
                        (self.peek().clone(), self.tokens.get(self.index + 1).map(|t| &t.token))
                    {
                        variable = Some(name);
                        self.index += 2;
                    }
                    let approach = std::mem::replace(&mut self.approach, operation == Operation::Limit);
                    lower = Some(if braced { self.limit_point(&mut side)? } else { self.postfix()? });
                    self.approach = approach;
                    if braced {
                        self.expect_close(Bracket::Brace)?;
                    }
                }
                Token::Caret if upper.is_none() => {
                    self.advance();
                    upper =
                        Some(if *self.peek() == Token::Open(Bracket::Brace) { self.braced()? } else { self.unary()? });
                }
                _ => break,
            }
        }
        // An integral ends at its differential; the others take one product.
        let body = if operation == Operation::Integral {
            self.free_differential();
            match self.peek() {
                Token::Differential if !self.draft && blanks == 0 => self.integer(1)?,
                _ => self.sum()?,
            }
        } else {
            self.product()?
        };
        if operation == Operation::Integral {
            if let (Token::Differential, Some(Token::Variable(name))) =
                (self.peek().clone(), self.tokens.get(self.index + 1).map(|t| t.token.clone()))
            {
                variable = Some(name);
                self.index += 2;
            } else if !self.draft {
                return Err(EvaluationError::syntax(self.position(), SyntaxIssue::MissingDifferential));
            }
        }
        let mut arguments = vec![*body];
        arguments.extend(lower.into_iter().chain(upper).map(|bound| *bound));
        let (fewest, most) = operation.arity();
        let unbounded = operation == Operation::Integral && arguments.len() == 2;
        if !self.draft && (arguments.len() < fewest || arguments.len() > most || unbounded) {
            return Err(EvaluationError::about(self.position(), SyntaxIssue::ArgumentCount, operation.name()));
        }
        self.call(operation, variable, side, arguments)
    }

    /// The point of a limit, with `0^{+}` and `0^+` giving the side.
    fn limit_point(&mut self, side: &mut Side) -> Result<Box<Node>> {
        let start = self.index;
        let depth = |t: &Token| match t {
            Token::Open(_) => 1,
            Token::Close(_) => -1,
            _ => 0,
        };
        let (mut end, mut level) = (start, 0);
        while level >= 0 && self.tokens[end].token != Token::End {
            level += depth(&self.tokens[end].token);
            end += 1;
        }
        // tokens[end - 1] closes the subscript.
        let signs = [(Token::Plus, Side::Right), (Token::Minus, Side::Left)];
        for (sign, meaning) in signs {
            let brace = [Token::Caret, Token::Open(Bracket::Brace), sign.clone(), Token::Close(Bracket::Brace)];
            for mark in [&brace[..], &[Token::Caret, sign.clone()][..]] {
                let Some(from) = (end - 1).checked_sub(mark.len()).filter(|from| *from > start) else { continue };
                if self.tokens[from..end - 1].iter().map(|t| &t.token).eq(mark.iter()) {
                    self.tokens.drain(from..end - 1);
                    *side = meaning;
                    return self.sum();
                }
            }
        }
        let point = self.sum()?;
        *side = self.side();
        Ok(point)
    }

    /// The entries of a matrix up to its `\\end`.
    fn matrix(&mut self) -> Result<Box<Node>> {
        let mut rows = vec![Vec::new()];
        loop {
            let entry = self.inner()?;
            rows.last_mut().expect("a row").push(*entry);
            match self.peek() {
                Token::Cell => {}
                Token::Semicolon => rows.push(Vec::new()),
                Token::CloseMatrix => {
                    self.advance();
                    break;
                }
                _ if self.draft_ended() => break,
                _ => return Err(EvaluationError::about(self.position(), SyntaxIssue::Expected, "\\end")),
            }
            self.advance();
        }
        let width = rows.iter().map(Vec::len).max().expect("a row");
        if !self.draft && rows.iter().any(|row| row.len() != width) {
            return Err(EvaluationError::syntax(self.position(), SyntaxIssue::MatrixRows));
        }
        rows.iter_mut().for_each(|row| row.resize(width, Node::Hole));
        self.nodes += width * rows.len();
        self.node(Node::Matrix { rows: rows.len(), cells: rows.into_iter().flatten().collect() })
    }

    fn primary(&mut self) -> Result<Box<Node>> {
        let position = self.position();
        let missing = matches!(
            self.peek(),
            Token::End
                | Token::Close(_)
                | Token::CloseStep(_)
                | Token::Relation(_)
                | Token::Semicolon
                | Token::Cell
                | Token::CloseMatrix
                | Token::Times(_)
                | Token::Divide(_)
                | Token::Caret
        );
        let missing = missing || *self.peek() == Token::Differential && self.leibniz(self.index).is_none();
        if self.draft && missing {
            return self.node(Node::Hole);
        }
        let lexeme = self.advance();
        match lexeme.token {
            Token::Number(number) => self.node(Node::Number(number)),
            Token::Constant(constant) => self.node(Node::Constant(constant)),
            Token::Open(bracket) => {
                self.enter()?;
                let inner = self.inner()?;
                self.depth -= 1;
                if self.draft_ended() {
                    return self.node(Node::Open(inner, bracket));
                }
                self.expect_close(bracket)?;
                self.node(Node::Group(inner, bracket))
            }
            Token::Function(function) => {
                let function = match function.inverse() {
                    Some(inverse) if self.skip_inverse_mark() => inverse,
                    _ => function,
                };
                if lexeme.command {
                    self.one_digit_exponent();
                }
                let exponent = self.raised()?;
                let argument = self.argument(lexeme.command)?;
                let value = self.node(Node::Apply(function, argument))?;
                match exponent {
                    Some(exponent) => self.node(Node::Power(value, exponent)),
                    None => Ok(value),
                }
            }
            Token::Sqrt => {
                if lexeme.command && *self.peek() == Token::Open(Bracket::Square) {
                    self.advance();
                    let index = self.inner()?;
                    self.expect_close(Bracket::Square)?;
                    let radicand = self.argument(true)?;
                    return self.node(Node::Root { index, radicand });
                }
                // `√2` binds to the next operand, as `\sqrt 2` does in LaTeX.
                let radicand = match self.peek() {
                    Token::Open(_) => self.argument(true)?,
                    _ => self.postfix()?,
                };
                self.node(Node::Apply(Function::Sqrt, radicand))
            }
            Token::RadicalSign(n) => {
                let radicand = match self.peek() {
                    Token::Open(_) => self.argument(true)?,
                    _ => self.postfix()?,
                };
                let index = self.integer(n)?;
                self.node(Node::Root { index, radicand })
            }
            Token::Bar => {
                self.enter()?;
                self.bars += 1;
                let inner = self.sum()?;
                self.bars -= 1;
                self.depth -= 1;
                if self.draft_ended() {
                    return self.node(Node::Apply(Function::Abs, inner));
                }
                if *self.peek() != Token::Bar {
                    return Err(EvaluationError::about(self.position(), SyntaxIssue::Expected, "|"));
                }
                self.advance();
                self.node(Node::Apply(Function::Abs, inner))
            }
            Token::Root => {
                // root(x;n) follows log(x;b): the operand first, then its index.
                if self.draft_ended() {
                    let (index, radicand) = (self.node(Node::Hole)?, self.node(Node::Hole)?);
                    return self.node(Node::Root { index, radicand });
                }
                let Token::Open(bracket) = *self.peek() else {
                    return Err(EvaluationError::syntax(self.position(), SyntaxIssue::RootForm));
                };
                self.advance();
                let radicand = self.inner()?;
                if self.draft_ended() {
                    let index = self.node(Node::Hole)?;
                    return self.node(Node::Root { index, radicand });
                }
                if *self.peek() != Token::Semicolon {
                    return Err(EvaluationError::syntax(self.position(), SyntaxIssue::RootIndex));
                }
                self.advance();
                let index = self.inner()?;
                self.expect_close(bracket)?;
                self.node(Node::Root { index, radicand })
            }
            Token::Variable(name) => self.node(Node::Variable(name)),
            Token::Imaginary => self.node(Node::Imaginary),
            Token::Infinity => self.node(Node::Infinity),
            Token::OpenStep(function) => {
                self.enter()?;
                let inner = self.inner()?;
                self.depth -= 1;
                if *self.peek() == Token::CloseStep(function) {
                    self.advance();
                } else if !self.draft_ended() {
                    let mark = match function {
                        Function::Floor => "⌋",
                        Function::Ceil => "⌉",
                        _ => "|",
                    };
                    return Err(EvaluationError::about(self.position(), SyntaxIssue::Expected, mark));
                }
                self.node(Node::Apply(function, inner))
            }
            Token::OpenMatrix { bars } => {
                self.enter()?;
                let matrix = self.matrix()?;
                self.depth -= 1;
                if bars { self.call(Operation::Determinant, None, Side::Both, vec![*matrix]) } else { Ok(matrix) }
            }
            Token::Binomial => {
                let arguments = vec![*self.braced()?, *self.braced()?];
                self.call(Operation::Binomial, None, Side::Both, arguments)
            }
            Token::Operation(operation) => {
                self.enter()?;
                let node = self.operation(operation, lexeme.position)?;
                self.depth -= 1;
                Ok(node)
            }
            Token::Fraction | Token::Differential if self.leibniz(self.index - 1).is_some() => {
                let Some(mark) = self.leibniz(self.index - 1) else { unreachable!() };
                self.index = mark.end;
                self.enter()?;
                let operand = if self.draft_ended() { self.node(Node::Hole)? } else { self.product()? };
                self.depth -= 1;
                let order = mark.order.map(Node::Number);
                let arguments = std::iter::once(*operand).chain(order).collect();
                self.call(Operation::Derivative, Some(mark.variable), Side::Both, arguments)
            }
            Token::Fraction => {
                let numerator = self.braced()?;
                let denominator = self.braced()?;
                self.node(Node::Divide(numerator, denominator, Quotient::Fraction))
            }
            Token::Log => {
                let mut base = None;
                if *self.peek() == Token::Underscore {
                    self.advance();
                    base = Some(match self.peek() {
                        Token::Open(Bracket::Brace) => self.braced()?,
                        _ => self.primary()?,
                    });
                }
                if self.draft_ended() {
                    let argument = self.node(Node::Hole)?;
                    return self.node(Node::Log { base, argument });
                }
                let Token::Open(bracket) = *self.peek() else {
                    if lexeme.command && *self.peek() != Token::End {
                        let argument = self.bare_argument()?;
                        return self.node(Node::Log { base, argument });
                    }
                    // log10(5) or log2(8): the base belongs after a semicolon.
                    let issue = if matches!(self.peek(), Token::Number(_)) {
                        SyntaxIssue::LogBase
                    } else {
                        SyntaxIssue::MissingArgument
                    };
                    return Err(EvaluationError::syntax(self.position(), issue));
                };
                self.advance();
                let argument = self.inner()?;
                if *self.peek() == Token::Semicolon {
                    if base.is_some() {
                        return Err(EvaluationError::syntax(self.position(), SyntaxIssue::RepeatedLogBase));
                    }
                    self.advance();
                    base = Some(self.inner()?);
                }
                if self.draft_ended() {
                    return self.node(Node::Log { base, argument });
                }
                if *self.peek() != Token::Close(bracket) {
                    return Err(EvaluationError::about(self.position(), SyntaxIssue::Expected, closing(bracket)));
                }
                self.advance();
                self.node(Node::Log { base, argument })
            }
            Token::End if position == 0 => Err(EvaluationError::syntax(0, SyntaxIssue::Empty)),
            Token::Close(bracket) => Err(EvaluationError::about(position, SyntaxIssue::Unexpected, closing(bracket))),
            _ => Err(EvaluationError::syntax(position, SyntaxIssue::MissingOperand)),
        }
    }
}

pub fn parse(source: &str) -> Result<Box<Node>> {
    parse_as(source, false)
}

/// Reads input that may stop halfway, leaving a [`Node::Hole`] for each
/// operand still to come. The result can be shown but not evaluated.
pub fn parse_draft(source: &str) -> Result<Box<Node>> {
    parse_as(source, true)
}

fn parse_as(source: &str, draft: bool) -> Result<Box<Node>> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, index: 0, nodes: 0, depth: 0, bars: 0, approach: false, draft };
    let root = parser.statement()?;
    match parser.peek() {
        Token::End => Ok(root),
        Token::Close(bracket) => {
            Err(EvaluationError::about(parser.position(), SyntaxIssue::Unexpected, closing(*bracket)))
        }
        Token::Semicolon => Err(EvaluationError::syntax(parser.position(), SyntaxIssue::UnexpectedSemicolon)),
        Token::Bar => Err(EvaluationError::about(parser.position(), SyntaxIssue::Unexpected, "|")),
        Token::Arrow
            if matches!(parser.tokens.get(parser.index + 1).map(|t| &t.token), Some(Token::Variable('x' | 'y'))) =>
        {
            Err(EvaluationError::syntax(parser.position(), SyntaxIssue::AxisLetter))
        }
        _ => Err(EvaluationError::syntax(parser.position(), SyntaxIssue::UnexpectedElement)),
    }
}

// ── Preview ───────────────────────────────────────────────────────────────

/// Content without fractions, roots, powers or tall delimiters can use plain
/// brackets, which sit closer to a function name than `\left…\right`.
pub(crate) fn is_flat(latex: &str) -> bool {
    !["\\frac", "\\sqrt", "^", "\\left", "\\dfrac", "\\begin"].iter().any(|tall| latex.contains(tall))
}

pub(crate) fn bracketed(latex: &str, bracket: Bracket) -> String {
    let (open, close) = match bracket {
        Bracket::Square => ("[", "]"),
        _ => ("(", ")"),
    };
    if is_flat(latex) { format!("{open}{latex}{close}") } else { format!("\\left{open}{latex}\\right{close}") }
}

pub(crate) fn function_name(function: Function) -> &'static str {
    match function {
        Function::Sin => "\\sin",
        Function::Cos => "\\cos",
        Function::Tan => "\\tan",
        Function::Ln => "\\ln",
        Function::Exp => "\\exp",
        Function::Sqrt => "\\sqrt",
        Function::Abs => "\\operatorname{abs}",
        Function::Arcsin => "\\arcsin",
        Function::Arccos => "\\arccos",
        Function::Arctan => "\\arctan",
        Function::Sinh => "\\sinh",
        Function::Cosh => "\\cosh",
        Function::Tanh => "\\tanh",
        Function::Coth => "\\coth",
        Function::Sech => "\\operatorname{sech}",
        Function::Csch => "\\operatorname{csch}",
        Function::Arcoth => "\\operatorname{arcoth}",
        Function::Arsech => "\\operatorname{arsech}",
        Function::Arcsch => "\\operatorname{arcsch}",
        Function::Cot => "\\cot",
        Function::Sec => "\\sec",
        Function::Csc => "\\csc",
        Function::Arccot => "\\operatorname{arccot}",
        Function::Arcsec => "\\operatorname{arcsec}",
        Function::Arccsc => "\\operatorname{arccsc}",
        Function::Arsinh => "\\operatorname{arsinh}",
        Function::Arcosh => "\\operatorname{arcosh}",
        Function::Artanh => "\\operatorname{artanh}",
        Function::Floor => "\\operatorname{floor}",
        Function::Ceil => "\\operatorname{ceil}",
        Function::Round => "\\operatorname{round}",
        Function::Sign => "\\operatorname{sgn}",
    }
}

/// Bars that size to their content: plain for flat content, `\left|` around
/// fractions and roots.
pub(crate) fn absolute(latex: &str) -> String {
    if is_flat(latex) { format!("\\lvert {latex}\\rvert ") } else { format!("\\left|{latex}\\right|") }
}

/// `\!` cancels the thin space TeX puts between an operator name and `\left(`.
pub(crate) fn applied(name: &str, argument: &str) -> String {
    if is_flat(argument) { format!("{name}({argument})") } else { format!("{name}\\!\\left({argument}\\right)") }
}

fn strip(node: &Node) -> &Node {
    match node {
        Node::Group(inner, _) => strip(inner),
        _ => node,
    }
}

fn number_latex(number: &Number) -> String {
    let mut text = number.integer.clone();
    if number.point {
        if text.is_empty() {
            text.push('0');
        }
        text.push_str(if number.comma { "{,}" } else { "." });
        text.push_str(&number.fraction);
    }
    if let Some(exponent) = number.exponent {
        text.push_str(&format!("\\times10^{{{exponent}}}"));
    }
    text
}

/// Writes two factors side by side. A command name followed by a letter needs
/// a space, or `\pi` and `e` would merge into the unknown command `\pie`.
pub fn juxtaposed(left: &str, right: &str) -> String {
    let command_end = left.rfind('\\').is_some_and(|start| {
        let name = &left[start + 1..];
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic())
    });
    if command_end && right.starts_with(|c: char| c.is_ascii_alphabetic()) {
        format!("{left} {right}")
    } else if left.ends_with('d') && right.starts_with(['x', 'y', 't']) {
        // Together they would be a differential.
        format!("{left}\\,{right}")
    } else {
        format!("{left}{right}")
    }
}

fn factorial_operand(inner: &Node) -> String {
    let operand = to_latex(inner);
    match inner {
        Node::Number(number) if number.exponent.is_none() => operand,
        Node::Constant(_) | Node::Group(..) | Node::Apply(Function::Abs, _) => operand,
        _ => bracketed(&operand, Bracket::Round),
    }
}

/// An operand with a place of its own in the layout, such as an exponent or a
/// radicand: a missing one shows as a box. After a plain operator nothing is
/// drawn, since the next key would replace it at once.
fn slot(node: &Node) -> String {
    match strip(node) {
        Node::Hole => "\\square".into(),
        _ => to_latex(node),
    }
}

/// An operand after `\int`, `\sum`, `\lim` or `\frac{d}{dx}`: a lone sum
/// needs brackets to belong to the operator as a whole.
fn operand(node: &Node, always: bool) -> String {
    let inner = strip(node);
    let latex = slot(inner);
    let sum = matches!(inner, Node::Add(..) | Node::Subtract(..) | Node::Negate(_) | Node::Plus(_));
    if always || sum { bracketed(&latex, Bracket::Round) } else { latex }
}

pub(crate) fn relation_latex(relation: Relation) -> &'static str {
    match relation {
        Relation::Equal => "=",
        Relation::Less => "<",
        Relation::LessEqual => "\\le ",
        Relation::Greater => ">",
        Relation::GreaterEqual => "\\ge ",
        Relation::NotEqual => "\\ne ",
    }
}

fn call_latex(operation: Operation, variable: Option<char>, side: Side, arguments: &[Node]) -> String {
    let body = arguments.first().unwrap_or(&Node::Hole);
    let variable = variable.unwrap_or_else(|| main_variable(body));
    let bound = |index: usize| arguments.get(index).map_or_else(|| "\\square".into(), |node| slot(strip(node)));
    match operation {
        Operation::Piecewise => {
            let rows: Vec<String> = arguments
                .chunks(2)
                .map(|pair| match pair {
                    [value, condition] => format!("{}&{}", to_latex(value), to_latex(condition)),
                    _ => format!("{}&\\text{{otherwise}}", to_latex(&pair[0])),
                })
                .collect();
            format!("\\begin{{cases}}{}\\end{{cases}}", rows.join("\\\\"))
        }
        Operation::Derivative => match arguments.get(1) {
            Some(order) => {
                let order = slot(strip(order));
                format!("\\frac{{d^{{{order}}}}}{{d{variable}^{{{order}}}}}{}", operand(body, true))
            }
            None => format!("\\frac{{d}}{{d{variable}}}{}", operand(body, true)),
        },
        Operation::Integral if arguments.len() < 2 => {
            format!("\\int {}\\,d{variable}", operand(body, false))
        }
        Operation::Integral => {
            format!("\\int_{{{}}}^{{{}}}{}\\,d{variable}", bound(1), bound(2), operand(body, false))
        }
        Operation::Limit => {
            let mark = match side {
                Side::Both => "",
                Side::Left => "^{-}",
                Side::Right => "^{+}",
            };
            format!("\\lim_{{{variable}\\to {}{mark}}}{}", bound(1), operand(body, false))
        }
        Operation::Sum | Operation::Product => {
            let symbol = if operation == Operation::Sum { "\\sum" } else { "\\prod" };
            format!("{symbol}_{{{variable}={}}}^{{{}}}{}", bound(1), bound(2), operand(body, false))
        }
        Operation::Solve => to_latex(body),
        Operation::Conjugate => format!("\\overline{{{}}}", slot(strip(body))),
        Operation::Binomial => format!("\\binom{{{}}}{{{}}}", bound(0), bound(1)),
        _ => {
            let name = match operation {
                Operation::Gcd => "\\gcd".into(),
                Operation::Min => "\\min".into(),
                Operation::Max => "\\max".into(),
                Operation::Permutations => "\\operatorname{nPr}".into(),
                Operation::Determinant => "\\det".into(),
                Operation::Totient => "\\varphi".into(),
                Operation::Argument => "\\arg".into(),
                Operation::Gamma => "\\Gamma".into(),
                Operation::RealPart => "\\operatorname{Re}".into(),
                Operation::ImaginaryPart => "\\operatorname{Im}".into(),
                _ => format!("\\operatorname{{{}}}", operation.name()),
            };
            // A matrix brings its own brackets.
            if let ([only], true) = (arguments, operation.takes_matrix()) {
                if matches!(strip(only), Node::Matrix { .. }) {
                    return format!("{name}{}", to_latex(strip(only)));
                }
            }
            let list: Vec<String> = arguments.iter().map(slot).collect();
            applied(&name, &list.join(";\\,"))
        }
    }
}

/// Whether it is written as a name and a matrix without brackets around: det[…].
/// Whether a product written with its sign is shown without it: a×x is ax,
/// while 2×3 and x×2 need it.
fn goes_without_sign(a: &Node, b: &Node, left: &str, right: &str) -> bool {
    fn has_letter(node: &Node) -> bool {
        matches!(node, Node::Variable(_) | Node::Constant(_) | Node::Imaginary)
            || node.children().into_iter().any(has_letter)
    }
    let mut last = a;
    while let Node::Multiply(_, next, _) = last {
        last = next;
    }
    let mut first = b;
    while let Node::Multiply(next, ..) = first {
        first = next;
    }
    let closed = |node: &Node| match node {
        Node::Variable(_) | Node::Constant(_) | Node::Imaginary | Node::Number(_) => true,
        Node::Group(inner, _) => !matches!(**inner, Node::Matrix { .. }),
        Node::Power(base, _) => {
            matches!(
                **base,
                Node::Variable(_) | Node::Constant(_) | Node::Imaginary | Node::Number(_) | Node::Group(..)
            )
        }
        Node::Apply(Function::Abs | Function::Sqrt, _) | Node::Root { .. } => true,
        Node::Divide(_, _, style) => !matches!(style, Quotient::Obelus | Quotient::Colon),
        _ => false,
    };
    // 2×(1/x) would be read as a mixed number.
    let mixed = matches!(last, Node::Number(_)) && right.starts_with("\\frac");
    let opens = closed(first) || matches!(first, Node::Apply(..) | Node::Log { .. });
    let sign_first = |latex: &str| latex.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
    (has_letter(last) || has_letter(first))
        && closed(last)
        && opens
        && !mixed
        && !sign_first(right)
        && !hides_a_name(left, right)
}

/// Whether letters that meet would spell a name, as p·i does.
fn hides_a_name(left: &str, right: &str) -> bool {
    let start = left
        .rfind(|c: char| !c.is_ascii_alphabetic())
        .map_or(0, |at| at + left[at..].chars().next().map_or(1, char::len_utf8));
    if left[..start].ends_with('\\') {
        return false;
    }
    let before = &left[start..];
    let after: String = right.chars().take_while(char::is_ascii_alphabetic).collect();
    let run = format!("{before}{after}").to_ascii_lowercase();
    (0..before.len())
        .any(|from| NAMES.iter().any(|(name, _)| run[from..].starts_with(name) && from + name.len() > before.len()))
}

/// Whether letters written together are read as their product, with what follows them.
pub fn reads_as_product(run: &str, next: Option<char>) -> bool {
    // The constant C of an answer cannot be typed, and hides no name.
    let run = run.trim_start_matches('C');
    let apart = run.chars().map(String::from).collect::<Vec<_>>().join("·");
    let after = match next {
        Some('(') => "(x)",
        Some('^') => "^2",
        _ => "",
    };
    match (parse(&format!("{run}{after}")), parse(&format!("{apart}{after}"))) {
        (Ok(together), Ok(apart)) => to_latex(&together) == to_latex(&apart),
        _ => false,
    }
}

fn ends_in_matrix(node: &Node) -> bool {
    match node {
        Node::Call { operation, arguments, .. } => {
            operation.takes_matrix() && matches!(&arguments[..], [only] if matches!(strip(only), Node::Matrix { .. }))
        }
        _ => false,
    }
}

fn grid(node: &Node) -> String {
    let Node::Matrix { rows, cells } = node else { return to_latex(node) };
    let lines = cells.chunks(cells.len() / rows).map(|row| row.iter().map(slot).collect::<Vec<_>>().join("&"));
    format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", lines.collect::<Vec<_>>().join("\\\\"))
}

/// The unknown an operation acts on when none is named: `x` if it is there,
/// else the first of the other usual names.
pub fn main_variable(node: &Node) -> char {
    preferred(&node.variables())
}

pub fn preferred(variables: &[char]) -> char {
    variables.iter().copied().min_by_key(|name| preference(*name)).unwrap_or('x')
}

/// Where a letter stands among the unknowns to solve for.
pub fn preference(name: char) -> usize {
    let order = "xyztnkuvwabcpqrsmlhgjθαβγδελμρστφω";
    order.chars().position(|other| other == name).unwrap_or(order.len())
}

pub fn to_latex(node: &Node) -> String {
    match node {
        Node::Variable(name) => letter_latex(*name),
        Node::Imaginary => "i".into(),
        Node::Infinity => "\\infty".into(),
        Node::Degrees(inner) => format!("{}^{{\\circ}}", to_latex(inner)),
        Node::Sexagesimal { degrees, minutes, seconds } => {
            let part = |number: &Option<Number>, mark: &str| {
                number.as_ref().map_or(String::new(), |number| format!("{}{mark}", number_latex(number)))
            };
            format!("{}^{{\\circ}}{}{}", number_latex(degrees), part(minutes, "'"), part(seconds, "''"))
        }
        Node::Call { operation, variable, side, arguments } => call_latex(*operation, *variable, *side, arguments),
        Node::Compare(a, relation, b) => {
            format!("{}{}{}", to_latex(a), relation_latex(*relation), to_latex(b))
        }
        Node::Chain(first, rest) => rest.iter().fold(to_latex(first), |latex, (relation, node)| {
            format!("{latex}{}{}", relation_latex(*relation), to_latex(node))
        }),
        Node::System(relations) => {
            let lines: Vec<String> = relations.iter().map(to_latex).collect();
            format!("\\begin{{cases}}{}\\end{{cases}}", lines.join("\\\\"))
        }
        Node::Apply(Function::Floor, a) => format!("\\left\\lfloor {}\\right\\rfloor ", slot(strip(a))),
        Node::Apply(Function::Ceil, a) => format!("\\left\\lceil {}\\right\\rceil ", slot(strip(a))),
        Node::Hole => "{}".into(),
        Node::Open(inner, bracket) => {
            let open = if *bracket == Bracket::Square { "[" } else { "(" };
            let inner = to_latex(inner);
            if is_flat(&inner) {
                format!("\\mathopen{{{open}}}{inner}")
            } else {
                format!("\\left{open}{inner}\\right.")
            }
        }
        Node::Number(number) => number_latex(number),
        Node::Constant(Constant::Pi) => "\\pi".into(),
        Node::Constant(Constant::E) => "e".into(),
        // A matrix brings its own brackets.
        Node::Group(inner, _) if matches!(**inner, Node::Matrix { .. }) => to_latex(inner),
        Node::Group(inner, bracket) => bracketed(&to_latex(inner), *bracket),
        Node::Negate(inner) => format!("-{}", to_latex(inner)),
        Node::Plus(inner) => format!("+{}", to_latex(inner)),
        Node::Add(a, b) => format!("{}+{}", to_latex(a), to_latex(b)),
        Node::Subtract(a, b) => format!("{}-{}", to_latex(a), to_latex(b)),
        Node::Multiply(a, b, style) => {
            let (mut left, right) = (to_latex(a), to_latex(b));
            if ends_in_matrix(a) && right.starts_with("\\begin{bmatrix}") {
                left = bracketed(&left, Bracket::Round);
            }
            match style {
                Product::Times | Product::Dot if goes_without_sign(a, b, &left, &right) => juxtaposed(&left, &right),
                Product::Times => format!("{left}\\times {right}"),
                Product::Dot => format!("{left}\\cdot {right}"),
                Product::Implicit => juxtaposed(&left, &right),
            }
        }
        Node::Divide(a, b, style) => match style {
            Quotient::Obelus => format!("{}\\div {}", to_latex(a), to_latex(b)),
            Quotient::Colon => format!("{}:{}", to_latex(a), to_latex(b)),
            _ => format!("\\frac{{{}}}{{{}}}", slot(strip(a)), slot(strip(b))),
        },
        Node::Power(base, exponent) => {
            let base_latex = slot(base);
            let base_latex = match base.as_ref() {
                Node::Divide(_, _, Quotient::Slash | Quotient::Fraction) | Node::Power(..) | Node::Percent(_) => {
                    bracketed(&base_latex, Bracket::Round)
                }
                // 1E2^2: the literal already carries an exponent.
                Node::Number(number) if number.exponent.is_some() => bracketed(&base_latex, Bracket::Round),
                // det[…]² would be read as the determinant of the square.
                base if ends_in_matrix(base) => bracketed(&base_latex, Bracket::Round),
                _ => base_latex,
            };
            format!("{base_latex}^{{{}}}", slot(strip(exponent)))
        }
        Node::Percent(inner) => format!("{}\\%", to_latex(inner)),
        Node::Factorial(inner) => format!("{}!", factorial_operand(inner)),
        Node::DoubleFactorial(inner) => format!("{}!!", factorial_operand(inner)),
        Node::Apply(Function::Abs, argument) => absolute(&slot(strip(argument))),
        Node::Apply(Function::Sqrt, radicand) => format!("\\sqrt{{{}}}", slot(strip(radicand))),
        Node::Apply(function, argument) => applied(function_name(*function), &slot(argument)),
        Node::Log { base, argument } => {
            let name = match base {
                Some(base) => format!("\\log_{{{}}}", slot(strip(base))),
                None => "\\log".into(),
            };
            applied(&name, &slot(argument))
        }
        Node::Matrix { .. } => grid(node),
        Node::Transpose(inner) => format!("{}^{{T}}", to_latex(inner)),
        Node::Root { index, radicand } => {
            format!("\\sqrt[{}]{{{}}}", slot(strip(index)), slot(strip(radicand)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latex(source: &str) -> String {
        to_latex(&parse(source).unwrap())
    }

    fn error(source: &str) -> String {
        parse(source).unwrap_err().to_string()
    }

    #[test]
    fn names_split_into_known_words() {
        assert_eq!(latex("esin(30)"), "e\\sin(30)");
        assert_eq!(latex("2pie"), "2\\pi e");
        assert_eq!(latex("1E2^2"), "\\left(1\\times10^{2}\\right)^{2}");
        assert_eq!(latex("xsin(x)+2ax"), "x\\sin(x)+2ax");
        assert!(error("sen(30)").starts_with("Unsupported name: sen"));
        assert!(error("2+tg(30)").starts_with("Unsupported name: tg"));
    }

    #[test]
    fn latex_input_round_trips() {
        assert_eq!(latex("\\sqrt[3]{27}"), "\\sqrt[3]{27}");
        assert_eq!(latex("\\frac{1}{2}\\cdot\\left(3+4\\right)"), "\\frac{1}{2}\\cdot (3+4)");
        assert_eq!(latex("\\log_{2}(8)"), "\\log_{2}(8)");
        assert_eq!(latex("2e+3"), "2e+3");
        assert_eq!(latex("1/2^3"), "\\frac{1}{2^{3}}");
        assert_eq!(latex("sin((1+2)/3)"), "\\sin\\!\\left(\\frac{1+2}{3}\\right)");
    }

    #[test]
    fn operations_read_as_calls_and_as_latex() {
        for (call, typeset) in [
            ("diff(x^2)", "\\frac{d}{dx}(x^2)"),
            ("int(x^2;0;1)", "\\int_{0}^{1}x^2\\,dx"),
            ("int(t+1;t)", "\\int (t+1)\\,dt"),
            ("sum(n^2;n;1;10)", "\\sum_{n=1}^{10}n^2"),
            ("lim(1/x;0+)", "\\lim_{x\\to 0^{+}}\\frac{1}{x}"),
            ("ncr(5;2)", "\\binom{5}{2}"),
            ("floor(x)", "⌊x⌋"),
        ] {
            assert_eq!(latex(call), latex(typeset), "{call}");
        }
        assert_eq!(latex("x²=4"), "x^{2}=4");
        assert_eq!(latex("x+y=3;x-y=1"), "\\begin{cases}x+y=3\\\\x-y=1\\end{cases}");
        assert!(error("lim(x)").starts_with("Wrong number of arguments: lim"));
        assert!(error("∫x").starts_with("Close the integral"));
    }

    #[test]
    fn drafts_show_what_is_missing() {
        let draft = |source: &str| to_latex(&parse_draft(source).unwrap());
        assert_eq!(draft("root(;3)"), "\\sqrt[3]{\\square}");
        assert_eq!(draft("root(8;)"), "\\sqrt[\\square]{8}");
        assert_eq!(draft("2+sin()"), "2+\\sin(\\square)");
        assert_eq!(draft("e^"), "e^{\\square}");
        assert_eq!(draft("1/"), "\\frac{1}{\\square}");
        assert_eq!(draft("12×"), "12\\times {}");
        assert_eq!(draft("2(3+4"), "2\\mathopen{(}3+4");
        assert_eq!(draft("|1/2"), "\\left|\\frac{1}{2}\\right|");
        assert_eq!(draft("log_2()"), "\\log_{2}(\\square)");
        assert_eq!(draft("sin(30)/2"), latex("sin(30)/2"));
        assert!(parse_draft("2)").is_err());
        assert!(parse("sin()").is_err() && parse("2+").is_err());
    }

    #[test]
    fn diagnostics_name_the_problem() {
        assert_eq!(error("2 3"), "Missing operator between numbers (position 3).");
        assert_eq!(error("(1+2"), "Expected ')' (position 5).");
        assert_eq!(error("sin 30"), "The function requires an argument in parentheses (position 5).");
        assert_eq!(error("log2(8)"), "Write the base after a semicolon: log(x;b) (position 4).");
        assert!(parse("-(2)").unwrap().is_number_literal());
    }
}
