// SPDX-License-Identifier: GPL-3.0-only
//! Kotlin-facing mirror of the axioma-core API. Types are duplicated here so
//! the core stays free of binding concerns and can also target WASM.

use axioma_core as core;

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

#[uniffi::export]
pub fn calculate(
    source: String,
    angle: AngleUnit,
    format: ResultFormat,
    digits: u32,
) -> Result<Calculation, EngineError> {
    let options = core::Options {
        angle: angle.into(),
        format: match format {
            ResultFormat::Exact => core::ResultFormat::Exact,
            ResultFormat::Numerical => core::ResultFormat::Numerical,
        },
        digits: digits as usize,
    };
    let c = core::calculate(&source, options)?;
    Ok(Calculation {
        exact: c.exact,
        precise: c.precise,
        display: c.display,
        continuation: c.continuation,
        text: c.text,
        latex: c.latex,
        exact_display: c.exact_display,
        notice: c.notice.into(),
    })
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
}

#[derive(uniffi::Record)]
pub struct Mark {
    pub kind: MarkKind,
    pub x: f64,
    pub y: f64,
}

#[derive(uniffi::Record)]
pub struct Trace {
    pub branches: Vec<Vec<f64>>,
    pub asymptotes: Vec<f64>,
    pub marks: Vec<Mark>,
}

#[derive(uniffi::Object)]
pub struct Curve(core::Curve);

#[uniffi::export]
impl Curve {
    #[uniffi::constructor]
    pub fn new(source: String, angle: AngleUnit) -> Result<Self, EngineError> {
        Ok(Self(core::Curve::new(&source, angle.into())?))
    }

    pub fn at(&self, x: f64) -> f64 {
        self.0.at(x)
    }

    pub fn trace(&self, view: Viewport) -> Trace {
        let Viewport { left, right, bottom, top, width, height } = view;
        let trace = self.0.trace(core::Viewport { left, right, bottom, top, width, height });
        let mark = |mark: core::Mark| Mark {
            kind: match mark.kind {
                core::MarkKind::Zero => MarkKind::Zero,
                core::MarkKind::Minimum => MarkKind::Minimum,
                core::MarkKind::Maximum => MarkKind::Maximum,
                core::MarkKind::Intercept => MarkKind::Intercept,
            },
            x: mark.x,
            y: mark.y,
        };
        Trace {
            branches: trace.branches,
            asymptotes: trace.asymptotes,
            marks: trace.marks.into_iter().map(mark).collect(),
        }
    }
}

#[uniffi::export]
pub fn engine_version() -> String {
    core::VERSION.to_owned()
}
