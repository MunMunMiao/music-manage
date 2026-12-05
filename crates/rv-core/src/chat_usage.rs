//! Token usage extracted from TanStack and AG-UI `RUN_FINISHED` chunks.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTurnUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::wire::present"
    )]
    pub reasoning_tokens: Option<u64>,
}

fn non_negative_finite(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() && value >= 0.0 => value,
        _ => 0.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct TokenCounts {
    input: f64,
    output: f64,
    reasoning: f64,
}

// Counts come from non-negative finite inputs and sums can only overflow to infinity.
impl Eq for TokenCounts {}

impl TokenCounts {
    fn into_usage(self) -> ChatTurnUsage {
        let reasoning = self.reasoning as u64;
        ChatTurnUsage {
            input_tokens: self.input as u64,
            output_tokens: self.output as u64,
            reasoning_tokens: (reasoning > 0).then_some(reasoning),
        }
    }
}

fn number_field(object: &Map<String, Value>, key: &str) -> Result<f64, ()> {
    match object.get(key) {
        None => Ok(0.0),
        Some(Value::Null) => Err(()),
        Some(value) => value
            .as_f64()
            .map(|number| non_negative_finite(Some(number)))
            .ok_or(()),
    }
}

fn parse_token_usage(value: &Value) -> Option<TokenCounts> {
    let object = value.as_object()?;
    let prompt = object.get("promptTokens")?.as_f64()?;
    let completion = object.get("completionTokens")?.as_f64()?;
    let mut reasoning = 0.0;
    if let Some(details) = object.get("completionTokensDetails") {
        if details.is_null() {
            return None;
        }
        let details = details.as_object()?;
        if details.contains_key("reasoningTokens") {
            reasoning = number_field(details, "reasoningTokens").ok()?;
        }
    }
    Some(TokenCounts {
        input: non_negative_finite(Some(prompt)),
        output: non_negative_finite(Some(completion)),
        reasoning,
    })
}

fn leftover_reasoning(metadata: Option<&Value>) -> f64 {
    non_negative_finite(metadata.and_then(|value| {
        value
            .get("tanstack")?
            .get("usage")?
            .get("completionTokensDetails")?
            .get("reasoningTokens")?
            .as_f64()
    }))
}

fn parse_spec_array(value: &Value, metadata: Option<&Value>) -> Option<TokenCounts> {
    let entries = value.as_array()?;
    if entries.is_empty() {
        return None;
    }
    let mut counts = TokenCounts::default();
    for entry in entries {
        let object = entry.as_object()?;
        counts.input += number_field(object, "inputTokens").ok()?;
        counts.output += number_field(object, "outputTokens").ok()?;
        counts.reasoning += number_field(object, "reasoningTokens").ok()?;
    }
    if counts.reasoning == 0.0 {
        counts.reasoning = leftover_reasoning(metadata);
    }
    Some(counts)
}

pub fn extract_usage_from_run_finished_chunk(
    usage_value: Option<&Value>,
    metadata: Option<&Value>,
) -> Option<ChatTurnUsage> {
    extract_token_counts(usage_value, metadata).map(TokenCounts::into_usage)
}

fn extract_token_counts(
    usage_value: Option<&Value>,
    metadata: Option<&Value>,
) -> Option<TokenCounts> {
    let usage_value = usage_value?;
    if let Some(parsed) = parse_token_usage(usage_value) {
        return Some(parsed);
    }
    parse_spec_array(usage_value, metadata)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunUsageAccumulator {
    chunks: TokenCounts,
    input_tokens: u64,
    output_tokens: u64,
    reasoning_tokens: u64,
}

impl RunUsageAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_chunk(&mut self, usage_value: Option<&Value>, metadata: Option<&Value>) {
        let Some(extracted) = extract_token_counts(usage_value, metadata) else {
            return;
        };
        self.chunks.input += extracted.input;
        self.chunks.output += extracted.output;
        self.chunks.reasoning += extracted.reasoning;
    }

    pub fn add_usage(&mut self, usage: &ChatTurnUsage) {
        self.input_tokens = self.input_tokens.saturating_add(usage.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(usage.output_tokens);
        self.reasoning_tokens = self
            .reasoning_tokens
            .saturating_add(usage.reasoning_tokens.unwrap_or(0));
    }

    pub fn to_usage(&self) -> Option<ChatTurnUsage> {
        let chunks = self.chunks.into_usage();
        let input = self.input_tokens.saturating_add(chunks.input_tokens);
        let output = self.output_tokens.saturating_add(chunks.output_tokens);
        let reasoning = self
            .reasoning_tokens
            .saturating_add(chunks.reasoning_tokens.unwrap_or(0));
        (input > 0 || output > 0 || reasoning > 0).then_some(ChatTurnUsage {
            input_tokens: input,
            output_tokens: output,
            reasoning_tokens: (reasoning > 0).then_some(reasoning),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_tanstack_and_spec_usage() {
        let tanstack = json!({
            "promptTokens": 3,
            "completionTokens": 4,
            "completionTokensDetails": { "reasoningTokens": 2 }
        });
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&tanstack), None),
            Some(ChatTurnUsage {
                input_tokens: 3,
                output_tokens: 4,
                reasoning_tokens: Some(2),
            })
        );

        let negative = json!({ "promptTokens": -5.0, "completionTokens": 1.9, "completionTokensDetails": { "reasoningTokens": 0 } });
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&negative), None),
            Some(ChatTurnUsage {
                input_tokens: 0,
                output_tokens: 1,
                reasoning_tokens: None,
            })
        );

        assert_eq!(extract_usage_from_run_finished_chunk(None, None), None);
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&json!([])), None),
            None
        );
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&json!({"promptTokens": 1})), None),
            None
        );

        let spec = json!([
            { "inputTokens": 1, "outputTokens": 2 },
            { "inputTokens": 3, "outputTokens": 4, "reasoningTokens": -1 }
        ]);
        let metadata = json!({
            "tanstack": { "usage": { "completionTokensDetails": { "reasoningTokens": 7 } } }
        });
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&spec), Some(&metadata)),
            Some(ChatTurnUsage {
                input_tokens: 4,
                output_tokens: 6,
                reasoning_tokens: Some(7),
            })
        );

        let with_reasoning = json!([{ "inputTokens": 1, "outputTokens": 1, "reasoningTokens": 5 }]);
        assert_eq!(
            extract_usage_from_run_finished_chunk(Some(&with_reasoning), Some(&metadata))
                .unwrap()
                .reasoning_tokens,
            Some(5)
        );
    }

    #[test]
    fn accumulator_sums_chunks_and_direct_usage() {
        let mut acc = RunUsageAccumulator::new();
        acc.add_chunk(None, None);
        assert_eq!(acc.to_usage(), None);
        acc.add_chunk(
            Some(&json!({ "promptTokens": 2, "completionTokens": 3, "completionTokensDetails": { "reasoningTokens": 1 } })),
            None,
        );
        acc.add_usage(&ChatTurnUsage {
            input_tokens: 4,
            output_tokens: 0,
            reasoning_tokens: None,
        });
        assert_eq!(
            acc.to_usage(),
            Some(ChatTurnUsage {
                input_tokens: 6,
                output_tokens: 3,
                reasoning_tokens: Some(1),
            })
        );
    }

    #[test]
    fn spec_sums_fractions_before_rounding_and_reasoning_fallback() {
        let metadata = json!({
            "tanstack": { "usage": { "completionTokensDetails": { "reasoningTokens": 7 } } }
        });
        let entry = json!({ "inputTokens": 0.75, "outputTokens": 1.75, "reasoningTokens": 0.75 });
        for (entries, expected) in [
            (json!([entry]), (0, 1, None)),
            (json!([entry, entry]), (1, 3, Some(1))),
        ] {
            let usage =
                extract_usage_from_run_finished_chunk(Some(&entries), Some(&metadata)).unwrap();
            assert_eq!(
                (
                    usage.input_tokens,
                    usage.output_tokens,
                    usage.reasoning_tokens
                ),
                expected
            );
        }
    }

    #[test]
    fn accumulator_sums_fractional_tokens_across_chunk_formats() {
        let mut acc = RunUsageAccumulator::new();
        acc.add_chunk(
            Some(&json!({
                "promptTokens": 0.75,
                "completionTokens": 0.75,
                "completionTokensDetails": { "reasoningTokens": 0.75 }
            })),
            None,
        );
        assert_eq!(acc.to_usage(), None);
        acc.add_chunk(
            Some(&json!([{ "inputTokens": 0.75, "outputTokens": 0.75, "reasoningTokens": 0.75 }])),
            None,
        );
        assert_eq!(
            acc.to_usage(),
            Some(ChatTurnUsage {
                input_tokens: 1,
                output_tokens: 1,
                reasoning_tokens: Some(1),
            })
        );
    }

    #[test]
    fn to_usage_saturates_u64_max_instead_of_overflowing() {
        let mut acc = RunUsageAccumulator::new();
        acc.add_usage(&ChatTurnUsage {
            input_tokens: u64::MAX,
            output_tokens: 1,
            reasoning_tokens: Some(2),
        });
        let usage = acc.to_usage().expect("saturated total is non-zero");
        assert_eq!(usage.input_tokens, u64::MAX);
        assert_eq!(usage.output_tokens, 1);
        assert_eq!(usage.reasoning_tokens, Some(2));
    }
}
