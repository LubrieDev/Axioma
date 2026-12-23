// SPDX-License-Identifier: GPL-3.0-only
//! Curves y = f(x) as polylines for a screen. Samples are added where the
//! curve bends or climbs on screen, edges of the domain are found by
//! bisection, and a jump is never joined by a vertical line.
//! Adapted from LMath's `TrazadorExplicitoAdaptativo`.

use crate::real::Real;
use crate::syntax::{Node, Relation};
use crate::{AngleUnit, EvaluationError, read};

/// Horizontal pixels between the first samples.
const COLUMN: f64 = 2.0;
/// A longer vertical step on screen asks for a sample in between.
const MAX_STEP: f64 = 8.0;
/// So does a middle point this far from the straight line.
const MAX_BEND: f64 = 0.35;
const MAX_DEPTH: u32 = 12;
const MAX_VERTICES: usize = 24_000;
const MAX_MARKS: usize = 24;

#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    Zero,
    Minimum,
    Maximum,
    /// Where the curve meets the vertical axis.
    Intercept,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub kind: MarkKind,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// Each branch is a run of x and y values, one after the other.
    pub branches: Vec<Vec<f64>>,
    /// Vertical asymptotes.
    pub asymptotes: Vec<f64>,
    pub marks: Vec<Mark>,
}

/// A function of one unknown, ready to evaluate many times.
#[derive(Clone, Debug)]
pub struct Curve {
    f: Real,
}

struct Tracer<'a> {
    f: &'a Real,
    view: Viewport,
    trace: Trace,
    branch: Vec<f64>,
    vertices: usize,
}

type Sample = (f64, f64);

impl Curve {
    /// Reads `f(x)` or `y = f(x)`.
    pub fn new(source: &str, angle: AngleUnit) -> Result<Curve, EvaluationError> {
        let node = read(source)?;
        let body = match node.ungrouped() {
            Node::Compare(left, Relation::Equal, right) if **left == Node::Variable('y') => right.ungrouped(),
            Node::Compare(left, Relation::Equal, right) if **right == Node::Variable('y') => left.ungrouped(),
            other => other,
        };
        let names = body.variables();
        // `int(t;t;0;x)` names other letters inside, so x wins when present.
        let unknown = if names.contains(&'x') { 'x' } else { names.first().copied().unwrap_or('x') };
        let f = Real::of_node(body, unknown, angle == AngleUnit::Degrees).ok_or(EvaluationError::NotSupported)?;
        Ok(Curve { f })
    }

    /// The value at `x`; NaN where there is none.
    pub fn at(&self, x: f64) -> f64 {
        self.f.at(x)
    }

    pub fn trace(&self, view: Viewport) -> Trace {
        let valid = view.right > view.left && view.top > view.bottom && view.width >= 1.0 && view.height >= 1.0;
        if !valid {
            return Trace::default();
        }
        let mut tracer = Tracer { f: &self.f, view, trace: Trace::default(), branch: Vec::new(), vertices: 0 };
        tracer.run();
        tracer.trace
    }
}

impl Tracer<'_> {
    fn sample(&self, x: f64) -> Sample {
        let y = self.f.at(x);
        (x, if y.is_finite() { y } else { f64::NAN })
    }

    fn row(&self, y: f64) -> f64 {
        (self.view.top - y) / (self.view.top - self.view.bottom) * self.view.height
    }

    fn visible(&self, y: f64) -> bool {
        y >= self.view.bottom && y <= self.view.top
    }

    fn run(&mut self) {
        let Viewport { left, right, width, .. } = self.view;
        let columns = (width / COLUMN).ceil().clamp(2.0, 4000.0) as usize;
        let step = (right - left) / columns as f64;
        // One column more on each side, so that lines leave the screen.
        let samples: Vec<Sample> = (0..=columns + 2).map(|i| self.sample(left + (i as f64 - 1.0) * step)).collect();
        for pair in samples.windows(2) {
            if !pair[0].1.is_nan() && self.branch.is_empty() {
                self.push(pair[0]);
            }
            self.join(pair[0], pair[1], 0);
        }
        self.finish();
        self.find_marks(&samples);
    }

    fn push(&mut self, (x, y): Sample) {
        // Far outside the screen only the direction matters.
        let height = self.view.top - self.view.bottom;
        let y = y.clamp(self.view.bottom - 20.0 * height, self.view.top + 20.0 * height);
        self.branch.extend([x, y]);
        self.vertices += 1;
    }

    fn finish(&mut self) {
        if self.branch.len() >= 4 {
            self.trace.branches.push(std::mem::take(&mut self.branch));
        }
        self.branch.clear();
    }

    /// Draws from `a`, already on the branch if it exists, to `b`.
    fn join(&mut self, a: Sample, b: Sample, depth: u32) {
        match (a.1.is_nan(), b.1.is_nan()) {
            (true, true) => return,
            (false, true) => {
                let edge = self.edge(a, b.0);
                self.join_known(a, edge, depth);
                self.asymptote_at(edge, a);
                self.finish();
                return;
            }
            (true, false) => {
                let edge = self.edge(b, a.0);
                self.finish();
                self.push(edge);
                self.asymptote_at(edge, b);
                self.join_known(edge, b, depth);
                return;
            }
            _ => {}
        }
        self.join_known(a, b, depth);
    }

    fn join_known(&mut self, a: Sample, b: Sample, depth: u32) {
        if a.0 == b.0 {
            return;
        }
        let (height, above, below) = (self.view.height, self.row(a.1), self.row(b.1));
        let outside = |p: f64, q: f64| p < -height && q < -height || p > 2.0 * height && q > 2.0 * height;
        let middle = self.sample((a.0 + b.0) / 2.0);
        if middle.1.is_nan() {
            // A hole or a gap narrower than a column.
            if depth < MAX_DEPTH {
                self.join(a, middle, depth + 1);
                self.finish();
                self.push_if_real(b);
            } else {
                self.push(b);
            }
            return;
        }
        let bend = (self.row(middle.1) - (above + below) / 2.0).abs();
        let steep = (above - below).abs() > MAX_STEP || (self.row(middle.1) - above).abs() > MAX_STEP;
        let smooth = !steep && bend <= MAX_BEND;
        if smooth || outside(above, below) && outside(self.row(middle.1), above) {
            self.push(b);
            return;
        }
        if depth < MAX_DEPTH && self.vertices < MAX_VERTICES {
            self.join(a, middle, depth + 1);
            // A cut inside the first half already restarted the branch.
            if self.branch.is_empty() {
                self.push(middle);
            }
            self.join(middle, b, depth + 1);
            return;
        }
        // Still a step after every halving: the curve jumps here.
        if (above - below).abs() > MAX_STEP {
            let grows = a.1.abs().max(b.1.abs()) > 4.0 * (self.view.top - self.view.bottom);
            self.finish();
            if grows {
                self.asymptote((a.0 + b.0) / 2.0);
            }
        }
        self.push(b);
    }

    fn push_if_real(&mut self, sample: Sample) {
        if !sample.1.is_nan() {
            self.push(sample);
        }
    }

    /// The last point with a value between `known` and `missing`.
    fn edge(&self, known: Sample, missing: f64) -> Sample {
        let (mut inside, mut outside) = (known, missing);
        for _ in 0..50 {
            let middle = self.sample((inside.0 + outside) / 2.0);
            if middle.1.is_nan() { outside = middle.0 } else { inside = middle }
        }
        inside
    }

    /// An edge where the values shoot out of the screen is an asymptote.
    fn asymptote_at(&mut self, edge: Sample, from: Sample) {
        let height = self.view.top - self.view.bottom;
        if (edge.1 - from.1).abs() > height && !self.visible(edge.1) || self.climbs(edge, from) {
            self.asymptote(edge.0);
        }
    }

    /// Logarithms climb too slowly to leave the screen, yet never stop.
    fn climbs(&self, edge: Sample, from: Sample) -> bool {
        let gap = from.0 - edge.0;
        let at = |share: f64| self.f.at(edge.0 + gap * share);
        let (first, second) = (at(1e-3) - at(1e-6), at(1e-6) - at(1e-9));
        let height = self.view.top - self.view.bottom;
        first.abs() > 1e-3 * height && (second / first - 1.0).abs() < 0.2
    }

    fn asymptote(&mut self, x: f64) {
        let near = (self.view.right - self.view.left) / self.view.width;
        let shown = x >= self.view.left && x <= self.view.right;
        if shown && self.trace.asymptotes.iter().all(|other| (other - x).abs() > near) {
            // Bisection stops next to a whole value, not on it.
            let round = (x / near * 64.0).round() * near / 64.0;
            let tidy = (x * 1e6).round() / 1e6;
            self.trace.asymptotes.push(if (tidy - x).abs() < near * 1e-2 {
                tidy
            } else if round == x {
                round
            } else {
                x
            });
        }
    }

    fn mark(&mut self, kind: MarkKind, x: f64, y: f64) {
        let near = (self.view.right - self.view.left) / self.view.width;
        let inside = x >= self.view.left && x <= self.view.right && self.visible(y);
        let repeated = self.trace.marks.iter().any(|m| m.kind == kind && (m.x - x).abs() < near);
        if inside && !repeated && self.trace.marks.len() < MAX_MARKS {
            let clean = |v: f64| if v.abs() < near * 1e-6 { 0.0 } else { v };
            self.trace.marks.push(Mark { kind, x: clean(x), y: clean(y) });
        }
    }

    fn find_marks(&mut self, samples: &[Sample]) {
        let height = self.view.top - self.view.bottom;
        for pair in samples.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.1.is_nan() || b.1.is_nan() {
                continue;
            }
            if a.1 == 0.0 && b.1 != 0.0 {
                self.mark(MarkKind::Zero, a.0, 0.0);
            } else if (a.1 < 0.0) != (b.1 < 0.0) && b.1 != 0.0 {
                let (mut low, mut high) = (a, b);
                for _ in 0..60 {
                    let middle = self.sample((low.0 + high.0) / 2.0);
                    if (middle.1 < 0.0) == (a.1 < 0.0) { low = middle } else { high = middle }
                }
                // A change of sign across a pole or a jump is not a zero.
                if low.1.abs().max(high.1.abs()) < 1e-6 * height {
                    self.mark(MarkKind::Zero, (low.0 + high.0) / 2.0, 0.0);
                }
            }
        }
        for three in samples.windows(3) {
            let (a, b, c) = (three[0], three[1], three[2]);
            let peak = b.1 >= a.1 && b.1 > c.1;
            let valley = b.1 <= a.1 && b.1 < c.1;
            if !(peak || valley) || a.1.is_nan() || c.1.is_nan() {
                continue;
            }
            let sign = if peak { 1.0 } else { -1.0 };
            let (mut low, mut high) = (a.0, c.0);
            for _ in 0..80 {
                let (p, q) = (low + (high - low) * 0.382, low + (high - low) * 0.618);
                if sign * self.f.at(p) < sign * self.f.at(q) { low = p } else { high = q }
            }
            let x = (low + high) / 2.0;
            let y = self.f.at(x);
            // Next to a pole the search runs away from the samples.
            let settled = (y - b.1).abs() <= 2.0 * ((a.1 - b.1).abs() + (c.1 - b.1).abs()) + 1e-9 * height;
            if settled {
                self.mark(if peak { MarkKind::Maximum } else { MarkKind::Minimum }, x, y);
            }
        }
        let y = self.f.at(0.0);
        if y.is_finite() {
            self.mark(MarkKind::Intercept, 0.0, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport =
        Viewport { left: -10.0, right: 10.0, bottom: -10.0, top: 10.0, width: 1080.0, height: 1080.0 };

    fn trace(source: &str) -> Trace {
        Curve::new(source, AngleUnit::Radians).unwrap().trace(VIEW)
    }

    fn marks(trace: &Trace, kind: MarkKind) -> Vec<f64> {
        let mut found: Vec<f64> =
            trace.marks.iter().filter(|m| m.kind == kind).map(|m| (m.x * 1e6).round() / 1e6).collect();
        found.sort_by(f64::total_cmp);
        found
    }

    #[test]
    fn smooth_curves_are_one_branch() {
        let parabola = trace("y=x^2-3x+2");
        assert_eq!((parabola.branches.len(), parabola.asymptotes.len()), (1, 0));
        assert_eq!(marks(&parabola, MarkKind::Zero), [1.0, 2.0]);
        assert_eq!(marks(&parabola, MarkKind::Minimum), [1.5]);
        assert_eq!(trace("3").branches.len(), 1);
        assert_eq!(trace("sin(x)").branches.len(), 1);
    }

    #[test]
    fn poles_split_the_curve() {
        let hyperbola = trace("1/(x-1)");
        assert_eq!(hyperbola.branches.len(), 2);
        assert_eq!(hyperbola.asymptotes, [1.0]);
        assert!(marks(&hyperbola, MarkKind::Zero).is_empty());
        let tangent = trace("tan(x)");
        assert_eq!((tangent.asymptotes.len(), marks(&tangent, MarkKind::Zero).len()), (6, 7));
        assert_eq!(trace("1/x^2").asymptotes, [0.0]);
    }

    #[test]
    fn steps_and_edges() {
        let floor = trace("floor(x)");
        assert!(floor.asymptotes.is_empty());
        assert!(floor.branches.len() >= 20, "{}", floor.branches.len());
        let root = trace("sqrt(x-1)");
        assert_eq!((root.branches.len(), root.asymptotes.len()), (1, 0));
        assert!((root.branches[0][0] - 1.0).abs() < 1e-9);
        assert_eq!(trace("ln(x)").asymptotes, [0.0]);
    }

    #[test]
    fn work_stays_bounded() {
        for source in ["sin(1/x)", "sin(1000x)", "tan(50x)", "x sin(1/x)"] {
            let trace = trace(source);
            let vertices: usize = trace.branches.iter().map(|b| b.len() / 2).sum();
            assert!(vertices < 40_000, "{source}: {vertices}");
        }
    }
}
