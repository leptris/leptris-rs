#!/usr/bin/env bash
# scripts/build_engine.sh — build the checked-out libleptris engine as a
# shared library for the shared rust CI (leptris/.github issue #2,
# docs/runtime-native-release.md §3.2).
#
# The shared rust-crate-ci workflow checks the engine out at the SSOT
# engine tag (leptris-runtime.toml engine_version) into ENGINE_SRC and
# runs this script; the path it prints on its LAST stdout line is
# exported as LEPTRIS_LIB_PATH for cargo build/test/clippy, which
# build.rs links against.
#
# UTF8PROC/ICONV are OFF: the crate's tests then run against the same
# no-external-deps engine the `vendored` feature compiles (the shared
# CI installs no utf8proc/libicu, and the vendored TUs use the same
# defines).
set -euo pipefail

ENGINE_SRC="${ENGINE_SRC:-engine}"
BUILD_DIR="${ENGINE_BUILD_DIR:-$ENGINE_SRC/build-shared}"

if [ ! -f "$ENGINE_SRC/CMakeLists.txt" ]; then
  echo "build_engine.sh: no CMakeLists.txt under ENGINE_SRC=$ENGINE_SRC" >&2
  exit 1
fi

# cmake's logs go to stderr: stdout carries ONLY the library path, so
# the caller's `| tail -n 1` always reads the path.
cmake -S "$ENGINE_SRC" -B "$BUILD_DIR" \
  -DCMAKE_BUILD_TYPE=Release \
  -DLEPTRIS_BUILD_SHARED=ON -DLEPTRIS_BUILD_STATIC=OFF \
  -DBUILD_TESTING=OFF -DLEPTRIS_BUILD_CLI=OFF \
  -DLEPTRIS_BUILD_BENCHMARKS=OFF \
  -DLEPTRIS_ENABLE_UTF8PROC=OFF -DLEPTRIS_ENABLE_ICONV=OFF >&2
cmake --build "$BUILD_DIR" --config Release >&2

LIB=$(find "$BUILD_DIR" \( -type f -o -type l \) 2>/dev/null \
  | grep -iE '(^|/)(lib)?leptris\.(dylib|so)$' | head -1 || true)
if [ -z "$LIB" ]; then
  echo "build_engine.sh: libleptris shared library not found under $BUILD_DIR" >&2
  exit 1
fi

# Absolute path — build.rs resolves relative paths against the crate
# directory, and the workflow runs from the repo root.
echo "$(cd "$(dirname "$LIB")" && pwd)/$(basename "$LIB")"
