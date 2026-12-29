//! Regression guard for leptris-rs#164: the vendored engine's
//! `common/port.h` must shim `strndup` on mingw, not only on MSVC.
//!
//! The `x86_64-pc-windows-gnu` vendored build (rake-compiler-dock,
//! xpack gcc 12.4.0) links against a mingw-w64 runtime that does not
//! export `strndup`; with the shim gated on `_MSC_VER` alone, the
//! engine's `xsd/compile.c` call fell through to an undefined
//! `strndup` at link time. The cargo test matrix runs on macOS/Linux
//! and cannot link that target, so pin the guard's presence here.
//! The upstream fix lives in leptris/leptris `common/port.h`; a
//! re-vendor that predates it trips this test.

#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;

#[test]
fn vendored_port_h_shims_strndup_for_mingw() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vendor/libleptris/src/leptris/common/port.h");
    let text = std::fs::read_to_string(&path).expect("read vendored port.h");

    // The shim block: the guard must name both `_MSC_VER` and
    // `__MINGW32__`, and introduce the `leptris_strndup` helper plus
    // the `strndup` mapping before its closing `#endif`.
    let guard = text
        .lines()
        .find(|l| {
            let l = l.trim();
            l.starts_with("#if") && l.contains("_MSC_VER") && l.contains("__MINGW32__")
        })
        .unwrap_or_else(|| {
            panic!(
                "vendor port.h has no `_MSC_VER || __MINGW32__` guard (#164): {}",
                path.display()
            )
        });
    let start = text.find(guard).expect("guard line is in text");
    let after = &text[start..];
    let end = after.find("\n#endif").unwrap_or(after.len());
    let block = &after[..end];
    assert!(
        block.contains("leptris_strndup"),
        "the mingw guard block must define the leptris_strndup shim (#164)"
    );
    assert!(
        block.contains("define strndup"),
        "the mingw guard block must map strndup onto the shim (#164)"
    );
}
