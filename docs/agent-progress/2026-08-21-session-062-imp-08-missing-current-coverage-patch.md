# Session 062 - IMP-08 Missing-Current Coverage Patch

Date: 2026-08-24
Agent: Codex
Branch: `feature/imp-08-momentum-wow-velocity`
Starting commit: `7bd4b4b feat: add entity momentum prototype`

## Objective

Resolve the PR #6 self-review blocker where a previous-week-only entity was assigned a synthetic current score of zero, persisted, and classified as `cooling` without completed current-week collection coverage.

## Blocker Summary

The original key union sent both current and previous score keys through trusted momentum construction. A key missing from the current week therefore received zero score and mentions. That absence can represent incomplete collection rather than a confirmed decline, so persisting it as cooling violated the design rule that missing observations do not prove absence.

## Fix Behavior

- Persisted momentum rows are now built only from current-week trusted score keys.
- A current key still compares with its matching previous row when available.
- Missing or zero previous score still produces `new_signal` without infinite growth.
- Previous-only keys now produce `missing_current_observation` diagnostics.
- Diagnostic wording states that no completed collection coverage exists and the evidence is not treated as cooling.
- The UI reuses the existing diagnostic list and now labels it `Momentum Diagnostics` so identity-review and missing-observation cases are not conflated.

## Persistence Boundary

- `entity_momentum_metrics` receives no row for previous-only evidence.
- No synthetic current score or mention count is created.
- `cross_source_entity_scores`, `weekly_entity_metrics`, and `weekly_agent_metrics` remain read-only inputs.
- No schema migration or destructive cleanup was added.

## Tests Changed

- Removed the unit expectation that missing current data is `cooling`.
- Preserved new, rising, stable, cooling, rank-change, mention-baseline, regional, idempotency, non-mutation, and rollback assertions.
- Added `previous_only_score_is_diagnostic_without_collection_coverage` to verify:
  - no persisted current-week momentum row for the previous-only entity;
  - no cooling result;
  - diagnostic label, region, and coverage-safe explanation.

## Validation

- Targeted previous-only regression: passed, 1 test.
- Targeted momentum suite: passed, 9 tests.
- `npm run build`: passed.
- `cargo fmt --check`: passed.
- `cargo check --locked`: passed with seven unchanged dead-code warnings.
- `cargo test --locked`: passed, 100 tests passed and 1 intentionally ignored live Threads test.
- `cargo test --locked -- --test-threads=1`: passed, 100 tests passed and 1 intentionally ignored live Threads test.
- `git diff --check`: passed.
- No live Threads, Apify, or ExplainX call ran.
- No process-global `DATABASE_PATH` mutation was introduced.

## Security

Requested tracked-file scans found no real Apify token, Threads token, THAAP token, or app secret. Matches were limited to CI patterns and historical documentation naming those patterns. Runtime databases, caches, exports, `dist`, `node_modules`, and Rust targets remain ignored.

## Explicitly Not Implemented

- Collection coverage persistence or coverage confidence.
- IMP-09.
- Programming Fit.
- LLM scoring.
- Changes to the IMP-07 scoring formula.
- New collectors or live source calls.

## Remaining Risk

A two-place rank change may still be aggressive in a very small regional cohort such as Indonesia. This remains non-blocking prototype calibration work; future hardening should consider minimum cohort size or volume before rank movement alone drives a directional label.

## Recommended Next Step

Push the focused patch to PR #6, wait for CI, then repeat the PR self-review with special attention to the new diagnostic boundary. Do not merge PR #6 or begin IMP-09 before that review passes.

## Token Usage

- Start: Unknown
- Used: Estimated
- Remaining: Unknown
- Source: Codex runtime token accounting unavailable
- Accuracy: Low
