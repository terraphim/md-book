# Handover: macOS CI on the self-hosted runner

**Date**: 2026-12-29
**UTC Time**: 11:42 UTC
**Change Slug**: md-book-macos-self-hosted
**Branch**: ci/md-book-macos-self-hosted
**Session File**: `.agent/sessions/2026-12-29-md-book-macos-self-hosted.md`

## Progress Summary
- Trusted macOS test jobs now run on `md-book-macos-1`; PR https://github.com/terraphim/md-book/pull/33 is open and not merged.

## Artefact Index
- Workflow: `.github/workflows/ci.yml` (`test` job only)
- Verification: CI run 52511364638 on commit f95c9d3; every job passed, coverage and docs skipped as expected

## Current State
- Known-good: macOS stable (rustc 1.100.1) and beta (rustc 1.102.0-beta.3) passed on the Mac
- Not exercised: the fork pull request and schedule paths that stay hosted

## Resume Procedure
1. `gh pr checks 33 -R terraphim/md-book`
2. `gh api repos/terraphim/md-book/actions/runners`

## Next Steps
1. Review and merge PR 33

## Open Questions and Risks
- Dependabot pull requests count as same-repository and so run on the Mac
- The Mac's stable toolchain is deliberately not updated by CI, so it can lag hosted stable

## Notes for the Next Session
- Cleanup: removed temporary files and job logs made by this session
- Skipped: `mbx gc`, `cargo clean` and blaze, because this session built nothing locally
- Kept: the `author` checkout (work awaiting review); untracked `.cachebro/` was left alone
- No worktrees or tmux sessions were created, so no disk space was reclaimed
