# Equations, algebra and calculus

Every letter but `e`, `f`, `i` and `o` can be an unknown; `e` is always Euler's number and
`i` the imaginary unit, unless a sum or another operation names it. The less usual letters
`d g h j l m q r s w` are read on their own or in pairs, as in `mx+b`, so that a misspelt function
is still reported. `dx`, `dy` and `dt` are kept for derivatives, integrals and differential
equations, and inside an integral `d` is never a letter.
Everything can be written in the LaTeX used in notes such as Obsidian's; see
[what is read](expressions.md#supported-latex). Press ⇆ on the scientific
keypad twice for algebra and calculus, three times for rewriting expressions, four times for matrices,
series and integers, and five times for complex numbers, differential equations, conics and data.
The keys write the same LaTeX, and `( )` moves to the
next place in the order it is read: for `Σ`, the start, the end and then the term.
The bounds of `∫` may stay empty.

## Equations, inequalities and systems

| Input | Result |
| --- | --- |
| `x^2-5x+6=0` | `x=2; x=3` |
| `sin(x)=1/2` | Every family of roots, with its period |
| `sin(5x)=sin(2x)` | `x=2πn/3; x=π/7+2πn/7; n∈ℤ` |
| `1+tan(x)^2=1/cos(x)^2` | An identity: `x∈ℝ`, with `x ≠ π/2+πn` |
| `ax^2+bx+c=0` with other letters | Solved for x |
| `x^2≤4` | `x∈[-2; 2]` |
| `1<x<3`, `x>1;x<3` | `x∈(1; 3)` |
| `x≠3` (`!=` would read as a factorial) | `x∈(-∞; 3)∪(3; ∞)` |
| `sin(x)>0` | `x∈(2πn; π+2πn); n∈ℤ` |
| `0<x<2π;sin(x)=1/2` | `x=π/6; x=5π/6` |
| `\begin{cases} x+y=3 \\ x-y=1 \end{cases}`, `x+y=3;x-y=1` | `x=2, y=1` |
| `cos(x)=x` | `x≈0.739085133215`, found numerically |
| `2^10=1024` | ✓ True |

When an answer with letters only holds for some of their values, the condition is written below it:
`√x = a` gives `x = a²` with `a ≥ 0`, and `eˣ = a` gives `x = ln a` with `a > 0`. When each solution
has its own, it goes beside that solution, or below when it does not fit: `(x²−1)/(x−a) = 0` needs `a ≠ −1` for
`x = −1` and `a ≠ 1` for `x = 1`.

A value of the letter that changes the solutions has a line of its own: `|x−a| = x` gives `x = a/2`
with `a > 0`, and every `x ≥ 0` with `a = 0`. It is the same with several letters:
`ax²+bx+c = 0` adds `x = −c/b` with `a = 0`, and `(a−b)·x = a²−b²` gives `x = a+b` with `a ≠ b` and
every x with `a = b`. Values that only matter at once are given together: `ax = b` adds every x with
`a = 0, b = 0`. In a system, `ax+y=1;x+y=1` gives `x = 0, y = 1` with `a ≠ 1` and `x = 1−y` with
`a = 1`.

Letters that only appear together share their condition: `√x = x−a−b` asks for `−1/4 ≤ a+b ≤ 0`.
Otherwise one is written between values of the other: `√x + √(x+a) = b` needs `b > 0` and
`−b² ≤ a ≤ b²`. What a solution already says is not repeated, such as `a ≥ 0` beside `√a` or
`a ≠ 0` beside `b/a`.

Every exact root is tried in the equation as written, so squaring or cancelling
never adds a false one. When no exact method applies, roots are searched
between −100 and 100 and the result says so: others may exist outside.

## Expressions with letters

`(x+1)(x-2)` simplifies to `x^2-x-2`. `factor(x^2-5x+6)` gives `(x-2)(x-3)` and,
below, the check of a factored quadratic: the crossed products add up to the
middle coefficient and the constants multiply to the last one. Irrational roots
factor too: `factor(x^2-2)` is `(x-√2)(x+√2)`. `factor(360)` gives the primes and
`expand(...)` multiplies out. Points that simplifying hides are kept as a
condition, such as x ≠ 0.

These write an expression in another way:

| Input | Result |
| --- | --- |
| `apart(1/(x^2-1))` | `1/(2(x-1))-1/(2(x+1))`, partial fractions |
| `together(1/(x-1)+1/(x+1))` | `2x/(x^2-1)`, a single fraction |
| `complete(2x^2-3x+1)` | `2(x-3/4)^2-1/8`, the completed square |
| `logsplit(ln(x^2y/z))` | `2ln(abs(x))+ln(abs(y))-ln(abs(z))` |
| `logjoin(2ln(x)-ln(x+1))` | `ln(x^2/(x+1))` |
| `texpand(sin(x+y))` | `sin(x)cos(y)+sin(y)cos(x)` |
| `tcollect(sin(x)^2)` | `(1-cos(2x))/2`, no products of sines and cosines |
| `tfactor(sin(5x)+sin(3x))` | `2sin(4x)cos(x)`, a sum of two as a product |

Whatever already has that form is returned as it is. `complete` takes every letter that has a
square with a number in front, as in `x^2+y^2-4x+6y`, and otherwise the main one. `apart` splits over
the rational numbers, so `1/(x^2-2)` stays whole; with letters it needs factors of first degree.

## Calculus

| LaTeX | Short form | Result |
| --- | --- | --- |
| `\frac{d}{dx}(x^3)` | `d/dx(x^3)`, `diff(x^3)` | `3x^2` |
| `\frac{d^2}{dx^2}(x^4)` | `d²/dx²(x^4)`, `diff(x^4;x;2)` | `12x^2` |
| `\int x^2\,dx` | `int(x^2)` | `x^3/3+C` |
| `\int_0^1 x^2\,dx` | `int(x^2;0;1)` | `1/3` |
| `\lim_{x\to 0}\frac{\sin x}{x}` | `lim(sin(x)/x;0)` | `1` |
| `\sum_{n=1}^{\infty} \frac{1}{n^2}` | `sum(1/n^2;n;1;∞)` | `π^2/6` |
| `\sum_{n=0}^{\infty} \frac{(-1)^n x^{2n}}{(2n)!}` | | `cos(x)` |
| `\sum_{n=1}^{\infty} \frac{(-1)^{n+1}}{n}` | `sum((-1)^(n+1)/n;n;1;∞)` | `ln(2)` |
| `\prod_{n=1}^{5} n` | `prod(n;n;1;5)` | `120` |

A sum, product or limit may name any letter but `d` and `e`, as in
`\sum_{i=0}^5 i`. With a value on the other side it is checked:
`\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}` is ✓ True.

`\infty`, `∞` or `inf` can be a limit. Infinite series are exact when the term is a quotient
of polynomials times a power `rⁿ`, or a polynomial times `rⁿ` over a factorial, and
its sum is known. Others that surely converge, such as Σ1/n³, are added up in
decimals. An area without an exact form is a double-precision
approximation, shown with ≈ and a note; unlike every other decimal in Axioma,
its digits are not proven. An integral or series without a value Diverges.

In DEG the variable is measured in degrees, so the derivative of `sin(x)`
carries a factor π/180. Use RAD for calculus.

## Differential equations

An equation with `y'`, `y''` or `\frac{dy}{dx}` is solved for y as a function of x. `C`, `C₁` and `C₂` are
the constants; initial conditions after semicolons settle them.

| Input | Result |
| --- | --- |
| `y'=2x` | `y=x^2+C` |
| `y'+y=x` | `y=Ce^(-x)+x-1` |
| `\frac{dy}{dx}=xy` | `y=Ce^(x^2/2)` |
| `y'=y;y(0)=3` | `y=3e^x` |
| `y''-3y'+2y=e^(3x)` | `y=C₁e^(2x)+C₂e^x+e^(3x)/2` |
| `y''+4y=0;y(0)=1;y'(0)=2` | `y=sin(2x)+cos(2x)` |

First order: linear, separable, Bernoulli, exact and homogeneous equations. Second order: linear
with constant coefficients. Others are Not supported. When y cannot be isolated, the answer is an
equation in x and y. The solution is put back into the equation before it is shown.

## Step by step

**Step by step**, in the overflow menu, shows how a result is reached, with the name of each rule:
derivatives, integrals, limits, Taylor polynomials, equations, inequalities, systems, differential
equations, matrices, gcd, factoring, partial fractions, completed squares, conics, and statistics. The first button copies everything as
LaTeX. The entry is off when there is nothing to explain, such as plain arithmetic or roots found
by search.

## Taylor polynomials and tangents

| Input | Result |
| --- | --- |
| `taylor(sin(x);0;5)` | `x-x^3/6+x^5/120` |
| `taylor(ln(x);1;3)` | `(x-1)-(x-1)^2/2+(x-1)^3/3` |
| `tangent(x^2;1)` | `y=2x-1` |

The arguments are the function, the point and the degree, up to 12. The coefficients are exact.
A point where the function has no series, such as 0 for `sqrt(x)` or `|x|`, is Not supported, and a
point where it has no value is Undefined.

## Matrices

Write them as `\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}`, up to 6×6. `pmatrix`, `matrix` and `array`
are read too, and `vmatrix` is a determinant. All are shown with square brackets, a determinant as
`det[…]`. The keys `2×2` and `3×3` write an empty
matrix, and `( )` moves from entry to entry.

| Input, with A and B matrices | Result |
| --- | --- |
| `A+B`, `A-B`, `2A`, `A/2`, `AB` | Exact; sizes that do not fit are Undefined |
| `A^{-1}`, `A^3`, `A^T` | Inverse, power and transpose |
| `\det(A)`, `\|A\|` | Determinant |
| `tr(A)`, `rank(A)`, `rref(A)` | Trace, rank and reduced row echelon form |
| `eig(A)` | Eigenvalues, real and complex; the real ones with their eigenvectors |
| `A\begin{bmatrix} x \\ y \end{bmatrix}=B` | Solved as a system |

Entries may have letters, with the condition an inverse needs written below it. `rank` and `rref`
take numbers only, and `eig` rational numbers. When some eigenvalues are complex, `λ∈ℝ` below the
result says that only the real ones are listed.

## Complex numbers

| Input | Result |
| --- | --- |
| `(3+4i)/(1-2i)` | `-1+2i` |
| `e^{i\pi}` | `-1` |
| `\|3+4i\|`, `conj(2+3i)`, `re(2+3i)`, `im(2+3i)` | `5`, `2-3i`, `2`, `3` |
| `arg(-1-i)`, `polar(1+i)` | `-3π/4`, `√2·e^((π/4)i)` |
| `csolve(x^2+x+1=0)` | Every root, real and complex |

Without `i` in it, an expression stays in the real numbers: `sqrt(-4)` is Not real, and `(-8)^(1/3)` is
−2. Powers, roots and logarithms take the principal value.

## Conics

`conic(...)` takes an equation of second degree in x and y. It names the curve and gives its reduced
equation with the centre, axes, vertices, foci, eccentricity, asymptotes or directrix that it has.
`conic(4x^2-9y^2=36)` is a hyperbola with foci at `(±√13; 0)`. A turned conic, such as
`conic(xy=1)`, is written in the turned axes x′ and y′ with its angle; the points are in x and y.

## Statistics and regression

| Input | Result |
| --- | --- |
| `mean(1;2;3;4)`, `median(1;2;3;4)`, `mode(1;2;2;3)` | `5/2`, `5/2`, `2` |
| `var(1;2;3;4)`, `stdev(1;2;3;4)` | `5/3`, `√15/3`, dividing by n − 1 |
| `varp(1;2;3;4)`, `stdevp(1;2;3;4)` | `5/4`, `√5/2`, dividing by n |
| `linreg(0;1;1;3;2;5)` | `y=2x+1; r=1; R²=1` |
| `quadreg(...)`, `cubicreg(...)` | A polynomial of degree 2 or 3 |
| `expreg(...)`, `logreg(...)`, `powreg(...)` | `ae^(bx)`, `a+b·ln(x)`, `ax^b` |

A regression takes its points one after another, `x;y;x;y`, or as a matrix with a point in each row.
The first three are exact. The last three fit a line to the logarithms.

## Integers

| Input | Result |
| --- | --- |
| `isprime(97)`, `nextprime(100)`, `prevprime(100)` | ✓ True, `101`, `97` |
| `factor(360)`, `divisors(28)`, `totient(36)` | `2^3×3^2×5`; `1, 2, 4, 7, 14, 28`; `12` |
| `modinv(3;11)`, `powmod(2;1000;1000007)` | `4`, `783922` |
| `crt(2;3;3;5;2;7)`: x is 2 mod 3, 3 mod 5 and 2 mod 7 | `x≡23 (mod 105)` |
| `cfrac(415/93)`, `cfrac(sqrt(7))` | `[4; 2, 6, 7]`, `[2; (1, 1, 1, 4)]` with the period in brackets |
| `convergents(π;4)` | `3, 22/7, 333/106, 355/113` |

`\gcd(12, 18)`, `lcm(4;6)`, `mod(17;5)` or `17 mod 5`, `ncr(5;2)`, `npr(5;2)`, `min(...)`, `max(...)`,
`floor`, `ceil`, `round` and `sign`. With letters, `max(x;1)` is written with an
absolute value, so `max(x;1)=2` can be solved. Arguments are separated by semicolons,
or by commas that cannot be decimal marks: `\max(1, 2)`, but not `max(1,2)`, which is
one argument, 1.2.

## Graphs

**Graph**, in the overflow menu, draws what is on the display. With an empty display it opens the
last list of curves that you edited.

| Input | What it draws |
| --- | --- |
| `x^2-4`, `y=x^2-4` | The function |
| `x^2+y^2=25`, `x=y^2` | The curve of the equation |
| `y<x^2`, `1<x<3` | The region, with a dashed border where the border is not included |
| `x+y=3;x-y=1` | Each condition as a curve of its own |
| `cos(x)=x` | Both sides, `y=cos(x)` and `y=x`: the solutions are where they cross |
| `conic(9x^2+4y^2=36)` | The conic of the equation |
| `abs(x)+abs(y)=x+y` | The region where both sides are the same; the whole plane for an identity in x and y |

- Drag to move, pinch or tap twice to zoom. The last button of the header returns to the first view.
- Touch a curve to read its coordinates. Near a zero, a minimum, a maximum, an axis intercept or an
  intersection, the reading goes to that point.
- The list holds up to six curves. The coloured dot hides or shows a curve, the formula opens the editor
  and × removes it.
- The table lists the values of the functions of x. There, the zoom buttons change the step.
- Any other letter takes a value, 1 at first. `y=a·sin(bx)+c` shows a slider for each of a, b and c, from
  −10 to 10. Tap its number to write another value, such as `2.5` or `π/2`; the slider then reaches it.

A function may use another single letter instead of x, as in `t^2`.
Graphs use double precision, not the exact engine: what they read is approximate.
A square, root or absolute value equal to zero, such as `(x-y)^2=0` or `|y-x^2|=0`, draws what is inside, and a conic that is a single point,
such as `x^2+y^2=0`, is marked as one. So do a sine or cosine equal to 1 or −1, such as `sin(x+y)=1`.
Other relations that reach zero without changing sign draw nothing.
Points of one kind are left out when there are too many of them to tell apart.

See [known issues](known-issues.md) for what is not supported.
