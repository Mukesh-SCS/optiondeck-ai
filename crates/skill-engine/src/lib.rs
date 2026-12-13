//! Native Trader Skill workflow engine for OptionDesk AI.
//! Deterministic calculations live here; SKILL.md files guide optional Ollama explanations.

pub mod clocks;
pub mod decision;
pub mod entry;
pub mod exit;
pub mod mtf;
pub mod opening_range;
pub mod pipeline;
pub mod regime;
pub mod registry;
pub mod risk_gate;
pub mod scanner;
pub mod schemas;
pub mod signals;

pub use clocks::{
    completed_candles_only, is_candle_complete, EvaluationClocks, CANONICAL_SETUP_MINUTES,
};
pub use decision::{evaluate_decision, DecisionSnapshot};
pub use entry::{evaluate_entry, EntryState};
pub use exit::{build_underlying_plan, UnderlyingTradePlan};
pub use mtf::{analyze_multi_timeframe, MultiTimeframeContext};
pub use pipeline::{run_pipeline, PipelineOutput, PipelineParams};
pub use regime::{classify_regime_detailed, RegimeReport};
pub use registry::{SkillDefinition, SkillRegistry};
pub use risk_gate::{evaluate_live_eligibility, LiveEligibility, RiskInputs, RiskReasonCode};
pub use scanner::{scan_market, ScanHit, ScannerConfig};
pub use schemas::*;
pub use signals::{SignalRecord, SignalStore, SignalTransition};
