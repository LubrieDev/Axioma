# Calculator guide

Axioma targets Android 8.0/API 26 or newer. See its
[known limits](known-issues.md). To build and
install it, use the separate [developer setup guide](../development/setup.md).

## First calculation

1. Enter an expression, such as `2×4`.
2. An operation shows a smaller, dimmed result below the expression. A number
   alone does not duplicate itself as a preview.
3. Press equals. The expression halves its editing size; the result doubles its
   target preview size and uses full opacity.
4. A digit starts a new calculation. An operator continues the previous exact
   result when available. Backspace can edit the original expression.
5. Clear all clears the input, not the history.

Long expressions shrink to a readable floor before scrolling. Edits reveal their
final mathematical token. Results fit separately and can shrink further; nominal
size changes do not guarantee that every long result doubles its fitted width.
Tall display content can scroll vertically.

## Controls

- The header has history on the left; the source keyboard, the keypad mode and the
  overflow menu on the right.
- The mode button switches between the basic and the scientific keypad. The
  scientific one compresses the basic keys to make room for four rows of functions,
  so the display stays where it is. ⇆ turns the page: roots, inverse and
  hyperbolic functions, factorial and powers; then unknowns, equations and calculus; then
  partial fractions, squares, logarithms and sines; then matrices, series and integers; and then complex numbers, differential equations, conics and data.
- The bin clears the calculation and ⌫ deletes; holding ⌫ repeats. Deleting takes
  a whole function name at once.
- `1/x` inverts a finished result; while typing it starts a fraction, `1÷`. `+/−`
  changes the sign of the last number or group.
- For ʸ√ type the index first: `3`, ʸ√, `27` gives ∛27. Without a number before it,
  ʸ√ leaves an empty index, and `( )` moves from the index to the radicand.
- `n!` and `x²` continue a finished result, as operators do.
- The RAD/DEG key of the scientific keypad picks the angle unit and is remembered. Gradians are not
  active. History rows with trigonometry show the unit they used.
- The keyboard button or a tap on the expression opens the in-app source editor.
- History takes the place of the keypad and lists the latest 50 calculations. Selecting an entry restores its angle
  mode and reevaluates using the current result format.
- The overflow menu contains editing, copying and Settings. Settings has the
  result format, digits, angle unit, theme and [other choices](results-and-settings.md). **Graph** draws
  what is on the display; see [graphs](algebra.md#graphs).

The interface follows system light/dark themes and font scaling, with
the author's Design system. Keys, the source editor and the interface use Fluvent Sans Serif;
formulas on the display and in history keep the typeface of MathJax. Labels are in English and Spanish; the Greek startup
wordmark `Αξίωμα` is intentional artwork.

Continue with [expressions](expressions.md), [algebra and calculus](algebra.md), [results](results-and-settings.md),
[the source keyboard](expression-keyboard.md) and [privacy](privacy.md).
