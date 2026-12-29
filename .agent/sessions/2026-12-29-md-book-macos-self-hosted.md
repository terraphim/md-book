# Session Start: macOS CI on the self-hosted runner

**Date**: 2026-12-29
**UTC Start**: 11:24 UTC
**Change Slug**: md-book-macos-self-hosted
**Branch**: ci/md-book-macos-self-hosted
**Scope**: Move the macOS test jobs in `.github/workflows/ci.yml` to the self-hosted runner `md-book-macos-1`
**Linked Issue**: none

## Repository Context
- Base: origin/main at 60c74da
- Working tree: clean apart from untracked `.cachebro/` (left alone)

## Inbox and Last Handoff
- `gtr` not used: no Gitea token in the environment, and this GitHub change must not read secrets

## Build Tooling
- Not diagnosed: workflow-only change, nothing is compiled locally

## Planned Artefact Chain
- Verification: the pull request's own CI run
- Handover: `.agent/handoffs/2026-12-29-md-book-macos-self-hosted.md`

## Subtasks
1. [S] Route trusted macOS jobs to the self-hosted runner
2. [M] Keep the job's setup from changing the host
3. [S] Open the pull request and check the macOS jobs
