use serde::{Deserialize, Serialize};

pub const ENTITY_MOMENTUM_VERSION: &str = "entity-momentum-v1-proposal";
pub const NEW_SIGNAL_LABEL: &str = "new_signal";
pub const RISING_LABEL: &str = "rising";
pub const STABLE_LABEL: &str = "stable";
pub const COOLING_LABEL: &str = "cooling";
pub const MOMENTUM_NEEDS_REVIEW_LABEL: &str = "needs_review";
pub const MISSING_CURRENT_OBSERVATION_LABEL: &str = "missing_current_observation";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct MomentumFactorBreakdown {
    pub score_growth_threshold_pct: f64,
    pub rank_change_threshold: i64,
    pub mention_growth_threshold_pct: f64,
    pub minimum_previous_mentions: usize,
    pub current_score: f64,
    pub previous_score: Option<f64>,
    pub score_delta: f64,
    pub score_growth_pct: Option<f64>,
    pub current_rank: Option<usize>,
    pub previous_rank: Option<usize>,
    pub rank_delta: Option<i64>,
    pub current_mentions: usize,
    pub previous_mentions: usize,
    pub mention_delta: i64,
    pub mention_growth_pct: Option<f64>,
    pub score_component: f64,
    pub rank_component: f64,
    pub mention_component: f64,
    pub momentum_score: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityMomentumPreview {
    pub momentum_version: String,
    pub week_start: String,
    pub week_end: String,
    pub previous_week_start: Option<String>,
    pub previous_week_end: Option<String>,
    pub entity_id: String,
    pub canonical_name: String,
    pub entity_type: String,
    pub region: String,
    pub current_score: f64,
    pub previous_score: Option<f64>,
    pub score_delta: f64,
    pub score_growth_pct: Option<f64>,
    pub current_rank: Option<usize>,
    pub previous_rank: Option<usize>,
    pub rank_delta: Option<i64>,
    pub current_mentions: usize,
    pub previous_mentions: usize,
    pub mention_delta: i64,
    pub mention_growth_pct: Option<f64>,
    pub momentum_score: f64,
    pub momentum_label: String,
    pub factor_breakdown_json: String,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct MomentumDiagnostic {
    pub entity_name: String,
    pub entity_type: Option<String>,
    pub region: Option<String>,
    pub momentum_label: String,
    pub reason: String,
    pub source_record_key: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityMomentumAggregationResult {
    pub momentum_version: String,
    pub week_start: Option<String>,
    pub week_end: Option<String>,
    pub previous_week_start: Option<String>,
    pub previous_week_end: Option<String>,
    pub rows_generated: usize,
    pub rising_rows: usize,
    pub stable_rows: usize,
    pub cooling_rows: usize,
    pub new_signal_rows: usize,
    pub needs_review_rows: usize,
    pub top_rising_global: Vec<EntityMomentumPreview>,
    pub top_rising_indonesia: Vec<EntityMomentumPreview>,
    pub cooling: Vec<EntityMomentumPreview>,
    pub new_signals: Vec<EntityMomentumPreview>,
    pub stable: Vec<EntityMomentumPreview>,
    pub needs_review: Vec<MomentumDiagnostic>,
    pub message: String,
}
