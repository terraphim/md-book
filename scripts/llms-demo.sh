#!/usr/bin/env bash
# Generate and check the Markdown versions and llms.txt of the built demo book
# (KTC-146). Every workflow that deploys the demo runs this first; the unit
# tests run with `cargo test --lib`.
# Usage: bash scripts/llms-demo.sh [built-site-dir]
set -euo pipefail
site=${1:-dist}
manifest=$(dirname "$0")/../Cargo.toml
# md-book.pages.dev is the canonical address of the demo.
base=https://md-book.pages.dev
# The same profile and features as the workflows' release build, so this reuses it.
llms_md() {
  cargo run --quiet --release --all-features --manifest-path "$manifest" -- llms-md "$@"
}
llms_md build "$site" --base-url "$base" \
  --title "md-book demo" --summary "Demo book used to test and validate md-book output."
llms_md check "$site" --base-url "$base"
