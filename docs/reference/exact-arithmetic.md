# Exact arithmetic and trigonometric angles

## Motivation

In an early version, `sin(pi)` in RAD mode displayed `8.671810130123781e-35`:
an approximation of π was passed to a numerical sine, and a result that is
mathematically zero became a visible residual. More digits cannot establish an
identity. Axioma therefore computes exactly first and approximates last.

## Integer and rational foundation

`Nat` stores little-endian base-10⁹ limbs and implements addition, subtraction,
schoolbook multiplication, Knuth division, powers, GCD and Newton integer roots.
`Rational` stores a sign, a reduced numerator and a positive denominator; zero is
`0/1`. Decimals and scientific literals are read from their token text, never
through floating point, so `0.1+0.2` is exactly 3/10 and `(1E100+1)-1E100` is 1.

## Canonical exact values

The syntax tree is lowered into `Expr`, a canonical exact value: numbers, π and
e, sums, products, powers, sin/cos/tan, ln and log. Subtraction, division and
roots do not exist in it: `a − b` is `a + (−1)·b`, `a/b` is `a·b⁻¹` and `√a` is
`a^(1/2)`. Every constructor simplifies as it builds:

- Sums collect like terms; products collect like bases and add their exponents.
  `sin²x + cos²x` becomes 1.
- Products distribute over sums of numbers, constants and radicals while the
  result has at most 32 terms, so algebraic numbers keep one form:
  (1 + √2)(1 − √2) = −1. Powers of such sums expand up to the 64th power.
- Radicals of any index take out perfect powers by trial division with primes
  below 1000 and a final exact-root test: √12 = 2√3, ∜48 = 2∜3. A radicand that
  is itself a power lowers the index: ⁶√4 = ∛2. Radicals with the same index
  merge: √2·√3 = √6, ∛2·∛4 = 2.
- Denominators are rationalized when each term has a rational square, splitting
  off one radical at a time: 1/(√5 − √3) = (√3 + √5)/2 and
  1/(1 + √2 + √3) = (2 + √2 − √6)/4.
- √(a + b√c) is denested when a² − b²c is the square of a rational d:
  √(2 + √3) = (√2 + √6)/2. The principal nonnegative root is kept:
  √((√2 − 2)²) = 2 − √2.
- Rational exponents of negative numbers are decided from the exact exponent:
  odd roots are real, (−8)^(1/3) = −2 and (−8)^(2/3) = 4; even roots are Not real.
- Logarithms of exact powers are exact: log(1000) = 3, log(8;4) = 3/2,
  ln(e³) = 3, e^(ln 5) = 5. Other logarithms keep their form.

Division by an exact zero is Undefined, `0/0` and `0^0` are Indeterminate, and
these decisions happen before any rounding: `1/(0.1+0.2-0.3)` is Undefined.

## Trigonometric recognition

Each argument is split into a rational multiple of π plus a rest. In degrees,
the angle is first converted exactly, so 30 becomes π/6.

- Whole turns vanish exactly, whatever the size of the multiple:
  `sin(1E4000*pi)` is 0.
- With no rest, multiples of π/12 (15°), π/10 (18°) and π/8 (22.5°) have exact values
  from a table of radicals: sin(15°) = (√6 − √2)/4, cos(36°) = (1 + √5)/4,
  sin(22.5°) = √(2 − √2)/2, tan(75°) = 2 + √3. Poles such as `tan(pi/2)`
  and `tan(90)` in DEG are Undefined.
- With a rest, a quarter-turn shift is applied as an identity:
  tan(π/2 + x) = −1/tan x, sin(π + x) = −sin x. A tiny offset is therefore never
  lost against a rounded π: `tan(pi/2+1E-4950)` is about −1E4950.
- A negative coefficient comes out by parity: sin(−x) = −sin x.

Decimal approximations such as `3.141592653589793` are not symbolic π. In DEG,
`pi` still means π degrees.

## Main calculation pipeline

`calculate(source, angle, format)` parses, lowers into `Expr`, approximates it
(see [decimal precision](decimal-precision.md)) and chooses the presentation.
`Calculation` carries distinct strings; empty means unavailable, never zero:

- `exact`: the canonical exact value as parseable text, such as `(√6-√2)/4`.
- `precise` and `display`: the certain 40- and 30-digit decimals.
- `text` and `latex`: what the screen shows.
- `continuation`: what an operator after equals inserts.
- `exact_display`: whether the shown value is exact.

## Screen, history and continuation

- Exact mode shows the closed form when it is built from numbers, radicals and
  powers of π and e with small exponents, fits 256 characters, and does not only
  repeat the input. Fractions show up to 30 digits per component; integers up to
  100 digits, in right-aligned lines of 30. A sum over a common denominator
  longer than six digits shows its decimal instead.
- Otherwise the decimal is shown, marked with ≈ unless it is the whole value
  (`0.125` of 1/8, or 1 × 10⁹⁹⁹⁹ of `10^9999`).
- Numerical mode shows the decimal and keeps the exact value internally.
- The overflow menu offers Copy exact result independently of Copy full
  precision result.
- Operators after equals use the exact value, grouped unless it is a
  nonnegative integer, a constant or a function call. Thus `1/3`, equals,
  multiply, 3, equals produces exactly 1. New digits start a new calculation;
  backspace edits the source expression.
- Continuation must parse and fit 1024 characters. Otherwise the original
  expression is used in parentheses. No rounded decimal replaces an exact value.
- History saves exact, decimal, continuation and presentation data with the
  angle mode. Selecting a record reevaluates its original expression with the
  current engine. Activity recreation also reevaluates without adding duplicates.

## Limits

- Input: 2048 characters, 256 nodes, 48 levels.
- Exact integers and fractions keep up to 8192 digits. Radicands are factored
  only below 300 digits, radical indices up to 1000. Sums keep at most 32 terms
  when expanding, and an exact value holds at most 4000 nodes. Beyond these, a
  value stays unexpanded or the result is Too complex.

Engine tests on the host cover exact arithmetic, radicals, rationalization,
denesting, special angles, logarithms, the K1–K5 cases and diagnostics. Neither
the application nor its tests include third-party mathematical libraries.
