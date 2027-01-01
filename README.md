# Axioma

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/cover-dark.png"><img src="docs/images/cover-light.png" alt="Axioma, an exact calculator for Android: a graph with three curves and the solution of a differential equation" width="100%"></picture>

An Android calculator with an own Rust mathematical engine, exact fractions and
radicals, and offline LaTeX rendering. Kotlin uses the Android SDK, the
[Design](https://github.com/LubrieDev/Design) system and Fluvent Sans Serif;
MathJax 4.1.3 typesets notation without evaluating mathematics.

**Version 0.4.0** adds triangles, probability and tests, vectors, functions by pieces,
polar and parametric graphs, and values kept in letters. Read the
[release notes](docs/releases/0.4.0.md) and the
[known issues and limitations](docs/user/known-issues.md).

<br><br><br><br><br><br><br><br>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/exact-dark.png"><img src="docs/images/exact-light.png" alt="Exact results: the inverse of a matrix, a differential equation and an equation with a letter, solved for each case" width="100%"></picture>

<br><br><br><br><br><br><br><br>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/steps-dark.png"><img src="docs/images/steps-light.png" alt="Step by step: the integral of x cos(x) by parts, each line with the name of its rule" width="100%"></picture>

<br><br><br><br><br><br><br><br>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/graphs-dark.png"><img src="docs/images/graphs-light.png" alt="Graphs: a circle, a parabola and a line with their crossings, and a wave with a slider for each letter" width="100%"></picture>

<br><br><br><br><br><br><br><br>

## Calculator capabilities

- Arithmetic, powers, percent, grouping and implicit multiplication.
- Constants `pi`, `π`, `e`; `sqrt`, `root`, `abs`, `sin`, `cos`, `tan`, their inverses,
  `sinh`, `cosh`, `tanh`, `ln`, `log`, `exp` and factorial.
- [Equations, algebra and calculus](docs/user/algebra.md): inequalities, systems,
  factoring, derivatives, integrals, limits and series.
- Explicit RAD/DEG and arbitrary logarithm bases: `log(8;2)` or `\log_{2}(8)`.
- Numerical and Exact formats, reduced fractions, radicals of any index,
  rationalized denominators and exact values at multiples of π/12 (15°).
- Up to 40 retained and 30 displayed significant digits, all of them certain:
  interval arithmetic raises the working precision until they are.
- Typeset input/results, an in-app source keyboard, persistent result-format
  settings and the latest 50 calculations in local history.
- Offline operation with no Internet permission. Installation floor: Android
  8.0/API 26. Typeset formulas need Android System WebView 86; without it the
  display is plain text. The APK build matrix includes ARM64, ARMv7, x86_64 and x86;
  see [recorded API/ABI validation](docs/development/validation.md) for actual tests.
- Exact [matrices](docs/user/algebra.md#matrices), Taylor polynomials, continued fractions and
  number theory.
- [Rewriting](docs/user/algebra.md#expressions-with-letters): partial fractions, completed squares, logarithms
  and trigonometric sums and products.
- [Complex numbers](docs/user/algebra.md#complex-numbers), conics, statistics, regressions and
  [differential equations](docs/user/algebra.md#differential-equations).
- [Triangles](docs/user/algebra.md#triangles), [probabilities](docs/user/algebra.md#probability), confidence intervals,
  hypothesis tests, vectors, gradients and functions by pieces.
- [Step-by-step work](docs/user/algebra.md#step-by-step) with the name of each rule.
- [Graphs](docs/user/algebra.md#graphs) of functions, polar and parametric curves, equations and inequalities in x and y, up to
  six at once, with their zeros, extremes and intersections, sliders for other letters and a table of
  values.

Assignments are not implemented. A keyboard character
or renderable notation does not implement a CAS operation.

| Input | Exact result | Numerical result |
| --- | --- | --- |
| `1/2+1/3` | `5/6` | Decimal approximation |
| `2(3+4)` | `14` | `14` |
| `-2^2` | `-4` | `-4` |
| `sqrt(8)` | `2√2` | `2.82842712474619009760337744842` |
| `sqrt(8)+sqrt(18)` | `5√2` | Decimal approximation |
| `1/(1+sqrt(2))` | `√2-1` | Decimal approximation |
| `sin(15)` in DEG | `(√6-√2)/4` | Decimal approximation |
| `sin(pi)` in RAD | `0` | `0` |

Results are shown as copied text; the screen renders fractions and radicals.

## Documentation

- [Calculator guide](docs/user/README.md): controls, expressions, results, history,
  precision, privacy and known issues.
- [Documentation index](docs/README.md): user, technical and developer guides.
- [Build and test](docs/development/setup.md): terminal tools and USB testing;
  Android Studio is optional.
- [Android APK matrix](docs/development/android-matrix.md): reproducible ABI
  artifacts and separate Android 13–16 runtime evidence.
- [Production releases](docs/development/releasing.md): permanent private signing,
  key backups and the versioned public APK/source folder.
- [Contributing](CONTRIBUTING.md): engineering and documentation expectations.

Published versions are on the repository's
[releases page](https://github.com/LubrieDev/Axioma/releases).

## Source and dependencies

All evaluation and CAS transformations are own Rust code, without third-party
mathematical crates. The source repository
retains tests, fixtures, build scripts, editable vectors, the Gradle Wrapper and
pinned offline renderer assets needed to modify and reproduce Axioma.
[Architecture](docs/development/architecture.md) explains the layers;
[source map](docs/development/source-map.md) locates their implementations.

## License

Axioma-authored code, documentation and artwork use the GNU General Public License
**version 3 only**, SPDX `GPL-3.0-only`. See [LICENSE](LICENSE) and
[COPYRIGHT](COPYRIGHT). Third-party components retain their original licenses and
notices; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
