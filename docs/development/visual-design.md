# Axioma visual design

Axioma follows [Design](https://github.com/LubrieDev/Design), the design system it
shares with Tactus and that grew from Ordo: neutral greys, 1 px
lines, 8 dp controls and 12 dp cards, and a terracotta accent reserved for what is
active. The interface uses the Android SDK, own vector icons and Fluvent.

## Palette

| Role | Light | Dark |
| --- | --- | --- |
| Window | `#F9F9F9` | `#191919` |
| Digit keys, cards | `#FFFFFF` | `#1F1F1F` |
| Operator keys | `#E9E9E9` | `#303030` |
| Function keys | none, line only | none, line only |
| Equals, main action | `#191919` | `#EFEFEF` |
| Clear and backspace | `#C01C28` | `#FF7B63` |
| Active state | `#BA5B3C` | `#BA5B3C` |

Depth says what a key is: functions lie flat, digits are cards and operators rise
above them. The complete palette is in `values/colors.xml` and
`values-night/colors.xml`.

## Typefaces

- Fluvent Sans Serif is for everything that is pressed or read as interface: keys,
  the source editor and its keyboard, menus, Settings and messages. Its strokes
  have no serifs, like the icons beside them. Text is Regular; controls and titles
  are Medium.
- Serifs are only for typeset formulas.
- Fluvent 1.110 has every character the interface shows, with ∛, ∜ and the Greek
  letters. Only what is typed or pasted from elsewhere can come from the system font.
- The root keys raise a number or a letter over √: at their size the 3 of ∛ is hard to
  read and would not match ʸ√.
- MathJax draws formulas and results in its own typeface, New Computer Modern.

## Composition

The layout takes the order of the Samsung calculator, drawn with Design:

- History is on the left of the header; the source keyboard, the keypad mode and the
  menu are on the right. There is no wordmark.
- The display has no panel around it. The expression is near the top and the answer
  rests above the keypad.
- The keypad opens with clear, backspace, percent and divide, and closes with
  brackets, zero, decimal point and equals.
- The scientific mode fits nine rows in the height of the basic five, so switching
  never moves the display. A swap key turns the pages of functions.
- History takes the place of the keypad and leaves the display in view.
- Landscape puts the display beside the keypad, and functions beside the digits.
- Settings and credits are two pages of one dialog, laid out like those of ADB Scan: a
  centred title between back and close, and titled groups of cards.
- Long expressions shrink to a readable minimum before they scroll.

Icons come from the Design system and share rounded 1.65-unit strokes on a 28 x 24
canvas. Every row of the menu and of Settings opens with one, 20 dp tall; see
[artwork/icons](../../artwork/icons/README.md).

## Launcher icon

The launcher uses the supplied therefore symbol: three warm dots on charcoal.
Adaptive vector layers preserve the design across launcher masks, and a
monochrome layer supports themed icons. Original artwork and integration notes
are kept in [artwork/icon](../../artwork/icon/README.md).

## Startup branding

The startup logo places the exact Greek wordmark `Αξίωμα` below the therefore
symbol. Its own vector lettering uses rounded strokes and the warm light ink on
charcoal. The launch presentation is held for a 500 ms minimum from activity
creation, without delaying restored activity state. Editable SVGs and platform
integration notes are in [artwork/branding](../../artwork/branding/README.md).

## Local references

Design provides the palette, shapes, motion and icons. LMath informed the prominence and
readability of notation, and the Samsung calculator the arrangement of the screen;
nothing was copied from either. Design and the Fluvent fonts are by the same author. MathJax is obtained independently
for formula presentation; see [mathematical rendering](../reference/math-rendering.md).
