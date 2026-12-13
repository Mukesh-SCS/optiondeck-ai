//! AI provider abstraction (Ollama + Gemini; OpenAI stub).

pub mod agents;
pub mod error;
pub mod gemini;
pub mod grounding;
pub mod ollama;
pub mod provider;
pub mod registry;
pub mod secrets;
pub mod settings;
pub mod stubs;
pub mod types;

pub use agents::AgentOrchestrator;
pub use error::{AiError, Result};
pub use gemini::GeminiProvider;
pub use grounding::{
    classify_rsi, compare_f64, rsi_evidence, sanitize_agent_evidence, validate_numerical_claims,
    ComparisonResult, NumericalEvidence,
};
pub use ollama::OllamaProvider;
pub use provider::AiProvider;
pub use registry::{OfflineProvider, ProviderRegistry};
pub use secrets::{GeminiKeyStatus, SecretStore};
pub use settings::{AiRuntimeSettings, AnalysisMode, SharedAiSettings};
pub use stubs::OpenAiProvider;
pub use types::{AgentProgressEvent, *};
