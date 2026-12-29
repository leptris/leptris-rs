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
    let lines: Vec<&str> = text.lines().collect();

    // The portable helper must exist.
    assert!(
        lines.iter().any(|l| l.contains("leptris_strndup(")),
        "vendor port.h must define the leptris_strndup helper (#164)"
    );

    // The `strndup` mapping must sit under a preprocessor guard that
    // includes mingw (`__MINGW32__`, or the wider `_WIN32` form the
    // upstream engine fix uses). An `_MSC_VER`-only guard leaves the
    // mingw cross build with an undefined strndup (#164).
    let map_idx = lines
        .iter()
        .position(|l| l.trim_start().starts_with('#') && l.contains("define strndup"))
        .unwrap_or_else(|| {
            panic!(
                "vendor port.h has no strndup mapping (#164): {}",
                path.display()
            )
        });
    let guard = lines[..map_idx]
        .iter()
        .rev()
        .find(|l| l.trim_start().starts_with("#if"))
        .unwrap_or_else(|| panic!("no #if guard before the strndup mapping (#164)"));
    assert!(
        guard.contains("__MINGW32__") || guard.contains("_WIN32"),
        "the strndup mapping guard must cover mingw, not just MSVC (#164): {guard}"
    );
}
