# Axioma interface icons

Keep editable SVG artwork here and active Android VectorDrawable counterparts in
`app/src/main/res/drawable/`. Both versions must retain the same paths, viewport,
stroke widths, and rounded caps and joins when edited. No icon font or external
icon library is used.

The source is the `icons` folder of the author's Design system. To bring its changes,
or new icons by name, run `python3 scripts/update-icons.py [name ...]`: it writes both
versions, the vectors at Axioma's nominal size.

`backspace.svg` uses a softly pointed left edge, restrained rounded corners, and a
small inset cross. The 1.65-unit strokes on its 28 x 24 canvas keep it close to
Axioma's existing navigation strokes. Android tints the vector with the current
key foreground color and centers it inside the full accessible button area.

## Icon family

All icons use a 28 x 24 canvas, 1.65-unit strokes, and rounded caps and joins.
The native resources have a nominal size of 34 x 29.143 dp and use the current
foreground color in both light and dark themes.

| Editable SVG | Android vector | Purpose |
| --- | --- | --- |
| `backspace.svg` | `ic_backspace.xml` | Delete the selection or previous character |
| `clear_all.svg` | `android/ic_clear_all.xml` | Clear all, with own geometric A and C strokes |
| `trash.svg` | `ic_trash.xml` | Clear all, from Tactus |
| `history.svg` | `ic_history.xml` | History, as a paper tape |
| `scientific.svg` | `ic_scientific.xml` | Switch to the scientific keypad |
| `basic.svg` | `ic_basic.xml` | Switch to the basic keypad |
| `swap.svg` | `ic_swap.xml` | Turn to the other page of functions |
| `more.svg` | `ic_more.xml` | Overflow menu: the therefore sign of the launcher |
| `back.svg` | `ic_back.xml` | Return from credits to Settings |
| `close.svg` | `ic_close.xml` | Close a dialog |
| `chevron.svg` | `ic_chevron.xml` | A row that opens another page |
| `keyboard.svg` | `ic_keyboard.xml` | Open the in-app expression keyboard |
| `zoom_in.svg`, `zoom_out.svg`, `graph_reset.svg` | `ic_zoom_in.xml`… | View of the graph |
| `table.svg`, `curve_add.svg` | `ic_table.xml`, `ic_curve_add.xml` | Table of values and a new curve in the graph |
| `shift_on.svg`, `caps_lock.svg`, `done.svg` | `ic_shift_on.xml`… | Keyboard states and its confirm key |
| `edit.svg`, `copy.svg`, `latex.svg`, `full_precision.svg`, `equals.svg`, `steps.svg`, `graph.svg`, `settings.svg` | `ic_edit.xml`… | Overflow menu: edit, copy as source, LaTeX, decimals or exact, step by step, graph, Settings |
| `result_format.svg`, `decimal_places.svg`, `angle.svg`, `history.svg`, `palette.svg`, `globe.svg`, `vibrate.svg`, `screen_on.svg`, `book.svg`, `tag.svg` | `ic_result_format.xml`… | Rows of Settings |
| `cursor_left.svg` | `android/ic_cursor_left.xml` | Move the source cursor left |
| `cursor_right.svg` | `android/ic_cursor_right.xml` | Move the source cursor right |
| `shift.svg` | `ic_shift.xml` | Toggle keyboard letter case |
| `enter.svg` | `android/ic_enter.xml` | Insert a line break |
| `unit_degrees.svg` | `android/ic_unit_degrees.xml` | Angle unit: theta with a small D |
| `unit_gradians.svg` | `android/ic_unit_gradians.xml` | Angle unit: theta with a small G |
| `unit_radians.svg` | `android/ic_unit_radians.xml` | Angle unit: theta with a small R |

Vectors under `android/` are not packaged in the APK. The interface shows the
angle unit as text (`RAD`/`DEG`). The artwork stays here for reuse.

The angle family uses LMath's theta-and-unit concept as a reference, with newly
drawn paths and no imported LMath assets. Gradians are not offered as a
calculation mode.

Action icons use native vectors. The scientific keys are Fluvent text; expressions, results and history rows use the shared MathJax
renderer.
