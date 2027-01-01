// SPDX-License-Identifier: GPL-3.0-only
//! Functions as polylines for a screen. Samples are added where the
//! curve bends or climbs on screen, edges of the domain are found by
//! bisection, and a jump is never joined by a vertical line.
//! Adapted from LMath's `TrazadorExplicitoAdaptativo`.

/// Horizontal pixels between the first samples.
const COLUMN: f64 = 2.0;
/// A longer vertical step on screen asks for a sample in between.
const MAX_STEP: f64 = 8.0;
/// So does a middle point this far from the straight line.
const MAX_BEND: f64 = 0.35;
const MAX_DEPTH: u32 = 12;
const MAX_VERTICES: usize = 24_000;
/// More of one kind than this hide the curve instead of explaining it.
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
    /// A point of the relation with nothing else around it.
    Isolated,
    /// An end of a stretch at a jump that belongs to the curve, and one that does not.
    Included,
    Excluded,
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
    /// Borders that do not belong to their region.
    pub dashed: Vec<Vec<f64>>,
    /// Vertical asymptotes.
    pub asymptotes: Vec<f64>,
    pub marks: Vec<Mark>,
    pub region: Option<Region>,
}

/// Which cells of a grid over the screen satisfy an inequality, by rows from the top.
#[derive(Clone, Debug)]
pub struct Region {
    pub columns: usize,
    pub rows: usize,
    pub cells: Vec<u8>,
}

struct Tracer<'a> {
    f: &'a dyn Fn(f64) -> f64,
    view: Viewport,
    trace: Trace,
    branch: Vec<f64>,
    vertices: usize,
}

type Sample = (f64, f64);

impl Viewport {
    pub fn is_valid(&self) -> bool {
        self.right > self.left && self.top > self.bottom && self.width >= 1.0 && self.height >= 1.0
    }

    /// The same window with its axes swapped.
    pub fn turned(&self) -> Viewport {
        let Viewport { left, right, bottom, top, width, height } = *self;
        Viewport { left: bottom, right: top, bottom: left, top: right, width: height, height: width }
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x <= self.right && y >= self.bottom && y <= self.top
    }
}

pub fn trace_function(f: &dyn Fn(f64) -> f64, view: Viewport) -> Trace {
    let mut tracer = Tracer { f, view, trace: Trace::default(), branch: Vec::new(), vertices: 0 };
    tracer.run();
    tracer.trace
}

/// Where `f` is zero between `from` and `to`, both by crossing it and by touching
/// it. Stretches where it stays at zero have no root to point at. `scale` says what
/// is small.
pub fn roots(f: &dyn Fn(f64) -> f64, from: f64, to: f64, columns: usize, scale: f64) -> Vec<f64> {
    let step = (to - from) / columns as f64;
    let samples: Vec<Sample> = (0..=columns + 2).map(|i| from + (i as f64 - 1.0) * step).map(|x| (x, f(x))).collect();
    roots_among(f, &samples, scale)
}

fn roots_among(f: &dyn Fn(f64) -> f64, samples: &[Sample], scale: f64) -> Vec<f64> {
    let mut found = Vec::new();
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !(a.1 < 0.0 && b.1 > 0.0 || a.1 > 0.0 && b.1 < 0.0) {
            continue;
        }
        let (mut low, mut high) = (a, b);
        for _ in 0..60 {
            let x = (low.0 + high.0) / 2.0;
            let middle = (x, f(x));
            if (middle.1 < 0.0) == (a.1 < 0.0) { low = middle } else { high = middle }
        }
        // A change of sign across a pole or a jump is not a zero.
        if low.1.abs().max(high.1.abs()) < 1e-6 * scale {
            found.push((low.0 + high.0) / 2.0);
        }
    }
    for three in samples.windows(3) {
        let (a, b, c) = (three[0], three[1], three[2]);
        if b.1 == 0.0 {
            if a.1 != 0.0 && c.1 != 0.0 {
                found.push(b.0);
            }
            continue;
        }
        let touches = a.1.signum() == b.1.signum() && b.1.signum() == c.1.signum();
        if touches && b.1.abs() <= a.1.abs() && b.1.abs() < c.1.abs() {
            let x = valley(&|x| f(x).abs(), a.0, c.0);
            // floor(x) − x/2 comes to zero just before a jump, and is 1 at it.
            let step = (c.0 - a.0) * 1e-9;
            let stays = [x - step, x + step].into_iter().map(f).all(|v| !v.is_finite() || v.abs() < 1e-6 * scale);
            if stays && f(x).abs() < 1e-12 * scale {
                found.push(x);
            }
        }
    }
    found.sort_by(f64::total_cmp);
    found
}

/// The lowest point between `low` and `high`, by golden section.
pub fn valley(f: &dyn Fn(f64) -> f64, mut low: f64, mut high: f64) -> f64 {
    for _ in 0..80 {
        let (p, q) = (low + (high - low) * 0.382, low + (high - low) * 0.618);
        if f(p) > f(q) { low = p } else { high = q }
    }
    (low + high) / 2.0
}

/// Adds the marks that can be seen, without repeating any.
pub fn show_marks(trace: &mut Trace, view: Viewport, marks: impl IntoIterator<Item = Mark>) {
    let near = (view.right - view.left) / view.width;
    let level = (view.top - view.bottom) / view.height;
    for mark in marks {
        let repeated = |m: &Mark| m.kind == mark.kind && (m.x - mark.x).abs() < near && (m.y - mark.y).abs() < level;
        if view.contains(mark.x, mark.y) && !trace.marks.iter().any(repeated) {
            let clean = |v: f64, unit: f64| if v.abs() < unit * 1e-5 { 0.0 } else { v };
            trace.marks.push(Mark { kind: mark.kind, x: clean(mark.x, near), y: clean(mark.y, level) });
        }
    }
    for kind in [MarkKind::Zero, MarkKind::Minimum, MarkKind::Maximum, MarkKind::Intercept, MarkKind::Isolated] {
        if trace.marks.iter().filter(|m| m.kind == kind).count() > MAX_MARKS {
            trace.marks.retain(|m| m.kind != kind);
        }
    }
}

impl Tracer<'_> {
    /// Whether f rises on both sides of a lowest point (`sign` 1), or falls from
    /// a highest one (−1): not on a flat stretch, nor at a jump.
    fn turns_at(&self, x: f64, y: f64, reach: f64, sign: f64) -> bool {
        let noise = 1e-14 * y.abs();
        [-reach, reach].into_iter().all(|step| {
            let (far, near) = (sign * ((self.f)(x + step) - y), sign * ((self.f)(x + step * 1e-3) - y));
            far.is_nan() || far > noise && near <= 0.1 * far + noise
        })
    }

    fn sample(&self, x: f64) -> Sample {
        let y = (self.f)(x);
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
            if let Some((low, high)) = self.band(pair[0], pair[1]) {
                self.push((pair[0].0, low));
                self.push((pair[0].0, high));
                continue;
            }
            self.join(pair[0], pair[1], 0);
        }
        self.finish();
        self.find_marks(&samples);
    }

    /// The least and greatest values between two samples where the curve turns too
    /// often to be followed: a full band is what such a screen shows. A pole also
    /// turns, but its values have no bound.
    fn band(&self, a: Sample, b: Sample) -> Option<(f64, f64)> {
        const PROBES: usize = 16;
        let mut values = [0.0; PROBES + 1];
        for (i, value) in values.iter_mut().enumerate() {
            *value = (self.f)(a.0 + (b.0 - a.0) * i as f64 / PROBES as f64);
        }
        let turns = values.windows(3).filter(|v| (v[1] > v[0]) != (v[2] > v[1])).count();
        if turns < 4 || values.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(*v), high.max(*v)));
        let middle = (low + high) / 2.0;
        let mut sizes = values.map(|v| (v - middle).abs());
        sizes.sort_by(f64::total_cmp);
        let bounded = sizes[PROBES] < 20.0 * sizes[PROBES / 2];
        (bounded && self.row(low) - self.row(high) > 2.0).then_some((low, high))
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
        // e^(1/x²) overflows long before it reaches its pole.
        if edge.1.abs() > 1e250 {
            let near = (self.view.right - self.view.left) / self.view.width;
            if edge.0.abs() < 8.0 * near && !(self.f)(0.0).is_finite() {
                self.asymptote(0.0);
                return;
            }
        }
        if (edge.1 - from.1).abs() > height && !self.visible(edge.1) || self.climbs(edge, from) {
            self.asymptote(edge.0);
        }
    }

    /// Logarithms climb too slowly to leave the screen, yet never stop.
    fn climbs(&self, edge: Sample, from: Sample) -> bool {
        let gap = from.0 - edge.0;
        let at = |share: f64| (self.f)(edge.0 + gap * share);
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

    fn find_marks(&mut self, samples: &[Sample]) {
        let height = self.view.top - self.view.bottom;
        let mark = |kind, x, y| Mark { kind, x, y };
        let mut found: Vec<Mark> =
            roots_among(self.f, samples, height).into_iter().map(|x| mark(MarkKind::Zero, x, 0.0)).collect();
        let mut poles = Vec::new();
        for three in samples.windows(3) {
            let (a, b, c) = (three[0], three[1], three[2]);
            let peak = b.1 >= a.1 && b.1 > c.1;
            let hollow = b.1 <= a.1 && b.1 < c.1;
            if !(peak || hollow) || a.1.is_nan() || c.1.is_nan() {
                continue;
            }
            let sign = if peak { -1.0 } else { 1.0 };
            let x = valley(&|x| sign * (self.f)(x), a.0, c.0);
            let y = (self.f)(x);
            // Next to a pole the search runs away from the samples.
            if (y - b.1).abs() <= 2.0 * ((a.1 - b.1).abs() + (c.1 - b.1).abs()) + 1e-9 * height {
                if self.turns_at(x, y, (b.0 - a.0) / 4.0, sign) {
                    found.push(mark(if peak { MarkKind::Maximum } else { MarkKind::Minimum }, x, y));
                }
            } else if y.abs() > 1e6 * height || self.climbs((x, y), a) {
                // A pole with the same sign on both sides, as 1/(x − 0.3)².
                poles.push(x);
            }
        }
        for pair in samples.windows(2) {
            let (known, missing) = match (pair[0].1.is_nan(), pair[1].1.is_nan()) {
                (false, true) => (pair[0], pair[1]),
                (true, false) => (pair[1], pair[0]),
                _ => continue,
            };
            // The end of a root, as in √(5 − x²); not an underflow such as e^(−1/x).
            let edge = self.edge(known, missing.0);
            let inside = edge.0 + (known.0 - edge.0) * 1e-3;
            let open = edge.0.abs() < 1e-9 && !(self.f)(0.0).is_finite();
            if edge.1.abs() < 1e-6 * height && (self.f)(inside) != 0.0 && !open {
                found.push(mark(MarkKind::Zero, edge.0, 0.0));
            }
        }
        for x in poles {
            self.asymptote(x);
        }
        found.push(mark(MarkKind::Intercept, 0.0, (self.f)(0.0)));
        show_marks(&mut self.trace, self.view, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AngleUnit, Curve};

    const VIEW: Viewport =
        Viewport { left: -10.0, right: 10.0, bottom: -10.0, top: 10.0, width: 1080.0, height: 1080.0 };

    fn trace(source: &str) -> Trace {
        Curve::new(source, AngleUnit::Radians, &[]).unwrap().trace(VIEW)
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
    fn waves_too_fast_to_follow_are_a_band() {
        let wave = trace("sin(1000x)");
        assert_eq!(wave.branches.len(), 1);
        let (low, high) = wave.branches[0]
            .chunks(2)
            .filter(|p| p[0] > 9.0)
            .fold((1.0f64, -1.0f64), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        assert!(low < -0.99 && high > 0.99 && wave.branches[0].len() < 8000);
    }

    #[test]
    fn a_curve_that_touches_the_axis_has_a_zero_there() {
        assert_eq!(marks(&trace("(x-1)^2"), MarkKind::Zero), [1.0]);
        assert!(marks(&trace("0"), MarkKind::Zero).is_empty() && marks(&trace("x^2+0.01"), MarkKind::Zero).is_empty());
    }

    #[test]
    fn marks_only_where_the_curve_has_them() {
        for source in ["1/ln(x)", "1/(1/x)", "e^(-1/x)"] {
            assert!(marks(&trace(source), MarkKind::Zero).is_empty(), "{source}");
        }
        for source in ["max(x;2)", "abs(x)+abs(x-2)", "floor(x)", "x-floor(x)"] {
            let trace = trace(source);
            assert!(marks(&trace, MarkKind::Minimum).is_empty(), "{source}");
            assert!(marks(&trace, MarkKind::Maximum).is_empty(), "{source}");
        }
        assert_eq!(marks(&trace("abs(x-1)"), MarkKind::Minimum), [1.0]);
        for source in ["1/(x-0.3)^2", "ln(abs(x-0.3))"] {
            assert_eq!(trace(source).asymptotes.len(), 1, "{source}");
        }
        assert_eq!(trace("e^(1/x^2)").asymptotes, [0.0]);
        assert_eq!(marks(&trace("sqrt(5-x^2)"), MarkKind::Zero), [-2.236068, 2.236068]);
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
