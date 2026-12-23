# Logarithms with arbitrary bases

The parser accepts a base as a second subtree of a `log` function. Its
left child is the argument; its optional right child is the base. A missing base
retains the existing base-10 behavior. `ln` remains the natural logarithm.

| Input | Meaning | Approximate result |
| --- | --- | --- |
| `log(100)` | Common logarithm | `2` |
| `ln(e)` | Natural logarithm | `1` |
| `log(8;2)` | Logarithm of 8 to base 2 | `3` |
| `\log_{2}(8)` | The same, written in LaTeX | `3` |
| `\log_2 8` | Single ungrouped argument | `3` |
| `\log_{2+1}\left(81\right)` | An expression as the base | `4` |
| `log(8;0.5)` | A base between zero and one | `-3` |

Use braces around compound bases and parentheses or braces around compound
arguments. A bare argument after a subscript consumes one unary/power expression;
for example `\log_2 8+1` means `log(8;2)+1`.

Plain two-argument input uses a **semicolon**, in argument-then-base order.
Commas retain their original decimal meaning: `log(8,2)` means the common
logarithm of `8.2`, not the logarithm of 8 to base 2. `log(8;0,5)` is valid.
Writing both a subscript and a second base, extra arguments, or an empty base
is rejected with a positioned input error.

## Evaluation and presentation

For real values, the base must be positive and different from one, and the
argument must be positive. Both are checked on exact values, so a base such as
`1+1E-100` is valid. When the argument is an exact power of the base the result
is exact: `log(8;4)` is 3/2 and `log(7;7^30)` is 1/30. Otherwise Axioma evaluates
`ln(argument)/ln(base)` with certain digits and the same 40/30-digit formatting
as other results. See the [NIST logarithm definitions](https://dlmf.nist.gov/4.2).

An invalid base is `Undefined`, a zero argument is `Undefined`, and a negative
argument is `Not real`. Child diagnostics propagate before outer evaluation.
`log10(5)` or `log2(8)` explain that the base goes after a semicolon.

Generated LaTeX writes an explicit base as `\log_{base}(argument)`, with
`\left(`…`\right)` only around a tall argument. The notation round-trips through
the parser and is rendered by MathJax.
Node count, depth, and input limits cover both the argument and the base.
LMath's subscripted logarithm notation informed the input design; no LMath
modules or mathematical dependencies are imported.
