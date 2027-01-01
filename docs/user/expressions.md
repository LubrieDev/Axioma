# Expressions and mathematical syntax

See [known issues](known-issues.md) for limits. Everything here works over the real
numbers. Unknowns, equations and calculus have [their own page](algebra.md).

## Numbers and operators

Accept decimal points or commas, scientific literals (`1E-3`), constants `pi`, `π`,
`e`, and `+ - * / ^ %`. Unicode `× ÷ − · √` is accepted. Parentheses, brackets and
braces group ordinary expressions. Adjacent operands can multiply: `2(3+4)`,
`(2+3)(4-1)`, `2pi`.

| Expression | Meaning/result |
| --- | --- |
| `2+3*4` | `14` |
| `(2+3)*4` | `20` |
| `-2^2` | `-4` |
| `(-2)^2` | `4` |
| `2^3^2` | `512`: powers associate right |
| `6/2(1+2)` | `9`: multiplication/division share precedence and associate left |
| `200*10%` | `20`: percent divides by 100 |
| `200+10%` | `200.1`, not a contextual percentage increase |
| `200*(1+10%)` | `220` |

Percent binds before powers; `(2^3)%` is 0.08. Use explicit grouping where needed.
Only an upper-case `E` starts scientific notation: `2E3` is 2000. A lower-case
`e` is always Euler's number, so `2e+3` is 2e + 3. Letters run together split
into known names: `esin(30)` is e·sin(30).

## Functions and angle units

Names: `sqrt`, `root`, `abs`, `sin`, `cos`, `tan`,
`cot`, `sec`, `csc`, `arcsin`, `arccos`, `arctan`, `sinh`, `cosh`, `tanh`, `coth`, `sech`, `csch` and their inverses, `ln`, `log`, `exp`. Functions normally need a
grouped argument. `ln` is natural log; plain `log` is base 10. Use a semicolon for
an arbitrary base: `log(argument;base)`. `log(8;2)=3`; `log(8,2)` instead means
base-10 log of decimal 8.2.

RAD means radians; DEG means degrees. Units are not inferred. In RAD,
`sin(pi)=0`, `tan(pi)=0`, and `tan(pi/2)` is Undefined. In DEG, `sin(90)=1` and
`tan(90)` is Undefined. Selected multiples of pi/12 in RAD or 15 degrees in DEG
have exact radical values.

## Degrees, minutes and seconds

`17°34'23"` is an angle, also written `17°34′23″` or `17^{\circ}34'23''`. The `° ′ ″` key, on the
second page of the scientific keypad, writes the sign that comes next.

- Angles added, subtracted or scaled by numbers are answered the same way:
  `89°59'60"-48°34'23"` is `41°25′37″`.
- One angle on its own is converted, as `75°` is: radians in RAD, decimal degrees in DEG (`10°30'` is `10.5°`).
- `dms(x)` writes x degrees this way, whatever the unit: `dms(72.345687)` is `72°20′44.4732″`.

Seconds are rounded to four decimals, and marked with ≈ when that loses something.

## Proportions

A colon is a ratio, so `2:3=4:x` (or `2:3::4:x`) gives `x=6`.

## Supported LaTeX

Formulas can be pasted from a note as they are, `$…$` included:

- `\frac{1}{2}`, `\frac12`, `\dfrac`, `\tfrac`, `\sqrt{8}`, `\sqrt[3]{27}`, `2^{3}`, `\binom{5}{2}`.
- `\pi`, `\infty`, `30^\circ`, `\cdot`, `\times`, `\div`, `\bmod`, `\le`, `\ge`, `\ne`.
- `\sin 2x` is sin(2x), `\sin^2 x` is (sin x)² and `\sin^{-1} x` is arcsin(x). Without
  brackets a function takes a coefficient and its letters, but not `\sin x \cos x` whole.
- `\log_{2} 8`, `\ln x`, `\left|x\right|`, `\lvert x\rvert`, `\lfloor x\rfloor`, `\lceil x\rceil`.
- `\sum`, `\prod`, `\int`, `\lim` and `\frac{d}{dx}`, with `dx` or `\mathrm{d}x`: see
  [algebra and calculus](algebra.md#calculus).
- Greek letters as unknowns: `\theta`, `\alpha`, `\beta`, `\gamma`, `\delta`, `\epsilon`, `\lambda`,
  `\mu`, `\rho`, `\sigma`, `\tau`, `\phi`, `\omega`. A `\var…` form is the same letter.
- `{a \over b}`, and `n 2^n` without a sign between the letter and the power.
- `\begin{cases} … \\ … \end{cases}` for systems, `\operatorname{lcm}`, and spacing
  commands, which are ignored.
- `bmatrix`, `pmatrix`, `vmatrix`, `matrix`, `smallmatrix` and `array`, `A^T` and `\det`: see
  [matrices](algebra.md#matrices).

This is a subset, not a complete LaTeX parser: `\pm` and `\vec` are not read. `x^23` is x²³, where LaTeX would need `x^{23}`.

Indexed roots such as `\sqrt[3]{27}` are read with their index, and
`27^(1/3)` is the same value: both give 3. Odd roots of negative numbers are
real, `(-8)^(1/3)` is −2.

## Inverse and hyperbolic functions

| Expression | Meaning/result |
| --- | --- |
| `arcsin(1/2)`, `asin(1/2)`, `sin⁻¹(1/2)`, `sin^-1(1/2)` | `π/6`, or 30 in degrees |
| `arctan(1)` | `π/4`, or 45 in degrees |
| `arcsin(2)` | Not real: the argument must be between −1 and 1 |
| `sinh(1)` | `e/2-1/(2e)`: hyperbolic functions are written with powers of e |
| `cosh(ln(2))` | `5/4` |

`sin⁻¹` is the inverse function, not 1/sin; write `1/sin(x)` for that. The angle
unit applies to the result of inverse functions, and not to hyperbolic ones.

## Roots, absolute value and factorial

| Expression | Meaning/result |
| --- | --- |
| `root(27;3)`, `∛27`, `\sqrt[3]{27}` | `3`: the index follows a semicolon, as the base of `log(x;b)` |
| `root(48;4)`, `∜48` | `2∜3` |
| `root(-16;4)` | Not real: even roots of negative numbers |
| `\|sqrt(2)-2\|`, `abs(sqrt(2)-2)` | `2-√2`: the sign is decided on the exact value |
| `\|1/2-1\|`, `\left\|\frac{1}{2}-1\right\|`, `\lvert -2\rvert` | `1/2`, `2` |
| `5!` | `120` |
| `2^3!` | `64`: factorial binds before powers, like percent |
| `-3!` | `-6` |
| `5!!` | `15`: the double factorial 5·3·1; write `(5!)!` for the factorial of 120 |
| `(-1)!` | Undefined |
| `(1/2)!` | `√π/2`: half-integers have an exact value |
| `(1/3)!`, `π!` | Not supported: the gamma function is not implemented in general |

A bar where an operator could stand closes the innermost open bar, so
`||-2|-5|` is 3 and `2|-3|+1` is 7. Brackets inside bars start afresh:
`|(2|-3|)|` is 6. For anything less clear, use `abs(...)`.

Factorials are exact integers up to `3248!` and double factorials up to
`5982!!`; beyond, the value passes 10^9999 and is Out of range. Integers longer
than 100 digits are shown as decimals and copied exactly.

Inputs are bounded to 2048 characters, 256 nodes and 48 levels. Unknown names,
invalid arguments and exceeded bounds produce a message with the position of the problem, in English or Spanish. The keyboard
can enter more characters than the mathematical parser accepts.
