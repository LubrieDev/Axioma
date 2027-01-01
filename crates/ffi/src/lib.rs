// SPDX-License-Identifier: GPL-3.0-only
//! Kotlin-facing mirror of the axioma-core API. Types are duplicated here so
//! the core stays free of binding concerns and can also target WASM.

use axioma_core as core;
use std::collections::HashMap;
use std::sync::Arc;

uniffi::setup_scaffolding!();

#[derive(uniffi::Enum)]
pub enum AngleUnit {
    Radians,
    Degrees,
}

#[derive(uniffi::Enum)]
pub enum ResultFormat {
    Exact,
    Numerical,
}

#[derive(uniffi::Record)]
pub struct Formula {
    pub latex: String,
    pub number_literal: bool,
}

#[derive(uniffi::Record)]
pub struct Calculation {
    pub exact: String,
    pub precise: String,
    pub display: String,
    pub continuation: String,
    pub text: String,
    pub latex: String,
    pub exact_display: bool,
    pub notice: Notice,
    /// The letter of `5→a`, and what to keep in it.
    pub letter: Option<String>,
    pub value: String,
    /// The letters read with a value kept before.
    pub used: Vec<String>,
}

#[derive(uniffi::Enum)]
pub enum Notice {
    None,
    Quadrature,
    Searched,
    NoSolution,
    AllReals,
    Holds,
    Fails,
    Circle,
    Ellipse,
    Parabola,
    Hyperbola,
    Point,
    Lines,
}

#[derive(Debug, uniffi::Enum)]
pub enum SyntaxIssue {
    Empty,
    Unfinished,
    TooLong,
    TooManyNodes,
    TooDeep,
    RepeatedDecimalMark,
    MissingExponent,
    NumberRange,
    IncompleteCommand,
    ApproximationSign,
    UnsupportedCommand,
    UnsupportedName,
    UnsupportedSymbol,
    UppercaseE,
    Expected,
    Unexpected,
    UnexpectedElement,
    UnexpectedSemicolon,
    AxisLetter,
    MissingOperator,
    MissingOperand,
    MissingBraces,
    MissingArgument,
    RootForm,
    RootIndex,
    LogBase,
    RepeatedLogBase,
    ArgumentCount,
    MissingDifferential,
    MatrixRows,
}

/// Kotlin names the generated exception `EngineException`; `detail`, the
/// English text, avoids clashing with `Throwable.message`.
#[derive(Debug, uniffi::Error)]
pub enum EngineError {
    Syntax { detail: String, issue: SyntaxIssue, token: String, position: u32 },
    Undefined,
    Indeterminate,
    NotReal,
    OutOfRange,
    Divergent,
    NotSupported,
    ResourceLimit,
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for EngineError {}

impl From<core::SyntaxIssue> for SyntaxIssue {
    fn from(issue: core::SyntaxIssue) -> Self {
        match issue {
            core::SyntaxIssue::Empty => Self::Empty,
            core::SyntaxIssue::Unfinished => Self::Unfinished,
            core::SyntaxIssue::TooLong => Self::TooLong,
            core::SyntaxIssue::TooManyNodes => Self::TooManyNodes,
            core::SyntaxIssue::TooDeep => Self::TooDeep,
            core::SyntaxIssue::RepeatedDecimalMark => Self::RepeatedDecimalMark,
            core::SyntaxIssue::MissingExponent => Self::MissingExponent,
            core::SyntaxIssue::NumberRange => Self::NumberRange,
            core::SyntaxIssue::IncompleteCommand => Self::IncompleteCommand,
            core::SyntaxIssue::ApproximationSign => Self::ApproximationSign,
            core::SyntaxIssue::UnsupportedCommand => Self::UnsupportedCommand,
            core::SyntaxIssue::UnsupportedName => Self::UnsupportedName,
            core::SyntaxIssue::UnsupportedSymbol => Self::UnsupportedSymbol,
            core::SyntaxIssue::UppercaseE => Self::UppercaseE,
            core::SyntaxIssue::Expected => Self::Expected,
            core::SyntaxIssue::Unexpected => Self::Unexpected,
            core::SyntaxIssue::UnexpectedElement => Self::UnexpectedElement,
            core::SyntaxIssue::UnexpectedSemicolon => Self::UnexpectedSemicolon,
            core::SyntaxIssue::AxisLetter => Self::AxisLetter,
            core::SyntaxIssue::MissingOperator => Self::MissingOperator,
            core::SyntaxIssue::MissingOperand => Self::MissingOperand,
            core::SyntaxIssue::MissingBraces => Self::MissingBraces,
            core::SyntaxIssue::MissingArgument => Self::MissingArgument,
            core::SyntaxIssue::RootForm => Self::RootForm,
            core::SyntaxIssue::RootIndex => Self::RootIndex,
            core::SyntaxIssue::LogBase => Self::LogBase,
            core::SyntaxIssue::RepeatedLogBase => Self::RepeatedLogBase,
            core::SyntaxIssue::ArgumentCount => Self::ArgumentCount,
            core::SyntaxIssue::MissingDifferential => Self::MissingDifferential,
            core::SyntaxIssue::MatrixRows => Self::MatrixRows,
        }
    }
}

impl From<core::EvaluationError> for EngineError {
    fn from(error: core::EvaluationError) -> Self {
        let detail = error.to_string();
        match error {
            core::EvaluationError::Syntax { position, issue, token } => {
                Self::Syntax { detail, issue: issue.into(), token, position }
            }
            core::EvaluationError::Undefined => Self::Undefined,
            core::EvaluationError::Indeterminate => Self::Indeterminate,
            core::EvaluationError::NotReal => Self::NotReal,
            core::EvaluationError::OutOfRange => Self::OutOfRange,
            core::EvaluationError::Divergent => Self::Divergent,
            core::EvaluationError::NotSupported => Self::NotSupported,
            core::EvaluationError::ResourceLimit => Self::ResourceLimit,
        }
    }
}

impl From<AngleUnit> for core::AngleUnit {
    fn from(angle: AngleUnit) -> Self {
        match angle {
            AngleUnit::Radians => Self::Radians,
            AngleUnit::Degrees => Self::Degrees,
        }
    }
}

impl From<core::Notice> for Notice {
    fn from(notice: core::Notice) -> Self {
        match notice {
            core::Notice::None => Self::None,
            core::Notice::Quadrature => Self::Quadrature,
            core::Notice::Searched => Self::Searched,
            core::Notice::NoSolution => Self::NoSolution,
            core::Notice::AllReals => Self::AllReals,
            core::Notice::Holds => Self::Holds,
            core::Notice::Fails => Self::Fails,
            core::Notice::Circle => Self::Circle,
            core::Notice::Ellipse => Self::Ellipse,
            core::Notice::Parabola => Self::Parabola,
            core::Notice::Hyperbola => Self::Hyperbola,
            core::Notice::Point => Self::Point,
            core::Notice::Lines => Self::Lines,
        }
    }
}

#[uniffi::export]
pub fn parse(source: String) -> Result<Formula, EngineError> {
    let formula = core::parse(&source)?;
    Ok(Formula { latex: formula.latex, number_literal: formula.number_literal })
}

/// LaTeX for input still being typed, or `None` when it cannot be laid out.
#[uniffi::export]
pub fn draft(source: String) -> Option<String> {
    core::draft(&source).ok()
}

fn options(angle: AngleUnit, format: ResultFormat, digits: u32) -> core::Options {
    core::Options {
        angle: angle.into(),
        format: match format {
            ResultFormat::Exact => core::ResultFormat::Exact,
            ResultFormat::Numerical => core::ResultFormat::Numerical,
        },
        digits: digits as usize,
    }
}

/// Letters and what they are worth, in alphabetical order.
fn kept(stored: HashMap<String, String>) -> Vec<core::Stored> {
    let mut all: Vec<core::Stored> = stored
        .into_iter()
        .filter_map(|(name, value)| Some(core::Stored { letter: name.chars().next()?, value }))
        .collect();
    all.sort_by_key(|one| one.letter);
    all
}

#[uniffi::export]
pub fn calculate(
    source: String,
    angle: AngleUnit,
    format: ResultFormat,
    digits: u32,
    stored: HashMap<String, String>,
) -> Result<Calculation, EngineError> {
    let c = core::calculate_with(&source, options(angle, format, digits), &kept(stored))?;
    Ok(Calculation {
        exact: c.exact,
        precise: c.precise,
        display: c.display,
        continuation: c.continuation,
        text: c.text,
        latex: c.latex,
        exact_display: c.exact_display,
        notice: c.notice.into(),
        letter: c.kept.as_ref().map(|kept| kept.letter.to_string()),
        value: c.kept.map_or_else(String::new, |kept| kept.value),
        used: c.used.into_iter().map(|one| one.letter.to_string()).collect(),
    })
}

#[derive(uniffi::Enum)]
pub enum Rule {
    Given,
    Result,
    NextDerivative,
    Linearity,
    PowerRule,
    KnownDerivative,
    ProductRule,
    QuotientRule,
    ChainRule,
    LogarithmicDerivative,
    KnownIntegral,
    ChangeOfVariable,
    ByParts,
    PartialFractions,
    Antiderivative,
    Barrow,
    Simplify,
    DirectSubstitution,
    Indeterminate,
    LHopital,
    ValuesAtPoint,
    Terms,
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
    AugmentedMatrix,
    RowOperations,
    Cofactors,
    CharacteristicPolynomial,
    Division,
    Prime,
    RationalRoot,
    Mean,
    Deviations,
    Sums,
    NormalEquations,
    Linearise,
    Centre,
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
    GeneralSolution,
    InitialConditions,
    AngleSum,
    CosineRule,
    SineRule,
    Area,
    NoTriangle,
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
    PartialDerivative,
    Eigenvectors,
    BothSides,
    EachPiece,
    Continuity,
    SlopesFromEachSide,
    FromEachSide,
    SplitIntegral,
    GramSchmidt,
    JordanChains,
    Elimination,
    LeastSquares,
}

impl From<core::Rule> for Rule {
    fn from(rule: core::Rule) -> Self {
        match rule {
            core::Rule::Given => Self::Given,
            core::Rule::Result => Self::Result,
            core::Rule::NextDerivative => Self::NextDerivative,
            core::Rule::Linearity => Self::Linearity,
            core::Rule::PowerRule => Self::PowerRule,
            core::Rule::KnownDerivative => Self::KnownDerivative,
            core::Rule::ProductRule => Self::ProductRule,
            core::Rule::QuotientRule => Self::QuotientRule,
            core::Rule::ChainRule => Self::ChainRule,
            core::Rule::LogarithmicDerivative => Self::LogarithmicDerivative,
            core::Rule::KnownIntegral => Self::KnownIntegral,
            core::Rule::ChangeOfVariable => Self::ChangeOfVariable,
            core::Rule::ByParts => Self::ByParts,
            core::Rule::PartialFractions => Self::PartialFractions,
            core::Rule::Antiderivative => Self::Antiderivative,
            core::Rule::Barrow => Self::Barrow,
            core::Rule::Simplify => Self::Simplify,
            core::Rule::DirectSubstitution => Self::DirectSubstitution,
            core::Rule::Indeterminate => Self::Indeterminate,
            core::Rule::LHopital => Self::LHopital,
            core::Rule::ValuesAtPoint => Self::ValuesAtPoint,
            core::Rule::Terms => Self::Terms,
            core::Rule::StandardForm => Self::StandardForm,
            core::Rule::Isolate => Self::Isolate,
            core::Rule::InverseFunction => Self::InverseFunction,
            core::Rule::Coefficients => Self::Coefficients,
            core::Rule::Discriminant => Self::Discriminant,
            core::Rule::QuadraticFormula => Self::QuadraticFormula,
            core::Rule::ZeroProduct => Self::ZeroProduct,
            core::Rule::CriticalPoints => Self::CriticalPoints,
            core::Rule::NotAllowed => Self::NotAllowed,
            core::Rule::CompleteSquare => Self::CompleteSquare,
            core::Rule::AugmentedMatrix => Self::AugmentedMatrix,
            core::Rule::RowOperations => Self::RowOperations,
            core::Rule::Cofactors => Self::Cofactors,
            core::Rule::CharacteristicPolynomial => Self::CharacteristicPolynomial,
            core::Rule::Division => Self::Division,
            core::Rule::Prime => Self::Prime,
            core::Rule::RationalRoot => Self::RationalRoot,
            core::Rule::Mean => Self::Mean,
            core::Rule::Deviations => Self::Deviations,
            core::Rule::Sums => Self::Sums,
            core::Rule::NormalEquations => Self::NormalEquations,
            core::Rule::Linearise => Self::Linearise,
            core::Rule::Centre => Self::Centre,
            core::Rule::DirectIntegration => Self::DirectIntegration,
            core::Rule::LinearEquation => Self::LinearEquation,
            core::Rule::IntegratingFactor => Self::IntegratingFactor,
            core::Rule::Separate => Self::Separate,
            core::Rule::ConstantSolutions => Self::ConstantSolutions,
            core::Rule::Bernoulli => Self::Bernoulli,
            core::Rule::ExactEquation => Self::ExactEquation,
            core::Rule::Homogeneous => Self::Homogeneous,
            core::Rule::Substitution => Self::Substitution,
            core::Rule::CharacteristicEquation => Self::CharacteristicEquation,
            core::Rule::HomogeneousSolution => Self::HomogeneousSolution,
            core::Rule::ParticularSolution => Self::ParticularSolution,
            core::Rule::GeneralSolution => Self::GeneralSolution,
            core::Rule::InitialConditions => Self::InitialConditions,
            core::Rule::AngleSum => Self::AngleSum,
            core::Rule::CosineRule => Self::CosineRule,
            core::Rule::SineRule => Self::SineRule,
            core::Rule::Area => Self::Area,
            core::Rule::NoTriangle => Self::NoTriangle,
            core::Rule::Formula => Self::Formula,
            core::Rule::Standardise => Self::Standardise,
            core::Rule::NormalCurve => Self::NormalCurve,
            core::Rule::CriticalValue => Self::CriticalValue,
            core::Rule::Freedom => Self::Freedom,
            core::Rule::StandardError => Self::StandardError,
            core::Rule::Margin => Self::Margin,
            core::Rule::Hypothesis => Self::Hypothesis,
            core::Rule::Statistic => Self::Statistic,
            core::Rule::PValue => Self::PValue,
            core::Rule::InOrder => Self::InOrder,
            core::Rule::Median => Self::Median,
            core::Rule::LowerHalf => Self::LowerHalf,
            core::Rule::UpperHalf => Self::UpperHalf,
            core::Rule::PartialDerivative => Self::PartialDerivative,
            core::Rule::Eigenvectors => Self::Eigenvectors,
            core::Rule::BothSides => Self::BothSides,
            core::Rule::EachPiece => Self::EachPiece,
            core::Rule::Continuity => Self::Continuity,
            core::Rule::SlopesFromEachSide => Self::SlopesFromEachSide,
            core::Rule::FromEachSide => Self::FromEachSide,
            core::Rule::SplitIntegral => Self::SplitIntegral,
            core::Rule::GramSchmidt => Self::GramSchmidt,
            core::Rule::JordanChains => Self::JordanChains,
            core::Rule::Elimination => Self::Elimination,
            core::Rule::LeastSquares => Self::LeastSquares,
        }
    }
}

#[derive(uniffi::Record)]
pub struct Step {
    pub rule: Rule,
    pub latex: String,
}

/// How the result is reached, one line after another.
#[uniffi::export]
pub fn steps(
    source: String,
    angle: AngleUnit,
    format: ResultFormat,
    digits: u32,
    stored: HashMap<String, String>,
) -> Result<Vec<Step>, EngineError> {
    let steps = core::steps_with(&source, options(angle, format, digits), &kept(stored))?;
    Ok(steps.into_iter().map(|step| Step { rule: step.rule.into(), latex: step.latex }).collect())
}

#[derive(uniffi::Record)]
pub struct Viewport {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(uniffi::Enum)]
pub enum MarkKind {
    Zero,
    Minimum,
    Maximum,
    Intercept,
    Isolated,
    Included,
    Excluded,
}

#[derive(uniffi::Record)]
pub struct Mark {
    pub kind: MarkKind,
    pub x: f64,
    pub y: f64,
}

/// Which cells of a grid over the window are inside, one byte each, from the top.
#[derive(uniffi::Record)]
pub struct Region {
    pub columns: u32,
    pub rows: u32,
    pub cells: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct Trace {
    pub branches: Vec<Vec<f64>>,
    pub dashed: Vec<Vec<f64>>,
    pub asymptotes: Vec<f64>,
    pub marks: Vec<Mark>,
    pub region: Option<Region>,
}

#[derive(uniffi::Record)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(uniffi::Object)]
pub struct Curve(core::Curve);

impl From<Viewport> for core::Viewport {
    fn from(view: Viewport) -> Self {
        let Viewport { left, right, bottom, top, width, height } = view;
        Self { left, right, bottom, top, width, height }
    }
}

#[uniffi::export]
impl Curve {
    /// The letters other than x and y take their value from `values`, or 1.
    #[uniffi::constructor]
    pub fn new(source: String, angle: AngleUnit, values: HashMap<String, f64>) -> Result<Self, EngineError> {
        let values: Vec<_> = values.iter().filter_map(|(name, value)| Some((name.chars().next()?, *value))).collect();
        Ok(Self(core::Curve::new(&source, angle.into(), &values)?))
    }

    pub fn latex(&self) -> String {
        self.0.latex().to_owned()
    }

    /// Whether every x has at most one y.
    pub fn is_function(&self) -> bool {
        self.0.is_function()
    }

    pub fn at(&self, x: f64) -> f64 {
        self.0.at(x)
    }

    pub fn trace(&self, view: Viewport) -> Trace {
        let trace = self.0.trace(view.into());
        let mark = |mark: core::Mark| Mark {
            kind: match mark.kind {
                core::MarkKind::Zero => MarkKind::Zero,
                core::MarkKind::Minimum => MarkKind::Minimum,
                core::MarkKind::Maximum => MarkKind::Maximum,
                core::MarkKind::Intercept => MarkKind::Intercept,
                core::MarkKind::Isolated => MarkKind::Isolated,
                core::MarkKind::Included => MarkKind::Included,
                core::MarkKind::Excluded => MarkKind::Excluded,
            },
            x: mark.x,
            y: mark.y,
        };
        Trace {
            branches: trace.branches,
            dashed: trace.dashed,
            asymptotes: trace.asymptotes,
            marks: trace.marks.into_iter().map(mark).collect(),
            region: trace.region.map(|region| Region {
                columns: region.columns as u32,
                rows: region.rows as u32,
                cells: region.cells,
            }),
        }
    }

    pub fn crossings(&self, other: Arc<Curve>, view: Viewport) -> Vec<Point> {
        core::crossings(&self.0, &other.0, view.into()).into_iter().map(|(x, y)| Point { x, y }).collect()
    }
}

/// The curves to draw for an input, each as LaTeX.
#[uniffi::export]
pub fn curve_parts(source: String, angle: AngleUnit) -> Result<Vec<String>, EngineError> {
    Ok(core::parts(&source, angle.into())?)
}

/// The letters that need a value before the input can be drawn.
#[uniffi::export]
pub fn letters_with_values(source: String) -> Result<Vec<String>, EngineError> {
    Ok(core::letters_with_values(&source)?)
}

#[uniffi::export]
pub fn engine_version() -> String {
    core::VERSION.to_owned()
}
