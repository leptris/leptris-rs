# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

### Fixed

- Ride libleptris 1.9.403 (#1936 regex close + rs#25-29 wave) by @[object]

### Fixed

- Stub rng_regex_supported for the 1.9.403 pattern-sweep link by @[object]

### Other

- Ride engine 1.9.404 (rs#35 wave) by @[object]

### Other

- Ride engine 1.9.406 by @[object]

### Added

- Serialize options (expand-empty) + c14n faces for the conformance tiers by @[object]

### Other

- Bump the crate to 1.6.18 by @[object]

### Fixed

- *printf returns the emitted character count by @[object]

### Other

- Bump the crate to 1.6.19 by @[object]

### Fixed

- The content reads serve every served kind (moxml-ts#7) by @[object]

### Added

- The batched tree reads — element_rows + node_table (the data plane on the engine tier) by @[object]

### Other

- Gitignore the engine checkout (the wasm build's vendored source) by @[object]

### Fixed

- Export the tier-2 budgeted-read faces by @[object]

### Added

- The live-mutation faces — insert_before/after + clear_children by @[object]
- The node identity token + the detach face (the live-face foundations, moxml-ts#7 stage 2) by @[object]

### Added

- The parent face (the live-face siblings ride it) by @[object]

### Added

- The HTML faces - Document::parse_html (WHATWG engine) + parse_html4 (Nokogiri lane) ([#91](https://github.com/leptris/leptris-rs/pull/91)) by @[object]

### Fixed

- Ride rng_regex.c - the #2184 dialect split broke the wasm link by @[object]
- Guard -Wl,-rpath by target env - msvc links ([#88](https://github.com/leptris/leptris-rs/pull/88)) by @[object]

### Added

- C14n_canonicalize_with_comments — explicit comment policy over c14n_ex by @[object]
- Document::has_doctype over leptris_document_internal_subset ([#98](https://github.com/leptris/leptris-rs/pull/98)) by @[object]
- Document::new + document-level PI/comment writers ([#98](https://github.com/leptris/leptris-rs/pull/98)) by @[object]
- Native safe-API faces for parse options, node walks, namespaces and mutation ([#98](https://github.com/leptris/leptris-rs/pull/98)) by @[object]

### Fixed

- Attribute_rows past 255 attributes — handle walk when attr_count wraps ([#98](https://github.com/leptris/leptris-rs/pull/98)) by @[object]

### Fixed

- Expose Node::set_text_content over the node content setters by @[object]

### Fixed

- Release publish guard checks the crates.io sparse index by @[object]
- Wasm-release installs wasm-pack from crates.io + dispatchable tag by @[object]

### Other

- Split release-plz release / publish / release-pr steps by @[object]

### Fixed

- Fetch tags before release-plz release-pr by @[object]

### Added

- Vendored libleptris build + HTML serialization options ([#113](https://github.com/leptris/leptris-rs/pull/113)) by @[object]

### Fixed

- Vendor libleptris 1.10.7 (WHATWG head-run whitespace fix) by @[object]

### Fixed

- Vendor libleptris 1.10.8 (html4 nested-table parity) by @[object]

### Other

- Normalize source paths in vendored build filters for Windows ([#124](https://github.com/leptris/leptris-rs/pull/124)) by @[object]

### Fixed

- Safe HTML-method serialization — serialize_html/serialize_html_with_options ([#126](https://github.com/leptris/leptris-rs/pull/126)) by @[object]

### Fixed

- Use sysctl for x86_64 Darwin CPU detection by @[object]

### Fixed

- Vendor libleptris 1.10.9 (xslt positional predicate linear walk) by @[object]

### Fixed

- Vendor libleptris 1.10.10 (compact overflow table process-wide, #2422) by @[object]

### Fixed

- Vendor libleptris 1.10.11 (recover-mode libxml2 parity, #2428) ([#135](https://github.com/leptris/leptris-rs/pull/135)) by @[object]

### Fixed

- Vendor libleptris 1.10.12 (#2428 parity wave 2) ([#137](https://github.com/leptris/leptris-rs/pull/137)) by @[object]

### Fixed

- Vendor libleptris 1.10.13 (Ractor-safe XPath cache, recover parity) ([#139](https://github.com/leptris/leptris-rs/pull/139)) by @[object]

### Fixed

- Vendor libleptris 1.10.14 (process-wide XSLT dispatch generation) ([#141](https://github.com/leptris/leptris-rs/pull/141)) by @[object]

### Fixed

- Vendor libleptris 1.10.15 (recover-lane entity-ref diagnostics) ([#143](https://github.com/leptris/leptris-rs/pull/143)) by @[object]

### Fixed

- Vendor libleptris 1.10.16 (XSLT document face carries top-level result nodes) ([#145](https://github.com/leptris/leptris-rs/pull/145)) by @[object]

### Fixed

- Vendor libleptris 1.10.18 (small-document fixed cost; batch-drop RSS) ([#147](https://github.com/leptris/leptris-rs/pull/147)) by @[object]

### Fixed

- Define _BSD_SOURCE so glibc 2.17 (manylinux2014) sees MAP_ANONYMOUS by @[object]

### Fixed

- Vendor libleptris 1.10.19 (XSLT + scorecard wave) ([#152](https://github.com/leptris/leptris-rs/pull/152)) by @[object]

### Added

- XSD, Schematron, XSLT/XSLT 3.0, XQuery, diff and plan in the native API ([#154](https://github.com/leptris/leptris-rs/pull/154)) by @[object]

### Fixed

- Vendor libleptris 1.10.20 (scorecard residual wave, XSD unprefixed builtins, i686 port) ([#157](https://github.com/leptris/leptris-rs/pull/157)) by @[object]

### Fixed

- Vendor libleptris 1.10.21 (C14N long-name fix, SAX normalization, internal DTD subsets, empty-default xmlns) ([#159](https://github.com/leptris/leptris-rs/pull/159)) by @[object]

### Fixed

- Restore the x86_64 Darwin sysctl CPU detection lost in the 1.10.18 re-vendor ([#161](https://github.com/leptris/leptris-rs/pull/161)) by @[object]

### Fixed

- Vendor libleptris 1.10.22 (C14N inclusive revert, unabsorb fix, xpath order, noblanks, ns href, XSD subst-group); keeps the Darwin sysctl cpu.c ([#161](https://github.com/leptris/leptris-rs/pull/161)) ([#166](https://github.com/leptris/leptris-rs/pull/166)) by @[object]

### Other

- Fix for #890: leptris 1.10.0 lacks three public native Rust APIs required by lutaml-rs: access to document and element handles for Descriptor::walk, configurabl ([#163](https://github.com/leptris/leptris-rs/pull/163)) by @[object]

### Fixed

- Vendor libleptris 1.10.23 ([#171](https://github.com/leptris/leptris-rs/pull/171)) by @[object]
- Keep leptris-descriptor at the published 1.9.381 so leptris 1.10.25 can publish ([#169](https://github.com/leptris/leptris-rs/pull/169)) by @[object]
- Publish leptris-descriptor before leptris when its version bumps (crates.io resolution) ([#168](https://github.com/leptris/leptris-rs/pull/168)) by @[object]
- Shim strndup for mingw in the vendored port.h (leptris-rs#164) by @[object]

### Other

- Vendor port guard accepts the upstream Windows-wide strndup mapping by @[object]

### Fixed

- Vendor libleptris 1.10.24 (wasm32 emcc const fix, mingw strndup shim) ([#172](https://github.com/leptris/leptris-rs/pull/172)) by @[object]
- Spinlock mutex on Windows without MSVC (mingw/gnullvm cross) ([#173](https://github.com/leptris/leptris-rs/pull/173)) by @[object]

### Fixed

- Vendor libleptris 1.10.25 (C14N 1.1 inclusive empty-default, Windows non-MSVC spinlock) ([#175](https://github.com/leptris/leptris-rs/pull/175)) by @[object]

### Added

- Expose exclusive C14N and node-set selection in the safe API ([#177](https://github.com/leptris/leptris-rs/pull/177)) by @[object]

### Fixed

- Vendor libleptris 1.10.26 (RNG name classes, XInclude base/catalog, serialize/mutation/memory perf, DTD/XSD fixes) ([#179](https://github.com/leptris/leptris-rs/pull/179)) by @[object]

### Fixed

- Vendor libleptris 1.10.28 ([#182](https://github.com/leptris/leptris-rs/pull/182)) by @[object]

### Fixed

- Vendor libleptris 1.10.29 ([#184](https://github.com/leptris/leptris-rs/pull/184)) by @[object]

### Fixed

- Vendor libleptris 1.10.30 ([#186](https://github.com/leptris/leptris-rs/pull/186)) by @[object]

### Fixed

- Vendor libleptris 1.10.31 ([#188](https://github.com/leptris/leptris-rs/pull/188)) by @[object]

### Fixed

- Vendor libleptris 1.10.32 (leptris-ruby#840) ([#190](https://github.com/leptris/leptris-rs/pull/190)) by @[object]

### Other

- Move the release train to the shared rust-crate-release caller (leptris/.github#2) ([#197](https://github.com/leptris/leptris-rs/pull/197)) by @[object]
- Migrate leptris-rs CI to the shared rust-crate-ci caller (leptris/.github#2) ([#195](https://github.com/leptris/leptris-rs/pull/195)) by @[object]
- Add runtime SSOT, shared engine build script and release dry-run lane (leptris/.github#2) ([#193](https://github.com/leptris/leptris-rs/pull/193)) by @[object]
- Add binding-surface parity caller (leptris/.github#10) ([#192](https://github.com/leptris/leptris-rs/pull/192)) by @[object]

### Added

- Expose parse_flags::STRICT_WF ([#2607](https://github.com/leptris/leptris-rs/pull/2607)) ([#201](https://github.com/leptris/leptris-rs/pull/201)) by @[object]

### Other

- Engine v1.10.34 — refresh vendored libleptris snapshot and SSOT engine pin ([#205](https://github.com/leptris/leptris-rs/pull/205)) by @[object]
- Sync vendored libleptris comments after SOTA cleanup ([#203](https://github.com/leptris/leptris-rs/pull/203)) by @[object]
- Engine v1.10.33 — refresh vendored libleptris snapshot and SSOT engine pin ([#202](https://github.com/leptris/leptris-rs/pull/202)) by @[object]
- Security/support policies and release SBOM ([#2613](https://github.com/leptris/leptris-rs/pull/2613)) ([#200](https://github.com/leptris/leptris-rs/pull/200)) by @[object]
- Record the engine-surface parity baseline and enforce the gate (leptris/.github#37) ([#199](https://github.com/leptris/leptris-rs/pull/199)) by @[object]

### Other

- Engine v1.10.35 — refresh vendored libleptris snapshot and SSOT engine pin ([#207](https://github.com/leptris/leptris-rs/pull/207)) by @[object]

### Added

- Expose parse_flags::STRICT_WF ([#2607](https://github.com/leptris/leptris-rs/pull/2607)) ([#201](https://github.com/leptris/leptris-rs/pull/201)) by @[object]
- Expose exclusive C14N and node-set selection in the safe API ([#177](https://github.com/leptris/leptris-rs/pull/177)) by @[object]
- XSD, Schematron, XSLT/XSLT 3.0, XQuery, diff and plan in the native API ([#154](https://github.com/leptris/leptris-rs/pull/154)) by @[object]
- Vendored libleptris build + HTML serialization options ([#113](https://github.com/leptris/leptris-rs/pull/113)) by @[object]

### Fixed

- Vendor libleptris 1.10.32 (leptris-ruby#840) ([#190](https://github.com/leptris/leptris-rs/pull/190)) by @[object]
- Vendor libleptris 1.10.31 ([#188](https://github.com/leptris/leptris-rs/pull/188)) by @[object]
- Vendor libleptris 1.10.30 ([#186](https://github.com/leptris/leptris-rs/pull/186)) by @[object]
- Vendor libleptris 1.10.29 ([#184](https://github.com/leptris/leptris-rs/pull/184)) by @[object]
- Vendor libleptris 1.10.28 ([#182](https://github.com/leptris/leptris-rs/pull/182)) by @[object]
- Vendor libleptris 1.10.27 ([#181](https://github.com/leptris/leptris-rs/pull/181)) by @[object]
- Vendor libleptris 1.10.26 (RNG name classes, XInclude base/catalog, serialize/mutation/memory perf, DTD/XSD fixes) ([#179](https://github.com/leptris/leptris-rs/pull/179)) by @[object]
- Vendor libleptris 1.10.25 (C14N 1.1 inclusive empty-default, Windows non-MSVC spinlock) ([#175](https://github.com/leptris/leptris-rs/pull/175)) by @[object]
- Vendor libleptris 1.10.24 (wasm32 emcc const fix, mingw strndup shim) ([#172](https://github.com/leptris/leptris-rs/pull/172)) by @[object]
- Spinlock mutex on Windows without MSVC (mingw/gnullvm cross) ([#173](https://github.com/leptris/leptris-rs/pull/173)) by @[object]
- Vendor libleptris 1.10.23 ([#171](https://github.com/leptris/leptris-rs/pull/171)) by @[object]
- Keep leptris-descriptor at the published 1.9.381 so leptris 1.10.25 can publish ([#169](https://github.com/leptris/leptris-rs/pull/169)) by @[object]
- Publish leptris-descriptor before leptris when its version bumps (crates.io resolution) ([#168](https://github.com/leptris/leptris-rs/pull/168)) by @[object]
- Shim strndup for mingw in the vendored port.h (leptris-rs#164) by @[object]
- Vendor libleptris 1.10.22 (C14N inclusive revert, unabsorb fix, xpath order, noblanks, ns href, XSD subst-group); keeps the Darwin sysctl cpu.c ([#161](https://github.com/leptris/leptris-rs/pull/161)) ([#166](https://github.com/leptris/leptris-rs/pull/166)) by @[object]
- Restore the x86_64 Darwin sysctl CPU detection lost in the 1.10.18 re-vendor ([#161](https://github.com/leptris/leptris-rs/pull/161)) by @[object]
- Vendor libleptris 1.10.21 (C14N long-name fix, SAX normalization, internal DTD subsets, empty-default xmlns) ([#159](https://github.com/leptris/leptris-rs/pull/159)) by @[object]
- Vendor libleptris 1.10.20 (scorecard residual wave, XSD unprefixed builtins, i686 port) ([#157](https://github.com/leptris/leptris-rs/pull/157)) by @[object]
- Vendor libleptris 1.10.19 (XSLT + scorecard wave) ([#152](https://github.com/leptris/leptris-rs/pull/152)) by @[object]
- Define _BSD_SOURCE so glibc 2.17 (manylinux2014) sees MAP_ANONYMOUS by @[object]
- Vendor libleptris 1.10.18 (small-document fixed cost; batch-drop RSS) ([#147](https://github.com/leptris/leptris-rs/pull/147)) by @[object]
- Vendor libleptris 1.10.16 (XSLT document face carries top-level result nodes) ([#145](https://github.com/leptris/leptris-rs/pull/145)) by @[object]
- Vendor libleptris 1.10.15 (recover-lane entity-ref diagnostics) ([#143](https://github.com/leptris/leptris-rs/pull/143)) by @[object]
- Vendor libleptris 1.10.14 (process-wide XSLT dispatch generation) ([#141](https://github.com/leptris/leptris-rs/pull/141)) by @[object]
- Vendor libleptris 1.10.13 (Ractor-safe XPath cache, recover parity) ([#139](https://github.com/leptris/leptris-rs/pull/139)) by @[object]
- Vendor libleptris 1.10.12 (#2428 parity wave 2) ([#137](https://github.com/leptris/leptris-rs/pull/137)) by @[object]
- Vendor libleptris 1.10.11 (recover-mode libxml2 parity, #2428) ([#135](https://github.com/leptris/leptris-rs/pull/135)) by @[object]
- Vendor libleptris 1.10.10 (compact overflow table process-wide, #2422) by @[object]
- Vendor libleptris 1.10.9 (xslt positional predicate linear walk) by @[object]
- Use sysctl for x86_64 Darwin CPU detection by @[object]
- Safe HTML-method serialization — serialize_html/serialize_html_with_options ([#126](https://github.com/leptris/leptris-rs/pull/126)) by @[object]
- Vendor libleptris 1.10.8 (html4 nested-table parity) by @[object]
- Vendor libleptris 1.10.7 (WHATWG head-run whitespace fix) by @[object]
- Fetch tags before release-plz release-pr by @[object]

### Other

- Release v1.10.38 ([#206](https://github.com/leptris/leptris-rs/pull/206)) by @[object]
- Engine v1.10.35 — refresh vendored libleptris snapshot and SSOT engine pin ([#207](https://github.com/leptris/leptris-rs/pull/207)) by @[object]
- Release v1.10.37 ([#198](https://github.com/leptris/leptris-rs/pull/198)) by @[object]
- Engine v1.10.34 — refresh vendored libleptris snapshot and SSOT engine pin ([#205](https://github.com/leptris/leptris-rs/pull/205)) by @[object]
- Sync vendored libleptris comments after SOTA cleanup ([#203](https://github.com/leptris/leptris-rs/pull/203)) by @[object]
- Engine v1.10.33 — refresh vendored libleptris snapshot and SSOT engine pin ([#202](https://github.com/leptris/leptris-rs/pull/202)) by @[object]
- Security/support policies and release SBOM ([#2613](https://github.com/leptris/leptris-rs/pull/2613)) ([#200](https://github.com/leptris/leptris-rs/pull/200)) by @[object]
- Record the engine-surface parity baseline and enforce the gate (leptris/.github#37) ([#199](https://github.com/leptris/leptris-rs/pull/199)) by @[object]
- Release v1.10.36 ([#196](https://github.com/leptris/leptris-rs/pull/196)) by @[object]
- Move the release train to the shared rust-crate-release caller (leptris/.github#2) ([#197](https://github.com/leptris/leptris-rs/pull/197)) by @[object]
- Migrate leptris-rs CI to the shared rust-crate-ci caller (leptris/.github#2) ([#195](https://github.com/leptris/leptris-rs/pull/195)) by @[object]
- Add runtime SSOT, shared engine build script and release dry-run lane (leptris/.github#2) ([#193](https://github.com/leptris/leptris-rs/pull/193)) by @[object]
- Add binding-surface parity caller (leptris/.github#10) ([#192](https://github.com/leptris/leptris-rs/pull/192)) by @[object]
- Release v1.10.35 ([#191](https://github.com/leptris/leptris-rs/pull/191)) by @[object]
- Release v1.10.34 ([#189](https://github.com/leptris/leptris-rs/pull/189)) by @[object]
- Release v1.10.33 ([#187](https://github.com/leptris/leptris-rs/pull/187)) by @[object]
- Release v1.10.32 ([#185](https://github.com/leptris/leptris-rs/pull/185)) by @[object]
- Release v1.10.31 ([#183](https://github.com/leptris/leptris-rs/pull/183)) by @[object]
- Release v1.10.30 ([#180](https://github.com/leptris/leptris-rs/pull/180)) by @[object]
- Release v1.10.29 ([#178](https://github.com/leptris/leptris-rs/pull/178)) by @[object]
- Release v1.10.28 ([#176](https://github.com/leptris/leptris-rs/pull/176)) by @[object]
- Release v1.10.27 ([#174](https://github.com/leptris/leptris-rs/pull/174)) by @[object]
- Release v1.10.26 ([#170](https://github.com/leptris/leptris-rs/pull/170)) by @[object]
- Vendor port guard accepts the upstream Windows-wide strndup mapping by @[object]
- Release ([#165](https://github.com/leptris/leptris-rs/pull/165)) by @[object]
- Fix for #890: leptris 1.10.0 lacks three public native Rust APIs required by lutaml-rs: access to document and element handles for Descriptor::walk, configurabl ([#163](https://github.com/leptris/leptris-rs/pull/163)) by @[object]
- Release v1.10.24 ([#162](https://github.com/leptris/leptris-rs/pull/162)) by @[object]
- Release v1.10.23 ([#160](https://github.com/leptris/leptris-rs/pull/160)) by @[object]
- Release v1.10.22 ([#158](https://github.com/leptris/leptris-rs/pull/158)) by @[object]
- Release v1.10.21 ([#156](https://github.com/leptris/leptris-rs/pull/156)) by @[object]
- Release v1.10.20 ([#155](https://github.com/leptris/leptris-rs/pull/155)) by @[object]
- Release v1.10.19 by @[object]
- Release v1.10.17 ([#149](https://github.com/leptris/leptris-rs/pull/149)) by @[object]
- Release v1.10.16 ([#146](https://github.com/leptris/leptris-rs/pull/146)) by @[object]
- Release v1.10.15 ([#144](https://github.com/leptris/leptris-rs/pull/144)) by @[object]
- Release v1.10.14 ([#142](https://github.com/leptris/leptris-rs/pull/142)) by @[object]
- Release v1.10.13 ([#140](https://github.com/leptris/leptris-rs/pull/140)) by @[object]
- Release v1.10.12 ([#138](https://github.com/leptris/leptris-rs/pull/138)) by @[object]
- Release v1.10.11 ([#136](https://github.com/leptris/leptris-rs/pull/136)) by @[object]
- Release v1.10.10 by @[object]
- Release v1.10.9 by @[object]
- Release v1.10.8 by @[object]
- Release v1.10.7 by @[object]
- Release v1.10.6 by @[object]
- Normalize source paths in vendored build filters for Windows ([#124](https://github.com/leptris/leptris-rs/pull/124)) by @[object]
- Release v1.10.5 by @[object]
- Release v1.10.4 by @[object]
- Correct the release version to 1.10.3 (patch-only) by @[object]
- Release v1.11.0 by @[object]
- Release v1.10.2 by @[object]
- Restore the 1.10.x line — version 1.10.1 + patch-only guard by @[object]

### Added

- Rust bindings for schema-aware compile options and extension functions ([#212](https://github.com/leptris/leptris-rs/pull/212)) by @[object]

### Added

- XSLT compile/apply, params, extension functions, streaming and schema-aware exports ([#222](https://github.com/leptris/leptris-rs/pull/222)) by @[object]
- Streaming XSLT 3.0 wrappers (check_streamable, apply_stream, apply_stream_file) ([#219](https://github.com/leptris/leptris-rs/pull/219)) by @[object]
- Rust bindings for schema-aware compile options and extension functions ([#212](https://github.com/leptris/leptris-rs/pull/212)) by @[object]
- Expose parse_flags::STRICT_WF ([#2607](https://github.com/leptris/leptris-rs/pull/2607)) ([#201](https://github.com/leptris/leptris-rs/pull/201)) by @[object]
- Expose exclusive C14N and node-set selection in the safe API ([#177](https://github.com/leptris/leptris-rs/pull/177)) by @[object]
- XSD, Schematron, XSLT/XSLT 3.0, XQuery, diff and plan in the native API ([#154](https://github.com/leptris/leptris-rs/pull/154)) by @[object]
- Vendored libleptris build + HTML serialization options ([#113](https://github.com/leptris/leptris-rs/pull/113)) by @[object]

### Fixed

- Pthread_once shim returns int to match Emscripten libc ABI ([#216](https://github.com/leptris/leptris-rs/pull/216)) ([#217](https://github.com/leptris/leptris-rs/pull/217)) by @[object]
- Add the two XSLT sources missing from the v1.10.35 snapshot ([#210](https://github.com/leptris/leptris-rs/pull/210)) by @[object]
- Vendor libleptris 1.10.32 (leptris-ruby#840) ([#190](https://github.com/leptris/leptris-rs/pull/190)) by @[object]
- Vendor libleptris 1.10.31 ([#188](https://github.com/leptris/leptris-rs/pull/188)) by @[object]
- Vendor libleptris 1.10.30 ([#186](https://github.com/leptris/leptris-rs/pull/186)) by @[object]
- Vendor libleptris 1.10.29 ([#184](https://github.com/leptris/leptris-rs/pull/184)) by @[object]
- Vendor libleptris 1.10.28 ([#182](https://github.com/leptris/leptris-rs/pull/182)) by @[object]
- Vendor libleptris 1.10.27 ([#181](https://github.com/leptris/leptris-rs/pull/181)) by @[object]
- Vendor libleptris 1.10.26 (RNG name classes, XInclude base/catalog, serialize/mutation/memory perf, DTD/XSD fixes) ([#179](https://github.com/leptris/leptris-rs/pull/179)) by @[object]
- Vendor libleptris 1.10.25 (C14N 1.1 inclusive empty-default, Windows non-MSVC spinlock) ([#175](https://github.com/leptris/leptris-rs/pull/175)) by @[object]
- Vendor libleptris 1.10.24 (wasm32 emcc const fix, mingw strndup shim) ([#172](https://github.com/leptris/leptris-rs/pull/172)) by @[object]
- Spinlock mutex on Windows without MSVC (mingw/gnullvm cross) ([#173](https://github.com/leptris/leptris-rs/pull/173)) by @[object]
- Vendor libleptris 1.10.23 ([#171](https://github.com/leptris/leptris-rs/pull/171)) by @[object]
- Keep leptris-descriptor at the published 1.9.381 so leptris 1.10.25 can publish ([#169](https://github.com/leptris/leptris-rs/pull/169)) by @[object]
- Publish leptris-descriptor before leptris when its version bumps (crates.io resolution) ([#168](https://github.com/leptris/leptris-rs/pull/168)) by @[object]
- Shim strndup for mingw in the vendored port.h (leptris-rs#164) by @[object]
- Vendor libleptris 1.10.22 (C14N inclusive revert, unabsorb fix, xpath order, noblanks, ns href, XSD subst-group); keeps the Darwin sysctl cpu.c ([#161](https://github.com/leptris/leptris-rs/pull/161)) ([#166](https://github.com/leptris/leptris-rs/pull/166)) by @[object]
- Restore the x86_64 Darwin sysctl CPU detection lost in the 1.10.18 re-vendor ([#161](https://github.com/leptris/leptris-rs/pull/161)) by @[object]
- Vendor libleptris 1.10.21 (C14N long-name fix, SAX normalization, internal DTD subsets, empty-default xmlns) ([#159](https://github.com/leptris/leptris-rs/pull/159)) by @[object]
- Vendor libleptris 1.10.20 (scorecard residual wave, XSD unprefixed builtins, i686 port) ([#157](https://github.com/leptris/leptris-rs/pull/157)) by @[object]
- Vendor libleptris 1.10.19 (XSLT + scorecard wave) ([#152](https://github.com/leptris/leptris-rs/pull/152)) by @[object]
- Define _BSD_SOURCE so glibc 2.17 (manylinux2014) sees MAP_ANONYMOUS by @[object]
- Vendor libleptris 1.10.18 (small-document fixed cost; batch-drop RSS) ([#147](https://github.com/leptris/leptris-rs/pull/147)) by @[object]
- Vendor libleptris 1.10.16 (XSLT document face carries top-level result nodes) ([#145](https://github.com/leptris/leptris-rs/pull/145)) by @[object]
- Vendor libleptris 1.10.15 (recover-lane entity-ref diagnostics) ([#143](https://github.com/leptris/leptris-rs/pull/143)) by @[object]
- Vendor libleptris 1.10.14 (process-wide XSLT dispatch generation) ([#141](https://github.com/leptris/leptris-rs/pull/141)) by @[object]
- Vendor libleptris 1.10.13 (Ractor-safe XPath cache, recover parity) ([#139](https://github.com/leptris/leptris-rs/pull/139)) by @[object]
- Vendor libleptris 1.10.12 (#2428 parity wave 2) ([#137](https://github.com/leptris/leptris-rs/pull/137)) by @[object]
- Vendor libleptris 1.10.11 (recover-mode libxml2 parity, #2428) ([#135](https://github.com/leptris/leptris-rs/pull/135)) by @[object]
- Vendor libleptris 1.10.10 (compact overflow table process-wide, #2422) by @[object]
- Vendor libleptris 1.10.9 (xslt positional predicate linear walk) by @[object]
- Use sysctl for x86_64 Darwin CPU detection by @[object]
- Safe HTML-method serialization — serialize_html/serialize_html_with_options ([#126](https://github.com/leptris/leptris-rs/pull/126)) by @[object]
- Vendor libleptris 1.10.8 (html4 nested-table parity) by @[object]
- Vendor libleptris 1.10.7 (WHATWG head-run whitespace fix) by @[object]
- Fetch tags before release-plz release-pr by @[object]

### Other

- Ride libleptris v1.10.46 (crate 1.10.49) ([#237](https://github.com/leptris/leptris-rs/pull/237)) by @[object]
- Ride libleptris v1.10.45 (crate 1.10.48) ([#235](https://github.com/leptris/leptris-rs/pull/235)) by @[object]
- Engine v1.10.44 (crate 1.10.47) — vendor refresh, parity engine_ref + baseline ([#233](https://github.com/leptris/leptris-rs/pull/233)) by @[object]
- Engine v1.10.43 (crate 1.10.46) — vendor refresh, parity engine_ref ([#231](https://github.com/leptris/leptris-rs/pull/231)) by @[object]
- Engine v1.10.42 (crate 1.10.45) — vendor refresh, parity engine_ref ([#229](https://github.com/leptris/leptris-rs/pull/229)) by @[object]
- Engine v1.10.41 (crate 1.10.44) — vendor refresh, parity engine_ref ([#227](https://github.com/leptris/leptris-rs/pull/227)) by @[object]
- Engine v1.10.40 (crate 1.10.43) — vendor refresh, parity engine_ref ([#225](https://github.com/leptris/leptris-rs/pull/225)) by @[object]
- Engine v1.10.39 (crate 1.10.42) — vendor refresh, parity engine_ref/baseline ([#224](https://github.com/leptris/leptris-rs/pull/224)) by @[object]
- Engine v1.10.38 (crate 1.10.41) — vendor refresh, XmlWriter + chunk-feed SAX wrappers ([#220](https://github.com/leptris/leptris-rs/pull/220)) by @[object]
- Release v1.10.40 ([#211](https://github.com/leptris/leptris-rs/pull/211)) by @[object]
- Engine v1.10.37 — refresh vendored libleptris snapshot, collation.c in vendored build, SSOT engine pin ([#213](https://github.com/leptris/leptris-rs/pull/213)) by @[object]
- Release v1.10.39 ([#208](https://github.com/leptris/leptris-rs/pull/208)) by @[object]
- Release v1.10.38 ([#206](https://github.com/leptris/leptris-rs/pull/206)) by @[object]
- Engine v1.10.35 — refresh vendored libleptris snapshot and SSOT engine pin ([#207](https://github.com/leptris/leptris-rs/pull/207)) by @[object]
- Release v1.10.37 ([#198](https://github.com/leptris/leptris-rs/pull/198)) by @[object]
- Engine v1.10.34 — refresh vendored libleptris snapshot and SSOT engine pin ([#205](https://github.com/leptris/leptris-rs/pull/205)) by @[object]
- Sync vendored libleptris comments after SOTA cleanup ([#203](https://github.com/leptris/leptris-rs/pull/203)) by @[object]
- Engine v1.10.33 — refresh vendored libleptris snapshot and SSOT engine pin ([#202](https://github.com/leptris/leptris-rs/pull/202)) by @[object]
- Security/support policies and release SBOM ([#2613](https://github.com/leptris/leptris-rs/pull/2613)) ([#200](https://github.com/leptris/leptris-rs/pull/200)) by @[object]
- Record the engine-surface parity baseline and enforce the gate (leptris/.github#37) ([#199](https://github.com/leptris/leptris-rs/pull/199)) by @[object]
- Release v1.10.36 ([#196](https://github.com/leptris/leptris-rs/pull/196)) by @[object]
- Move the release train to the shared rust-crate-release caller (leptris/.github#2) ([#197](https://github.com/leptris/leptris-rs/pull/197)) by @[object]
- Migrate leptris-rs CI to the shared rust-crate-ci caller (leptris/.github#2) ([#195](https://github.com/leptris/leptris-rs/pull/195)) by @[object]
- Add runtime SSOT, shared engine build script and release dry-run lane (leptris/.github#2) ([#193](https://github.com/leptris/leptris-rs/pull/193)) by @[object]
- Add binding-surface parity caller (leptris/.github#10) ([#192](https://github.com/leptris/leptris-rs/pull/192)) by @[object]
- Release v1.10.35 ([#191](https://github.com/leptris/leptris-rs/pull/191)) by @[object]
- Release v1.10.34 ([#189](https://github.com/leptris/leptris-rs/pull/189)) by @[object]
- Release v1.10.33 ([#187](https://github.com/leptris/leptris-rs/pull/187)) by @[object]
- Release v1.10.32 ([#185](https://github.com/leptris/leptris-rs/pull/185)) by @[object]
- Release v1.10.31 ([#183](https://github.com/leptris/leptris-rs/pull/183)) by @[object]
- Release v1.10.30 ([#180](https://github.com/leptris/leptris-rs/pull/180)) by @[object]
- Release v1.10.29 ([#178](https://github.com/leptris/leptris-rs/pull/178)) by @[object]
- Release v1.10.28 ([#176](https://github.com/leptris/leptris-rs/pull/176)) by @[object]
- Release v1.10.27 ([#174](https://github.com/leptris/leptris-rs/pull/174)) by @[object]
- Release v1.10.26 ([#170](https://github.com/leptris/leptris-rs/pull/170)) by @[object]
- Vendor port guard accepts the upstream Windows-wide strndup mapping by @[object]
- Release ([#165](https://github.com/leptris/leptris-rs/pull/165)) by @[object]
- Fix for #890: leptris 1.10.0 lacks three public native Rust APIs required by lutaml-rs: access to document and element handles for Descriptor::walk, configurabl ([#163](https://github.com/leptris/leptris-rs/pull/163)) by @[object]
- Release v1.10.24 ([#162](https://github.com/leptris/leptris-rs/pull/162)) by @[object]
- Release v1.10.23 ([#160](https://github.com/leptris/leptris-rs/pull/160)) by @[object]
- Release v1.10.22 ([#158](https://github.com/leptris/leptris-rs/pull/158)) by @[object]
- Release v1.10.21 ([#156](https://github.com/leptris/leptris-rs/pull/156)) by @[object]
- Release v1.10.20 ([#155](https://github.com/leptris/leptris-rs/pull/155)) by @[object]
- Release v1.10.19 by @[object]
- Release v1.10.17 ([#149](https://github.com/leptris/leptris-rs/pull/149)) by @[object]
- Release v1.10.16 ([#146](https://github.com/leptris/leptris-rs/pull/146)) by @[object]
- Release v1.10.15 ([#144](https://github.com/leptris/leptris-rs/pull/144)) by @[object]
- Release v1.10.14 ([#142](https://github.com/leptris/leptris-rs/pull/142)) by @[object]
- Release v1.10.13 ([#140](https://github.com/leptris/leptris-rs/pull/140)) by @[object]
- Release v1.10.12 ([#138](https://github.com/leptris/leptris-rs/pull/138)) by @[object]
- Release v1.10.11 ([#136](https://github.com/leptris/leptris-rs/pull/136)) by @[object]
- Release v1.10.10 by @[object]
- Release v1.10.9 by @[object]
- Release v1.10.8 by @[object]
- Release v1.10.7 by @[object]
- Release v1.10.6 by @[object]
- Normalize source paths in vendored build filters for Windows ([#124](https://github.com/leptris/leptris-rs/pull/124)) by @[object]
- Release v1.10.5 by @[object]
- Release v1.10.4 by @[object]
- Correct the release version to 1.10.3 (patch-only) by @[object]
- Release v1.11.0 by @[object]
- Release v1.10.2 by @[object]
- Restore the 1.10.x line — version 1.10.1 + patch-only guard by @[object]

## [1.6.2] - 2026-11-02

### Added

- Tier-2 faces — namespaces, attribute snapshot, capabilities, schema-set VFS, HTML

### Fixed

- Honor the error-carrying-handle contract on xsd compile faces by @[object]

### Other

- Cover the tier-2 faces in the node/browser suite by @[object]

### Other

- The XPath result kind enum is 0-based (fixes #19) by @[object]
- Export the XSD validate face (leptris-rs#15 item 4) by @[object]

### Added

- Node-handle walk/write faces + full XPath result shape ([#15](https://github.com/leptris/leptris-rs/pull/15)) by @[object]

### Other

- Cargo fmt by @[object]
- Record the wasm size budget in the release body via the API by @[object]

### Added

- Ns_prefix row fields for plan-path serialization by @[object]
- PLAN_KIND_WILDCARD = 7 by @[object]
- Bootstrap leptris-rs — standalone Rust binding repository by @[object]

### Fixed

- Grant id-token: write for crates.io trusted publishing by @[object]
- The Rust repo uses README.md by @[object]
- Point the readme manifest field at README.adoc by @[object]
- Descriptor_abi literals carry the ns_prefix field by @[object]

### Other

- Attach the wasm bundle + size budget to GitHub releases (leptris#1900 slice 3) by @[object]
- Browser leg — shared test bodies, node + headless-chrome runners by @[object]
- Single-allocator fix — C malloc routes through std::alloc by @[object]
- XSD validate face + test — known-issue on the wasm-pack runner by @[object]
- Rustfmt by @[object]
- Wasm([#1900](https://github.com/leptris/leptris-rs/pull/1900)) slice 2: wasm-bindgen face — engine compiled into the crate by @[object]
- Slice-1 probe kit — engine runs on wasm32-unknown-unknown ([#1900](https://github.com/leptris/leptris-rs/pull/1900)) by @[object]
- Safe descriptor builder + walk lane (leptris-ruby#294) by @[object]
- Convert the readme to Markdown by @[object]
- Release-plz publish pipeline with crates.io trusted publishing by @[object]
- Trusted-publishing workflow for crates.io by @[object]
