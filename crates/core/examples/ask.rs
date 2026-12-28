// SPDX-License-Identifier: GPL-3.0-only
//! Evaluates each line of the standard input: `cargo run --example ask`.
//! A line starting with `deg ` works in degrees, and one with `steps ` shows the working.

use axioma_core::{AngleUnit, Options, calculate, steps};
use std::io::BufRead;

fn main() {
    for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()) {
        let (source, angle) = match line.strip_prefix("deg ") {
            Some(rest) => (rest, AngleUnit::Degrees),
            None => (line.as_str(), AngleUnit::Radians),
        };
        if let Some(source) = source.strip_prefix("steps ") {
            println!("{line}");
            match steps(source, Options { angle, ..Options::default() }) {
                Ok(found) => found.iter().for_each(|step| println!("    {:?}: {}", step.rule, step.latex)),
                Err(error) => println!("    !! {error}"),
            }
            continue;
        }
        let start = std::time::Instant::now();
        let result = calculate(source, Options { angle, ..Options::default() });
        let time = start.elapsed().as_millis();
        match result {
            Ok(c) => println!("{line}  →  {}   ⟨{}⟩ {:?} {time} ms", c.text, c.latex, c.notice),
            Err(error) => println!("{line}  →  !! {error} {time} ms"),
        }
    }
}
