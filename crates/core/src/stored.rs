// SPDX-License-Identifier: GPL-3.0-only
//! Values kept in letters: `5→a` asks for one, and later input reads it.

use crate::expr::{self, lower};
use crate::syntax::{self, Node, Operation};
use crate::{AngleUnit, Calculation, EvaluationError, MAX_SOURCE_CHARS, Options, print};

type Result<T> = std::result::Result<T, EvaluationError>;

/// A letter with its value in calculator syntax, which reads the same in both angle units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub letter: char,
    pub value: String,
}

const ARROWS: [&str; 4] = ["→", "\\to", "\\rightarrow", "->"];

/// The axes stay free: every function, equation and graph is written with them.
fn keeps(letter: char) -> bool {
    !matches!(letter, 'x' | 'y')
}

/// The calculation and the letter it goes to, in `5→a`.
pub fn split(source: &str) -> Option<(&str, char)> {
    let (at, arrow) = ARROWS.iter().filter_map(|arrow| Some((source.rfind(arrow)?, arrow))).max()?;
    // \top is another command.
    if arrow.starts_with('\\') && source[at + arrow.len()..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let Ok(target) = syntax::parse(&source[at + arrow.len()..]) else { return None };
    match *target {
        Node::Variable(letter) if keeps(letter) && !source[..at].trim().is_empty() => Some((&source[..at], letter)),
        _ => None,
    }
}

/// The letter that an operation keeps for itself in its first argument.
fn bound(node: &Node) -> Option<char> {
    use Operation::{ArcLength, Gradient, Implicit, Path, Sequence, ValueAt};
    let Node::Call { operation, variable, arguments, .. } = node else { return None };
    let binds =
        operation.binds_variable() || matches!(operation, ArcLength | ValueAt | Gradient | Implicit | Path | Sequence);
    binds.then(|| variable.unwrap_or_else(|| syntax::main_variable(&arguments[0])))
}

struct Filling<'a> {
    values: &'a [(char, Node)],
    used: Vec<char>,
}

impl Filling<'_> {
    fn fill(&mut self, node: &Node, kept: &[char]) -> Result<Node> {
        if let Node::Variable(name) = node {
            let found = self.values.iter().find(|(letter, _)| letter == name && !kept.contains(name));
            return Ok(match found {
                Some((_, value)) => {
                    self.used.push(*name);
                    Node::Group(Box::new(value.clone()), syntax::Bracket::Round)
                }
                None => node.clone(),
            });
        }
        let own = bound(node);
        node.rebuilt(&mut |place, child| match own {
            // The limits of a sum are outside the reach of its letter.
            Some(own) if place == 0 => self.fill(child, &[kept, &[own]].concat()),
            _ => self.fill(child, kept),
        })
    }
}

/// The input with the values in place of the letters, and the letters that had one.
pub fn fill(node: &Node, stored: &[Stored], degrees: bool) -> Result<(Node, Vec<char>)> {
    let names = node.variables();
    let mut values = Vec::new();
    for Stored { letter, value } in stored.iter().filter(|one| names.contains(&one.letter)) {
        let read = syntax::parse(value)?;
        // Angles inside a value are written for radians.
        let read = if degrees && lower(&read, false).is_ok() {
            syntax::parse(&print::text(&expr::in_degrees(&lower(&read, false)?)?))?
        } else {
            read
        };
        values.push((*letter, *read));
    }
    let mut kept = Vec::new();
    if crate::ode::is_differential(node) {
        kept.push('t');
    }
    // An equation keeps something to solve for, so that a = 5 can still be asked.
    let relation = matches!(node.ungrouped(), Node::Compare(..) | Node::Chain(..) | Node::System(..));
    if relation && node.free_variables().iter().all(|name| values.iter().any(|(letter, _)| letter == name)) {
        kept.push(syntax::main_variable(node));
    }
    let mut filling = Filling { values: &values, used: Vec::new() };
    let filled = filling.fill(node, &kept)?;
    let mut used = filling.used;
    used.sort_unstable();
    used.dedup();
    Ok((filled, used))
}

/// The value of a result, to be written in place of a letter.
pub fn value(node: &Node, found: &Calculation, options: Options) -> Result<String> {
    let degrees = options.angle == AngleUnit::Degrees;
    let text = match lower(node, degrees) {
        Ok(value) if !value.has_unknowns() && !crate::answer::applies(node) => print::text(&value),
        _ => found.continuation.clone(),
    };
    let read = syntax::parse(&text).map_err(|_| EvaluationError::NotSupported)?;
    if !read.variables().is_empty()
        || matches!(read.ungrouped(), Node::Compare(..) | Node::Chain(..) | Node::System(..))
    {
        return Err(EvaluationError::NotSupported);
    }
    if text.chars().count() > MAX_SOURCE_CHARS / 2 { Err(EvaluationError::ResourceLimit) } else { Ok(text) }
}
