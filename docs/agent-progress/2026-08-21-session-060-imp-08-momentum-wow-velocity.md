# Session 060 - IMP-08 Momentum / WoW / Velocity

Date: 2026-08-24
Agent: Codex
Branch: `feature/imp-08-momentum-wow-velocity`

## Objective

Implement an additive, explainable momentum prototype that compares consecutive trusted cross-source score weeks without changing IMP-07 scoring or existing weekly pipelines.

## Schema Changes

- Added additive `entity_momentum_metrics` persistence.
- Added unique `(momentum_version, week_start, entity_id, region)` buckets.
- Added current/previous score, rank, and mention snapshots plus deltas, growth percentages, momentum score, label, and factor JSON.
- Kept prior-week fields nullable so first signals do not invent a baseline.
- Added transactional version/week rebuild, historical preservation, rollback behavior, and local demo reset coverage.
- Did not modify or replace `cross_source_entity_scores`, `weekly_entity_metrics`, or `weekly_agent_metrics`.

## Momentum Behavior

- Formula version: `entity-momentum-v1-proposal`.
- Reads trusted `cross-source-v1-proposal` rows only.
- Uses a previous week only when it starts exactly seven days before the current week.
- Keeps Indonesia and Global ranking cohorts independent.
- Defines rank delta as previous rank minus current rank, so positive means improvement.
- Uses bounded score-growth, rank-change, and mention-growth components weighted `50% / 30% / 20%`.
- Returns unresolved identity and registry-watchlist evidence as `needs_review` diagnostics; diagnostic evidence is never persisted as trusted momentum.

## Label Rules

- `new_signal`: current trusted score exists while comparable previous score is missing or zero.
- `rising`: score growth is at least `25%`, rank improves by at least two places, or mention growth is at least `50%` with a previous baseline of at least three mentions.
- `stable`: movement remains inside the conservative thresholds.
- `cooling`: score declines by at least `25%`, rank drops by at least two places, mention count declines by at least `50%` from a sufficient baseline, or the current trusted score disappears.
- Conflicting directional signals use the bounded momentum score neutral band: `>=55` rising, `<=45` cooling, otherwise stable.

## UI Behavior

- Added read-only `Momentum / WoW Preview` panel.
- Added explicit aggregate/loading state, version/current/previous week summary, and label counts.
- Added separate Rising Indonesia, Rising Global, New Signals, Cooling, Stable, and Needs Review views.
- Added current/previous score, score delta, rank change, mention change, bounded momentum score, label, and factor-backed explanation.
- Existing cross-source score and report export panels remain unchanged.

## Tests Added

- New, rising, stable, and cooling score-threshold labels.
- Two-place rank improvement and decline labels.
- Conservative mention-growth baseline and threshold behavior.
- Missing and zero previous score without division by zero or infinite growth.
- Non-consecutive historical week exclusion.
- Indonesia/Global separation.
- Idempotent rebuild and unchanged source/weekly table counts.
- Review-needed diagnostics excluded from persistence.
- Failed rebuild rollback preservation.
- Unique thread-local scoped DuckDB paths; no `DATABASE_PATH` environment mutation.

## Validation

- Targeted momentum tests: passed, 8 passed / 0 failed.
- `npm run build`: passed, 111 modules transformed.
- `cargo fmt --check`: passed.
- `cargo check --locked`: passed with seven unchanged dead-code warnings.
- `cargo test --locked`: passed, 99 passed / 0 failed / 1 intentionally ignored live Threads test.
- `cargo test --locked -- --test-threads=1`: passed, 99 passed / 0 failed / 1 intentionally ignored live Threads test.
- No live Threads, Apify, or ExplainX call ran.

## Security Result

- Tracked-file secret scan found no real access token or app secret value.
- No `.env`, local DuckDB, cache, export, `dist`, `node_modules`, or Rust target artifact is included in the checkpoint.

## Explicitly Not Implemented

- Programming Fit.
- LLM scoring or classification.
- Live ExplainX scraping or new external sources.
- Fuzzy merge or automatic identity approval.
- Changes to the IMP-07 formula.
- Replacement of cross-source or weekly metric tables.
- Report export changes.

## Risks

- The `25%` score, two-rank, and `50%` mention thresholds are prototype calibration choices and require real multi-week evidence before production use.
- A missing current trusted row is treated as cooling, but collection coverage is not yet modeled; users must distinguish true disappearance from incomplete source collection.
- Momentum compares score rows only when consecutive weekly buckets exist; reappearing entities after a gap are conservatively labeled new signals.
- Momentum score is explainability-oriented, not a replacement for the trusted cross-source score.

## Recommended Next Step

Keep the implementation in a draft PR for human review. Validate the preview against a deterministic two-week fixture before considering any threshold revision or Programming Fit work.

## Token Usage

- Start: Unknown
- Used: Estimated
- Remaining: Unknown
- Source: Codex runtime token accounting unavailable
- Accuracy: Low
