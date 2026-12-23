# Equations, algebra and calculus

Letters `a b c k n p t u v x y z` are unknowns; `e` is always Euler's number.
Everything can be written in the LaTeX used in notes such as Obsidian's; see
[what is read](expressions.md#supported-latex). Press ⇆ twice on the scientific
keypad for the keys of this page. They write the same LaTeX, and `( )` moves to the
next place in the order it is read: for `Σ`, the start, the end and then the term.
The bounds of `∫` may stay empty.

## Equations, inequalities and systems

| Input | Result |
| --- | --- |
| `x^2-5x+6=0` | `x=2; x=3` |
| `sin(x)=1/2` | Every family of roots, with its period |
| `a·x^2+b·x+c=0` with other letters | Solved for x |
| `x^2≤4` | `x∈[-2; 2]` |
| `1<x<3`, `x>1;x<3` | `x∈(1; 3)` |
| `x≠3` (`!=` would read as a factorial) | `x∈(-∞; 3)∪(3; ∞)` |
| `sin(x)>0` | `x∈(2πn; π+2πn); n∈ℤ` |
| `0<x<2π;sin(x)=1/2` | `x=π/6; x=5π/6` |
| `\begin{cases} x+y=3 \\ x-y=1 \end{cases}`, `x+y=3;x-y=1` | `x=2, y=1` |
| `cos(x)=x` | `x≈0.739085133215`, found numerically |
| `2^10=1024` | ✓ True |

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

## Integers

`\gcd(12, 18)`, `lcm(4;6)`, `mod(17;5)` or `17 mod 5`, `ncr(5;2)`, `npr(5;2)`, `min(...)`, `max(...)`,
`floor`, `ceil`, `round` and `sign`. With letters, `max(x;1)` is written with an
absolute value, so `max(x;1)=2` can be solved. Arguments are separated by semicolons,
or by commas that cannot be decimal marks: `\max(1, 2)`, but not `max(1,2)`, which is
one argument, 1.2.

## Graphs

Unfinished. Published versions show **Graph** dimmed in the menu, as coming soon.

See [known issues](known-issues.md) for what is not supported.
