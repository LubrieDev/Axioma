# Contextual multiplication notation

## Two writers

The parser keeps the user's notation in its syntax tree, and `syntax::to_latex`
writes the preview from it: the input display and history show the expression as
typed. `print::latex` writes exact results from the canonical value, after
simplification. Numerical results use their own decimal formatter.

LMath's `src/CAS/presentacion/latex.ts` separator policy and its AST-based
presentation in `src/algebra/latex/nodoATex.ts` were references. Axioma
implements its own Rust writers and imports no LMath code or dependencies.

## Preview rules

- An explicit operator is kept: `*` and `·` become `\cdot`, `×` becomes `\times`,
  `÷` becomes `\div`, and `/` becomes a fraction bar.
- An implicit product stays implicit: `2(3+4)`, `2\pi`, `e\sin(30)`.
- A command name followed by a letter gets a space, so `pi e` is `\pi e`, never
  the unknown command `\pie`.
- A scientific literal used as a base is grouped: `1E2^2` displays as
  `\left(1\times10^{2}\right)^{2}`, not as a double superscript.
- Groups the user typed are kept, and a function applied to a tall argument uses
  `\left(`…`\right)`.

## Result rules

- Factors are juxtaposed: `3\sqrt{6}`, `2\pi\sqrt{3}`, `\pi e`.
- A dot appears only before a factor that begins with a digit, where
  juxtaposition would merge numbers: `2\cdot 3^{\pi}`.
- A product with negative powers becomes one fraction: `\frac{e}{1+e}`. Inside
  the fraction bar a lone sum needs no parentheses; elsewhere sums used as
  factors are grouped.
- Sums of numbers, radicals and powers of constants print over a common
  denominator with a positive leading term: `\frac{\sqrt{6}-\sqrt{2}}{4}`,
  `\sqrt{2}-1`.
- Lower-case `e` is always Euler's number, so `2e+3` reads back as 2e + 3; only
  `E` starts scientific notation.

The reference input `\frac{1+3\sqrt{6}}{\sqrt{42}}` keeps exactly that LaTeX in
the preview. Its exact result is rationalized to `\frac{18\sqrt{7}+\sqrt{42}}{42}`.

Variables, vectors, matrices, composition and user-defined operators have no
syntax-tree support. `\times` is scalar multiplication, not a vector product.

## Verification

Engine tests check preview LaTeX, its round trip through the parser and result
LaTeX. A structural check over a thousand generated expressions found no
unbalanced groups, unknown commands, double scripts or commands glued to
letters. The instrumentation suite renders both writers through the packaged
MathJax.
