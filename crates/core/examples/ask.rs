// SPDX-License-Identifier: GPL-3.0-only
//! Evaluates each line of the standard input: `cargo run --example ask`.
//! A line starting with `deg ` works in degrees, and one with `steps ` shows the working.
//! What a line such as `5→a` keeps is there for the next ones.

use axioma_core::{AngleUnit, Options, Stored, calculate_with, steps_with};
use std::io::BufRead;

fn main() {
    let mut stored: Vec<Stored> = Vec::new();
    for line in std::io::stdin().lock().lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()) {
        let (source, angle) = match line.strip_prefix("deg ") {
            Some(rest) => (rest, AngleUnit::Degrees),
            None => (line.as_str(), AngleUnit::Radians),
        };
        if let Some(source) = source.strip_prefix("steps ") {
            println!("{line}");
            match steps_with(source, Options { angle, ..Options::default() }, &stored) {
                Ok(found) => found.iter().for_each(|step| println!("    {:?}: {}", step.rule, step.latex)),
                Err(error) => println!("    !! {error}"),
            }
            continue;
        }
        let start = std::time::Instant::now();
        let result = calculate_with(source, Options { angle, ..Options::default() }, &stored);
        let time = start.elapsed().as_millis();
        match result {
            Ok(c) => {
                println!("{line}  →  {}   ⟨{}⟩ {:?} {time} ms", c.text, c.latex, c.notice);
                if let Some(kept) = c.kept {
                    println!("    {} = {}", kept.letter, kept.value);
                    stored.retain(|other| other.letter != kept.letter);
                    stored.push(kept);
                }
            }
            Err(error) => println!("{line}  →  !! {error} {time} ms"),
        }
    }
}
