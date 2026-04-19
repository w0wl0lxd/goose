use serde::{Deserialize, Serialize};

/// CacheControlEphemeral specifies that content should be ephemeral, meaning it should
/// not be cached or persisted beyond the immediate request.
///
/// This is useful for sensitive information that shouldn't be stored long-term.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CacheControlEphemeral {
    /// The type is always "ephemeral" for this struct
    #[serde(default = "default_type")]
    pub r#type: String,
}

fn default_type() -> String {
    "ephemeral".to_string()
}

impl CacheControlEphemeral {
    /// Creates a new CacheControlEphemeral instance
    pub fn new() -> Self {
        Self {
            r#type: default_type(),
        }
    }
}

impl Default for CacheControlEphemeral {
    fn default() -> Self {
        Self::new()
    }
}

/// Fluent alias for authoring cache-control breakpoints.
///
/// Mirrors Anthropic's public SDK ergonomics:
///
/// ```no_run
/// use anthropic_rs::{CacheControl, TextBlock};
/// let block = TextBlock::new("system").with_cache_control(CacheControl::ephemeral());
/// ```
pub struct CacheControl;

impl CacheControl {
    /// Produce an ephemeral (prompt-caching) breakpoint.
    #[must_use]
    pub fn ephemeral() -> CacheControlEphemeral {
        CacheControlEphemeral::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialization() {
        let cache_control = CacheControlEphemeral::new();

        let json = serde_json::to_value(&cache_control).unwrap();
        let expected = serde_json::json!({"type": "ephemeral"});

        assert_eq!(json, expected);
    }

    #[test]
    fn deserialization() {
        let json = serde_json::json!({"type": "ephemeral"});
        let cache_control: CacheControlEphemeral = serde_json::from_value(json).unwrap();

        assert_eq!(cache_control.r#type, "ephemeral");
    }
}
