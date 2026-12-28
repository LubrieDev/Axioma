# Third-party notices

## Axioma-authored work

The project grant is GNU GPL version 3 only (`GPL-3.0-only`), as stated in
[COPYRIGHT](COPYRIGHT) and [LICENSE](LICENSE). It does not replace the licenses
or copyright notices of the upstream components below.

The expression keyboard (`KeyboardView.kt`, `KeyboardLayouts.kt`) and the Ordo
segmented control are adapted from Tactus, a keyboard by the same author under
GPL-3.0. Its autocorrection engine is not included.

The interface icons (`app/src/main/res/drawable`, `artwork/icons`), the palette, the
shapes and the motion come from [Design](https://github.com/LubrieDev/Design), a design
system by the same author under GPL-3.0-only.

## Interface font

| Font | Declared license | Where it ships |
| --- | --- | --- |
| Fluvent Sans Serif Regular and Medium | SIL Open Font License 1.1 | `app/src/main/res/font/fluvent_sans.ttf` and `fluvent_sans_medium.ttf`; license in `licenses/Fluvent-OFL.txt` |
| LMath up to 2.1 | MIT | Algebra, calculus and curve tracing adapted to Rust in `crates/core/src`; license in `licenses/LMath-MIT.txt` |
| LMath 3.0 and 3.0.1 | GPL-3.0-only | Matrices, series, number theory, complex numbers, conics, statistics, differential equations, rewriting and steps in `crates/core/src/matrix.rs`, `taylor.rs`, `numbers.rs`, `complex.rs`, `conic.rs`, `stats.rs`, `ode.rs`, `rewrite.rs` and `steps.rs`; same license as Axioma, in `LICENSE` |

The fonts are bundled unmodified and are not sold by themselves. Glyphs Fluvent
lacks (such as ∛) fall back to the system font.

## Offline mathematical presentation

All CAS operations and numerical evaluation are implemented by Axioma in the
Rust crates under `crates/`.
The following dependencies are used exclusively for mathematical presentation.

| Package | Version | Declared license | Purpose |
| --- | --- | --- | --- |
| `mathjax` | 4.1.3 | Apache-2.0 | LaTeX to SVG rendering |
| `@mathjax/mathjax-newcm-font` | 4.1.3 | Apache-2.0 | SVG mathematical glyph data |

MathJax is maintained by the MathJax Consortium and contributors.

- Project and license: <https://github.com/mathjax/MathJax>
- Rendering documentation: <https://docs.mathjax.org/en/latest/>
- Original pinned package metadata and full Apache license texts are preserved
  beside the assets in `app/src/main/assets/renderer/vendor/`.
- `manifest.json` records official npm package URLs, SHA-512 archive integrity,
  and SHA-256 hashes of each included file. No upstream JavaScript is modified.
- The font package declares Apache-2.0 in `package.json` but does not include a
  standalone license file. The matching MathJax Apache license text is included.

Only the SVG renderer and SVG font data are packaged. The app does not include
Obsidian, mathjs, KaTeX, or third-party CAS code. No network connection is used
for rendering, fonts, or mathematical evaluation.

## Rust–Kotlin bridge

These components carry calls between Kotlin and the Rust engine. None of them
performs mathematics.

| Component | Version | Declared license | Where it ships |
| --- | --- | --- | --- |
| UniFFI (`uniffi`, `uniffi_core`) | 0.33.0 | MPL-2.0 | Linked into `libaxioma_ffi.so`; generates the Kotlin bindings at build time |
| Transitive Rust crates of UniFFI | see `Cargo.lock` | MIT and/or Apache-2.0 (some also Unlicense or Apache-2.0 WITH LLVM-exception) | Linked into `libaxioma_ffi.so` where used |
| Rust standard library (`std`, `core`, `alloc`) | toolchain in `rust-toolchain.toml` | MIT OR Apache-2.0 | Linked into `libaxioma_ffi.so` |
| JNA (`net.java.dev.jna:jna`) | 5.19.1 | Apache-2.0 OR LGPL-2.1-or-later | Java classes and `libjnidispatch.so` in the APK |
| Kotlin standard library | 2.4.21 | Apache-2.0 | Java classes in the APK |
| JetBrains annotations | see Gradle | Apache-2.0 | Compile-time annotations pulled by the Kotlin standard library |

`cargo tree -p axioma-ffi -e normal --format '{p} {l}'` lists the exact crates
and licenses. MPL-2.0 is a file-level license compatible with GPL-3.0; UniFFI
files stay under MPL-2.0. The Gradle task `verifyOwnRuntime` rejects any Java
runtime module that is not listed here.

## Build tooling and native runtime

The Gradle Wrapper retains its Apache-2.0 text in `gradle/wrapper/LICENSE`.
Android SDK, NDK, Gradle, AGP, Rust/Cargo and cargo-ndk are build tools with their own terms.
They are not mathematical libraries and are not relicensed by the Axioma grant.

The NDK compiler runtimes (unwinder and compiler builtins) may contribute code
to native application binaries even though the project declares no external
Java/CAS dependency.
The unchanged NDK r28c `NOTICE.toolchain` is retained as
`licenses/android-ndk-r28c-NOTICE.txt`, covering LLVM/runtime licenses and other
toolchain notices. That broader collection does not mean every listed component
is shipped in Axioma. See [notice scope](licenses/README.md) and
[licensing/distribution guidance](docs/development/licensing.md).
