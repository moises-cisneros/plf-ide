# PLF IDE

<img src="design/brand/icon.svg" width="96" alt="PLF IDE icon">

Native Windows desktop IDE for the Haskell part of the course. Written in Rust
with [GPUI Kit](https://gpui-kit.com); no browser or webview.

## Requirements

- GHC on `PATH` (via [ghcup](https://www.haskell.org/ghcup/))
- Rust via [rustup](https://rustup.rs) and the Visual Studio C++ build tools.
  `rust-toolchain.toml` selects the compiler version for this folder only.

## Install

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

This downloads the [Ormolu](https://github.com/tweag/ormolu) formatter
(checksum verified), builds the IDE into `%LOCALAPPDATA%\plf-ide\app` and adds
Desktop and Start Menu shortcuts. `plf-ide.exe <folder>` opens a folder.

## Use

On first launch the IDE creates `%USERPROFILE%\PLF-Projects\hello-world` with a
`Main.hs` that prints a hello world. Later launches reopen the last project.

- **Save (Ctrl+S)** writes the file and type-checks it with `ghc -Wall`.
  Problems are underlined and listed; click one to jump to it.
- **Run (F5)** saves everything, builds and runs the active file. Type program
  input below the output.
- **Expression box**: evaluate something like `sumList [1,2,3]` against the
  active file, which is useful for exercise files without `main`.

| Shortcut | Action |
| --- | --- |
| Ctrl+S / Ctrl+Shift+S | Save and compile / save all |
| F5 / Shift+F5 | Run / stop |
| Ctrl+Shift+F | Format code |
| Ctrl+N / Ctrl+Shift+N | New file / new project |
| Ctrl+O / Ctrl+Shift+O | Open file / open folder |
| Ctrl+W / Ctrl+Tab | Close tab / next tab |
| F2 | Rename the selected file or folder |
| Ctrl+Shift+Delete | Delete the selected file or folder |
| Ctrl+F | Find in file |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| F1 | Show shortcuts |

Deleting from the tree moves the item to the recycle bin. A renamed file keeps
its extension unless you type a new one, and the status bar says so.

When another program changes an open file, the IDE reloads it if you have no
unsaved changes and asks which version to keep if you do. It checks when the
window regains focus, on save, on run and on Refresh.

## Environment overrides

- `PLF_GHC`: path to a specific `ghc`
- `PLF_FORMATTER`: path to a specific `ormolu` or `fourmolu`

## Development

```powershell
cargo test --release                      # workflow and window tests need GHC and Ormolu
cargo clippy --release --all-targets
cargo run -p plf-ide
```

`crates/core` holds all logic without UI; `crates/app` is the window. A new
language implements the `Language` trait in `crates/core/src/language.rs`, gets
listed in `LANGUAGES`, and registers its highlighter in `crates/app/src/main.rs`.

Instructions for coding agents (architecture, invariants, definition of done)
are in [`AGENTS.md`](AGENTS.md).

## Limits

No autocompletion or hover types (Haskell Language Server is not integrated),
and no Cabal/Stack dependency management: programs use the packages that ship
with GHC.

## Project documents

- [Roadmap](docs/roadmap.md)
- [Design system and brand](design/README.md)
- [Changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md)

## License

[MIT](LICENSE)
