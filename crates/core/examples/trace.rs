// SPDX-License-Identifier: GPL-3.0-only
//! `cargo run --release -p axioma-core --example trace -- CURVE…` prints what each
//! curve draws on a phone screen, where they cross and how long it takes.

use axioma_core::{AngleUnit, Curve, Viewport, crossings};
use std::time::Instant;

fn main() {
    let view = Viewport { left: -6.0, right: 6.0, bottom: -8.0, top: 8.0, width: 1080.0, height: 1440.0 };
    let mut curves = Vec::new();
    for source in std::env::args().skip(1) {
        let curve = match Curve::new(&source, AngleUnit::Radians, &[]) {
            Ok(curve) => curve,
            Err(error) => {
                println!("{source}\n  {error}");
                continue;
            }
        };
        let start = Instant::now();
        let trace = curve.trace(view);
        let spent = start.elapsed();
        let points: usize = trace.branches.iter().chain(&trace.dashed).map(|branch| branch.len() / 2).sum();
        println!("{source}\n  {} branches, {points} points, {spent:.1?}", trace.branches.len() + trace.dashed.len());
        println!("  asymptotes {:?}", trace.asymptotes);
        for mark in &trace.marks {
            println!("  {:?} ({:.6}, {:.6})", mark.kind, mark.x, mark.y);
        }
        curves.push((source, curve));
    }
    for (i, (one, first)) in curves.iter().enumerate() {
        for (other, second) in &curves[i + 1..] {
            let start = Instant::now();
            let found = crossings(first, second, view);
            println!("{one} and {other}: {found:?}, {:.1?}", start.elapsed());
        }
    }
}
