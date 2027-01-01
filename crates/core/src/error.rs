// SPDX-License-Identifier: GPL-3.0-only
use std::fmt;

/// What is wrong with the source. The interface words these in its own
/// language; `Display` on the error is the English reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// x and y take no value: `5→x`.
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

/// Diagnostics stay distinct: a syntax error, an unsupported operation or an
/// exhausted budget is never reported as `Undefined`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvaluationError {
    /// `position` counts characters from the start of the source; `token` is
    /// the name or symbol the issue is about, or empty.
    Syntax {
        position: u32,
        issue: SyntaxIssue,
        token: String,
    },
    Undefined,
    Indeterminate,
    NotReal,
    OutOfRange,
    NotSupported,
    /// The integral, sum or limit has no finite or infinite value.
    Divergent,
    /// The value exists, but deciding it needs more work than the engine allows.
    ResourceLimit,
}

impl EvaluationError {
    pub(crate) fn syntax(position: usize, issue: SyntaxIssue) -> Self {
        Self::about(position, issue, "")
    }

    pub(crate) fn about(position: usize, issue: SyntaxIssue, token: impl Into<String>) -> Self {
        Self::Syntax { position: position as u32, issue, token: token.into() }
    }
}

fn describe(issue: SyntaxIssue, token: &str) -> String {
    use SyntaxIssue::*;
    let fixed = match issue {
        Empty => "Enter an expression",
        Unfinished => "The expression is unfinished",
        TooLong => "The expression exceeds 2048 characters",
        TooManyNodes => "The expression exceeds 256 nodes",
        TooDeep => "The expression exceeds 48 levels",
        RepeatedDecimalMark => "A number has only one decimal mark",
        MissingExponent => "Write the exponent after E",
        NumberRange => "Number out of range",
        IncompleteCommand => "Incomplete command",
        ApproximationSign => "Remove the approximation sign",
        UppercaseE => "Write the constant e in lower case",
        AxisLetter => "x and y stay free for functions and equations",
        UnexpectedSemicolon => "A semicolon only separates arguments or the equations of a system",
        UnexpectedElement => "Unexpected element",
        MissingOperator => "Missing operator between numbers",
        MissingOperand => "Expected a number, a function, or an opening parenthesis",
        MissingBraces => "This command takes its arguments in braces",
        MissingArgument => "The function requires an argument in parentheses",
        RootForm => "Write the root as root(x;n)",
        RootIndex => "Write the index after a semicolon: root(x;n)",
        LogBase => "Write the base after a semicolon: log(x;b)",
        MissingDifferential => "Close the integral with its differential, such as dx",
        MatrixRows => "Every row of a matrix needs the same number of entries",
        ArgumentCount => return format!("Wrong number of arguments: {token}"),
        RepeatedLogBase => "Specify the logarithm base only once",
        UnsupportedCommand => return format!("Unsupported command: {token}"),
        UnsupportedName => return format!("Unsupported name: {token}"),
        UnsupportedSymbol => return format!("Unsupported symbol: {token}"),
        Expected => return format!("Expected '{token}'"),
        Unexpected => return format!("Unexpected '{token}'"),
    };
    fixed.to_owned()
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { position, issue, token } => {
                write!(f, "{} (position {}).", describe(*issue, token), position + 1)
            }
            Self::Undefined => f.write_str("Undefined"),
            Self::Indeterminate => f.write_str("Indeterminate"),
            Self::NotReal => f.write_str("Not real"),
            Self::OutOfRange => f.write_str("Out of range"),
            Self::NotSupported => f.write_str("Not supported"),
            Self::Divergent => f.write_str("Diverges"),
            Self::ResourceLimit => f.write_str("Too complex"),
        }
    }
}

impl std::error::Error for EvaluationError {}
