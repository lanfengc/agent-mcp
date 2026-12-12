#!/usr/bin/env bash
set -euo pipefail

cd "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
    cat <<'EOF'
Usage: scripts/verify.sh [mode]

Modes:
  quick        fmt, source rules, architecture, clippy and library tests (default)
  full         quick, then every test target for the host packages
  test NAME    one test by name across the host packages
  Also accepted with a leading `--`: --quick, --full, --test NAME.
  gates        source, architecture and workflow checks

The package set covers every crate in the Windows workspace.
EOF
}

resolve_python() {
    local candidate
    for candidate in python3 python py; do
        if command -v "$candidate" >/dev/null 2>&1 &&
            "$candidate" -I -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 8) else 1)' \
                >/dev/null 2>&1; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    printf 'verify: no working Python 3.8+ interpreter on PATH (tried python3, python, py)\n' >&2
    return 1
}

HOST_PACKAGES=(-p agent-desktop-core -p agent-desktop-windows -p agent-desktop -p agent-desktop-ffi)

run() {
    printf '\n▶ %s\n' "$1"
    shift
    "$@"
}

VERIFY_LOG_DIR=""
cleanup_verify_logs() {
    if [ -n "${VERIFY_LOG_DIR:-}" ]; then
        rm -rf "$VERIFY_LOG_DIR"
        VERIFY_LOG_DIR=""
    fi
}
trap cleanup_verify_logs EXIT

run_parallel_gates() {
    local python log_dir failed i pid status
    python="$1"
    log_dir="$(mktemp -d "${TMPDIR:-/tmp}/agent-desktop-verify.XXXXXX")"
    VERIFY_LOG_DIR="$log_dir"

    local -a labels=(
        "Rust source rules"
        "Architecture boundaries"
        "No delivery-plan references in source"
        "No application names in runtime source"
        "CI workflow and cache hygiene"
    )
    local -a pids=()

    "$python" -I scripts/check_rust_source.py > "$log_dir/0.log" 2>&1 &
    pids+=("$!")
    "$python" -I scripts/check_architecture.py "$PWD" > "$log_dir/1.log" 2>&1 &
    pids+=("$!")
    bash scripts/check-no-phase-references.sh > "$log_dir/2.log" 2>&1 &
    pids+=("$!")
    scripts/check-no-app-names.sh > "$log_dir/3.log" 2>&1 &
    pids+=("$!")
    "$python" -I scripts/check_ci_hygiene.py > "$log_dir/4.log" 2>&1 &
    pids+=("$!")

    failed=0
    i=0
    while [ "$i" -lt "${#labels[@]}" ]; do
        pid="${pids[$i]}"
        set +e
        wait "$pid"
        status=$?
        set -e
        printf '\n▶ %s\n' "${labels[$i]}"
        if [ -s "$log_dir/$i.log" ]; then
            cat "$log_dir/$i.log"
        fi
        if [ "$status" -ne 0 ]; then
            failed=1
        fi
        i=$((i + 1))
    done

    cleanup_verify_logs
    [ "$failed" -eq 0 ]
}

quick() {
    local python
    python="$(resolve_python)"
    run_parallel_gates "$python"
    run "cargo fmt --all -- --check" cargo fmt --all -- --check
    run "cargo clippy ${HOST_PACKAGES[*]} --all-targets" cargo clippy --locked "${HOST_PACKAGES[@]}" --all-targets -- -D warnings
    run "cargo test --lib" scripts/cargo-test-isolated-home.sh test --locked "${HOST_PACKAGES[@]}" --lib
}

mode="${1:-quick}"
case "$mode" in
    quick | --quick)
        quick
        ;;
    full | --full)
        quick
        run "every host test target" scripts/cargo-test-isolated-home.sh test --locked "${HOST_PACKAGES[@]}"
        ;;
    test | --test)
        if [ "$#" -lt 2 ]; then
            usage >&2
            exit 2
        fi
        shift
        run "cargo test $*" scripts/cargo-test-isolated-home.sh test --locked "${HOST_PACKAGES[@]}" "$@"
        ;;
    gates | --gates)
        run_parallel_gates "$(resolve_python)"
        ;;
    -h | --help | help)
        usage
        exit 0
        ;;
    *)
        usage >&2
        exit 2
        ;;
esac

printf '\n✓ verify: %s passed\n' "$mode"
