#!/usr/bin/env bash
set -euo pipefail

cd "$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

for interpreter in python3 python py; do
    if command -v "$interpreter" >/dev/null 2>&1 &&
        "$interpreter" -I -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then
        exec "$interpreter" -I scripts/check_rust_source.py
    fi
done

printf 'no working Python 3.8+ interpreter on PATH (tried python3, python, py)\n' >&2
exit 1
