# DuckDB Schema Foundation

This is the MVP local storage boundary for AI Agent Trend Radar. It is intentionally small and can be migrated later when ingestion and reporting requirements become clearer.

## Storage Boundary

- `threads_posts_raw` stores raw Threads post records and source metadata.
- `crawl_runs` stores summary diagnostics for discovery crawl runs.
- `agent_mentions` stores normalized AI agent/tool mentions and optional canonical identity linkage.
- `entity_review_decisions` stores durable approve/ignore decisions for unknown candidates.
- `weekly_agent_metrics` stores report-ready weekly aggregates by agent and region.
- `weekly_entity_metrics` stores canonical UUID-based weekly aggregates for resolved mentions.
- `cross_source_entity_scores` stores versioned trusted-ranking scores derived from canonical conversation metrics and approved registry evidence.
- `entity_momentum_metrics` stores versioned week-over-week movement derived only from trusted cross-source score rows.
- `canonical_entities` stores opaque, source-independent AI technology identities.
- `source_collection_runs` stores bounded external-source collection attempts.
- `source_records` stores durable external objects outside the Threads post model.
- `source_observations` stores append-oriented historical snapshots of source records.
- `source_record_entity_links` stores reviewed many-to-many relationships between external records and canonical entities.

No Threads access token, API key, or app secret should ever be stored in DuckDB.

## Tables

### threads_posts_raw

Raw local archive of Threads posts collected for trend analysis.

- `post_id`: Threads post identifier.
- `thread_id`: Optional parent/thread identifier.
- `author_id`: Threads author identifier from API data.
- `author_username`: Display username if available.
- `author_display_name`: Optional display name from fallback sources when available.
- `text`: Post text.
- `text_missing`: `true` when keyword/detail response did not provide text or caption.
- `permalink`: Optional post URL.
- `media_type`: Optional Threads media type from the API response.
- `source_type`: Source connector label, such as `apify_threads_scraper` for the experimental fallback.
- `source_seed_keyword`: Seed/search keyword that produced the raw post when available.
- `keyword_match`: Source-provided keyword match diagnostic when available.
- `language`: Optional detected or API-provided language.
- `region_hint`: Optional region hint such as `indonesia`, `global`, or `unknown`.
- `region_confidence`: Rule-based classifier confidence for the post region.
- `region_reason`: Short explainable reason for the post region label.
- Engagement fields: like, reply, repost, quote, share, and view counts.
- `posted_at`: Post timestamp from Threads.
- `collected_at`: Local collection timestamp.
- `raw_json`: Optional raw API payload as text for replay/debugging.

### crawl_runs

Discovery crawler run history for local diagnostics and demo readiness.

- `id`: Local crawl run identifier.
- `mode`: Crawl mode, such as `real_threads`, `sample_mock`, or mock detail validation mode.
- `seed_group`: Seed group requested by the UI, such as `all`, `global`, or `indonesia`.
- `max_per_seed`: Maximum posts accepted per seed.
- `seeds_processed`: Number of configured seeds processed.
- `fetched_total`: Total post records returned by keyword search before cross-seed dedupe.
- `saved_total`: Unique raw posts saved to `threads_posts_raw`.
- `duplicates_skipped`: Duplicate Threads post IDs skipped across seeds.
- `zero_result_seeds`: Number of seeds where keyword search succeeded but returned no posts.
- `failed_seeds`: Number of seeds with permission/API/request errors.
- `detail_fetched_total`: Number of ID-only search results resolved through post detail fetch.
- `detail_failed_total`: Number of post detail fetch failures.
- `text_missing_total`: Number of posts where detail fetch still did not provide text.
- `started_at`: Local run start timestamp as Unix milliseconds text.
- `finished_at`: Local run finish timestamp as Unix milliseconds text.
- `duration_ms`: Run duration in milliseconds.
- `status`: Local summary status such as `completed`, `completed_with_diagnostics`, or `needs_attention`.
- `error_summary`: Safe error summary without tokens or secrets.

Seed-level diagnostics are returned by the `run_discovery_crawl` command response for UI display. They are not persisted yet, keeping the MVP schema focused.

### agent_mentions

Normalized entity extraction results derived from raw posts.

- `mention_id`: Stable local mention identifier.
- `post_id`: Source post identifier.
- `agent_name`: Normalized agent/tool name.
- `agent_alias`: Matched alias or raw mention text.
- `category`: MVP entity category such as `coding_agent`, `skill_or_mode`, `mcp_or_connector`, `registry_or_discovery`, or `unknown_candidate`.
- `detection_source`: `known_alias` for configured aliases or `candidate_pattern` for rule-based discovery candidates.
- `needs_review`: `true` for candidate entities that should be manually reviewed before being treated as known entities.
- `review_status`: Review workflow state: `pending`, `approved`, or `ignored`. Known aliases default to `approved`; new unknown candidates default to `pending`.
- `reviewed_as`: Optional canonical name assigned during candidate approval.
- `reviewed_category`: Optional approved category assigned during candidate approval.
- `review_note`: Optional local reviewer note.
- `reviewed_at`: Local timestamp for the latest review action.
- `entity_id`: Nullable UUID of the resolved `canonical_entities` row. This is validated by the linkage service rather than a DuckDB foreign key so legacy rows and updates remain safe.
- `identity_resolution_status`: Nullable linkage state: `resolved`, `unresolved`, `ambiguous`, `missing_alias`, or `skipped`.
- `identity_resolution_reason`: Explainable alias lookup or abstention reason.
- `identity_resolution_confidence`: Deterministic linkage confidence between 0 and 1.
- `identity_resolved_at`: Timestamp set only when the current linkage status is `resolved`.
- `region`: `indonesia`, `global`, or `unknown`.
- `region_confidence`: Rule-based classifier confidence copied from the source post classification.
- `region_reason`: Short explainable reason copied from the source post classification.
- `confidence`: Numeric confidence from deterministic rules or future classifier.
- `match_confidence`: Alias/context match confidence from deterministic entity rules.
- `relevance_score`: Lightweight score for whether the mention appears in an agent/tool context.
- `sentiment`: Rule-based MVP sentiment label: `positive`, `neutral`, `negative`, `mixed`, or `unknown`.
- `sentiment_confidence`: Rule-based classifier confidence for the sentiment label.
- `sentiment_reason`: Short explainable reason for the sentiment label.
- `cost_signal`: Rule-based MVP cost label: `not_mentioned`, `cost_positive`, `cost_negative_boros`, or `cost_mixed`.
- `cost_confidence`: Rule-based classifier confidence for the cost label.
- `cost_reason`: Short explainable reason for the cost label.
- `source_snippet`: Short post text snippet for UI preview and local audit.
- `detected_at`: Local detection timestamp.

### entity_review_decisions

Durable candidate review registry used to apply approve/ignore decisions to future detections.

- `id`: Normalized case-insensitive candidate key.
- `candidate_name`: Original candidate display name.
- `normalized_name`: Canonical entity name used when status is `approved`.
- `category`: Approved entity category used when status is `approved`.
- `status`: Durable decision status: `approved` or `ignored`.
- `note`: Optional reviewer note.
- `created_at`: Local creation timestamp.
- `updated_at`: Local update timestamp.

When an unknown candidate is detected, the entity detector checks this registry. Approved candidates are saved as `reviewed_candidate` mentions with `needs_review = false`; ignored candidates are saved with `review_status = ignored` and excluded from weekly metrics.

### weekly_agent_metrics

Aggregated weekly reporting table.

- Primary key: `week_start`, `region`, `agent_name`.
- `week_start`: Start date of the weekly bucket.
- `week_end`: End date of the weekly bucket.
- `region`: `indonesia`, `global`, or `unknown`.
- `agent_name`: Normalized agent/tool name.
- `category`: MVP entity category copied from `agent_mentions`.
- `mentions`: Mention count for the agent/region/week.
- `mention_count`: Compatibility alias for mention count.
- `unique_author_count`: Placeholder for future author-aware metrics; currently `0`.
- Sentiment counts: positive, neutral, negative, and mixed.
- Cost counts: not mentioned, cost positive, cost negative/boros, and cost mixed.
- Percentages: positive %, negative %, and cost negative/boros %.
- `trend_score`: MVP ranking score.
- `computed_at`: Local computation timestamp.

Weekly aggregation includes only `known_alias` mentions and approved `reviewed_candidate` mentions. Pending or ignored candidates and generic concepts such as standalone `MCP`, `AI Agent`, `HTML`, or `LLM` are excluded from Top Indonesia/Global/Unknown metrics so unreviewed or non-concrete discoveries do not pollute rankings.

Rows are grouped by `week_start`, `region`, canonical entity key, and `category`. The canonical key is based on `lower(trim(agent_name))`, so casing or source-record variants such as `Claude Code` and `claude code` collapse into one row per region/week/category.

The MVP dashboard and report export loaders select only the maximum available `week_start`. Historical rows remain stored, while Top Indonesia/Global/Unknown shows one canonical row per region for the latest week.

MVP trend score formula:

```text
mentions * 10
+ positive_count * 3
+ mixed_count * 1
- negative_count * 2
- cost_negative_boros_count * 1
```

The score formula should move to `config/scoring.yml` when the ranking design stabilizes.

### weekly_entity_metrics

Canonical weekly reporting table introduced by IMP-04. This table is additive and does not replace or rewrite `weekly_agent_metrics`.

- Primary key: opaque UUID in `id`.
- Unique canonical bucket: `(week_start, entity_id, region)`.
- `entity_id`: Resolved canonical UUID validated through the IMP-03 linkage service. No DuckDB foreign key is used so canonical metadata updates remain compatible with DuckDB limitations.
- `canonical_name` and `entity_type`: Canonical metadata snapshots used for readable rankings.
- `week_start` and `week_end`: Monday-to-Sunday reporting bucket, matching the existing weekly aggregation.
- `region`: `indonesia`, `global`, or `unknown` from the existing mention classifier output.
- `mention_count`: Total resolved mentions for the canonical entity, region, and week.
- Sentiment counts: positive, neutral, negative, and mixed.
- Cost counts: cost positive, cost negative/boros, cost mixed, and not mentioned.
- `source_count`: Distinct raw-post `source_type` values in the bucket, defaulting to `threads` when source metadata is absent.
- `first_seen_at` and `last_seen_at`: Earliest and latest source-post timestamps in the bucket.
- `trend_score`: Existing MVP formula applied without weight changes.
- `created_at` and `updated_at`: Local derived-row timestamps.

Canonical aggregation includes only mentions where `entity_id` is present, `identity_resolution_status = resolved`, and the referenced canonical entity is active. Null/unresolved, ambiguous, missing-alias, skipped, archived, and invalid canonical references are excluded rather than guessed. The command reports these exclusions separately.

Rebuild is idempotent and transactional: existing derived canonical rows are deleted and all eligible weeks are inserted in one transaction. A failed insert rolls back to the previous derived state. Dashboard loaders rank only the maximum available week per requested region, matching the legacy dashboard convention.

### cross_source_entity_scores

Versioned, additive IMP-07 score rows for the latest trusted canonical conversation week. This table does not replace or mutate either weekly metrics table.

- Unique score bucket: `(score_version, week_start, entity_id, region)`.
- `score_version`: Formula contract, currently `cross-source-v1-proposal`.
- Canonical snapshot: `entity_id`, `canonical_name`, and `entity_type` from an active canonical entity.
- Regional bucket: `week_start`, `week_end`, and either `indonesia` or `global`. Unknown-region evidence remains diagnostic and is not folded into either ranking.
- Input counts: mention count, approved registry record count, and conversation source count.
- Conversation factors: normalized mention count, sentiment, cost signal, regional display strength, and combined conversation score.
- Cross-source factors: approved registry presence, trusted source diversity, explicit review confidence, and current-week recency.
- Explainability: signed sentiment/cost adjustments, factor breakdown JSON, and source evidence JSON.
- `cross_source_score`: Versioned final score in the `0..100` range.
- `ranking_label`: `trusted_ranking` for persisted IMP-07 rows.
- Timestamps: local creation and update timestamps for the derived row.

Trusted persistence requires a current `weekly_entity_metrics` row, resolved active canonical identity, and Indonesia or Global region. An active ExplainX record contributes registry and review-confidence factors only through an explicitly approved `same_entity` link. Pending, rejected, ambiguous, child-resource, related-entity, and mentioned-entity relationships never contribute registry boost.

Registry-only identities are returned as `watchlist` diagnostics and create no score row. Missing, unresolved, or ambiguous identities are returned as `needs_review`; generic, rejected, no-product, unsupported-relationship, and unknown-region evidence is returned as `excluded_from_score`. These diagnostics remain outside `cross_source_entity_scores`.

The rebuild is transactional and idempotent per score version and week. It deletes only derived rows for the selected version/week bucket, inserts the replacement trusted rows, preserves historical weeks, and rolls back to the previous score set on failure. Formula or normalization changes require a new score version.

Prototype formula:

```text
conversation_score =
    mention_count_score * 0.55
  + sentiment_score     * 0.25
  + cost_signal_score   * 0.15
  + recency_score       * 0.05

cross_source_score =
    conversation_score      * 0.55
  + registry_score          * 0.20
  + source_diversity_score  * 0.10
  + review_confidence_score * 0.10
  + recency_score           * 0.05
```

### entity_momentum_metrics

Versioned, additive IMP-08 rows comparing consecutive trusted `cross_source_entity_scores` weeks. This table does not replace or mutate cross-source scores or either weekly metrics table.

- Unique momentum bucket: `(momentum_version, week_start, entity_id, region)`.
- Formula version: `entity-momentum-v1-proposal`.
- Current bucket: latest trusted `cross-source-v1-proposal` score week.
- Previous bucket: used only when the immediately preceding available week starts exactly seven days earlier. A non-consecutive historical week is not treated as comparable.
- Canonical snapshot: entity UUID, name, type, and separate `indonesia` or `global` region.
- Movement fields: current/previous score, score delta/growth, current/previous regional rank, rank delta, current/previous mentions, and mention delta/growth.
- `rank_delta` is previous rank minus current rank, so a positive value means improvement.
- Missing or zero previous score produces `new_signal` with undefined growth rather than division by zero or infinite growth.
- `factor_breakdown_json` records thresholds, raw movement values, bounded factor components, final momentum score, and explanation.
- `needs_review` evidence is returned as a diagnostic and is never persisted as a trusted momentum row.
- A previous-week entity/region with no current trusted score is returned as a `missing_current_observation` diagnostic. Without completed collection coverage, it is not assigned a zero current score, persisted, or classified as `cooling`.

Prototype label rules are intentionally conservative:

```text
new_signal = current trusted score exists and comparable previous score is missing or zero
rising     = score growth >= 25%, rank improves by >= 2, or mention growth >= 50%
stable     = directional movement remains inside those thresholds
cooling    = score decline >= 25%, rank drops by >= 2, or mention decline >= 50%
```

Mention-growth labels require at least three mentions in the previous week, preventing a sparse `1 -> 2` change from becoming an aggressive momentum signal. Conflicting positive and negative threshold signals use the bounded momentum score: `>=55` is rising, `<=45` is cooling, and the neutral band is stable.

The momentum score is an explainability aid in the `0..100` range, centered near 50 for neutral movement:

```text
momentum_score =
    score_growth_component * 0.50
  + rank_change_component  * 0.30
  + mention_growth_component * 0.20
```

Rebuild is transactional and idempotent for the selected momentum version and current week. It persists only entities represented by a current trusted score, replaces only that derived bucket, preserves historical momentum versions/weeks, and rolls back if any replacement row fails validation.

## Multi-Source Foundation

The Phase A multi-source tables are additive. They do not replace `threads_posts_raw` or change weekly aggregation. IMP-03 adds optional canonical IDs to `agent_mentions` while preserving its original string fields.

### canonical_entities

Source-independent identities for tools, frameworks, skills, protocols, connectors, registries, and app builders.

- Primary key: opaque DuckDB `UUID` in `entity_id`.
- `canonical_name`: current display name.
- `normalized_name`: lookup aid only; it is intentionally not unique.
- `primary_type`: controlled type such as `agent_tool`, `framework_sdk`, or `skill_mode`.
- `status`: `active` or `archived`.
- Optional descriptive metadata: description, primary website, and primary repository.

Two distinct entities may have the same normalized display name. Identity must never be inferred from this field alone.

### source_collection_runs

One bounded attempt to observe an external source.

- Primary key: `collection_run_id` UUID.
- Controlled source values are validated in Rust rather than by a database constraint.
- Modes: `scheduled`, `manual`, `import`, or `replay`.
- Statuses: `running`, `completed`, `partial`, or `failed`.
- `scope_json` describes the requested surface/window without coupling schema to one source.
- `records_seen` and `observations_saved` update transactionally with successful observation inserts.

A missing observation means only “not observed.” A failed or partial run must not imply confirmed absence.

### source_records

A durable object on an external ecosystem source, such as an ExplainX profile or GitHub repository.

- Primary key: `source_record_id` UUID.
- Unique external identity: `(source, source_record_key)`.
- `resolution_state`: `single_entity`, `multiple_entities`, `no_product_entity`, or `unresolved`.
- Mutable descriptive metadata is updated during upsert while `first_seen_at` remains stable and `last_seen_at` advances.
- Source-specific metadata remains optional JSON text.

Source records remain separate from canonical entities. ExplainX or future ecosystem records must not be inserted into `threads_posts_raw`.

### explainx_records

Source-specific, mutable ExplainX registry metadata imported from a local JSON array.

- Primary key: opaque DuckDB UUID in `id`.
- Unique external identity: `source_record_key`; `source_record_id` points to the corresponding durable `source_records` identity at the service boundary.
- Stores name/normalized name, description, category, tags JSON, URLs, pricing/platform text, status, import batch UUID, and first/last-seen timestamps.
- `raw_json` preserves the complete imported object for audit and future contract evolution.
- Upsert is idempotent: an unchanged record is counted as skipped, changed source metadata updates the existing row, and no duplicate key is inserted.
- Every valid import also appends a source observation under an ExplainX import collection run. Invalid JSON is rejected before any database write; records without a usable name increment the invalid count.

ExplainX import bootstraps curated aliases and performs exact active alias lookup in ExplainX/global scope. A single non-ambiguous product alias creates only a `pending` same-entity link. Child-resource surfaces create a pending `child_resource` link and remain review-needed. Ambiguous or missing aliases are not linked. No import path writes to Candidate Review or `weekly_entity_metrics`.

DuckDB currently prevents updates to a `source_records` parent row after observations or links reference it. Re-import therefore preserves that durable source identity row and keeps current mutable metadata in `explainx_records`; later observations still provide append-only seen history. This avoids deleting/recreating referenced source records.

### source_observations

Append-oriented snapshots of a source record during a collection run.

- Primary key: `observation_id` UUID.
- Foreign keys reference `source_collection_runs` and `source_records`.
- Common nullable metrics include rank, source score, views, installs, GitHub stars, and upvotes.
- `source_payload_json` preserves the complete source-specific observation payload.
- Same-run duplicate protection uses `(collection_run_id, source_record_id, surface, observation_kind, time_window)`.

The same record and payload may appear in different runs; those rows are valid historical observations and are not deduplicated across runs.

### source_record_entity_links

Reviewed many-to-many relationships between external records and canonical entities.

- Primary key: `link_id` UUID.
- Unique pair: `(source_record_id, entity_id)`.
- Relationship types: `same_entity`, `child_resource`, `related_entity`, or `mentioned_entity`.
- Review states: `pending`, `approved`, `rejected`, or `ambiguous`.
- Match confidence is diagnostic only and never causes automatic approval.
- Optional `evidence_json` preserves resolution evidence.

Service-level validation allows no-product and unresolved records while preventing an approved link from being attached to a record currently classified as `no_product_entity`.

## Entity Identity Persistence

The IMP-02 identity tables are additive. `config/aliases.yml` remains the deterministic entity-detector input and bootstrap source; IMP-03 adds an explicit command that bootstraps those aliases idempotently before linking existing mentions. Collectors, classifiers, and weekly metrics remain unchanged.

### entity_aliases

Durable aliases for canonical entities with their origin and matching context.

- Primary key: `entity_alias_id` UUID.
- Foreign key: `entity_id` references `canonical_entities`.
- Uniqueness: `(entity_id, normalized_alias, source_scope)`. `normalized_alias` is intentionally not globally unique.
- Source scopes: `global`, `threads`, `explainx`, `github`, `hacker_news`, and `product_hunt`.
- Provenance values: `bootstrap_yaml`, `candidate_review`, `source_review`, and `manual`.
- `is_ambiguous` and optional `context_terms_json` preserve contextual disambiguation requirements.
- Status values are `active` and `archived`; lookup returns active aliases and may return multiple candidate entities.

The explicit curated bootstrap reads the real `config/aliases.yml`, creates a canonical entity only when no normalized-name candidate exists, reuses exactly one candidate, and abstains when multiple candidates exist. It is idempotent, is not run during database initialization, and is invoked only by an explicit identity-linkage operation.

### Mention identity linkage

`link_agent_mentions_to_entities` resolves eligible `agent_mentions` through persistent aliases without changing `agent_name` or any classifier field.

- Eligibility includes a missing `entity_id` or a null/retryable status (`unresolved` or `missing_alias`).
- Alias lookup normalizes the mention name, prefers an exact source scope over `global`, and considers active aliases and active canonical entities only.
- Multiple canonical candidates always produce `ambiguous`; the resolver never silently selects the first row.
- Aliases marked ambiguous require at least one configured context term to match the mention snippet as a normalized phrase.
- Archived aliases/entities and clear category/type conflicts produce `skipped`; absent aliases produce `missing_alias`.
- Resolved identity is stored as the canonical UUID plus reason, confidence, and timestamp. `INSERT OR REPLACE` mention detection preserves these fields on later detector runs.
- The batch update changes only the five identity-linkage columns. Weekly metrics continue to group and score by the existing mention name and category.

### external_identity_reviews

Append-only service-level history of explicit decisions about a `source_record_entity_links` relation.

- Primary key: `review_id` UUID.
- Each row snapshots `link_id`, `source_record_id`, `entity_id`, proposed relationship, match evidence, reviewer, and timestamps.
- Decisions are `approved`, `rejected`, or `ambiguous`; pending is represented only by the effective link state.
- Repository operations expose append and chronological read only. Existing audit rows are never updated by the review service.
- Audit insertion, effective link update, review timestamp, and source-record resolution reconciliation occur in one DuckDB transaction.
- Confidence remains diagnostic and never auto-approves a relationship.
- The desktop review commands list ExplainX link candidates, submit explicit decisions through the transactional repository operation, and expose chronological history. They do not write audit rows directly.
- The review list joins source-specific ExplainX metadata with canonical entity metadata for presentation only. No compatibility view or additional persistence table is required.
- Invalid link IDs, relationship values, decisions, or blank reviewers fail before an effective state change; a successful later decision appends history rather than replacing an earlier decision.

DuckDB currently rejects updates to a parent row referenced by a foreign key, even when the parent key itself is unchanged. Because the review transaction must append an audit row before updating the effective link and source-record resolution, this audit table intentionally has no database foreign-key constraints. The repository first loads the link and copies its link, source-record, and entity IDs inside the same transaction, preserving referential integrity at the service boundary. The `entity_aliases` foreign key is unaffected.

## Assumptions

- Raw, normalized, and aggregated data stay separate for auditability.
- External source records, observations, and canonical identities remain separate from social post storage.
- Persistent aliases coexist with YAML detector configuration; they do not replace detector reads.
- Mention-to-canonical linkage is explicit and additive; unresolved legacy mentions remain valid.
- Candidate Review (`entity_review_decisions`) and external source identity review (`external_identity_reviews`) answer different questions and remain separate.
- Schema initialization uses `CREATE TABLE IF NOT EXISTS` for MVP.
- Schema initialization uses additive `ALTER TABLE ... ADD COLUMN IF NOT EXISTS` migrations. If a real legacy `agent_mentions_compatible` table or view is present, initialization removes that compatibility object before applying the current schema.
- Phantom compatibility metadata that DuckDB does not expose as a real object is never repaired by deleting the database automatically. Local demo reset returns a friendly local-only cleanup instruction instead.
- A fuller migration system should be introduced only when schema changes become frequent or data migration becomes risky.
- The Apify connector is an experimental fallback. Its extra source metadata is additive and should be reviewed for compliance before production use.
- Apify applies an entity-first gate before raw storage. Generic AI/MCP context is not sufficient; a known concrete alias or strict product-like unknown candidate must be detected. Recruitment/job posts are filtered unless a concrete named entity is present.
- Apify enforces the actor's minimum of 10 max posts. Its synchronous run timeout defaults to 300 seconds and is configurable with `APIFY_RUN_TIMEOUT_SECONDS` within a 30-900 second bound.
- Local demo reset clears `threads_posts_raw`, `agent_mentions`, `weekly_agent_metrics`, `weekly_entity_metrics`, `cross_source_entity_scores`, `crawl_runs`, and optional `crawl_seed_results` while preserving `entity_review_decisions`.
