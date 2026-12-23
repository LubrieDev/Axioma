// SPDX-License-Identifier: GPL-3.0-only
//! `cargo run -p axioma-core --example calc -- [--deg] [--num] EXPRESSION…`
//! prints what the app would show for each expression.

use axioma_core::{AngleUnit, Options, ResultFormat, calculate, parse};

fn main() {
    let mut options = Options::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--deg" => options.angle = AngleUnit::Degrees,
            "--num" => options.format = ResultFormat::Numerical,
            source => {
                let preview = parse(source).map(|formula| formula.latex).unwrap_or_else(|error| error.to_string());
                match calculate(source, options) {
                    Ok(c) => println!(
                        "{source}\n  preview  {preview}\n  shown    {}  [{}]\n  text     {}\n  exact    {}\n  precise  {}\n  continue {}\n",
                        c.latex,
                        if c.exact_display { "=" } else { "≈" },
                        c.text,
                        c.exact,
                        c.precise,
                        c.continuation
                    ),
                    Err(error) => println!("{source}\n  preview  {preview}\n  error    {error}\n"),
                }
            }
        }
    }
}
