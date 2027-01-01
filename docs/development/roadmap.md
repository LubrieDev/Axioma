# Mathematical development roadmap

What is not marked as done is future work, not calculator functionality.

## Rust and Kotlin rewrite

The engine moves to Rust and the interface to Kotlin, in phases:

0. Cargo workspace, UniFFI bridge, `cargo ndk` in Gradle, host tests and CI.
   Done.
1. Rust engine with exact arithmetic, radicals and certain decimals, deciding
   domains, parity and ranges on exact values. Done: it replaced the C++
   engine and closes K1–K5.
2. Kotlin interface with the shared visual language of the author's other
   projects and the Fluvent typeface. Done, with Android views.
3. Absolute value, factorial, typed indexed roots, inverse and hyperbolic
   functions, and the scientific keypad. Done.
4. Algebra and calculus, adapted from LMath: unknowns, factoring, equations,
   inequalities, systems, derivatives, integrals, limits and series. Done.
5. Graphs of functions, equations and inequalities in x and y, several at once,
   with their notable points, intersections and a table of values. Done.
6. Matrices, Taylor polynomials, tangents, number theory and continued fractions,
   adapted from LMath 3.0. Done.
7. Complex numbers, conics, statistics and regression, differential equations, step-by-step
   work, and letters with sliders in graphs, adapted from LMath 3.0.1. Done.
8. Trigonometric identities, partial fractions, completed squares, and logarithms and waves
   split or joined. Done.
9. From the exercises of school and first-year textbooks: angles in degrees, minutes and seconds,
   proportions, triangles, probabilities, intervals and tests, vectors, polar and parametric
   graphs, gradients, arc lengths, sequences, functions by pieces and equations of third order. Done.
10. Steps for the topics of 9, implicit derivatives, and derivatives, equations and arithmetic of
   functions by pieces. Done.
11. Values kept in letters, systems of two differential equations, LU, QR and Jordan, the gamma
   function, and sinusoidal and logistic regression. Done.

MathJax stays as the renderer: Axioma shows real LaTeX.

## Later

Steps for what has none yet, such as arithmetic with fractions and radicals.

## Presentation and distribution

Align controls with active capabilities. Gradians artwork stays inactive until
engine semantics exist. Review precision-loss reporting, notice access and
source/artifact correspondence before a future release. No publication or timeline
is implied by this roadmap.
