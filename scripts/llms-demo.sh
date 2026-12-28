#!/usr/bin/env bash
# Generate and check the Markdown versions and llms.txt of the built demo book
# (KTC-146). Every workflow that deploys the demo runs this first.
# Usage: bash scripts/llms-demo.sh [built-site-dir]
set -euo pipefail
site=${1:-dist}
scripts=$(dirname "$0")
# md-book.pages.dev is the canonical address of the demo.
base=https://md-book.pages.dev
python3 -B -m unittest discover -s "$scripts" -p 'test_llms_md.py'
python3 -B "$scripts/llms_md.py" build "$site" --base-url "$base" \
  --title "md-book demo" --summary "Demo book used to test and validate md-book output."
python3 -B "$scripts/llms_md.py" check "$site" --base-url "$base"
