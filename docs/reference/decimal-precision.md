# Decimal precision

Axioma retains up to **40 significant decimal digits** and displays up to **30**,
or fewer when Settings asks for it: the shorter display is rounded from the 40.
The integer part counts, leading zeros do not, and scientific exponents do not.
For example, the displayed approximation of e has 29 decimal places:

```text
2.71828182845904523536028747135
```

The retained approximation is:

```text
2.718281828459045235360287471352662497757
```

Trailing zeros are omitted. These are digit budgets, not a requirement to append
zeros to every result. Exact integers, fractions and radicals remain separate
from decimal approximations; no fraction is guessed from rounded digits.
Settings selects Numerical or Exact presentation. Both retain exact expressions
for continuation; see [result formats](result-formats.md).

## Certain digits

Every digit shown is a digit of the exact value. The engine evaluates the
canonical exact expression (see [exact arithmetic](exact-arithmetic.md)) with
**ball arithmetic**: each intermediate value is a decimal midpoint and a radius
that bounds its error. Elementary functions add a proven bound for their own
truncation and rounding.

Evaluation starts with 50 working digits. When the two ends of the resulting
interval round to different 40- or 30-digit strings, or a sign, domain or pole
decision cannot be made because the interval contains the critical point, the
evaluation is repeated with twice the digits, up to 3200. The first precision at
which both ends agree gives the result. A value that still cannot be separated
from zero at 3200 digits, about 10⁻³⁰⁰⁰, is reported as 0; any other undecided
case is reported as Too complex, never guessed.

Rationals do not go through the ball: their 40- and 30-digit strings are rounded
directly from the exact numerator and denominator.

## Own working arithmetic

All production arithmetic is own Rust code, without floating-point types:

- `Nat`: natural numbers in base-10⁹ limbs, with Knuth division and Newton
  integer roots.
- `Rational`: reduced fractions with a sign.
- `Float`: a decimal mantissa and exponent. Rounding is to nearest, upward or
  downward, and reports whether it was exact, so error bounds are never lost.
  Division carries a sticky digit; addition of a far smaller operand uses a
  stand-in that keeps the rounding direction.

Output rounds to nearest with ties to even, independently at 40 and 30 digits.
Magnitudes below 10⁻⁶ or from 10²¹ use scientific notation: `1.5E-7` in copied
text, 1.5 × 10⁻⁷ on screen. Significant-digit budgets apply to the mantissa, and a
carry through 10 adjusts the exponent.

## Elementary functions

The functions are fixed-point series with 20 guard digits:

- π by Machin's formula; ln 2 and ln 10 by atanh series. All three are cached
  at the highest precision computed so far.
- Exponential: reduction by an integer multiple of ln 10, twelve halvings, a
  Taylor series and repeated squaring.
- Natural logarithm: the decimal order contributes a multiple of ln 10; the
  mantissa is halved down to at most 1.5, square roots bring it within 10⁻³ of
  one, and the odd series of 2·atanh((x−1)/(x+1)) finishes.
- Sine and cosine: reduction modulo π/2 with enough digits of π for the size of
  the argument, quadrant folding and their series. Arguments below 10⁻³ use a
  decimal Taylor series, so a tiny result keeps its relative precision.
  Tangent divides sine by cosine once the cosine is certainly nonzero.
- Powers: integer powers by squaring; other positive bases through
  exp(exponent · ln base); square roots by Newton iteration.

The series follow the NIST DLMF identities for
[logarithms and exponentials](https://dlmf.nist.gov/4.6) and
[trigonometric functions](https://dlmf.nist.gov/4.19). These references supply
mathematical identities, not implementation code or dependencies.

Exact angles are recognized before any numerical work: `sin(pi)` is exactly zero,
`tan(pi/2)` is Undefined, and `sin(pi+1E-40)` is about −1E-40 because the shift
by π is an identity, not a subtraction of a rounded π.

## Range and resources

- Decimal orders range from −9999 to 9999; beyond that the result is Out of
  range. Range failures stay distinct from Undefined and from input errors.
- Trigonometric arguments up to 10⁴⁰⁰⁰ are reduced numerically: `sin(10^4000)`
  is evaluated. Larger arguments that are not exact multiples of π are Too
  complex.
- Exact integers and fractions keep up to 8192 digits; longer exact values stay
  as powers and are approximated by the ball.

## Verification

`cargo test` covers certain rounding, tiny and huge values and the K1–K5 cases on
the host. `scripts/generate-precision-fixtures.py` generates 106 test-only
references with Python's Decimal at 160 digits for the instrumentation suite;
Python never enters the APK. The `calc` example prints the retained and displayed
strings of any expression for manual checks.
