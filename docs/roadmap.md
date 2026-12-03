# Implementation roadmap

Order: protect the student's work, apply the design, then add features. Each
release is one or more pull requests and ends with the checks below.

| Release | Goal | Effort | Depends on |
| --- | --- | --- | --- |
| 0.2.0 | Safe to trust with real work | Low/medium | - |
| 0.3.0 | Design system and icon | Medium | 0.2.0 |
| 0.4.0 | GHCi panel | Medium | 0.3.0 |
| 0.5.0 | Navigation and preferences | Medium | 0.3.0 |
| 0.6.0 | Haskell Language Server | High | 0.2.0 |
| 0.7.0 | Prolog | Medium/high | 0.4.0 |

Not scheduled: integrated terminal (ConPTY and terminal emulation) and
Cabal/Stack dependencies.

## 0.2.0 Safety (released 2026-12-03)

- [x] Verify new, rename and delete, Stop and program input (headless window
      tests; native dialogs are simulated).
- [x] Detect files changed outside the IDE. Clean tabs reload; dirty tabs ask.
      Saving never overwrites an outside change silently.
- [x] Move the testable state logic of `crates/app` into `crates/core` and test it.

Done when: each case above has a test or a recorded manual check.

## 0.3.0 Design

- [ ] Add `crates/app/src/ui/` with a theme module holding the tokens of
      [`design.md`](../design/design.md).
- [ ] Extract the reusable components; views keep no raw colors or sizes.
- [ ] Generate `icon.ico` from `icon.svg`; embed it in the executable and shortcuts.

Done when: the window matches the tokens and no existing shortcut changes.

## 0.4.0 GHCi panel

- [ ] Session type in `crates/core`: start, send, interrupt, stop, tested against
      the real GHCi.
- [ ] "GHCi" tab in the bottom panel with history on up/down.
- [ ] Load the active file on start; reload (`:r`) after a successful save.

Done when: `:t`, `:i`, definitions and a runaway expression (interrupt) work, and
closing the window leaves no `ghci` process behind.

## 0.5.0 Navigation and preferences

- [ ] Search across the project.
- [ ] Font size, light theme (define its tokens first) and recent projects.

## 0.6.0 Haskell Language Server

- [ ] Choose a supported GHC: prebuilt HLS 2.14 does not cover 9.8.2; 9.6.7 works.
- [ ] Hover types first, then completion and go to definition.
- [ ] The IDE keeps working when HLS is missing.

## 0.7.0 Prolog

- [ ] Implement `Language` for SWI-Prolog and register its highlighter.
- [ ] Remove Haskell assumptions in `crates/app` (`Main.hs`, `NewFile.hs`).
- [ ] Query panel built on the GHCi panel components.

## Checks for every release

```powershell
cargo test --release
cargo clippy --release --all-targets
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Then update versions and [`CHANGELOG.md`](../CHANGELOG.md).
