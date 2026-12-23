// SPDX-License-Identifier: GPL-3.0-only
//! Own number types: no third-party arithmetic.

pub mod float;
pub mod functions;
mod nat;
mod rational;

pub use float::{Float, Rounding};
pub use nat::Nat;
pub use rational::Rational;
