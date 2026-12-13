//! AI provider abstraction (Ollama live; OpenAI/Gemini stubs).

pub mod agents;
pub mod error;
pub mod grounding;
pub mod ollama;
pub mod provider;
pub mod settings;
pub mod stubs;
pub mod types;

pub use agents::AgentOrchestrator;
pub use error::{AiError, Result};
pub use grounding::{
    classify_rsi, compare_f64, rsi_evidence, sanitize_agent_evidence, validate_numerical_claims,
    ComparisonResult, NumericalEvidence,
};
pub use ollama::OllamaProvider;
pub use provider::AiProvider;
pub use settings::{AiRuntimeSettings, SharedAiSettings};
pub use stubs::{GeminiProvider, OpenAiProvider};
pub use types::*;
