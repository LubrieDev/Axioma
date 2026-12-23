# Architecture and runtime flows

The Android SDK supplies native UI, written in Kotlin with plain views (no
AndroidX or Compose). Kotlin coordinates input,
preferences and activity state. Own Rust code evaluates mathematics and reaches
the app through UniFFI. MathJax 4.1.3 in an offline WebView typesets supplied
LaTeX and exports control glyphs; it has no CAS bridge.

## Components

- `crates/core` (`axioma-core`) is the engine. It has no dependencies, so it
  builds for the host (tests, the `calc` example) as well as for Android.
- `crates/ffi` (`axioma-ffi`) exposes `parse`, `calculate` and `engine_version`
  through UniFFI and builds `libaxioma_ffi.so`. The core stays free of binding
  code so it can also target WASM.
- Gradle runs `cargo ndk` for the selected ABIs (`cargoNdk<Variant>`) and
  generates Kotlin bindings in package `org.axioma.engine` (`uniffiBindings`).
  Both outputs are registered through the AGP variant API, so a plain
  `./gradlew assembleDebug` builds everything.
- `NativeCalculator.kt` adapts the generated API to the UI and maps engine
  errors to `EvaluationException` codes or to syntax messages with a position.

## Evaluation flow

1. CalculatorInput edits source/selection; ExpressionEditor supplies the app-owned
   keyboard, a KeyboardView adapted from Tactus. MainActivity schedules preview evaluation, and
   EngineJob runs it on a thread of its own: short calculations are waited for, long
   ones arrive later, and a result the input no longer asks for is dropped.
2. `parse` reads the source into a syntax tree that keeps the user's notation
   (÷ or a fraction bar, × or juxtaposition) and returns its LaTeX for the
   preview. A run of letters is split into known names, longest first, so `esin`
   reads as e·sin. Only an upper-case `E` starts scientific notation; `e` is
   always the constant.
3. `calculate(source, angle, format)` lowers the tree into a canonical exact
   value and simplifies it while lowering (see below).
4. The exact value is approximated by interval (ball) arithmetic. Precision
   starts at 50 digits and doubles up to 3200 until both ends of the interval
   round to the same 40 and 30 significant digits. A domain or pole decision is
   taken only when the interval excludes the doubt; otherwise precision grows.
   What stays undecided at the top precision is reported, never guessed.
5. The format chooses an exact or decimal presentation; continuation always
   carries the exact text when it fits.
6. MainActivity forwards LaTeX to FormulaView. Generations, serialized rendering and stale
   result checks coordinate asynchronous WebView updates.

`Calculation` contains `exact`, `precise`, `display`, `continuation`, `text`,
`latex` and `exact_display`. Empty means unavailable, never zero.

## Mathematical representation

- `Nat` holds natural numbers in base-10⁹ limbs (Knuth division, Newton roots);
  `Rational` keeps reduced fractions with a sign. `Float` is a decimal mantissa
  and exponent with directed rounding that reports whether it was exact.
  Elementary functions (π, ln 2, ln 10, exp, ln, sin/cos) are fixed-point series
  over these types. No production path uses binary floating point.
- `Expr` is the canonical exact value: numbers, π and e, sums, products, powers,
  sin/cos/tan, ln and log. Subtraction, division and roots do not exist in it
  (`a − b` is `a + (−1)·b`, `√a` is `a^(1/2)`), so like terms and like powers
  meet. Constructors take radicals out (√12 = 2√3), lower radical indices
  (⁶√4 = ∛2), rationalize denominators with up to a few square roots, denest
  √(a + b√c) when possible, read exact angles at multiples of π/12, π/10 and π/8, apply
  quarter-turn shifts as identities, and decide parity and domains on exact
  exponents and arguments. Bounds on digits, radicands, terms and nodes keep
  every step finite.
- `EvaluationError` (syntax with a position, undefined, indeterminate, not real,
  out of range, not supported, too complex) crosses the bridge as a typed
  exception.

## State and rendering

SharedPreferences stores the format and up to 50 history records. Restoring a
record/completed state reevaluates source instead of treating saved decimals as
exact. History restores the entry's angle mode and current global result format.

One FormulaView serves expressions, results and glyph generation. MathGlyphs caches
bitmaps for history rows (MathView). Keys and interface text use
Fluvent Sans Serif; action icons use native vectors. Input shrinks then
pans to its last token. The engine breaks integers longer than 30 digits and wide
sums into right-aligned lines, and the renderer shrinks the answer until its
measured width fits, so no digit is ever clipped. Equals reverses the size
hierarchy. LaunchScreen holds fresh startup branding for 500 ms without
blocking the main thread.

Use [source map](source-map.md), [exact arithmetic](../reference/exact-arithmetic.md),
[surds/results](../reference/result-formats.md), [decimals](../reference/decimal-precision.md),
[diagnostics](../reference/mathematical-status.md), [products](../reference/multiplication-notation.md)
and [rendering](../reference/math-rendering.md). Read
[known issues](../user/known-issues.md) before treating contracts as universally met.
