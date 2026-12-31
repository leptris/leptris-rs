# Security Policy

leptris-rs is a Rust binding for the libleptris engine: it wraps the
engine's public C API in a safe Rust crate, links the C engine at build
time (system library via `LEPTRIS_LIB_PATH`, or the vendored snapshot
with the `vendored` feature) and ships a companion descriptor crate.
Memory safety and predictable resource behavior on hostile input are
part of the product, not an afterthought.

## Supported versions

The crate follows its own `1.x` release line and pins the engine in
`leptris-runtime.toml` (`engine_version`, currently `1.10.32`). Security
fixes land on the latest release of the current `1.x` line and ship in
the next patch release; a fix is delivered only when the release
carrying the fixed engine is published.

| Version | Supported |
|---|---|
| latest `1.x` crate release | yes |
| any earlier release/tag | no (upgrade to the latest patch) |

The support window and the patch cadence are documented in
[SUPPORT.md](SUPPORT.md): each release line receives security updates for
at least 5 years from its release date while it is the current line. The
supported-version policy is shared with the
[engine](https://github.com/leptris/leptris/blob/main/SECURITY.md) and the
lockstep bindings (`leptris-ruby`, `leptris-py`, `leptris-ts`), which pin
the engine by version.

## Reporting a vulnerability

**Do not open a public issue for a security report.**

Use GitHub's private vulnerability reporting on this repository:
**Security → Advisories → Report a vulnerability** (direct link:
<https://github.com/leptris/leptris-rs/security/advisories/new>).

Please include, when available:

- the crate version (`Cargo.toml`), the pinned engine version
  (`leptris-runtime.toml` `engine_version`) and the build mode (system
  engine via `LEPTRIS_LIB_PATH` vs the `vendored` snapshot),
- the target triple / rustc version,
- the input document/expression that triggers the problem,
- the build configuration (sanitizer output, compiler, features),
- the observed impact (crash, out-of-bounds access, infinite loop,
  excessive memory, code execution, information disclosure).

Most defects live in the shared C engine: if the report affects the
engine's parsing/query semantics it belongs there first (see the
[engine security policy](https://github.com/leptris/leptris/blob/main/SECURITY.md)).
Include both versions either way — the engine fix rides to this crate
through the next `leptris-rs` release.

## What to expect

These targets align with the EU Cyber Resilience Act reporting timelines
(Reg. (EU) 2024/2847, Art. 14: 24-hour early warning, 72-hour
notification, 1-month final report) for the cases where they apply:

| Situation | Target |
|---|---|
| Report of an **actively exploited** vulnerability, or a severe memory-safety issue | **acknowledge within 24 hours** |
| Same — initial triage, severity assessment and mitigation advice | **within 72 hours** |
| Same — fixed patch release and published advisory | **within 1 month** of confirmation |
| Any other report | acknowledgment within 5 business days |

- **Triage and reproduction** in the private advisory thread. We may
  ask for the exact input, target triple and a minimized reproducer.
- **Fix and coordinated disclosure.** The fix lands on a private or
  public branch as circumstances require, is released through the normal
  release workflow (crates.io Trusted Publishing + release-plz GitHub
  release), and the advisory is published with credit (unless you prefer
  to remain anonymous). Engine fixes ride through the next binding
  release.
- **CVE assignment** is requested through the GitHub advisory when the
  issue warrants one.

Please give us a reasonable window to ship a patch before public
disclosure. We will keep you informed of the timeline in the advisory
thread.

See also: [SUPPORT.md](SUPPORT.md) (support window and patch cadence),
the engine's [memory-safety statement](https://github.com/leptris/leptris/blob/main/docs/MEMORY-SAFETY.md)
and [reproducible-builds / SBOM procedure](https://github.com/leptris/leptris/blob/main/docs/REPRODUCIBLE-BUILDS.md).

## In scope

- The safe Rust wrapper crate (`src/`), `build.rs` link/vendored logic,
  the `leptris-descriptor` companion crate and the wasm bindings
  (`wasm/`).
- The FFI safety layer: lifetime/ownership of handles and strings,
  layout assertions against the engine, descriptor parsing.
- Behavior on untrusted input reachable through the public Rust API
  (unbounded recursion, allocation amplification, algorithmic
  complexity) when it is not caused by an explicitly disabled limit.
- The engine's C surface is covered by this policy too, because the
  crate links (or vendors) it; see the
  [engine security policy](https://github.com/leptris/leptris/blob/main/SECURITY.md).

## Out of scope

- Vulnerabilities in third-party Rust crates, unless the binding's
  handling of their output is unsafe.
- Builds with sanitizers or assertions disabled by the reporter.
- Reports that require a modified crate or a modified engine binary.
- Denial of service by simply feeding a very large document when the
  configured limits are explicitly disabled by the caller.

## Hardening in the repository

- **Lockstep engine pin**: `leptris-runtime.toml` is the single source
  of truth for the engine tag and package version; the vendored snapshot
  (`vendor/libleptris`) tracks the same engine release.
- **Layout gate**: the descriptor crate checks its `#[repr(C)]` layouts
  against the engine's own introspection; the vendored and system-engine
  lanes both run in CI (`ci.yml`).
- **Sanitizers and fuzzing in the engine**: AddressSanitizer/leak checks,
  TSan, and nightly libFuzzer runs live in the
  [engine CI](https://github.com/leptris/leptris) on the shared C code.
- **Conformance suites** (W3C XPath, libxslt, WHATWG html5lib, XSD, DTD)
  run on every engine change, so hardening fixes cannot regress silently.

## Recognition

We are happy to credit reporters in the published advisory and in the
release notes. Thank you for helping keep document parsing safe.
