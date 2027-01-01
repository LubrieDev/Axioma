// SPDX-License-Identifier: GPL-3.0-only
//! Least squares for y = a·sin(bx + c) + d and y = c/(1 + a·e^(−bx)), which no
//! change of variable turns into a line. In double precision.

use crate::EvaluationError;
use crate::syntax::Model;
use std::f64::consts::PI;

type Result<T> = std::result::Result<T, EvaluationError>;
type Data = [(f64, f64)];

/// Steps of the frequency for each turn that fits in the data.
const FINENESS: f64 = 12.0;
const MAX_FREQUENCIES: usize = 4000;
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// The parameters as they are named above, from a to the last.
pub fn fit(model: Model, points: &Data) -> Result<Vec<f64>> {
    let mut places: Vec<f64> = points.iter().map(|(x, _)| *x).collect();
    places.sort_by(f64::total_cmp);
    places.dedup();
    let needed = if model == Model::Sinusoidal { 5 } else { 4 };
    if places.len() < needed {
        return Err(EvaluationError::Undefined);
    }
    if points.iter().all(|(_, y)| *y == points[0].1) {
        return Err(EvaluationError::NotSupported);
    }
    let found = if model == Model::Sinusoidal { sinusoid(points, &places) } else { logistic(points, &places)? };
    if found.iter().all(|value| value.is_finite()) { Ok(found) } else { Err(EvaluationError::NotSupported) }
}

pub fn at(model: Model, p: &[f64], x: f64) -> f64 {
    if model == Model::Sinusoidal {
        p[0] * (p[1] * x + p[2]).sin() + p[3]
    } else {
        p[2] / (1.0 + p[0] * (-p[1] * x).exp())
    }
}

pub fn missed(model: Model, p: &[f64], points: &Data) -> f64 {
    points.iter().map(|(x, y)| (y - at(model, p, *x)).powi(2)).sum()
}

/// Gauss elimination with the largest pivot. A column of zeros gives a zero.
fn solved(mut rows: Vec<Vec<f64>>) -> Vec<f64> {
    let side = rows.len();
    for column in 0..side {
        let best = (column..side).max_by(|a, b| rows[*a][column].abs().total_cmp(&rows[*b][column].abs()));
        rows.swap(column, best.unwrap_or(column));
        let lead = rows[column].clone();
        if lead[column].abs() < 1e-300 {
            continue;
        }
        for (i, row) in rows.iter_mut().enumerate() {
            if i != column {
                let factor = row[column] / lead[column];
                row.iter_mut().zip(&lead).for_each(|(entry, above)| *entry -= factor * above);
            }
        }
    }
    (0..side).map(|i| if rows[i][i].abs() < 1e-300 { 0.0 } else { rows[i][side] / rows[i][i] }).collect()
}

/// The weights of some functions that come closest to the data.
fn weights(basis: &[Vec<f64>], values: &[f64]) -> Vec<f64> {
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let row = |one: &Vec<f64>| basis.iter().map(|other| dot(one, other)).chain([dot(one, values)]).collect();
    solved(basis.iter().map(row).collect())
}

/// With the frequency given, the rest is linear: p·sin(bx) + q·cos(bx) + d.
fn wave(points: &Data, middle: f64, b: f64) -> Vec<f64> {
    let basis = [
        points.iter().map(|(x, _)| (b * (x - middle)).sin()).collect(),
        points.iter().map(|(x, _)| (b * (x - middle)).cos()).collect(),
        vec![1.0; points.len()],
    ];
    let values: Vec<f64> = points.iter().map(|(_, y)| *y).collect();
    let found = weights(&basis, &values);
    let angle = found[1].atan2(found[0]) - b * middle;
    let turned = angle - 2.0 * PI * (angle / (2.0 * PI)).round();
    vec![found[0].hypot(found[1]), b, turned, found[2]]
}

fn sinusoid(points: &Data, places: &[f64]) -> Vec<f64> {
    let span = places[places.len() - 1] - places[0];
    let middle = places[0] + span / 2.0;
    let gap = places.windows(2).map(|pair| pair[1] - pair[0]).fold(f64::INFINITY, f64::min);
    // Any wave faster than two samples a turn has a slower one through the same points.
    let fastest = PI / gap;
    let step = (2.0 * PI / span / FINENESS).max(fastest / MAX_FREQUENCIES as f64);
    let error = |b: f64| missed(Model::Sinusoidal, &wave(points, middle, b), points);
    let count = (fastest / step).floor() as usize;
    let sizes: Vec<f64> = (1..=count).map(|k| error(k as f64 * step)).collect();
    let refined = |k: usize| {
        let (mut low, mut high) = ((k as f64) * step, ((k + 2) as f64 * step).min(fastest));
        for _ in 0..90 {
            let (a, b) = (high - GOLDEN * (high - low), low + GOLDEN * (high - low));
            if error(a) <= error(b) { high = b } else { low = a }
        }
        (low + high) / 2.0
    };
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|a, b| sizes[*a].total_cmp(&sizes[*b]));
    let mut best = (f64::INFINITY, step);
    let mut tried: Vec<f64> = order.into_iter().take(6).map(refined).collect();
    tried.sort_by(f64::total_cmp);
    let scale: f64 = points.iter().map(|(_, y)| y * y).sum();
    for b in tried {
        let size = error(b);
        // Of two that fit the same, the slower.
        if size < best.0 * (1.0 - 1e-9) - 1e-24 * scale {
            best = (size, b);
        }
    }
    polished(points, wave(points, middle, best.1))
}

/// Gauss and Newton take the last digits, which a search by size cannot tell apart.
fn polished(points: &Data, mut p: Vec<f64>) -> Vec<f64> {
    let model = Model::Sinusoidal;
    for _ in 0..30 {
        let inside = |x: f64| p[1] * x + p[2];
        let basis = [
            points.iter().map(|(x, _)| inside(*x).sin()).collect(),
            points.iter().map(|(x, _)| p[0] * x * inside(*x).cos()).collect(),
            points.iter().map(|(x, _)| p[0] * inside(*x).cos()).collect(),
            vec![1.0; points.len()],
        ];
        let left: Vec<f64> = points.iter().map(|(x, y)| y - at(model, &p, *x)).collect();
        let step = weights(&basis, &left);
        let next: Vec<f64> = p.iter().zip(&step).map(|(p, s)| p + s).collect();
        let reached = missed(model, &next, points);
        if !reached.is_finite() || reached > missed(model, &p, points) * (1.0 + 1e-12) {
            break;
        }
        p = next;
        if step.iter().zip(&p).all(|(s, p)| s.abs() <= 1e-15 * (1.0 + p.abs())) {
            break;
        }
    }
    p
}

/// From several ceilings, each with the line through ln(c/y − 1), by Levenberg and Marquardt.
fn logistic(points: &Data, places: &[f64]) -> Result<Vec<f64>> {
    let model = Model::Logistic;
    if points.iter().any(|(_, y)| *y <= 0.0) {
        return Err(EvaluationError::NotReal);
    }
    let top = points.iter().map(|(_, y)| *y).fold(0.0, f64::max);
    let start = places[0];
    let span = places[places.len() - 1] - start;
    // On x from 0 to 1 and y up to 1, so that every parameter has a like size.
    let points: Vec<(f64, f64)> = points.iter().map(|(x, y)| ((x - start) / span, y / top)).collect();
    // p = (ln a, b, c)
    let whole = |p: &[f64]| [p[0].exp(), p[1], p[2]];
    let error = |p: &[f64]| missed(model, &whole(p), &points);
    let mut best: Option<(f64, Vec<f64>)> = None;
    for ceiling in [1.001, 1.02, 1.1, 1.3, 2.0, 5.0] {
        let line: Vec<(f64, f64)> = points.iter().map(|(x, y)| (*x, (ceiling / y - 1.0).ln())).collect();
        let basis = [vec![1.0; line.len()], line.iter().map(|(x, _)| -x).collect()];
        let first = weights(&basis, &line.iter().map(|(_, z)| *z).collect::<Vec<_>>());
        let mut p = vec![first[0], first[1], ceiling];
        let mut size = error(&p);
        let mut damping = 1e-3;
        for _ in 0..400 {
            let slopes: Vec<[f64; 3]> = points
                .iter()
                .map(|(x, _)| {
                    let grown = (p[0] - p[1] * x).exp();
                    let share = 1.0 / (1.0 + grown);
                    [-p[2] * grown * share * share, p[2] * x * grown * share * share, share]
                })
                .collect();
            let left: Vec<f64> = points.iter().map(|(x, y)| y - at(model, &whole(&p), *x)).collect();
            let entry = |i: usize, j: usize| slopes.iter().map(|s| s[i] * s[j]).sum::<f64>();
            let rows = (0..3).map(|i| {
                let mut row: Vec<f64> = (0..3).map(|j| entry(i, j)).collect();
                row[i] *= 1.0 + damping;
                row.push(slopes.iter().zip(&left).map(|(s, r)| s[i] * r).sum());
                row
            });
            let step = solved(rows.collect());
            let next: Vec<f64> = p.iter().zip(&step).map(|(p, s)| p + s).collect();
            let reached = error(&next);
            if reached.is_finite() && reached <= size {
                let still = step.iter().zip(&p).all(|(s, p)| s.abs() <= 1e-15 * (1.0 + p.abs()));
                (p, size) = (next, reached);
                damping = (damping / 5.0).max(1e-15);
                if still {
                    break;
                }
            } else {
                damping *= 4.0;
                if damping > 1e14 {
                    break;
                }
            }
        }
        if size.is_finite() && best.as_ref().is_none_or(|(other, _)| size < *other) {
            best = Some((size, p));
        }
    }
    let (_, p) = best.ok_or(EvaluationError::NotSupported)?;
    // Data that never level off have no ceiling to find.
    if !(p[2] > 0.0 && p[2] < 50.0) {
        return Err(EvaluationError::NotSupported);
    }
    let rate = p[1] / span;
    Ok(vec![(p[0] + rate * start).exp(), rate, p[2] * top])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(found: &[f64], wanted: &[f64]) -> bool {
        found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-6 * (1.0 + b.abs()))
    }

    #[test]
    fn data_on_a_curve_give_the_curve_back() {
        for p in [[2.0, 0.8, 0.5, 3.0], [1.5, 2.5, -1.0, -4.0], [10.0, 0.5237, 2.0, 60.0], [0.3, 0.2, 3.0, 0.0]] {
            let data: Vec<_> = (0..14).map(|x| (x as f64, at(Model::Sinusoidal, &p, x as f64))).collect();
            let found = fit(Model::Sinusoidal, &data).unwrap();
            assert!(near(&found, &p), "{p:?}: {found:?}");
        }
        for p in [[9.0, 0.7, 100.0], [0.5, -1.2, 3.0], [1000.0, 0.05, 8.0], [40.0, 2.0, 0.01]] {
            let scale = 1.0 / f64::abs(p[1]);
            let data: Vec<_> = (0..12).map(|k| f64::from(k) * scale).map(|x| (x, at(Model::Logistic, &p, x))).collect();
            let found = fit(Model::Logistic, &data).unwrap();
            assert!(near(&found, &p), "{p:?}: {found:?}");
        }
        assert!(fit(Model::Sinusoidal, &[(0.0, 1.0), (1.0, 2.0), (2.0, 1.0), (3.0, 0.0)]).is_err());
        assert!(fit(Model::Logistic, &[(0.0, -1.0), (1.0, 2.0), (2.0, 1.0), (3.0, 0.0)]).is_err());
    }
}
