//! Link against libleptris — or compile the bundled engine sources.
//!
//! Resolution order (native targets):
//!   1. `vendored` feature — compile the engine sources in the bundled
//!      `vendor/libleptris` tree (or `LEPTRIS_SRC_PATH` when set) into
//!      a static library. No system library install required.
//!   2. `LEPTRIS_LIB_PATH` — full path to the shared library file, or a
//!      directory containing it. CI sets this after building the C
//!      library from source.
//!   3. Fallback: system linker search (`-lleptris`).
//!
//! wasm32-unknown-unknown with the `wasm` feature compiles the engine +
//! the freestanding libc shim from source (the bundled tree, or
//! `LEPTRIS_SRC_PATH` when set).

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    // The lib path changes the emitted link directives; without
    // this the build script output is cached across LEPTRIS_LIB_PATH
    // changes and tests link a stale library.
    println!("cargo:rerun-if-env-changed=LEPTRIS_LIB_PATH");
    println!("cargo:rerun-if-env-changed=LEPTRIS_SRC_PATH");
    // #1900: the wasm feature compiles the engine INTO the crate for
    // wasm32-unknown-unknown (freestanding; wasm/shim/ is the libc).
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    if target_arch == "wasm32" && env::var("CARGO_FEATURE_WASM").is_ok() {
        build_wasm();
        return;
    }
    // The vendored feature compiles the bundled engine sources into a
    // static library so downstream crates need no system libleptris.
    if env::var("CARGO_FEATURE_VENDORED").is_ok() {
        build_vendored();
        return;
    }
    // Windows: the DLL is libleptris.dll, so the import library is
    // libleptris.lib — link.exe resolves `-l <name>` as <name>.lib.
    // (TODO.concurrency/05 renamed the DLL from leptris.dll.)
    let name = if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        "libleptris"
    } else {
        "leptris"
    };
    if let Ok(path) = env::var("LEPTRIS_LIB_PATH") {
        // Tolerate repo-relative paths: cargo runs build.rs from the
        // crate directory, so a path like `build-shared/src` (natural
        // when set from the repository root) would not resolve.
        let mut p = PathBuf::from(&path);
        if !p.exists() {
            if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
                let repo_relative = Path::new(&manifest).parent().map(|root| root.join(&p));
                if let Some(cand) = repo_relative {
                    if cand.exists() {
                        p = cand;
                    }
                }
            }
        }
        let dir: PathBuf = if p.is_file() {
            p.parent().unwrap().to_path_buf()
        } else {
            p.clone()
        };
        // Absolute for -rpath: a relative rpath resolves against the
        // test binary's directory, not the crate.
        let dir = dir.canonicalize().unwrap_or(dir);
        let found = if p.is_file() { Some(p) } else { find_lib(&p) };
        assert!(
            found.is_some(),
            "LEPTRIS_LIB_PATH set but no libleptris shared library found under {path}"
        );
        println!("cargo:rustc-link-search=native={}", dir.display());
        println!("cargo:rustc-link-lib=dylib={name}");
        // Let test binaries find the dylib at run time without
        // requiring DYLD_LIBRARY_PATH.
        // #88: `-Wl,-rpath` is GNU-ld wrapper syntax. MSVC's link.exe
        // rejects it outright, which broke every LEPTRIS_LIB_PATH
        // build on the windows-msvc toolchain. Guard on the target
        // env so msvc skips it (windows has no runtime search-path
        // flag — the loader finds libleptris.dll beside the exe or on
        // PATH; LEPTRIS_LIB_DIR below still records the directory for
        // consumers). CARGO_CFG_TARGET_ENV is "gnu"/"musl" on Linux
        // and "unix" on macOS, so every existing unix target keeps
        // the exact same directives.
        let is_msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
        if !is_msvc {
            println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
        }
        println!("cargo:rustc-env=LEPTRIS_LIB_DIR={}", dir.display());
        return;
    }
    println!("cargo:rustc-link-lib=dylib={name}");
}

fn find_lib(dir: &Path) -> Option<PathBuf> {
    let prefixes = ["lib", ""];
    let exts = ["dylib", "so", "dll"];
    for ext in exts {
        for prefix in prefixes {
            let cand = dir.join(format!("{prefix}leptris.{ext}"));
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    // Windows often drops the prefix.
    let _ = fs::metadata(dir);
    None
}

/// The bundled engine source tree (copied from the engine release named
/// in `vendor/libleptris/ENGINE_VERSION`). Layout matches the engine
/// repository: `src/include` + `src/leptris`.
fn vendored_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor/libleptris")
}

/// Engine source root: `LEPTRIS_SRC_PATH` when set, else the bundled
/// `vendor/libleptris` tree.
fn engine_source_root() -> PathBuf {
    match env::var("LEPTRIS_SRC_PATH") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => vendored_dir(),
    }
}

fn include_engine_dirs(build: &mut cc::Build, src_root: &Path) {
    build.include(src_root.join("src/include"));
    build.include(src_root.join("src"));
    for sub in [
        "leptris/dom",
        "leptris/parse",
        "leptris/serialize",
        "leptris/xpath",
        "leptris/encoding",
        "leptris/memory",
        "leptris/flat",
    ] {
        let dir = src_root.join("src").join(sub);
        if dir.is_dir() {
            build.include(dir);
        }
    }
}

/// Compile the engine sources into a static library (`vendored` feature).
///
/// The source set mirrors the engine's default CMake build (87 TUs):
/// encoding conversion (iconv), utf8proc, the DUCET collation table and
/// the arch-specific SIMD TUs are NOT built — scalar dispatch serves.
/// `xpath/collation.c` IS compiled: the XPath evaluator references its
/// URI parser / compare entry points unconditionally, and without
/// utf8proc it falls back to the codepoint /
/// html-ascii-case-insensitive collations (leptris#2705).
fn build_vendored() {
    let src_root = engine_source_root();
    let header = src_root.join("src/include/leptris.h");
    assert!(
        header.is_file(),
        "vendored engine source tree not found at {} (set LEPTRIS_SRC_PATH)",
        src_root.display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        src_root.join("ENGINE_VERSION").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        src_root.join("src/include").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        src_root.join("src/leptris").display()
    );

    let mut build = cc::Build::new();
    build.std("c99");
    build.opt_level(2);
    build.define("_POSIX_C_SOURCE", Some("200809L"));
    build.define("LEPTRIS_ENABLE_UTF8PROC", Some("0"));
    build.define("LEPTRIS_ENABLE_ICONV", Some("0"));
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        build.define("_CRT_NONSTDC_NO_DEPRECATE", None);
        build.define("_CRT_SECURE_NO_WARNINGS", None);
        build.define("_CRT_SECURE_NO_DEPRECATE", None);
    }
    // Version defines: read the bundled ENGINE_VERSION so
    // leptris_version() reports the vendored engine version. Without a
    // version file engine/core.c's own fallback applies.
    if let Ok(raw) = fs::read_to_string(src_root.join("ENGINE_VERSION")) {
        let version = raw.trim();
        let mut parts = version.split('.');
        if let (Some(major), Some(minor), Some(patch)) = (parts.next(), parts.next(), parts.next())
        {
            let quoted = format!("\"{}\"", version);
            build.define("LEPTRIS_VERSION", Some(quoted.as_str()));
            build.define("LEPTRIS_VERSION_MAJOR", Some(major));
            build.define("LEPTRIS_VERSION_MINOR", Some(minor));
            build.define("LEPTRIS_VERSION_PATCH", Some(patch));
        }
    }
    include_engine_dirs(&mut build, &src_root);

    let engine_src = src_root.join("src/leptris");
    let mut files: Vec<PathBuf> = Vec::new();
    collect_c(&engine_src, &mut files);
    files.retain(|f| {
        let p = f.to_string_lossy().replace('\\', "/");
        !(p.contains("encoding/encoding.c")
            || p.contains("encoding/encoders.c")
            || p.contains("unicode/unicode.c")
            || p.contains("simd_text_avx2.c")
            || p.contains("simd_text_neon.c"))
    });

    // Architecture SIMD TUs (mirrors the engine's CMake):
    //  - aarch64: NEON is baseline; simd_text.c requires the NEON symbols.
    //  - x86_64: compile simd_text_avx2.c with -mavx2 when the compiler
    //    supports it and define LEPTRIS_HAS_AVX2_BUILD; the engine's
    //    runtime dispatch picks it only on AVX2 CPUs (scalar otherwise).
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let mut avx2_tu: Option<PathBuf> = None;
    if target_arch == "aarch64" {
        let f = engine_src.join("common/simd_text_neon.c");
        if f.is_file() {
            build.file(&f);
            println!("cargo:rerun-if-changed={}", f.display());
        }
    } else if target_arch == "x86_64" && build.is_flag_supported("-mavx2").unwrap_or(false) {
        let f = engine_src.join("common/simd_text_avx2.c");
        if f.is_file() {
            avx2_tu = Some(f);
            build.define("LEPTRIS_HAS_AVX2_BUILD", Some("1"));
        }
    }

    for f in &files {
        build.file(f);
        println!("cargo:rerun-if-changed={}", f.display());
    }
    build.compile("leptris_vendored");

    if let Some(f) = avx2_tu {
        // The AVX2 TU needs its own -mavx2 flag; compiling it in a
        // separate static lib keeps AVX2 instructions out of the
        // baseline objects (runtime dispatch is availability-checked).
        let mut avx = cc::Build::new();
        avx.std("c99");
        avx.opt_level(2);
        avx.flag("-mavx2");
        avx.define("_POSIX_C_SOURCE", Some("200809L"));
        avx.define("LEPTRIS_ENABLE_UTF8PROC", Some("0"));
        avx.define("LEPTRIS_ENABLE_ICONV", Some("0"));
        avx.file(&f);
        println!("cargo:rerun-if-changed={}", f.display());
        include_engine_dirs(&mut avx, &src_root);
        avx.compile("leptris_vendored_avx2");
    }

    // libm is separate from libc on Linux/BSD/Android; folded on
    // macOS/iOS/Windows.
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" && target_os != "macos" && target_os != "ios" {
        println!("cargo:rustc-link-lib=m");
    }
}

/// #1900 slice 2: compile the engine + the freestanding libc shim
/// into the crate for wasm32-unknown-unknown.
fn build_wasm() {
    let src_root = engine_source_root();
    let header = src_root.join("src/include/leptris.h");
    assert!(
        header.is_file(),
        "engine source tree not found at {} — set LEPTRIS_SRC_PATH or use \
         the bundled vendor/libleptris tree",
        src_root.display()
    );
    println!("cargo:rerun-if-env-changed=LEPTRIS_SRC_PATH");
    println!("cargo:rerun-if-changed={}", shim_dir().display());

    let mut build = cc::Build::new();
    build.target("wasm32-unknown-unknown");
    // Host gcc cannot emit wasm; rustc's sysroot ships a clang that can.
    if env::var_os("CC_wasm32_unknown_unknown").is_none() {
        build.compiler("clang");
    }
    build.opt_level(2);
    build.define("LEPTRIS_ENABLE_UTF8PROC", Some("0"));
    build.define("LEPTRIS_ENABLE_ICONV", Some("0"));
    build.define("LEPTRIS_VERSION", Some("\"wasm-1.4.x\""));
    build.include(shim_dir());
    include_engine_dirs(&mut build, &src_root);
    // The same exclusions the probe validated: encoding conversion,
    // utf8proc, and the arch SIMD TUs (scalar dispatch serves).
    // The RNG subsystem stays out of the wasm face EXCEPT
    // rng_regex.c: engine #2184 ("the pattern-facet dash laws split
    // by dialect") wired the XSD pattern facets to its dialect entry
    // points (rng_regex_supported_dialect / rng_regex_matches_dialect),
    // so the blanket /rng/ exclusion broke the wasm link with
    // undefined symbols. The matcher is freestanding-safe — calloc/
    // free/ctype only, no utf8proc/iconv (the \p{} category escapes
    // fail loudly without utf8proc, identical to the native
    // no-utf8proc build) — and does not reference rng/parse.c,
    // rng/validate.c, or rng_public.c.
    let engine_src = src_root.join("src/leptris");
    let mut files: Vec<PathBuf> = Vec::new();
    collect_c(&engine_src, &mut files);
    files.retain(|f| {
        let p = f.to_string_lossy().replace('\\', "/");
        if p.contains("encoding/encoding.c")
            || p.contains("unicode/unicode.c")
            || p.contains("simd_text_avx2.c")
            || p.contains("simd_text_neon.c")
        {
            return false;
        }
        if p.contains("/rng/") {
            return p.contains("rng_regex.c");
        }
        true
    });
    for f in &files {
        build.file(f);
        println!("cargo:rerun-if-changed={}", f.display());
    }
    // The freestanding libc shim.
    build.file(shim_dir().join("shim.c"));
    build.compile("leptris_wasm");
}

fn shim_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("wasm/shim")
}

fn collect_c(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect_c(&p, out);
            } else if p.extension().and_then(|s| s.to_str()) == Some("c") {
                out.push(p);
            }
        }
    }
}
