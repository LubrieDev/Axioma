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
5. Function graphs. The tracer (`trace.rs`) and the screen (`GraphActivity`) work, but
   are unfinished: release builds show the entry dimmed. Several curves at
   once, implicit curves and a table of values are missing.

MathJax stays as the renderer: Axioma shows real LaTeX.

## Later

Complex numbers, vectors and matrices, differential equations, the gamma
function, assignments, and step-by-step work with explicit intermediate
expressions, rule names and preconditions.

## Presentation and distribution

Align controls with active capabilities. Gradians artwork stays inactive until
engine semantics exist. Review precision-loss reporting, notice access and
source/artifact correspondence before a future release. No publication or timeline
is implied by this roadmap.
