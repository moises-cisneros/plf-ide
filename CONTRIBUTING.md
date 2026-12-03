# Contributing

## Quick path

1. Install GHC (ghcup), Rust (rustup) and the Visual Studio C++ build tools.
2. Branch from `main`.
3. Make the change with its tests and docs.
4. Run `cargo test --release` and `cargo clippy --release --all-targets`.
5. Add a line under `Unreleased` in [`CHANGELOG.md`](CHANGELOG.md).
6. Open a pull request.

## Where things go

| Change | Location |
| --- | --- |
| Logic without UI | `crates/core` |
| Window and interaction | `crates/app`, with a test in `src/e2e.rs` |
| Colors, sizes, components | [`design/design.md`](design/design.md) first, then code |
| Plans | [`docs/roadmap.md`](docs/roadmap.md) |

Project layout and known pitfalls are in [`AGENTS.md`](AGENTS.md).

## Commits and pull requests

- [Conventional Commits](https://www.conventionalcommits.org): `feat:`, `fix:`,
  `docs:`, `refactor:`, `test:`, `chore:`.
- Keep a pull request around 400 changed lines; split larger work.
- For interface changes, include a screenshot.

## Versions

| Change | Version bump while below 1.0 |
| --- | --- |
| Fix only | Patch (`0.1.0` to `0.1.1`) |
| New feature or breaking change | Minor (`0.1.0` to `0.2.0`) |

To release:

1. Set the same version in `crates/app/Cargo.toml` and `crates/core/Cargo.toml`.
2. Move `Unreleased` entries into a dated section and update the version table.
3. Run the release checks in the roadmap.
4. Tag the commit `vX.Y.Z`.

The design system has its own version, described in
[`design/design.md`](design/design.md#changing-the-design).
