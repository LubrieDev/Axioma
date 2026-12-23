# Result formats and exact radicals

Open the overflow menu in the upper-right corner, choose **Settings**, and select
**Numerical** or **Exact** under **Result format**. The preference is stored locally
and survives activity recreation and fresh launches. Exact is the default.

| Expression | Numerical | Exact |
| --- | --- | --- |
| `2+1/2` | `2.5` | `5/2` |
| `6/8` | `0.75` | `3/4` |
| `sqrt(81)` | `9` | `9` |
| `sqrt(8)` | `2.82842712474619009760337744842` | `2√2` |
| `sqrt(8)+sqrt(18)` | Decimal approximation | `5√2` |
| `1/sqrt(2)` | Decimal approximation | `√2/2` |
| `1/(1+sqrt(2))` | Decimal approximation | `√2-1` |
| `sqrt(3+2*sqrt(2))` | Decimal approximation | `1+√2` |
| `\sqrt[4]{48}` | Decimal approximation | `2×3^(1/4)`, shown as 2∜3 |
| `cos(pi/4)` in RAD | Decimal approximation | `√2/2` |
| `e` | `2.71828182845904523536028747135` | The same decimal, shown after ≈ |

The middle and right columns are the copied text. The screen typesets the result
with MathJax: stacked fractions and radical signs. An exact form that would only
repeat the input, such as `e` or `1/3`, is shown as its decimal with ≈.

Numerical mode retains 40 significant decimal digits and displays up to 30.
Integers stay integers, without appended decimal zeros. Exact mode shows closed
forms built from numbers, radicals and powers of π and e; values that need a
function with no exact rewrite, such as `sin(1)`, are shown as decimals while the
exact form is kept for copying and continuing.

Changing the preference recalculates the current preview or completed result
without adding history entries. Entering a number alone still has no provisional
duplicate result. History rows retain the representation originally recorded;
opening a row reevaluates its expression using the current preference. The
setting does not change the saved angle mode.

## Engine model

`NativeCalculator.calculateMode(source, degrees, exact)` calls the Rust engine's
`calculate` through UniFFI. Android stores the preference and displays the
engine's strings; it does not evaluate or simplify expressions. MathJax also
performs presentation only.

Radicals are powers with rational exponents of positive integers, so any index
works the same way. [Exact arithmetic](exact-arithmetic.md) describes how they
are simplified, merged, rationalized and denested. No floating-point proximity
test is used to establish equality, cancel terms or reconstruct a constant.

Sums print over a common denominator with a positive leading term:
(√6 − √2)/4, √2 − 1, (1 + π)/2. Products juxtapose factors and keep a dot only
before a digit: 2π√3, but 2·3^π.

## Continuation and diagnostics

Result format controls presentation. Both formats retain the exact expression for
continued operations. Consequently, a decimal preview of `sqrt(8)` multiplied by
`sqrt(2)` gives exactly 4. Sums, products and negative values are grouped before
insertion, preserving power precedence. If the exact text exceeds 1024
characters or fails to parse, continuation uses the original expression in
parentheses, never rounded digits.

Copy exact result copies the parseable exact text; Copy full precision result
copies the 40-digit decimal. Settings never converts a diagnostic into a number.
Both modes preserve Undefined, Indeterminate, Not real, Out of range and Too
complex. In particular, `1/(sqrt(8)-2*sqrt(2))` is Undefined and `0*sqrt(-1)`
remains Not real.

## Explicit bounds

- Input: 2048 characters, 256 nodes, 48 levels.
- Radicands are factored below 300 digits with primes under 1000 and an exact
  root test. Expansion keeps at most 32 terms.
- The screen shows exact forms up to 256 characters of text and 2048 of LaTeX,
  fractions up to 30 digits per component and integers up to 100 digits, and
  sums whose common denominator has at most six digits. Larger values use a
  marked decimal while keeping the complete exact text for copying and
  continuation.
- Unknowns and calculus are described in [algebra](../user/algebra.md); complex
  arithmetic is not implemented.

## Reference

LMath's `src/math/simbolico/valorExacto.ts` informed square-factor extraction,
integer-root proofs, conjugate division and shared denominator presentation;
`src/algebra/expr/radicales.ts` informed domain-preserving radical rewrites. All
production implementation is own Rust; no TypeScript, mathjs, Obsidian or
external mathematical library is imported.
