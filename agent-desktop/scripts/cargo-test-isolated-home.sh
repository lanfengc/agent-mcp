#!/usr/bin/env bash
set -euo pipefail

original_home="${HOME:?HOME is required}"
cargo_home="${CARGO_HOME:-$original_home/.cargo}"
rustup_home="${RUSTUP_HOME:-$original_home/.rustup}"
test_home="$(mktemp -d "${TMPDIR:-/tmp}/agent-desktop-test-home.XXXXXX")"

cleanup() {
    rm -rf -- "$test_home"
}
trap cleanup EXIT

test_userprofile="$test_home"
case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) test_userprofile="$(cygpath -w "$test_home")" ;;
esac

HOME="$test_home" USERPROFILE="$test_userprofile" CARGO_HOME="$cargo_home" RUSTUP_HOME="$rustup_home" cargo "$@"
