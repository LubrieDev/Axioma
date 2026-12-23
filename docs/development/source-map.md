# Source map

Paths are relative to the root. This map describes active code, not proposed features.

| Location | Responsibility |
| --- | --- |
| `Cargo.toml`, `crates/core/src/lib.rs` | Engine API (`parse`, `calculate`), result selection, continuation |
| `crates/core/src/syntax.rs` | Tokens, parser, syntax tree and preview LaTeX |
| `crates/core/src/expr.rs` | Canonical exact values: radicals, rationalization, exact angles, logarithms, domains |
| `crates/core/src/eval.rs` | Interval evaluation with growing precision and certain 40/30-digit rounding |
| `crates/core/src/algebra.rs`, `poly.rs` | Expanding, factoring, common denominators and polynomials over ℚ |
| `crates/core/src/calculus.rs`, `limit.rs`, `series.rs`, `operate.rs` | Derivatives, primitives, limits, infinite series, and the operations written by name |
| `crates/core/src/solve.rs`, `answer.rs` | Equations, inequalities, systems, and how their answers are written |
| `crates/core/src/real.rs`, `trace.rs` | Double-precision evaluation, quadrature and curves for the screen |
| `crates/core/src/consistency.rs` | Random expressions checked against that independent evaluation |
| `crates/core/src/num/` | `Nat`, `Rational`, `Float` and the elementary function series |
| `crates/core/src/print.rs`, `format.rs` | Exact LaTeX/text, line-broken display, decimal notation |
| `crates/core/src/error.rs` | Typed evaluation errors; syntax issues are codes that the app words in its language |
| `crates/core/examples/calc.rs`, `ask.rs` | Command-line calculators for trying expressions on the host |
| `crates/ffi/` | UniFFI bridge (`axioma-ffi`) and the `uniffi-bindgen` binary |
| `app/src/main/kotlin/org/axioma/calculator/NativeCalculator.kt` | Adapter to the engine and its errors |
| `MainActivity.kt` in that package | Screen, preview/equals, state, copying, Settings and history |
| `EngineJob.kt` | One calculation on the engine thread |
| `Results.kt`, `Storage.kt` | Preview/result/status data, persistent format, angle unit and local history |
| `CalculatorInput.kt`, `CalculatorKeypad.kt` | Selection-aware keypad editing; the basic and scientific keypad |
| `GraphActivity.kt`, `GraphView.kt` | Function graphs, behind `BuildConfig.GRAPHING` |
| `HistoryPanel.kt` | Past calculations in the place of the keypad |
| `ExpressionEditor.kt`, `KeyboardView.kt`, `KeyboardLayouts.kt` | Source editor and its keyboard, adapted from Tactus |
| `Ordo.kt`, `OrdoControls.kt`, `Sheets.kt` | Ordo surfaces, the Fluvent faces, segmented control, switch and menu |
| `SettingsSheet.kt` | Preferences and credits |
| `Appearance.kt` | Theme and language of Axioma alone, on every Android version |
| `FormulaView.kt`, `MathText.kt`, `MathGlyphs.kt`, `LaunchScreen.kt` | Offline presentation, unfinished input, cached formula images and startup |
| `app/src/main/assets/renderer/` | Own HTML/JS and pinned MathJax/font assets |
| `app/src/main/res/`, `app/src/main/AndroidManifest.xml` | Strings, themes, vectors, permissions and launcher |
| `artwork/` | Editable SVGs and maintained design specifications |
| `app/src/androidTest/` | Platform instrumentation and 106 precision fixtures |
| `scripts/` | Documentation check, Windows setup/run/test/vendor tools, reference generator |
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
