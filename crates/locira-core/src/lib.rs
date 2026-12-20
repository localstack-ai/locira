pub mod ambient;
pub mod attention;
pub mod belief;
pub mod brains;
pub mod config;
pub mod contamination;
pub mod dream_sandbox;
pub mod mastery;
pub mod model_probe;
pub mod region;
pub mod researcher;
pub mod router;
pub mod rsi;
pub mod scrubber;
pub mod sleep_llm;
pub mod telemetry;
pub mod traits;
pub mod types;
pub mod vector;

pub use config::LociraConfig;
pub use researcher::LeadResearcher;
pub use router::{Intent, IntentRouter};
pub use telemetry::HttpTelemetrySink;
pub use traits::{
    AuthTenantPolicy, InferenceProvider, LocalSingleUserPolicy, NoopTelemetry, StorageBackend,
    TelemetrySink,
};
pub use types::*;

/// Returns true for common English filler/stop words so FTS5, hashing vectors,
/// and CPU reranking keep rare entities and trailing nouns in long questions.
pub fn is_english_stopword(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "of"
            | "to"
            | "in"
            | "on"
            | "at"
            | "for"
            | "by"
            | "with"
            | "from"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "do"
            | "does"
            | "did"
            | "have"
            | "has"
            | "had"
            | "me"
            | "my"
            | "you"
            | "your"
            | "we"
            | "our"
            | "it"
            | "its"
            | "this"
            | "that"
            | "these"
            | "those"
            | "what"
            | "which"
            | "who"
            | "whom"
            | "when"
            | "where"
            | "why"
            | "how"
            | "many"
            | "much"
            | "there"
            | "about"
            | "into"
            | "can"
            | "could"
            | "would"
            | "should"
            | "will"
            | "just"
            | "some"
            | "any"
            | "than"
            | "then"
            | "also"
    )
}
