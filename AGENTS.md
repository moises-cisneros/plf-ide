# PLF IDE: project memory

Shared instructions for any coding agent working in this repository.

Native Windows desktop IDE for Haskell (Rust + GPUI Kit), for the Programación
Lógica y Funcional course. Prolog support is planned for later.

- Repository: private, `moises-cisneros/plf-ide`, branch `main`.
- License: MIT (`LICENSE`), present since the first commit.
- Engram project: `plf-ide` (detected from the git remote).
- Usage, shortcuts and install: `README.md`.
- Specs (S1-S12), tasks and log: `odd/tasks/plf-desktop-ide.md` (local only, not versioned).
- Cross-model verification reports: `docs/verification/` (local only, not versioned).

## Commands

```powershell
cargo test --release                      # needs GHC and Ormolu installed
cargo clippy --release --all-targets
powershell -ExecutionPolicy Bypass -File .\install.ps1   # close the IDE first
```

## Layout

| Path | Content |
| --- | --- |
| `crates/core` | UI-free logic: `language.rs` (trait), `haskell.rs`, `diagnostics.rs`, `process.rs`, `project.rs` |
| `crates/app` | GPUI window: `ide.rs` (state), `files.rs`, `build.rs`, `view.rs`, `actions.rs` |
| `crates/core/tests/workflow.rs` | End-to-end tests against the real GHC |

## Gotchas learned while building it

- `gpui-pre` needs a newer Rust than the machine default, so
  `rust-toolchain.toml` pins 1.100.1.
- The Haskell grammar is not bundled with GPUI Kit; it is registered in
  `crates/app/src/main.rs`.
- Files without `main` are checked with `-main-is PlfNoMain.main`.
- Programs run through a generated `PlfRunner.plfMain` wrapper that forces UTF-8
  and unbuffered output. Its entry name must not be `main`, or expressions
  become ambiguous.
- GHC columns expand tabs to 8; the editor counts characters (`char_column`).
- Compare paths with `project::same_path` / `relative_to` (case-insensitive on
  Windows).
- Tree rows must not set `on_click` for folders, or they never expand.
- The editor hover popup renders Markdown, so GHC messages are fenced.
- Formatter is Ormolu 0.9.0.0: the latest Fourmolu ships no Windows binary.
- Default `ghc` on this machine is 9.8.2; the prebuilt HLS 2.14 does not cover
  it (ghcup also has 9.6.7, which it does).

## Status (2026-12-02)

Done: files and projects, hello world template, compile on Ctrl+S with
underlines, run/stop with program input, expression evaluation, formatter,
shortcuts, installer. 23/23 tests, clippy clean.

Not verified by hand in the window: new/rename/delete dialogs, Stop button,
program input box. `crates/app` has no automated tests.

Not done: autocompletion and hover types (HLS), Prolog, Cabal/Stack
dependencies, reload of files changed outside the IDE (saving overwrites them).
A native gentle-ai review of the whole initial change was refused
(`lens_context_budget_exceeded`), so it never ran.

## Adding Prolog later

Implement `Language` (`crates/core/src/language.rs`), list it in `LANGUAGES`,
register its highlighter in `crates/app/src/main.rs`. Check for places in
`crates/app` that assume Haskell, such as the `Main.hs` auto-open in `ide.rs`
and the `NewFile.hs` suggestion in `files.rs`. SWI-Prolog is installed.
