# leptris-rs

Rust bindings for [libleptris](https://github.com/leptris/leptris), the
pure C99 XML 1.0 / XPath 1.0 / XSLT / XQuery engine with zero required
runtime dependencies.

This repository owns the publishable `leptris` crate (and its companion
`leptris-descriptor` crate). It is the standalone binding repository for
the engine — the same model as the
[leptris-ruby](https://github.com/leptris/leptris-ruby) and
[leptris-py](https://github.com/leptris/leptris-py) bindings: one engine,
many binding repositories, each with its own CI and releases.

## Workspace layout

| Crate | Purpose |
|---|---|
| `leptris` | Safe wrapper over the engine's public C API: documents (XML parse, plus the HTML faces — `Document::parse_html` for the WHATWG engine and `Document::parse_html4` for the libxml2/Nokogiri compatibility lane), elements, XPath/XQuery evaluation, serialization. `build.rs` links the engine through the `LEPTRIS_LIB_PATH` environment variable. |
| `leptris-descriptor` | `no_std` `#[repr(C)]` mirror of the engine's `src/include/leptris/descriptor.h` ABI descriptors. With the `link` feature it calls the engine directly and checks its layouts against the engine's own introspection. |

## Mapping to the C engine

The crate is a binding, not a reimplementation. Rust types map onto the
engine's opaque handles (`LeptrisDocument`, `LeptrisElement`, ...) and
every operation is a thin safe wrapper over the corresponding `leptris_*`
C function. Memory ownership follows the engine contract: strings
returned from a document are document-owned and live until
`leptris_document_free`; the wrappers encode that lifetime in Rust
types.

## Build and link contract

The crate never reimplements XML; it builds or links the C engine. Three
modes, in resolution order:

### 1. Vendored build (recommended for downstream crates)

```toml
[dependencies]
leptris = { version = "1.10", features = ["vendored"] }
```

With the `vendored` feature the crate compiles the engine sources bundled
in `vendor/libleptris` (pinned to engine **v1.10.6** —
`vendor/libleptris/ENGINE_VERSION`) into a static library via `cc`. No
system `libleptris` install is needed on any supported native target
(Linux, macOS, Windows). `LEPTRIS_SRC_PATH` may point at an unpacked
engine source tree to build a different engine revision instead.

Vendored build characteristics (the engine's default CMake source set):

- **87 TUs** — the same source list as the engine's default CMake build.
- Encoding conversion (iconv), utf8proc, and the DUCET/UCA collation
  table are **not** built: UTF-8/UTF-16 only, codepoint and
  `html-ascii-case-insensitive` collations apply (UCA URIs are rejected
  as unknown, exactly like the engine's no-utf8proc build).
- SIMD text scanning is included: NEON on aarch64; AVX2 on x86_64 when
  the compiler accepts `-mavx2` (runtime-dispatched by the engine — the
  baseline objects stay scalar-free of AVX2 instructions).
- `leptris_version()` reports the bundled engine version.

### 2. Prebuilt shared library

`LEPTRIS_LIB_PATH` — full path to the shared library file, or a
directory containing it. CI uses this after building the C library from
source:

```sh
cmake -B build-shared -S /path/to/leptris \
  -DCMAKE_BUILD_TYPE=Release \
  -DLEPTRIS_BUILD_SHARED=ON
cmake --build build-shared -j4
LEPTRIS_LIB_PATH=build-shared/src cargo test
```

> **Warning:** the CMake option is `LEPTRIS_BUILD_SHARED`, *not*
> `BUILD_SHARED`.

On macOS you may also need `DYLD_LIBRARY_PATH` pointing at the same
directory when running the test binaries.

On Windows (MSVC) no runtime search-path flag is emitted — `-Wl,-rpath`
is GNU-ld syntax that `link.exe` rejects. Place `libleptris.dll`
beside the executable or add the engine build directory to `PATH`;
the build script records the directory in the crate's
`LEPTRIS_LIB_DIR` environment variable either way.

### 3. System linker fallback

Plain `-lleptris` (the platform linker's search path, e.g. a distro
package or an installed `libleptris`).

### wasm32-unknown-unknown

```toml
leptris = { version = "1.10", features = ["wasm"] }
```

The `wasm` feature compiles the engine into the crate with the
freestanding libc shim in `wasm/shim/`. It uses `LEPTRIS_SRC_PATH` when
set, else the bundled `vendor/libleptris` tree — no source checkout is
required for a downstream wasm build.

## Native XML parsing and construction

`Document::parse_with_limits` accepts the usual `ParseOptions` and two
byte limits. A zero input limit allows any input length. A zero expansion
limit keeps the engine's default budget. The engine charges each general
entity reference against the budget along with its expanded bytes.

```rust
use leptris::{parse_flags, Document, ParseLimits, ParseOptions};

let options = ParseOptions {
    max_depth: 64,
    flags: parse_flags::REJECT_DOCTYPE,
    ..Default::default()
};
let limits = ParseLimits { max_input_bytes: 1_000_000, ..Default::default() };
let doc = Document::parse_with_limits(b"<r>ok</r>", &options, &limits).unwrap();
assert_eq!(doc.root().unwrap().text(), Some("ok"));
```

`REJECT_DOCTYPE` stops parsing before the internal subset is processed.
To allow DTDs with bounded expansion, omit that flag and set
`ParseLimits::max_entity_expansion`. Combining a custom budget with
`ALLOW_HUGE_EXPANSION` returns `Error::InvalidArg`. Both DOCTYPE rejection
and custom budgets require libleptris 1.10.6 or newer. To preserve named
references in content, use `KEEP_ENTITY_REFS` and read their names with
`Node::entity_ref_name`.

`STRICT_WF` turns on the engine's strict XML 1.0/1.1 + Namespaces
well-formedness validation (leptris#2607): unbound element/attribute
prefixes, reserved `xml`/`xmlns` declarations, duplicate expanded-name
attributes, invalid QName lexemes and illegal XML 1.0/1.1 characters
fail with `Error::Parse` (message + position via `last_parse_error`);
XML 1.1 prefix undeclaration (`xmlns:p=""`) is accepted. It requires
libleptris 1.10.33 or newer — older engines ignore the flag bit.

Build an XML document with `Document::new`. Append mixed children in wire
order. A default namespace applies to unprefixed elements, and
`set_namespace` selects a declared prefix by URI.

```rust
use leptris::Document;

let doc = Document::new().unwrap();
doc.set_root(doc.create_element("r").unwrap()).unwrap();
doc.add_comment_before_root("source").unwrap();
let root = doc.root().unwrap();
root.add_namespace_definition(None, "urn:example").unwrap();
root.add_child(doc.create_text("a & b").unwrap()).unwrap();
root.add_child(doc.create_cdata("<x>").unwrap()).unwrap();
root.add_child(doc.create_pi("show", "yes").unwrap()).unwrap();
assert_eq!(doc.serialize().unwrap(),
    r#"<!--source--><r xmlns="urn:example">a &amp; b<![CDATA[<x>]]><?show yes?></r>"#);
```

## Incremental SAX parsing

`sax::parse` runs the one-shot engine entry (`leptris_sax_parse`) over a
contiguous `&[u8]`. For streaming input, `sax::SaxParser` wraps the
engine's chunk-feed state machine (`leptris_sax_parser_create` /
`_feed` / `_free`, #218): feed arbitrary chunks, then finish with the
final chunk or `finish()`. Events fire as soon as the bytes that
complete them arrive; tokens split across chunk boundaries (names,
attribute values, references, comments, CDATA, PIs, DOCTYPE and
multi-byte UTF-8 sequences in text) are carried until complete.

```rust
use leptris::sax::{Handler, SaxParser};
use std::cell::RefCell;
use std::rc::Rc;

let text = Rc::new(RefCell::new(String::new()));
let t = Rc::clone(&text);
let mut parser = SaxParser::new(Handler {
    characters: Some(Box::new(move |chunk| t.borrow_mut().push_str(chunk))),
    ..Default::default()
}).unwrap();

parser.feed(b"<root><it").unwrap();
parser.feed(b"em>caf\xC3").unwrap();   // split inside a UTF-8 sequence
parser.feed(b"\xA9</item></root>").unwrap();
parser.finish().unwrap();
assert_eq!(*text.borrow(), "café");
```

`feed_final(&[u8])` feeds the last chunk with the final flag directly;
`feed_reader(reader, chunk_size)` drives the parser from any
`std::io::Read` in bounded chunks. Dropping an unfinished parser
cancels the parse. `characters` events may be split at chunk
boundaries (the engine SAX contract): concatenate them per element.
Namespace declarations arrive via `start_prefix_mapping` /
`end_prefix_mapping` around `start_element` / `end_element`; names are
delivered as QNames as written.

Malformed input and handler-callback panics both return
`Err(Error::Parse)`; a panic never unwinds across the C boundary,
subsequent callbacks are suppressed, and `sax::last_error()` exposes
the engine diagnostic (`message`, `line`, `column`) or the panic
payload. Tests in `tests/sax_feed.rs` pin event parity with one-shot
`sax::parse` at every byte split and at 1–7-byte chunk sizes.

## Serialization options

`Document::serialize` uses the engine defaults. `serialize_with_options`
covers indent / declaration / `expand_empty`; the full
`SerializeOptions` struct adds the HTML-method knobs
(`LeptrisSerializeExtOptions.html_method` / `indent_html`):

```rust
use leptris::{serialize_with, Document, HtmlMethod, SerializeOptions};

let doc = Document::parse(b"<html><body><div><p>x</p></div></body></html>").unwrap();
let out = serialize_with(&doc, &SerializeOptions {
    indent: 2,
    html_method: HtmlMethod::Html,
    indent_html: true,
    ..SerializeOptions::default()
}).unwrap();
```

`HtmlMethod::DocumentDefault` (0) keeps the document's method (HTML for
`parse_html`/`parse_html4` documents, XML otherwise); `HtmlMethod::Html`
(1) forces the HTML method; `HtmlMethod::Xml` (-1) forces XML.
`indent_html` nests the HTML-method layout with the indent machinery
(libxml2 `format=1` shape); it is meaningful only with
`html_method = HtmlMethod::Html` and `indent > 0`.

For HTML output on any document, `serialize_html` is the direct safe
wrapper over the engine's `leptris_document_serialize_html` entrypoint
(void elements unclosed, raw `script`/`style`, no XML declaration):

```rust
use leptris::{serialize_html, serialize_html_with_options, Document, SerializeOptions};

let doc = Document::parse(b"<html><body><br/><p>x</p></body></html>").unwrap();
let html = serialize_html(&doc, 2, false, true).unwrap(); // indent, xml_declaration, expand_empty
assert!(html.contains("<br>"));

let nested = serialize_html_with_options(&doc, &SerializeOptions {
    indent: 2,
    indent_html: true,
    ..SerializeOptions::default()
}).unwrap();
assert_eq!(doc.serialize_html().unwrap(), serialize_html(&doc, 0, false, false).unwrap());
```

`serialize_html_with_options` forces `html_method = HtmlMethod::Html`
and honors the full `SerializeOptions` surface (`indent`,
`xml_declaration`, `expand_empty`, `indent_html`); `Document::serialize_html`
is the compact-default convenience. Parity with the engine's C
`leptris_document_serialize_html` is pinned by
`tests/serialize_options.rs`.

## Validation, transform, diff and descriptor faces

Besides parsing and XPath, the crate wraps the engine's validation,
transform, diff and descriptor faces with the same shape — an owned
handle freed on drop, `Result<_, Error>` on every fallible call
(`#151`):

```rust
use leptris::{xsd, schematron, xslt, xslt30, xquery, diff, plan, Document};

// XSD: compile once, validate many. An empty Vec = valid.
let schema = xsd::Schema::compile(xsd_text).unwrap();
let violations = schema.validate(&doc).unwrap();       // Vec<xsd::Violation>

// Schematron: the SVRL report comes back as a queryable Document.
let sch = schematron::Schema::compile(sch_text, Some("quick")).unwrap();
let svrl = sch.validate(&doc).unwrap();                  // Document
assert!(!sch.is_valid(&doc));

// XSLT 1.0 and 3.0 share one compiled face; the processor reads the
// stylesheet's version attribute.
let style = xslt::Stylesheet::compile(xsl_text).unwrap();
let result = style.apply(&doc).unwrap();                 // Document
let text = style.apply_string(&doc).unwrap();            // String
let s30 = xslt30::Stylesheet::compile(xsl30_text).unwrap();

// XQuery: a compiled query, or the one-shot eval.
let hits = xquery::eval(&doc, "for $i in //item where $i/@qty > 3 return $i/name").unwrap();
let query = xquery::Query::compile("count(//item)").unwrap();

// Tree diff: an ordered edit script between two documents.
let d = diff::open(&before, &after, diff::Options::default()).unwrap();
for op in d.ops() { /* DiffOpKind + path + before/after payloads */ }

// Descriptor plan: build a plan tree, materialize a subtree in one call.
let descriptor = plan::Descriptor::build(
    plan::NodeSpec::new("catalog").attr("version", 1).nested("item", item_spec),
).unwrap();
let walk = descriptor.walk(&doc).unwrap();
let version = walk.attribute("version");                 // Option<&str>
```

`xsd::Violation` carries the engine's structured record (`kind`,
`component`, `line`, `column`, `message`); `plan::Walk`/`plan::Value`
read the materialized tree (`kind`, `name`, `type_tag`, `string`,
`attribute`, nested `at(i)`). The `#[repr(C)]` plan records this crate
packs are gated the same way as the descriptor crate's mirror (below).
`tests/validation_faces.rs`, `tests/transform_faces.rs` and
`tests/diff_plan_faces.rs` pin each face against the engine.

## The descriptor layout gate

For a plan built with `leptris_descriptor::safe::NodeSpec`, call
`element.walk_descriptor(&descriptor)` on a subtree or on `doc.root()`
for a whole-document walk. The element borrows its document, and the
binding keeps both native handles private. The returned walk owns its
data and can outlive the document.

`leptris-descriptor` mirrors the `#[repr(C)]` layout of the engine's
descriptor structs. The test suite gates that mirror against the engine
itself: `tests/descriptor_abi.rs` and `descriptor/tests/layout.rs`
compare `core::mem::size_of` on the Rust side with the engine's
`leptris_plan_*_struct_size` introspection functions. If the engine
changes a descriptor layout, these tests fail until the mirror is
updated — the ABI never drifts silently.

## Relationship to bindings/rust in the engine repository

The engine repository keeps an in-tree Rust harness at `bindings/rust/`
for engine-side development. THIS repository (`leptris-rs`) owns the
crate going forward: publishable releases, binding-level issues, and
binding CI. Engine changes that affect the ABI surface are validated
here against real engine builds from `main`.

## CI

`.github/workflows/ci.yml` is a thin caller of the shared org
`rust-crate-ci.yml` workflow, driven by `leptris-runtime.toml` (the
runtime SSOT). Its system-engine lane checks out the engine at the SSOT
tag (`engine_version`), builds the shared library through
`scripts/build_engine.sh` (UTF8PROC/ICONV off, matching the vendored
snapshot), then runs `cargo build --workspace`, `cargo test --workspace`,
`cargo fmt --all --check` and `cargo clippy --workspace --all-targets --
-D warnings` with `LEPTRIS_LIB_PATH` pointing at that build, on the
Ubuntu and macOS matrix. The vendored-snapshot lane runs on both OSes
and the MSRV lane on the SSOT `msrv`. The two wasm32 lanes live in
`.github/workflows/wasm.yml`.

## License

Same license as the engine — see the LICENSE file.

## Engine rides

The crate links libleptris at build time; CI checks out the engine at
the SSOT tag (`leptris-runtime.toml` `engine_version`). The 1.6.3 ride carries libleptris 1.9.403:
the leptris#1936 regex-family close (104 engine-wrong W3C XSD
suite rows resolved to zero) and the leptris-rs#25-29 wave —
empty content satisfies a fixed value (the v1.9.402 regression),
nilled elements skip the content model, temporal enumeration
compares by instant, `-0` is a valid nonNegativeInteger lexical,
and whiteSpace=collapse covers every non-string builtin.

## Security, support and compliance

- [SECURITY.md](SECURITY.md) — how to report a vulnerability (GitHub
  private vulnerability reporting), the CRA-aligned response targets
  (24 h acknowledgement / 72 h triage / 1 month fix for severe or
  memory-safety reports) and the supported-version policy.
- [SUPPORT.md](SUPPORT.md) — support window (at least 5 years per
  release line), patch-only cadence, engine rides and the end-of-life
  policy.
- **SBOM**: every release attaches a CycloneDX 1.5 `sbom.cdx.json` (the
  `leptris` + `leptris-descriptor` crates plus the pinned engine
  version), generated deterministically and offline by
  `.github/scripts/sbom.py` via `.github/workflows/sbom.yml`.
- Engine policy: [SECURITY.md](https://github.com/leptris/leptris/blob/main/SECURITY.md),
  [MEMORY-SAFETY.md](https://github.com/leptris/leptris/blob/main/docs/MEMORY-SAFETY.md)
  and [REPRODUCIBLE-BUILDS.md](https://github.com/leptris/leptris/blob/main/docs/REPRODUCIBLE-BUILDS.md)
  in the engine repository.
