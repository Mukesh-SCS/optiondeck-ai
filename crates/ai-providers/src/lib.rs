//! AI provider abstraction (Ollama live; OpenAI/Gemini stubs).

pub mod agents;
pub mod error;
pub mod ollama;
pub mod provider;
pub mod settings;
pub mod stubs;
pub mod types;

pub use agents::AgentOrchestrator;
pub use error::{AiError, Result};
pub use ollama::OllamaProvider;
pub use provider::AiProvider;
pub use settings::{AiRuntimeSettings, SharedAiSettings};
pub use stubs::{GeminiProvider, OpenAiProvider};
pub use types::*;
