# Changelog

Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org). Planned work lives in
the [roadmap](docs/roadmap.md).

| Version | Date | Design version | Summary |
| --- | --- | --- | --- |
| 0.2.0 | 2026-12-03 | 0.1 | Safe with outside changes; end-to-end tests; project guides |
| 0.1.0 | 2026-12-02 | - | First Haskell IDE |

## [Unreleased]

## [0.2.0] - 2026-12-03

### Added

- Implementation roadmap and contributing guide.
- Agent guide (`AGENTS.md`) with invariants and a definition of done.
- End-to-end tests of the window.
- Open files changed by other programs are reloaded, or you are asked which
  version to keep.

### Fixed

- Saving no longer overwrites a change made outside the IDE.
- A file renamed without typing an extension keeps it, so it can still be run,
  and the IDE says so.
- Overwriting an outside change also compiles.
- A file that comes back after being deleted reloads when you had not edited it.
- A check started before a reload no longer marks the new content.

### Design

- Design version 0.1: tokens, typography, spacing, layout and components.
- Application icon and logo (SVG).

## [0.1.0] - 2026-12-02

### Added

- Native Windows window: project tree, editor tabs, problems and output panels.
- Files and projects, with a hello world template.
- Type check on save with underlined problems.
- Run, stop, program input and expression evaluation.
- Formatting with Ormolu, keyboard shortcuts and installer.

### Fixed

- Expressions can be evaluated in files that define `main`.
- Unsaved work is protected.
