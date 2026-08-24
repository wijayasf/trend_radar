# Latest Handoff

Date: 2026-08-24
Session: 060-imp-08-momentum-wow-velocity
Agent: Codex

## Current State

PR #5 is merged on `main` at `bd9003f`. The fresh `feature/imp-08-momentum-wow-velocity` branch contains the completed IMP-08 prototype based on that merge. The implementation remains additive and review-only; it does not alter IMP-07 scoring, identity semantics, collectors, weekly metric sources, or report export behavior.

## Key Changes

- Added versioned `entity_momentum_metrics` persistence with transactional, idempotent rebuilds.
- Added `aggregate_entity_momentum_metrics()` over consecutive trusted cross-source score weeks.
- Added conservative `new_signal`, `rising`, `stable`, and `cooling` labels plus non-persisted `needs_review` diagnostics.
- Kept Indonesia and Global movement separate.
- Added a read-only Momentum / WoW Preview with factor-backed explanations.
- Added deterministic threshold, regional, sparse-baseline, non-consecutive-week, idempotency, source-table preservation, diagnostic, and rollback tests.

## Validation Snapshot

- Targeted momentum tests passed: 8 passed, 0 failed.
- Frontend build, Rust format, and locked check passed.
- Parallel and serial suites each passed: 99 passed, 0 failed, 1 intentionally ignored live Threads test.
- Seven pre-existing dead-code warnings remain unchanged.
- No live Threads, Apify, or ExplainX call ran.
- Test databases use unique scoped temp paths without process-global `DATABASE_PATH` mutation.

## Pending

- Human review of the draft IMP-08 PR and CI checks after push.
- Validate the read-only preview against representative multi-week local fixtures.
- Do not begin Programming Fit or revise momentum thresholds until IMP-08 is reviewed.

## Risk Note

The prototype thresholds are versioned but not calibrated against production history. Missing current rows can reflect incomplete collection rather than genuine cooling because collection coverage is not yet part of the momentum contract. Non-consecutive prior weeks are intentionally not compared.

## Token Usage

- Start: Unknown
- Used: Estimated
- Remaining: Unknown
- Source: Codex runtime token accounting unavailable
- Accuracy: Low
