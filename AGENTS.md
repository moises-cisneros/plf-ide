# PLF IDE agent guide

Instructions for AI coding agents. Human workflow, commits and versioning are in
[`CONTRIBUTING.md`](CONTRIBUTING.md) and apply to agents too.

PLF IDE is a native Windows desktop IDE for Haskell, written in Rust with GPUI
Kit, for students of a logic and functional programming course. Prolog support
is planned.

## Before you change anything

1. Find your task in [`docs/roadmap.md`](docs/roadmap.md). Do not start work from
   a later release unless the user asks.
2. Read the source you will touch and its callers.
3. For interface work, read [`design/design.md`](design/design.md).

## Commands

Run from the repository root. `rust-toolchain.toml` selects the compiler.

| Purpose | Command |
| --- | --- |
| Test (needs GHC and Ormolu) | `cargo test --release` |
| Lint | `cargo clippy --release --all-targets` |
| Format | `cargo fmt --all` |
| Run the app | `cargo run -p plf-ide` |
| Install (close the IDE first) | `powershell -ExecutionPolicy Bypass -File .\install.ps1` |

Run `install.ps1` only when the user asks: it replaces the installed app and its
shortcuts.

## Architecture

| Path | Owns |
| --- | --- |
| `crates/core/src/language.rs` | `Language` trait and the `LANGUAGES` list |
| `crates/core/src/haskell.rs` | GHC and formatter invocation |
| `crates/core/src/diagnostics.rs` | Compiler output parsing and column mapping |
| `crates/core/src/process.rs` | Running, cancelling and talking to processes |
| `crates/core/src/project.rs` | Documents, files, trees, paths and settings |
| `crates/core/src/console.rs` | Bounded output buffer |
| `crates/core/src/builds.rs` | Build folders and their cleanup |
| `crates/core/tests/workflow.rs` | End-to-end tests against the real GHC |
| `crates/app/src/ide.rs` | Window state and tabs |
| `crates/app/src/files.rs` | File and project operations, dialogs |
| `crates/app/src/build.rs` | Check, run, format and output |
| `crates/app/src/view.rs` | Rendering |
| `crates/app/src/actions.rs` | Actions, key bindings and shortcut table |
| `crates/app/src/e2e.rs` | End-to-end tests of the headless window |

Boundaries:

- `crates/core` never depends on GPUI. Put logic there so it can be tested.
- Language-specific behavior goes behind `Language`. `crates/app` still assumes
  Haskell in places (`Main.hs` in `ide.rs`, `NewFile.hs` in `files.rs`); do not
  add more.

## Invariants

Breaking one of these causes bugs that have already happened or lose user work.

| Area | Rule |
| --- | --- |
| User files | Open and save through `project::Document`, which keeps BOM and line endings and rejects non UTF-8 files |
| User files | Never discard unsaved changes without asking |
| User files | Call `Document::overwrite` or `overwrite_seen` only after the user chose to replace an outside change |
| Deletion | Move to the recycle bin, never delete permanently |
| Paths | Compare with `project::same_path` or `relative_to`; Windows ignores case |
| Columns | GHC expands tabs to 8, the editor counts characters; convert with `char_column` |
| Checking | Files without `main` are checked with `-main-is PlfNoMain.main` |
| Running | Programs go through the `PlfRunner.plfMain` wrapper (UTF-8, unbuffered). Do not rename its entry to `main`: expressions become ambiguous |
| Builds | Write build output to the work directory, not beside the user's source |
| Tree | Do not set `on_click` on folder rows, or they never expand |
| Hover | The popup renders Markdown, so keep GHC messages fenced |
| Highlighting | GPUI Kit does not bundle Haskell; the grammar is registered in `main.rs` |
| Toolchain | Keep the pinned Rust version unless a dependency requires another |

## How to make common changes

| Change | Steps |
| --- | --- |
| New action | Declare it in `actions.rs`, bind its key, add it to `SHORTCUTS`, handle it in `view.rs`, update the table in `README.md` |
| New language | Implement `Language`, add it to `LANGUAGES`, register its highlighter in `main.rs`, remove Haskell assumptions in `crates/app` |
| New or changed UI | Define tokens or components in `design/design.md` first, then code |
| New dependency or tool download | Ask first; downloads in `install.ps1` must verify a checksum |

## Testing

- For behavior changes in `crates/core`, write the failing test first.
- Test through the public interface and assert every effect: output, exit code
  and files on disk. Use temporary directories.
- Behavior seen in the window needs an end-to-end test in `crates/app/src/e2e.rs`:
  it drives the real window headless with shortcuts and simulated dialog answers.
  It does not check pixels or the native dialogs; report those as unverified.
- The delete test sends a temporary file to the recycle bin.
- Never report a check as passed unless you ran it and saw the result.

## Cross-model review

Never approve your own work. A different model than the author reviews it; use
whichever models and tools you have available.

- The reviewer works read-only and gives PASS or FAIL per requirement with
  evidence (`file:line` or command output).
- If no second model is available, say so and ask for a human review.
- Parallel tasks use separate worktrees and do not edit the same files.

## Definition of done

- [ ] Tests and lint pass.
- [ ] `README.md`, help text and `design/design.md` match the behavior.
- [ ] `CHANGELOG.md` has a line under `Unreleased`.
- [ ] The finished roadmap item is checked off.
- [ ] A different model or a person reviewed the change.
- [ ] Anything skipped or unverified is reported.

## Limits

- Commit on a branch, never directly on `main`. Commit, push, tag or open a pull
  request only when the user authorizes it.
- `odd/` and `docs/verification/` are local working files: never commit them.
- Code, comments, interface text and documentation are written in English.
