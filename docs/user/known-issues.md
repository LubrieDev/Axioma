# Known issues and mathematical limitations

Current version: 0.3.0, with the Rust engine. The five defect
groups reproduced in 0.1.0 on 2026-10-18 are **closed**: the new engine decides
domains, parity and ranges on exact values and approximates with intervals that
grow in precision until the answer is certain. Each section below states what
0.1.0 did and what the current engine does.

## K1. Indexed roots are parsed as a different expression

0.1.0 read `\sqrt[3]{27}` as `27*sqrt(3)`. The index is now part of the syntax
tree: `\sqrt[3]{27}` is 3, `\sqrt[4]{48}` is 2∜3 and `\sqrt[2]{4}` is 2. The
calculator also offers `root(x;n)` and the ∛ and ʸ√ keys.

## K2. Tangent range failure can return a false finite number

0.1.0 returned a positive value near 2.3e79 for `tan(pi/2+1e-4950)`. A shift by
π/2 is now an identity, tan(π/2 + x) = −1/tan x, so the result is about
−1E4950, and in degrees `tan(90+1E-4950)` is about −5.73E4951. A proven pole such
as `tan(pi/2)` is still Undefined.

## K3. Rounding can change exponent domain and parity

The parity of an exponent is read from its exact value. `(-1)^(10^80+1)` is −1,
and `(-1)^(1+1E-100)` is Not real, because its exact exponent is a fraction
with an even denominator.

## K4. Valid logarithm bases near one are labeled Undefined

Bases are checked exactly before any rounding. `log(2;1+1E-100)` and
`log(2;1-1E-100)` are about ±6.9314718056E99.

## K5. Original-expression LaTeX can change meaning

Only an upper-case `E` starts scientific notation; lower-case `e` is always
Euler's number. `2e+3` is 2e + 3 and `2e-3` is 2e − 3, so copied LaTeX reads back
with the same value.

## K6. Reciprocal square roots of non-rational values were inverted

Until 2026-12-22, commits up to `30a59cb` read an exponent of −1/2 as 1/2 when the base was
not rational: `1/√π` gave 1.772… instead of 0.564…. Fixed. Random expressions
are now compared with an independent double-precision evaluation in the tests.

## K7. Some equations closed the app or gained and lost solutions

Found and fixed on 2026-12-22:

- Equations whose two sides cancel, such as `(x²−1)/(x−1) = x+1`, failed inside the
  engine and closed the app, even while typing. They now give every x but 1. A
  failure inside the engine is shown as Not supported and never closes the app.
- `|x| = x` and other relations with absolute values or `√(x²)` were answered as
  if they held everywhere or nowhere. They are now solved stretch by stretch.
- Identities ignored their domain: `ln(x) = ln(x)` holds for x > 0, not for every x.
- Roots that only touch zero were missed or noisy: `sin(x) = x` gave 2.1E−8, and
  `eˣ = 1+x` was Not supported. Both give 0.
- Results with a sum, a product, a limit or an area carried conditions about the
  letter those operations use up, such as n ≠ 0.
- Long calculations stopped the screen. They run apart from it now.

Tests compare thousands of random relations with point-by-point checks.

## K8. Old or missing WebView closed the app or left it blank

Fixed on 2026-12-22, before 0.2.0. Without a usable Android System WebView the app closed
on opening, and with one older than Chromium 86 the display stayed empty. It now
shows plain text and asks to update WebView. On Android 8, graphs also closed the app or
drew no curve.

## Documented precision and scope limits

- Graphs do not find a relation that touches zero without changing sign, such as `sin(x)+cos(y)=2`,
  unless it is a power, root or absolute value equal to zero, a single wave at its limit, or a conic. See [graphs](algebra.md#graphs).
- Results keep 40 significant digits and show 30. Both are certain: the engine
  raises its working precision (up to 3200 digits) until the whole error
  interval rounds to the same digits. A value it cannot separate from zero at
  that precision is shown as 0.
- Decimal orders range from −9999 to 9999; beyond that the result is Out of
  range. Exact integers and fractions keep up to 4000 digits; longer values
  stay as powers.
- Input bounds: 2048 characters, 256 nodes, 48 levels. Radicands are factored
  only below 300 digits, products of sums expand to at most 32 terms, and an
  exact value holds at most 4000 nodes. Beyond these, the result is Too complex
  or falls back to its decimal. Sums and products add up to 2000 terms, fewer when
  each term is long, as with one sum inside another.
- Conditions on letters are solved for one of them when a single range tells them all. Those that
  hold in several regions are written as they come out, such as `ab/(1−b) ≥ 0` for `|x−a| = bx`, and
  so are those that no range describes. An equation whose conditions cannot be found, or that has more
  solutions along a whole range of a letter, such as `|a|+|x| = a−x`, is Not supported.
- An answer has a line for at most six special values of its letters. A value beyond those, or whose
  solutions cannot be found, is excluded with `≠` in the general answer.
- Exact rationalization handles denominators whose terms have rational squares,
  such as 1/(√5 − √3) or 1/(1 + √2 + √3). Denominators with cube roots stay as
  written.
- Matrices are limited to 6×6 and their powers to 100. An answer from `factor`, `divisors` or `totient` needs at most 40 digits with prime factors
  that can be found quickly; otherwise it is Too complex.
- A letter keeps a number, a matrix or a single solution, never an expression with other letters.
- `gamma(x)` and factorials between integers are exact at halves, such as `gamma(1/2) = √π`, and decimal elsewhere.
- `diag` and `jordan` need real, exact eigenvalues.
- [Functions by pieces](algebra.md#functions-by-pieces) take a single letter, with numbers in their
  conditions. An equation with waves on an endless piece, which has endless solutions there, is Not supported.
- `implicit(...)` takes equations in the letters x and y, and gives the first derivative only.
- With complex numbers, limits, areas, factorials and rounding are Not supported. `csolve` takes
  polynomials and quotients of them.
- [Differential equations](algebra.md#differential-equations) outside the listed kinds are Not supported.
- Not everything has [steps](algebra.md#step-by-step): plain arithmetic, roots found by search and
  trigonometric calculus in degrees do not.
- Not supported in [algebra and calculus](algebra.md): primitives without an
  elementary form (e^(x²), sin(x)/x), though their areas are approximated, and exact for
  sin(x)/x from 0 to ∞; series with waves or roots of the index, such as Σsin(n)/n, unless their
  signs alternate; power series other than Σp(n)xⁿ and Σxⁿ/n; inequalities that mix
  a wave with something that does not repeat, such as x·sin(x) > 0; `floor` of unknowns, and their factorials outside a sum.
- Areas without an exact form are double-precision approximations without a proven
  error, and roots found by search cover only −100 to 100. Both are labelled.
- `log10(...)` and `cbrt(...)` are not accepted aliases: use `log(...)`,
  `log(x;b)`, `∛x` or `root(x;3)`.

See [expressions](expressions.md), [results](results-and-settings.md),
[exact arithmetic](../reference/exact-arithmetic.md) and
[decimal precision](../reference/decimal-precision.md).
