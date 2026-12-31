# Support Policy

This document describes how long leptris-rs releases are supported,
how security fixes are delivered, and where to get help. It applies to
the `leptris` crate, its companion `leptris-descriptor` crate, and the
engine they pin. The engine (`libleptris`) and the other lockstep
bindings — `leptris-ruby`, `leptris-py`, `leptris-ts` — follow the same
policy.

## Supported versions

The crate follows its own `1.x` release line; the engine it links is
pinned in `leptris-runtime.toml` (`engine_version`, currently `1.10.32`).
Each engine release rides a new `leptris` crate release.

| Line / release | Status | Security updates |
|---|---|---|
| `1.x` — latest patch (latest `1.x` crate release) | **Current** | until at least **5 years** from the release date of the first release of the line, while it remains the current line |
| older patches of `1.x` | Superseded | no — upgrade to the latest patch |
| anything older than the current line | End of life | no — upgrade to the current line |

The line is **patch-only**: fixes ship as patch releases, there are no
scheduled minor or major churn releases, and security fixes are never
held for a feature release. Releases are listed at
https://github.com/leptris/leptris-rs/releases (tag
`leptris-v<version>`) and on crates.io.

### Support window and security updates

- **Support period: at least 5 years** from the date each release line
  is first released (EU Cyber Resilience Act, Reg. (EU) 2024/2847,
  support-period expectation), and we intend to provide security
  updates for **up to 10 years where feasible**.
- **Security fixes** land on the latest patch of the current line and
  are released through the normal release workflow (see
  [SECURITY.md](SECURITY.md) for the vulnerability-reporting process and
  response targets).
- Because the crate links (or vendors) the pinned engine, a fix is
  delivered when the crate release that carries the fixed engine is
  published — the lockstep ride shared by all leptris bindings.
- **End-of-life notice:** a release line is marked end-of-life in this
  file when it stops receiving security updates; we aim to give at least
  one release cycle of notice before that.

## Release contents

Every release ships:

- the `leptris` crate (and companion `leptris-descriptor` crate) on
  crates.io, published by the shared `rust-crate-release` workflow,
- a GitHub release at tag `leptris-v<version>` with generated notes,
- `CHANGELOG.md` notes for the line,
- `sbom.cdx.json` — the CycloneDX 1.5 software bill of materials (the
  crates + the pinned engine version), generated deterministically and
  offline by `.github/scripts/sbom.py` via `.github/workflows/sbom.yml`.

The engine version pinned by each release is visible in
`leptris-runtime.toml` (`engine_version`); the engine's release notes and
`build-manifest.json` live at https://github.com/leptris/leptris/releases.

## Getting help

- **Bug reports and feature requests:** open an issue at
  https://github.com/leptris/leptris-rs/issues (include crate version,
  engine version, rustc/target and a minimal reproducer).
- **Security vulnerabilities:** do **not** open a public issue — use
  GitHub private vulnerability reporting, as described in
  [SECURITY.md](SECURITY.md).
- **Engine behavior/questions:** the shared engine repository is
  https://github.com/leptris/leptris; include both the crate version and
  the engine version it pins.

## Scope of support

Support covers the documented public Rust API of the `leptris` and
`leptris-descriptor` crates, the published crates, and the build scripts
in this repository. Out of scope: private or patched engine binaries,
builds with sanitizers or assertions disabled, and third-party Rust
crates (unless the binding's handling of their output is unsafe — see
[SECURITY.md](SECURITY.md)).

## Related documents

- [SECURITY.md](SECURITY.md) — reporting, response targets, hardening.
- [Engine SUPPORT.md](https://github.com/leptris/leptris/blob/main/SUPPORT.md) —
  engine support window and release contents.
- [Engine memory-safety statement](https://github.com/leptris/leptris/blob/main/docs/MEMORY-SAFETY.md).
