# In-app expression keyboard

The keyboard button beside the scientific toggle opens an explicit source editor
at the bottom of Axioma. Tapping a formula or choosing Edit expression opens the
same editor. The keyboard is drawn by the app (adapted from Tactus); it never
launches the system keyboard. A hardware keyboard types into the field directly.

## Layout and editing

- A number row remains available in both layers.
- The letters layer has the Latin alphabet in QWERTY order. Shift types one
  capital, a double tap locks capitals and a third tap returns to lowercase.
  Shift changes only Latin letters, so `π` stays `π`.
- The bottom-left `√π` key opens the symbols layer: `+ − × ÷ = ^ √ π ! %`,
  grouping delimiters, vertical bar, backslash, underscore, `; < > ∞ ∫ Σ` and punctuation. It
  changes to `abc` to return to letters.
- Holding a key with a small mark in its corner shows its variants: `p` gives
  `π`, `(` gives `[` and `{`, `.` gives `,` and `;`, `×` gives `·` and `*`,
  `÷` gives `/`, `−` gives `-`, `=` gives `≠`, `≤`, `≥` and `→`, `√` gives `∛` and `∜`. The first variant is
  already selected, so holding `p` and lifting types `\pi`; slide to choose
  another one, or back onto the key itself.
- Holding the space bar and sliding moves the cursor one character per step.
  Backspace repeats while held.
- The return key applies, as does Enter on a hardware keyboard.
- Native selection and clipboard actions work in the source field. Typing
  replaces a selection; backspace deletes it or the previous Unicode code point.
- Apply transfers the source and selection to the calculator. Cancel discards
  the draft. Draft text, selection, Shift and layer survive activity recreation.

The field holds LaTeX, and opens with the calculator's `×`, `π` or `∞` written as
commands. Signs that have a command type it: `π` types `\pi`, `∞` types `\infty`, and
`√`, `Σ` and `∫` type `\sqrt{}`, `\sum_{n=}^{}` and `\int_{}^{}\,dx` with the cursor in the
first place. Backspace right after removes the whole command. Other keys insert
literal characters, and none rewrites its neighbours. The existing
2048-character input limit applies. Rows are lower in short landscape windows.

Each key is an accessible button: TalkBack reads it under the finger and a
double tap types it. The calculator's expression, result and history use
MathJax; the raw source appears only in this editor. Entering a command does not
add its mathematical operation to the engine: evaluation still accepts the
parser's supported subset. See [logarithms](../reference/logarithms.md).
