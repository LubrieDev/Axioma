# Source map

Paths are relative to the root. This map describes active code, not proposed features.

| Location | Responsibility |
| --- | --- |
| `Cargo.toml`, `crates/core/src/lib.rs` | Engine API (`parse`, `calculate`), result selection, continuation |
| `crates/core/src/syntax.rs` | Tokens, parser, syntax tree and preview LaTeX |
| `crates/core/src/expr.rs` | Canonical exact values: radicals, rationalization, exact angles, logarithms, domains |
| `crates/core/src/eval.rs` | Interval evaluation with growing precision and certain 40/30-digit rounding |
| `crates/core/src/algebra.rs`, `poly.rs`, `multi.rs` | Expanding, factoring, common denominators and polynomials over ℚ, of one letter and of several |
| `crates/core/src/rewrite.rs` | Partial fractions, completed squares, logarithms, and sines and cosines as sums or products |
| `crates/core/src/calculus.rs`, `limit.rs`, `series.rs`, `operate.rs` | Derivatives, primitives, limits, infinite series, and the operations written by name |
| `crates/core/src/matrix.rs`, `taylor.rs`, `numbers.rs` | Matrices, exact power series, primes, congruences and continued fractions |
| `crates/core/src/complex.rs`, `conic.rs`, `stats.rs`, `ode.rs`, `ode/couple.rs` | Complex numbers and roots, conics, statistics with regressions, and differential equations with systems of two |
| `crates/core/src/decomposition.rs`, `nonlinear.rs`, `stored.rs` | LU, QR and Jordan; sinusoidal and logistic fits; values kept in letters |
| `crates/core/src/angle.rs`, `triangle.rs` | Degrees, minutes and seconds, and triangles from three parts |
| `crates/core/src/chance.rs`, `inference.rs` | Binomial and normal probabilities, quartiles, Student's t, intervals and hypothesis tests |
| `crates/core/src/piecewise.rs` | Functions by pieces: where each piece holds, their arithmetic, slopes and equations |
| `crates/core/src/steps.rs`, `workings.rs` | The working behind a result, as rules and LaTeX |
| `crates/core/src/solve.rs`, `answer.rs` | Equations, inequalities, systems, and how their answers are written |
| `crates/core/src/real.rs` | Double-precision evaluation and quadrature |
| `crates/core/src/trace.rs`, `plot.rs` | Functions as polylines; relations, regions, notable points and intersections |
| `crates/core/src/consistency.rs` | Random expressions checked against that independent evaluation |
| `crates/core/src/num/` | `Nat`, `Rational`, `Float` and the elementary function series |
| `crates/core/src/print.rs`, `format.rs` | Exact LaTeX/text, line-broken display, decimal notation |
| `crates/core/src/error.rs` | Typed evaluation errors; syntax issues are codes that the app words in its language |
| `crates/core/examples/calc.rs`, `ask.rs`, `trace.rs` | Command-line calculators and curve tracer for trying expressions on the host |
| `crates/ffi/` | UniFFI bridge (`axioma-ffi`) and the `uniffi-bindgen` binary |
| `app/src/main/kotlin/org/axioma/calculator/NativeCalculator.kt` | Adapter to the engine and its errors |
| `MainActivity.kt` in that package | Screen, preview/equals, state, copying, Settings and history |
| `EngineJob.kt` | Calculations and curves on the engine threads |
| `Results.kt`, `Storage.kt` | Preview/result/status data, persistent format, angle unit and local history |
| `CalculatorInput.kt`, `CalculatorKeypad.kt` | Selection-aware keypad editing; the basic and scientific keypad |
| `GraphActivity.kt`, `GraphView.kt`, `ValuesTable.kt` | Graph screen with its list of curves, the plane and the table |
| `HistoryPanel.kt` | Past calculations in the place of the keypad |
| `ExpressionEditor.kt`, `KeyboardView.kt`, `KeyboardLayouts.kt` | Source editor and its keyboard, adapted from Tactus |
| `Ordo.kt`, `OrdoControls.kt`, `Sheets.kt` | Ordo surfaces, the Fluvent faces, segmented control, switch, slider, menu and modal |
| `SettingsSheet.kt`, `StepsSheet.kt`, `LettersSheet.kt` | Preferences and credits; the steps of a result; the stored letters |
| `Appearance.kt` | Theme and language of Axioma alone, on every Android version |
| `FormulaView.kt`, `MathText.kt`, `PlainMath.kt`, `MathGlyphs.kt`, `LaunchScreen.kt` | Offline presentation, unfinished input, formulas as plain text, cached formula images and startup |
| `app/src/main/assets/renderer/` | Own HTML/JS and pinned MathJax/font assets |
| `app/src/main/res/`, `app/src/main/AndroidManifest.xml` | Strings, themes, vectors, permissions and launcher |
| `artwork/` | Editable SVGs and maintained design specifications |
| `app/src/androidTest/` | Platform instrumentation and 106 precision fixtures |
| `scripts/` | Documentation check, Windows setup/run/test/vendor tools, reference generator |
| `scripts/showcase/` | Emulator captures (`capture.py`) and the plates made from them (`render.py`), into `docs/images/` |
| `scripts/build-android-matrix.ps1` | Isolated ABI builds, native verification, device/API matrix and safe output ownership |
| `scripts/android-artifacts.py`, `scripts/android-emulator.ps1` | Standard-library APK/ELF inspection and dedicated sequential AVDs |
| `scripts/configure-vscode.ps1` | Private editor workspace and JDK 17 daemon |
| `scripts/build-release.ps1`, `scripts/export-signing-backup.ps1` | Permanent private signing and interactive portable key backup |
| `scripts/prepare-release.py` | Public production folder, corresponding source, checksums and compatibility |
| `artifacts/android/` (ignored) | Canonical APKs, one build manifest, runtime reports and Gradle intermediates |
| `gradle/`, root/app Gradle files | Build configuration, wrapper and dependency/asset audits |
| `docs/user/`, `docs/reference/`, `docs/development/` | Calculator guides, technical contracts and engineering |
| `LICENSE`, `COPYRIGHT`, `THIRD_PARTY_NOTICES.md`, `licenses/` | Project grant and upstream notices |

See [architecture](architecture.md), [testing](testing.md) and
[repository policy](repository-policy.md) before moving/excluding modules.
