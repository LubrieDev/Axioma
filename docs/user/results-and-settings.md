# Results, settings and history

Open overflow → **Settings**. Every choice applies at once and is remembered;
changing one updates the current result without adding history entries.

| Setting | Choices |
| --- | --- |
| Result format | Exact (default) or Numerical; see below |
| Digits in decimals | 6, 10, 15 or 30 (default) significant digits on the display |
| Angle unit | Radians (default) or degrees, the same as the RAD/DEG key |
| Keep history | When off, new calculations are not saved; saved ones stay |
| Theme | The system's (default), light or dark |
| Language | The phone's (default), English or Español |
| Vibrate on key press | On by default; the system's touch feedback must be on too |
| Keep the screen on | Off by default |

**Credits** lists the projects behind Axioma, the components it ships and their
licenses.

## Result formats

| Input | Exact | Numerical |
| --- | --- | --- |
| `2+1/2` | `5/2` | `2.5` |
| `sqrt(81)` | `9` | `9` |
| `sqrt(8)` | `2√2` | `2.82842712474619009760337744842` |
| `1/sqrt(2)` | `√2/2` | Decimal approximation |
| `1/(sqrt(5)-sqrt(3))` | `(√3+√5)/2` | Decimal approximation |
| `e` | `e` | `2.71828182845904523536028747135` |

The screen typesets fractions and radicals. Exact shows a closed form built from
numbers, radicals, π and e. When the value needs a function with no exact
rewrite, such as `sin(1)`, or the exact form would only repeat the input, Exact
shows the decimal marked with ≈ and keeps the exact source for copying and
continuing. Integers up to 100 digits are shown in full, in right-aligned lines
of 30 digits; wide sums break between terms the same way.

Both modes preserve exact continuation instead of reconstructing rounded digits.
An oversized result can retain its original expression or report an input limit.
A digit after equals starts a new calculation.

## Precision and sizing

Approximate results retain up to 40 and display up to 30 **significant digits**.
The integer part counts: displayed e has 29 decimal places. Trailing zeros are
removed. Fewer digits can be chosen in Settings; the digits of a whole part are
never cut, so 123456789 stays complete with 6. Copying with full precision always
gives 40. Magnitudes below 10⁻⁶ or from 10²¹ use scientific notation, written
`1.5E-7` in copied text and 1.5 × 10⁻⁷ on screen. Output rounds to nearest, ties
to even, independently at each digit budget.

Every shown digit is certain: the engine works with an error interval and
raises its precision, up to 3200 digits, until the whole interval rounds to the
same digits. See [known limits](known-issues.md).

While editing, the result is half the input font size at reduced opacity. Equals
halves the input and doubles the result's target size with full opacity. Editing
restores the hierarchy. Long results fit further within the panel, independently
of the input's horizontal scrolling.

## Diagnostics

| Label | Intended meaning |
| --- | --- |
| Undefined | No defined finite value at the argument, such as `1/0` |
| Indeterminate | A form not assigned a value by policy: `0/0`, `0^0` |
| Not real | Outside the real domain, such as `sqrt(-1)` |
| Out of range | A numerical range limitation, not a mathematical identity |
| Diverges | An integral, limit or series without a finite value |
| Not supported | An operation unavailable to the evaluator |

Syntax and resource errors (Too complex) are separate. Syntax errors name the
problem and its position. Diagnostic labels are never numerical continuation values.

Some results carry a note: an approximated area, a limited search for roots, no
real solution, true for every number, or whether a comparison is true or false.

## History and copying

The latest 50 completed calculations retain input, angle mode and result data.
Saved rows keep their recorded presentation; opening a row reevaluates using the
current result format and its saved angle. History has its own clear action.

Overflow actions copy input, original-expression LaTeX, retained decimal digits
or exact source when available. Copied text and LaTeX read back to the same
value. See [privacy](privacy.md),
[result formats](../reference/result-formats.md) and
[decimal precision](../reference/decimal-precision.md).
