# Mathematical result labels

Axioma distinguishes a finite real result from a mathematical diagnostic, invalid
input and an exhausted resource budget. The Rust engine decides the diagnostic
at the failing operation and returns it as a typed error; Android receives it as
`EvaluationException` and does not infer mathematics by matching error text.

## Labels

| Label | Examples | Meaning |
| --- | --- | --- |
| `Undefined` | `tan(pi/2)` in RAD, `tan(90)` in DEG, `1/0`, `ln(0)`, `0^-1`, `log(5;1)` | The operation has no defined finite value at that argument. |
| `Indeterminate` | `0/0`, `0^0` | The written form is not assigned a value by Axioma's policy. |
| `Not real` | `sqrt(-1)`, `ln(-1)`, `(-2)^pi`, `(-1)^(1+1E-100)` | The value is not a real number; complex evaluation is not implemented. |
| `Out of range` | `10^10000`, `1E5000*1E5000` | The decimal order would exceed ±9999; this does not make the expression undefined. |
| `Too complex` | `sin(10^9000*pi)` | An exact or numerical budget ran out before the answer was certain. |

Odd roots of negative numbers are real: `(-8)^(1/3)` is −2. The parity of an
exponent is always read from its exact value, so a near-integer exponent is
never rounded into an integer.

Large exact values are results, not range errors: `1E4900*1E4900` is 10⁹⁸⁰⁰.
Only a decimal order beyond ±9999 is Out of range.

Invalid syntax, unknown names and input limits are syntax errors with a message
and a position, such as `Missing operator between numbers (position 3).` They
never become `Undefined`. Operand failures propagate before any outer operation
can erase them: `0*(1/0)` stays Undefined and `0*sqrt(-1)` stays Not real.

## Trigonometric behavior

In RAD mode, `tan(pi)` is exactly zero. Tangent is undefined at `pi/2 + k*pi`
for integer `k`, including positive and negative equivalents. These follow from
the [NIST trigonometric definitions and zeros](https://dlmf.nist.gov/4.14).
In DEG mode, the corresponding poles are `90 + 180*k` degrees.

The poles are recognized from exact rational multiples of π or exact degree
angles. No tolerance window is added around a pole: `tan(pi/2+1E-40)` is a
finite value near −1E40, not Undefined. A decimal approximation of π is not
treated as symbolic π. See [exact arithmetic](exact-arithmetic.md).

## Presentation and editing

Complete expressions show a typeset English label in the result area during
preview and after equals. Unfinished expressions wait for valid input; syntax
errors are explained on equals. Diagnostic labels use MathJax text and the same
single result area as numbers, at a smaller consistent text size in preview and
after equals. Accessibility announces them as a result rather than an
approximate number.

Labels never enter the numeric continuation, precision-copy action or numeric
history. After equals on a diagnostic, entering a number starts a new expression.
Backspace can still edit the expression that produced it. Switching angle modes
recomputes the diagnostic, and completed diagnostics are recomputed when saved
activity state is restored.

## LMath reference

LMath's `src/algebra/degeneradas.ts` and
`src/algebra/expr/diagnosticoConstante.ts` informed the separation of undefined,
indeterminate and non-real expressions. `src/CAS/numeros/resultadoNumerico.ts`
also separates numerical failures from successful approximations. Axioma uses
own Rust diagnostics, without the mathjs evaluator or tolerance-based pole
guards. Its algebra, calculus and curve tracing are adapted to Rust from LMath.
