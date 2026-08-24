use std::collections::HashMap;

use duckdb::{params, Connection, Transaction};

use crate::models::cross_source::CROSS_SOURCE_SCORE_VERSION;
use crate::models::momentum::{
    EntityMomentumAggregationResult, EntityMomentumPreview, MomentumDiagnostic,
    MomentumFactorBreakdown, COOLING_LABEL, ENTITY_MOMENTUM_VERSION,
    MISSING_CURRENT_OBSERVATION_LABEL, MOMENTUM_NEEDS_REVIEW_LABEL, NEW_SIGNAL_LABEL, RISING_LABEL,
    STABLE_LABEL,
};
use crate::services::multi_source_repository::MultiSourceRepository;

const SCORE_GROWTH_THRESHOLD_PCT: f64 = 25.0;
const RANK_CHANGE_THRESHOLD: i64 = 2;
const MENTION_GROWTH_THRESHOLD_PCT: f64 = 50.0;
const MINIMUM_PREVIOUS_MENTIONS: usize = 3;
const REGION_LIMIT: usize = 20;

#[derive(Debug, Clone)]
struct ScoreSnapshot {
    entity_id: String,
    canonical_name: String,
    entity_type: String,
    region: String,
    score: f64,
    mentions: usize,
    rank: usize,
}

pub fn aggregate_entity_momentum_metrics() -> Result<EntityMomentumAggregationResult, String> {
    let repository = MultiSourceRepository::open()?;
    let connection = repository.connection();
    let weeks = load_latest_comparable_weeks(connection)?;

    let Some((current_week_start, current_week_end)) = weeks.first().cloned() else {
        return Ok(empty_result(
            "No trusted cross-source score weeks are available. Aggregate cross-source scores first.",
        ));
    };

    let previous_week = match weeks.get(1).cloned() {
        Some(previous) if weeks_are_consecutive(connection, &previous.0, &current_week_start)? => {
            Some(previous)
        }
        _ => None,
    };
    let current_rows = load_ranked_score_rows(connection, &current_week_start)?;
    let previous_rows = match previous_week.as_ref() {
        Some((week_start, _)) => load_ranked_score_rows(connection, week_start)?,
        None => Vec::new(),
    };
    let (rows, missing_current_diagnostics) = compute_momentum_rows(
        &current_week_start,
        &current_week_end,
        previous_week.as_ref(),
        &current_rows,
        &previous_rows,
    )?;

    replace_momentum_rows(connection, &current_week_start, &rows)?;

    let mut needs_review = load_needs_review_diagnostics(connection, &current_week_start)?;
    needs_review.extend(missing_current_diagnostics);
    deduplicate_diagnostics(&mut needs_review);

    let top_rising_global = select_rows(&rows, Some("global"), RISING_LABEL, true);
    let top_rising_indonesia = select_rows(&rows, Some("indonesia"), RISING_LABEL, true);
    let cooling = select_rows(&rows, None, COOLING_LABEL, false);
    let new_signals = select_rows(&rows, None, NEW_SIGNAL_LABEL, true);
    let stable = select_rows(&rows, None, STABLE_LABEL, true);

    let rising_rows = rows
        .iter()
        .filter(|row| row.momentum_label == RISING_LABEL)
        .count();
    let stable_rows = rows
        .iter()
        .filter(|row| row.momentum_label == STABLE_LABEL)
        .count();
    let cooling_rows = rows
        .iter()
        .filter(|row| row.momentum_label == COOLING_LABEL)
        .count();
    let new_signal_rows = rows
        .iter()
        .filter(|row| row.momentum_label == NEW_SIGNAL_LABEL)
        .count();
    let previous_week_start = previous_week.as_ref().map(|week| week.0.clone());
    let previous_week_end = previous_week.as_ref().map(|week| week.1.clone());
    let comparison = previous_week_start
        .as_deref()
        .map(|week| format!(" against {week}"))
        .unwrap_or_else(|| " with no comparable prior week".to_string());

    Ok(EntityMomentumAggregationResult {
        momentum_version: ENTITY_MOMENTUM_VERSION.to_string(),
        week_start: Some(current_week_start.clone()),
        week_end: Some(current_week_end),
        previous_week_start,
        previous_week_end,
        rows_generated: rows.len(),
        rising_rows,
        stable_rows,
        cooling_rows,
        new_signal_rows,
        needs_review_rows: needs_review.len(),
        top_rising_global,
        top_rising_indonesia,
        cooling,
        new_signals,
        stable,
        needs_review,
        message: format!(
            "Built {} trusted momentum rows for {}{}. Review-needed and missing-observation evidence remain diagnostic only.",
            rows.len(), current_week_start, comparison
        ),
    })
}

fn empty_result(message: &str) -> EntityMomentumAggregationResult {
    EntityMomentumAggregationResult {
        momentum_version: ENTITY_MOMENTUM_VERSION.to_string(),
        week_start: None,
        week_end: None,
        previous_week_start: None,
        previous_week_end: None,
        rows_generated: 0,
        rising_rows: 0,
        stable_rows: 0,
        cooling_rows: 0,
        new_signal_rows: 0,
        needs_review_rows: 0,
        top_rising_global: Vec::new(),
        top_rising_indonesia: Vec::new(),
        cooling: Vec::new(),
        new_signals: Vec::new(),
        stable: Vec::new(),
        needs_review: Vec::new(),
        message: message.to_string(),
    }
}

fn load_latest_comparable_weeks(connection: &Connection) -> Result<Vec<(String, String)>, String> {
    let mut statement = connection
        .prepare(
            r#"
            SELECT CAST(week_start AS VARCHAR), CAST(MAX(week_end) AS VARCHAR)
            FROM cross_source_entity_scores
            WHERE score_version = ?1
            GROUP BY week_start
            ORDER BY week_start DESC
            LIMIT 2
            "#,
        )
        .map_err(|error| format!("DuckDB momentum week preparation failed: {error}"))?;
    let rows = statement
        .query_map(params![CROSS_SOURCE_SCORE_VERSION], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|error| format!("DuckDB momentum week query failed: {error}"))?;

    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("DuckDB momentum week row failed: {error}"))
}

fn weeks_are_consecutive(
    connection: &Connection,
    previous_week_start: &str,
    current_week_start: &str,
) -> Result<bool, String> {
    connection
        .query_row(
            "SELECT date_diff('day', CAST(?1 AS DATE), CAST(?2 AS DATE)) = 7",
            params![previous_week_start, current_week_start],
            |row| row.get(0),
        )
        .map_err(|error| format!("DuckDB momentum week comparison failed: {error}"))
}

fn load_ranked_score_rows(
    connection: &Connection,
    week_start: &str,
) -> Result<Vec<ScoreSnapshot>, String> {
    let mut statement = connection
        .prepare(
            r#"
            SELECT
                CAST(entity_id AS VARCHAR),
                canonical_name,
                entity_type,
                region,
                cross_source_score,
                mention_count
            FROM cross_source_entity_scores
            WHERE score_version = ?1
                AND week_start = CAST(?2 AS DATE)
                AND ranking_label = 'trusted_ranking'
            ORDER BY region, cross_source_score DESC, canonical_name, entity_id
            "#,
        )
        .map_err(|error| format!("DuckDB momentum input preparation failed: {error}"))?;
    let rows = statement
        .query_map(params![CROSS_SOURCE_SCORE_VERSION, week_start], |row| {
            Ok(ScoreSnapshot {
                entity_id: row.get(0)?,
                canonical_name: row.get(1)?,
                entity_type: row.get(2)?,
                region: row.get(3)?,
                score: row.get(4)?,
                mentions: row.get::<_, i64>(5)?.max(0) as usize,
                rank: 0,
            })
        })
        .map_err(|error| format!("DuckDB momentum input query failed: {error}"))?;
    let mut snapshots = rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("DuckDB momentum input row failed: {error}"))?;

    let mut regional_ranks: HashMap<String, usize> = HashMap::new();
    for snapshot in &mut snapshots {
        let rank = regional_ranks.entry(snapshot.region.clone()).or_default();
        *rank += 1;
        snapshot.rank = *rank;
    }
    Ok(snapshots)
}

fn compute_momentum_rows(
    current_week_start: &str,
    current_week_end: &str,
    previous_week: Option<&(String, String)>,
    current_rows: &[ScoreSnapshot],
    previous_rows: &[ScoreSnapshot],
) -> Result<(Vec<EntityMomentumPreview>, Vec<MomentumDiagnostic>), String> {
    let current_by_key: HashMap<(String, String), &ScoreSnapshot> = current_rows
        .iter()
        .map(|row| ((row.entity_id.clone(), row.region.clone()), row))
        .collect();
    let previous_by_key: HashMap<(String, String), &ScoreSnapshot> = previous_rows
        .iter()
        .map(|row| ((row.entity_id.clone(), row.region.clone()), row))
        .collect();
    let mut current_keys: Vec<_> = current_by_key.keys().cloned().collect();
    current_keys.sort();
    let rows = current_keys
        .into_iter()
        .map(|key| {
            build_momentum_row(
                current_week_start,
                current_week_end,
                previous_week,
                current_by_key[&key],
                previous_by_key.get(&key).copied(),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut previous_only_keys: Vec<_> = previous_by_key
        .keys()
        .filter(|key| !current_by_key.contains_key(*key))
        .cloned()
        .collect();
    previous_only_keys.sort();
    let diagnostics = previous_only_keys
        .into_iter()
        .map(|key| {
            let previous = previous_by_key[&key];
            MomentumDiagnostic {
                entity_name: previous.canonical_name.clone(),
                entity_type: Some(previous.entity_type.clone()),
                region: Some(previous.region.clone()),
                momentum_label: MISSING_CURRENT_OBSERVATION_LABEL.to_string(),
                reason: "Previous score exists, but current-week trusted score is missing. Without collection coverage, this is diagnostic only and not treated as cooling.".to_string(),
                source_record_key: None,
            }
        })
        .collect();

    Ok((rows, diagnostics))
}

fn build_momentum_row(
    current_week_start: &str,
    current_week_end: &str,
    previous_week: Option<&(String, String)>,
    current: &ScoreSnapshot,
    previous: Option<&ScoreSnapshot>,
) -> Result<EntityMomentumPreview, String> {
    let current_score = current.score;
    let previous_score = previous.map(|row| row.score);
    let score_delta = round_two(current_score - previous_score.unwrap_or(0.0));
    let score_growth_pct = growth_pct(current_score, previous_score);
    let current_rank = Some(current.rank);
    let previous_rank = previous.map(|row| row.rank);
    let rank_delta = current_rank
        .zip(previous_rank)
        .map(|(current, previous)| previous as i64 - current as i64);
    let current_mentions = current.mentions;
    let previous_mentions = previous.map(|row| row.mentions).unwrap_or(0);
    let mention_delta = current_mentions as i64 - previous_mentions as i64;
    let mention_growth_pct = if previous.is_some() && previous_mentions > 0 {
        Some(round_two(
            mention_delta as f64 / previous_mentions as f64 * 100.0,
        ))
    } else {
        None
    };

    let score_component = directional_component(score_growth_pct, previous.is_some());
    let rank_component = match rank_delta {
        Some(delta) => clamp(50.0 + delta as f64 * 12.5),
        None => 75.0,
    };
    let mention_component = match mention_growth_pct {
        Some(growth) => clamp(50.0 + growth * 0.5),
        None => 75.0,
    };
    let momentum_score =
        round_two(score_component * 0.5 + rank_component * 0.3 + mention_component * 0.2);
    let has_comparable_previous = previous_score.is_some_and(|score| score > 0.0);
    let momentum_label = classify_momentum(
        has_comparable_previous,
        score_growth_pct,
        rank_delta,
        mention_growth_pct,
        previous_mentions,
        momentum_score,
    );
    let reason = momentum_reason(momentum_label, score_growth_pct, rank_delta);
    let factors = MomentumFactorBreakdown {
        score_growth_threshold_pct: SCORE_GROWTH_THRESHOLD_PCT,
        rank_change_threshold: RANK_CHANGE_THRESHOLD,
        mention_growth_threshold_pct: MENTION_GROWTH_THRESHOLD_PCT,
        minimum_previous_mentions: MINIMUM_PREVIOUS_MENTIONS,
        current_score: round_two(current_score),
        previous_score: previous_score.map(round_two),
        score_delta,
        score_growth_pct,
        current_rank,
        previous_rank,
        rank_delta,
        current_mentions,
        previous_mentions,
        mention_delta,
        mention_growth_pct,
        score_component: round_two(score_component),
        rank_component: round_two(rank_component),
        mention_component: round_two(mention_component),
        momentum_score,
        reason: reason.clone(),
    };

    Ok(EntityMomentumPreview {
        momentum_version: ENTITY_MOMENTUM_VERSION.to_string(),
        week_start: current_week_start.to_string(),
        week_end: current_week_end.to_string(),
        previous_week_start: previous_week.map(|week| week.0.clone()),
        previous_week_end: previous_week.map(|week| week.1.clone()),
        entity_id: current.entity_id.clone(),
        canonical_name: current.canonical_name.clone(),
        entity_type: current.entity_type.clone(),
        region: current.region.clone(),
        current_score: round_two(current_score),
        previous_score: previous_score.map(round_two),
        score_delta,
        score_growth_pct,
        current_rank,
        previous_rank,
        rank_delta,
        current_mentions,
        previous_mentions,
        mention_delta,
        mention_growth_pct,
        momentum_score,
        momentum_label: momentum_label.to_string(),
        factor_breakdown_json: serde_json::to_string(&factors)
            .map_err(|error| format!("Momentum factor serialization failed: {error}"))?,
        explanation: reason,
    })
}

fn growth_pct(current: f64, previous: Option<f64>) -> Option<f64> {
    previous
        .filter(|value| *value > 0.0)
        .map(|previous| round_two((current - previous) / previous * 100.0))
}

fn directional_component(growth: Option<f64>, has_previous: bool) -> f64 {
    match growth {
        Some(value) => clamp(50.0 + value),
        None if !has_previous => 75.0,
        None => 50.0,
    }
}

fn classify_momentum(
    has_comparable_previous: bool,
    score_growth_pct: Option<f64>,
    rank_delta: Option<i64>,
    mention_growth_pct: Option<f64>,
    previous_mentions: usize,
    momentum_score: f64,
) -> &'static str {
    if !has_comparable_previous {
        return NEW_SIGNAL_LABEL;
    }

    let mention_baseline_is_sufficient = previous_mentions >= MINIMUM_PREVIOUS_MENTIONS;
    let rising = score_growth_pct.is_some_and(|value| value >= SCORE_GROWTH_THRESHOLD_PCT)
        || rank_delta.is_some_and(|value| value >= RANK_CHANGE_THRESHOLD)
        || (mention_baseline_is_sufficient
            && mention_growth_pct.is_some_and(|value| value >= MENTION_GROWTH_THRESHOLD_PCT));
    let cooling = score_growth_pct.is_some_and(|value| value <= -SCORE_GROWTH_THRESHOLD_PCT)
        || rank_delta.is_some_and(|value| value <= -RANK_CHANGE_THRESHOLD)
        || (mention_baseline_is_sufficient
            && mention_growth_pct.is_some_and(|value| value <= -MENTION_GROWTH_THRESHOLD_PCT));

    match (rising, cooling) {
        (true, false) => RISING_LABEL,
        (false, true) => COOLING_LABEL,
        (true, true) if momentum_score >= 55.0 => RISING_LABEL,
        (true, true) if momentum_score <= 45.0 => COOLING_LABEL,
        _ => STABLE_LABEL,
    }
}

fn momentum_reason(label: &str, score_growth_pct: Option<f64>, rank_delta: Option<i64>) -> String {
    match label {
        NEW_SIGNAL_LABEL => "First trusted score in the comparable weekly window; growth is intentionally left undefined.".to_string(),
        RISING_LABEL => format!(
            "Trusted score is rising: score growth {} and regional rank change {} (positive means improvement).",
            display_percent(score_growth_pct),
            display_delta(rank_delta)
        ),
        COOLING_LABEL => format!(
            "Trusted score is cooling: score growth {} and regional rank change {} (negative means decline).",
            display_percent(score_growth_pct),
            display_delta(rank_delta)
        ),
        _ => format!(
            "Trusted score remains within the neutral band: score growth {} and regional rank change {}.",
            display_percent(score_growth_pct),
            display_delta(rank_delta)
        ),
    }
}

fn display_percent(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.2}%"))
        .unwrap_or_else(|| "not comparable".to_string())
}

fn display_delta(value: Option<i64>) -> String {
    value
        .map(|value| format!("{value:+}"))
        .unwrap_or_else(|| "not comparable".to_string())
}

fn clamp(value: f64) -> f64 {
    value.clamp(0.0, 100.0)
}

fn round_two(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn replace_momentum_rows(
    connection: &Connection,
    week_start: &str,
    rows: &[EntityMomentumPreview],
) -> Result<(), String> {
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| format!("DuckDB momentum transaction failed: {error}"))?;
    if let Err(error) = replace_momentum_rows_in_transaction(&transaction, week_start, rows) {
        let rollback = transaction.rollback();
        return match rollback {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(format!(
                "{error} DuckDB momentum rollback also failed: {rollback_error}"
            )),
        };
    }
    transaction
        .commit()
        .map_err(|error| format!("DuckDB momentum commit failed: {error}"))
}

fn replace_momentum_rows_in_transaction(
    transaction: &Transaction<'_>,
    week_start: &str,
    rows: &[EntityMomentumPreview],
) -> Result<(), String> {
    transaction
        .execute(
            "DELETE FROM entity_momentum_metrics WHERE momentum_version = ?1 AND week_start = CAST(?2 AS DATE)",
            params![ENTITY_MOMENTUM_VERSION, week_start],
        )
        .map_err(|error| format!("DuckDB momentum reset failed: {error}"))?;

    let mut statement = transaction
        .prepare(
            r#"
            INSERT INTO entity_momentum_metrics (
                momentum_version, week_start, week_end, previous_week_start,
                previous_week_end, entity_id, canonical_name, entity_type, region,
                current_score, previous_score, score_delta, score_growth_pct,
                current_rank, previous_rank, rank_delta, current_mentions,
                previous_mentions, mention_delta, mention_growth_pct, momentum_score,
                momentum_label, factor_breakdown_json
            ) VALUES (
                ?1, CAST(?2 AS DATE), CAST(?3 AS DATE), CAST(?4 AS DATE), CAST(?5 AS DATE),
                CAST(?6 AS UUID), ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22, ?23
            )
            "#,
        )
        .map_err(|error| format!("DuckDB momentum insert preparation failed: {error}"))?;

    for row in rows {
        statement
            .execute(params![
                &row.momentum_version,
                &row.week_start,
                &row.week_end,
                &row.previous_week_start,
                &row.previous_week_end,
                &row.entity_id,
                &row.canonical_name,
                &row.entity_type,
                &row.region,
                row.current_score,
                row.previous_score,
                row.score_delta,
                row.score_growth_pct,
                row.current_rank.map(|value| value as i64),
                row.previous_rank.map(|value| value as i64),
                row.rank_delta,
                row.current_mentions as i64,
                row.previous_mentions as i64,
                row.mention_delta,
                row.mention_growth_pct,
                row.momentum_score,
                &row.momentum_label,
                &row.factor_breakdown_json,
            ])
            .map_err(|error| format!("DuckDB momentum insert failed: {error}"))?;
    }
    Ok(())
}

fn load_needs_review_diagnostics(
    connection: &Connection,
    current_week_start: &str,
) -> Result<Vec<MomentumDiagnostic>, String> {
    let mut diagnostics = Vec::new();
    let mut mention_statement = connection
        .prepare(
            r#"
            SELECT agent_name, category, region, identity_resolution_status
            FROM agent_mentions
            WHERE review_status != 'ignored'
                AND (
                    entity_id IS NULL
                    OR identity_resolution_status IS NULL
                    OR identity_resolution_status != 'resolved'
                )
            GROUP BY agent_name, category, region, identity_resolution_status
            ORDER BY agent_name
            "#,
        )
        .map_err(|error| {
            format!("DuckDB momentum mention diagnostic preparation failed: {error}")
        })?;
    let mention_rows = mention_statement
        .query_map([], |row| {
            let status: Option<String> = row.get(3)?;
            Ok(MomentumDiagnostic {
                entity_name: row.get(0)?,
                entity_type: row.get(1)?,
                region: row.get(2)?,
                momentum_label: MOMENTUM_NEEDS_REVIEW_LABEL.to_string(),
                reason: format!(
                    "Identity is {} and cannot enter trusted momentum.",
                    status.unwrap_or_else(|| "unresolved".to_string())
                ),
                source_record_key: None,
            })
        })
        .map_err(|error| format!("DuckDB momentum mention diagnostic query failed: {error}"))?;
    diagnostics.extend(
        mention_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("DuckDB momentum mention diagnostic row failed: {error}"))?,
    );

    let mut external_statement = connection
        .prepare(
            r#"
            SELECT
                COALESCE(records.title, entities.canonical_name, records.source_record_key),
                entities.primary_type,
                links.review_state,
                records.source_record_key
            FROM explainx_records explainx
            JOIN source_records records
                ON records.source_record_id = explainx.source_record_id
            LEFT JOIN source_record_entity_links links
                ON links.source_record_id = records.source_record_id
            LEFT JOIN canonical_entities entities
                ON entities.entity_id = links.entity_id
            WHERE explainx.status = 'active'
                AND (links.link_id IS NULL OR links.review_state IN ('pending', 'ambiguous'))
            ORDER BY records.source_record_key
            "#,
        )
        .map_err(|error| {
            format!("DuckDB momentum external diagnostic preparation failed: {error}")
        })?;
    let external_rows = external_statement
        .query_map([], |row| {
            let review_state: Option<String> = row.get(2)?;
            Ok(MomentumDiagnostic {
                entity_name: row.get(0)?,
                entity_type: row.get(1)?,
                region: None,
                momentum_label: MOMENTUM_NEEDS_REVIEW_LABEL.to_string(),
                reason: format!(
                    "External identity is {} and cannot enter trusted momentum.",
                    review_state.unwrap_or_else(|| "unlinked".to_string())
                ),
                source_record_key: row.get(3)?,
            })
        })
        .map_err(|error| format!("DuckDB momentum external diagnostic query failed: {error}"))?;
    diagnostics.extend(
        external_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("DuckDB momentum external diagnostic row failed: {error}"))?,
    );

    let mut watchlist_statement = connection
        .prepare(
            r#"
            SELECT entities.canonical_name, entities.primary_type, records.source_record_key
            FROM source_record_entity_links links
            JOIN canonical_entities entities ON entities.entity_id = links.entity_id
            JOIN source_records records ON records.source_record_id = links.source_record_id
            WHERE links.review_state = 'approved'
                AND links.relationship_type = 'same_entity'
                AND entities.status = 'active'
                AND NOT EXISTS (
                    SELECT 1
                    FROM cross_source_entity_scores scores
                    WHERE scores.score_version = ?1
                        AND scores.week_start = CAST(?2 AS DATE)
                        AND scores.entity_id = links.entity_id
                )
            ORDER BY entities.canonical_name
            "#,
        )
        .map_err(|error| format!("DuckDB momentum watchlist preparation failed: {error}"))?;
    let watchlist_rows = watchlist_statement
        .query_map(
            params![CROSS_SOURCE_SCORE_VERSION, current_week_start],
            |row| {
                Ok(MomentumDiagnostic {
                    entity_name: row.get(0)?,
                    entity_type: row.get(1)?,
                    region: None,
                    momentum_label: MOMENTUM_NEEDS_REVIEW_LABEL.to_string(),
                    reason: "Registry watchlist has no current trusted conversation score; momentum is unavailable.".to_string(),
                    source_record_key: row.get(2)?,
                })
            },
        )
        .map_err(|error| format!("DuckDB momentum watchlist query failed: {error}"))?;
    diagnostics.extend(
        watchlist_rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("DuckDB momentum watchlist row failed: {error}"))?,
    );

    Ok(diagnostics)
}

fn deduplicate_diagnostics(diagnostics: &mut Vec<MomentumDiagnostic>) {
    diagnostics.sort_by(|left, right| {
        left.entity_name
            .to_lowercase()
            .cmp(&right.entity_name.to_lowercase())
            .then(left.source_record_key.cmp(&right.source_record_key))
            .then(left.region.cmp(&right.region))
            .then(left.momentum_label.cmp(&right.momentum_label))
    });
    diagnostics.dedup_by(|left, right| {
        left.entity_name.eq_ignore_ascii_case(&right.entity_name)
            && left.source_record_key == right.source_record_key
            && left.region == right.region
            && left.momentum_label == right.momentum_label
    });
}

fn select_rows(
    rows: &[EntityMomentumPreview],
    region: Option<&str>,
    label: &str,
    descending: bool,
) -> Vec<EntityMomentumPreview> {
    let mut selected: Vec<_> = rows
        .iter()
        .filter(|row| row.momentum_label == label)
        .filter(|row| region.is_none_or(|region| row.region == region))
        .cloned()
        .collect();
    selected.sort_by(|left, right| {
        let score_order = left
            .momentum_score
            .partial_cmp(&right.momentum_score)
            .unwrap_or(std::cmp::Ordering::Equal);
        let score_order = if descending {
            score_order.reverse()
        } else {
            score_order
        };
        score_order.then(left.canonical_name.cmp(&right.canonical_name))
    });
    selected.truncate(REGION_LIMIT);
    selected
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use duckdb::{params, Connection};

    use super::*;
    use crate::services::duckdb_service;

    static TEST_DATABASE_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn classifies_new_rising_stable_and_cooling_signals() {
        assert_eq!(
            classify_momentum(false, None, None, None, 0, 75.0),
            NEW_SIGNAL_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(25.0), Some(0), Some(0.0), 4, 70.0),
            RISING_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(4.0), Some(0), Some(4.0), 4, 53.0),
            STABLE_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(-25.0), Some(0), Some(-25.0), 4, 30.0),
            COOLING_LABEL
        );
    }

    #[test]
    fn classifies_two_place_rank_changes_directionally() {
        assert_eq!(
            classify_momentum(true, Some(0.0), Some(2), Some(0.0), 4, 65.0),
            RISING_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(0.0), Some(-2), Some(0.0), 4, 35.0),
            COOLING_LABEL
        );
    }

    #[test]
    fn mention_growth_requires_a_minimum_baseline() {
        assert_eq!(
            classify_momentum(true, Some(0.0), Some(0), Some(100.0), 1, 60.0),
            STABLE_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(0.0), Some(0), Some(50.0), 4, 60.0),
            RISING_LABEL
        );
        assert_eq!(
            classify_momentum(true, Some(0.0), Some(0), Some(-50.0), 4, 40.0),
            COOLING_LABEL
        );
    }

    #[test]
    fn missing_previous_score_has_no_infinite_growth() {
        let current = score_snapshot("Claude Code", "global", 70.0, 8, 1);
        let row = build_momentum_row("2026-08-17", "2026-08-23", None, &current, None)
            .expect("new signal should build");
        let factors: MomentumFactorBreakdown =
            serde_json::from_str(&row.factor_breakdown_json).expect("factor payload should parse");

        assert_eq!(row.momentum_label, NEW_SIGNAL_LABEL);
        assert_eq!(row.score_growth_pct, None);
        assert_eq!(row.mention_growth_pct, None);
        assert_eq!(factors.reason, row.explanation);

        let zero_previous = score_snapshot("Claude Code", "global", 0.0, 0, 1);
        let previous_week = ("2026-08-10".to_string(), "2026-08-16".to_string());
        let zero_baseline_row = build_momentum_row(
            "2026-08-17",
            "2026-08-23",
            Some(&previous_week),
            &current,
            Some(&zero_previous),
        )
        .expect("zero baseline should build");
        assert_eq!(zero_baseline_row.momentum_label, NEW_SIGNAL_LABEL);
        assert_eq!(zero_baseline_row.score_growth_pct, None);
    }

    #[test]
    fn previous_only_score_is_diagnostic_without_collection_coverage() {
        with_test_database("previous-only-diagnostic", |database_path| {
            let connection = Connection::open(database_path).expect("test database should open");
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Caveman",
                "global",
                "2026-08-10",
                "2026-08-16",
                60.0,
                6,
            );
            insert_score(
                &connection,
                "22222222-2222-2222-2222-222222222222",
                "Claude Code",
                "global",
                "2026-08-17",
                "2026-08-23",
                65.0,
                8,
            );
            drop(connection);

            let result = aggregate_entity_momentum_metrics()
                .expect("coverage-safe momentum aggregation should pass");

            assert_eq!(result.rows_generated, 1);
            assert_eq!(result.cooling_rows, 0);
            assert_eq!(result.needs_review_rows, 1);
            let diagnostic = result
                .needs_review
                .iter()
                .find(|item| item.entity_name == "Caveman")
                .expect("previous-only entity should be diagnostic");
            assert_eq!(diagnostic.momentum_label, MISSING_CURRENT_OBSERVATION_LABEL);
            assert_eq!(diagnostic.region.as_deref(), Some("global"));
            assert!(diagnostic.reason.contains("Without collection coverage"));
            assert!(diagnostic.reason.contains("not treated as cooling"));

            let connection = Connection::open(database_path).expect("test database should reopen");
            let persisted_previous_only: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM entity_momentum_metrics WHERE entity_id = CAST('11111111-1111-1111-1111-111111111111' AS UUID) AND week_start = CAST('2026-08-17' AS DATE)",
                    [],
                    |row| row.get(0),
                )
                .expect("previous-only persistence count should load");
            assert_eq!(persisted_previous_only, 0);
        });
    }

    #[test]
    fn aggregates_regions_idempotently_without_mutating_source_tables() {
        with_test_database("aggregate-regions", |database_path| {
            let connection = Connection::open(database_path).expect("test database should open");
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-10",
                "2026-08-16",
                40.0,
                4,
            );
            insert_score(
                &connection,
                "22222222-2222-2222-2222-222222222222",
                "Ponytail",
                "global",
                "2026-08-10",
                "2026-08-16",
                50.0,
                5,
            );
            insert_score(
                &connection,
                "33333333-3333-3333-3333-333333333333",
                "Caveman",
                "global",
                "2026-08-10",
                "2026-08-16",
                60.0,
                6,
            );
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "indonesia",
                "2026-08-10",
                "2026-08-16",
                45.0,
                3,
            );
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-17",
                "2026-08-23",
                60.0,
                8,
            );
            insert_score(
                &connection,
                "22222222-2222-2222-2222-222222222222",
                "Ponytail",
                "global",
                "2026-08-17",
                "2026-08-23",
                49.0,
                5,
            );
            insert_score(
                &connection,
                "33333333-3333-3333-3333-333333333333",
                "Caveman",
                "global",
                "2026-08-17",
                "2026-08-23",
                58.0,
                5,
            );
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "indonesia",
                "2026-08-17",
                "2026-08-23",
                46.0,
                3,
            );
            insert_score(
                &connection,
                "44444444-4444-4444-4444-444444444444",
                "Cline",
                "indonesia",
                "2026-08-17",
                "2026-08-23",
                35.0,
                2,
            );
            connection.execute("INSERT INTO weekly_agent_metrics (week_start, week_end, region, agent_name, category, mentions, positive_count, neutral_count, negative_count, mixed_count, cost_not_mentioned_count, cost_positive_count, cost_negative_boros_count, cost_mixed_count, positive_pct, negative_pct, cost_negative_boros_pct, trend_score) VALUES (CAST('2026-08-17' AS DATE), CAST('2026-08-23' AS DATE), 'global', 'Legacy Agent', 'coding_agent', 1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 10)", []).expect("legacy metric should insert");
            connection.execute("INSERT INTO weekly_entity_metrics (week_start, week_end, entity_id, canonical_name, entity_type, region, mention_count, trend_score) VALUES (CAST('2026-08-17' AS DATE), CAST('2026-08-23' AS DATE), CAST('11111111-1111-1111-1111-111111111111' AS UUID), 'Claude Code', 'agent_tool', 'global', 8, 60)", []).expect("canonical metric should insert");
            drop(connection);

            let first =
                aggregate_entity_momentum_metrics().expect("first momentum build should pass");
            let second =
                aggregate_entity_momentum_metrics().expect("second momentum build should pass");

            assert_eq!(first.rows_generated, 5);
            assert_eq!(second.rows_generated, 5);
            assert!(first
                .top_rising_global
                .iter()
                .any(|row| row.canonical_name == "Claude Code"));
            assert!(first
                .new_signals
                .iter()
                .any(|row| row.canonical_name == "Cline" && row.region == "indonesia"));
            let indonesia_claude = first
                .stable
                .iter()
                .find(|row| row.canonical_name == "Claude Code" && row.region == "indonesia")
                .expect("Indonesia row should remain separate");
            assert_eq!(indonesia_claude.current_score, 46.0);

            let connection = Connection::open(database_path).expect("test database should reopen");
            let momentum_count: i64 = connection
                .query_row("SELECT COUNT(*) FROM entity_momentum_metrics", [], |row| {
                    row.get(0)
                })
                .expect("momentum count should load");
            let source_score_count: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM cross_source_entity_scores",
                    [],
                    |row| row.get(0),
                )
                .expect("score count should load");
            let weekly_agent_count: i64 = connection
                .query_row("SELECT COUNT(*) FROM weekly_agent_metrics", [], |row| {
                    row.get(0)
                })
                .expect("weekly agent count should load");
            let weekly_entity_count: i64 = connection
                .query_row("SELECT COUNT(*) FROM weekly_entity_metrics", [], |row| {
                    row.get(0)
                })
                .expect("weekly entity count should load");
            assert_eq!(momentum_count, 5);
            assert_eq!(source_score_count, 9);
            assert_eq!(weekly_agent_count, 1);
            assert_eq!(weekly_entity_count, 1);
        });
    }

    #[test]
    fn unresolved_identity_is_diagnostic_and_not_persisted_as_momentum() {
        with_test_database("needs-review-diagnostic", |database_path| {
            let connection = Connection::open(database_path).expect("test database should open");
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-17",
                "2026-08-23",
                60.0,
                8,
            );
            connection
                .execute(
                    "INSERT INTO threads_posts_raw (post_id, text, raw_json) VALUES ('momentum-review-post', 'NovaForge launch', '{}')",
                    [],
                )
                .expect("diagnostic raw post should insert");
            connection
                .execute(
                    "INSERT INTO agent_mentions (mention_id, post_id, agent_name, category, needs_review, review_status, identity_resolution_status, region) VALUES ('momentum-review-mention', 'momentum-review-post', 'NovaForge', 'unknown_candidate', TRUE, 'pending', 'missing_alias', 'global')",
                    [],
                )
                .expect("diagnostic mention should insert");
            drop(connection);

            let result = aggregate_entity_momentum_metrics()
                .expect("momentum diagnostic aggregation should pass");

            assert_eq!(result.rows_generated, 1);
            assert!(result
                .needs_review
                .iter()
                .any(|item| item.entity_name == "NovaForge"));
            let connection = Connection::open(database_path).expect("test database should reopen");
            let persisted_needs_review: i64 = connection
                .query_row(
                    "SELECT COUNT(*) FROM entity_momentum_metrics WHERE momentum_label = 'needs_review'",
                    [],
                    |row| row.get(0),
                )
                .expect("diagnostic persistence count should load");
            assert_eq!(persisted_needs_review, 0);
        });
    }

    #[test]
    fn nonconsecutive_history_is_not_used_as_previous_week() {
        with_test_database("nonconsecutive-week", |database_path| {
            let connection = Connection::open(database_path).expect("test database should open");
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-03",
                "2026-08-09",
                40.0,
                4,
            );
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-17",
                "2026-08-23",
                60.0,
                8,
            );
            drop(connection);

            let result = aggregate_entity_momentum_metrics()
                .expect("nonconsecutive momentum aggregation should pass");

            assert_eq!(result.previous_week_start, None);
            assert_eq!(result.new_signal_rows, 1);
            assert_eq!(result.new_signals[0].score_growth_pct, None);
        });
    }

    #[test]
    fn failed_rebuild_rolls_back_existing_momentum_rows() {
        with_test_database("rollback", |database_path| {
            let connection = Connection::open(database_path).expect("test database should open");
            insert_score(
                &connection,
                "11111111-1111-1111-1111-111111111111",
                "Claude Code",
                "global",
                "2026-08-17",
                "2026-08-23",
                60.0,
                8,
            );
            drop(connection);
            let result = aggregate_entity_momentum_metrics()
                .expect("initial momentum aggregation should pass");
            let mut invalid_row = result.new_signals[0].clone();
            invalid_row.region = "unknown".to_string();

            let connection = Connection::open(database_path).expect("test database should reopen");
            let error = replace_momentum_rows(&connection, "2026-08-17", &[invalid_row])
                .expect_err("invalid region should fail the rebuild");
            assert!(error.contains("momentum insert failed"));
            let persisted_name: String = connection
                .query_row(
                    "SELECT canonical_name FROM entity_momentum_metrics WHERE week_start = CAST('2026-08-17' AS DATE)",
                    [],
                    |row| row.get(0),
                )
                .expect("previous momentum row should survive rollback");
            assert_eq!(persisted_name, "Claude Code");
        });
    }

    fn score_snapshot(
        name: &str,
        region: &str,
        score: f64,
        mentions: usize,
        rank: usize,
    ) -> ScoreSnapshot {
        ScoreSnapshot {
            entity_id: "11111111-1111-1111-1111-111111111111".to_string(),
            canonical_name: name.to_string(),
            entity_type: "agent_tool".to_string(),
            region: region.to_string(),
            score,
            mentions,
            rank,
        }
    }

    fn insert_score(
        connection: &Connection,
        entity_id: &str,
        name: &str,
        region: &str,
        week_start: &str,
        week_end: &str,
        score: f64,
        mentions: usize,
    ) {
        connection
            .execute(
                r#"
            INSERT INTO cross_source_entity_scores (
                score_version, week_start, week_end, entity_id, canonical_name, entity_type,
                region, mention_count, approved_registry_record_count, conversation_source_count,
                mention_count_score, sentiment_score, cost_signal_score, region_signal_score,
                conversation_score, registry_score, source_diversity_score,
                review_confidence_score, recency_score, cost_adjustment,
                sentiment_adjustment, cross_source_score, ranking_label,
                factor_breakdown_json, source_evidence_json
            ) VALUES (
                ?1, CAST(?2 AS DATE), CAST(?3 AS DATE), CAST(?4 AS UUID), ?5, 'agent_tool',
                ?6, ?7, 0, 1, 50, 50, 50, 100, 50, 0, 33.33, 0, 100, 0, 0, ?8,
                'trusted_ranking', '{}', '{}'
            )
            "#,
                params![
                    CROSS_SOURCE_SCORE_VERSION,
                    week_start,
                    week_end,
                    entity_id,
                    name,
                    region,
                    mentions as i64,
                    score
                ],
            )
            .expect("cross-source fixture row should insert");
    }

    fn with_test_database<F>(name: &str, test: F)
    where
        F: FnOnce(&Path),
    {
        let database_path = test_database_path(name);
        cleanup_database_files(&database_path);
        let _database_path_guard =
            crate::utils::config::set_test_database_path(database_path.clone());
        duckdb_service::initialize_database().expect("test database should initialize");
        test(&database_path);
        cleanup_database_files(&database_path);
    }

    fn test_database_path(name: &str) -> PathBuf {
        let sequence = TEST_DATABASE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "ai-agent-trend-radar-momentum-{name}-{}-{sequence}.duckdb",
            std::process::id()
        ))
    }

    fn cleanup_database_files(path: &Path) {
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(path.with_extension("duckdb.wal"));
        let _ = fs::remove_file(path.with_extension("duckdb.tmp"));
    }
}
