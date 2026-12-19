//! A deterministic stand-in for the shared adapter contract.
use super::super::interface::ConditionsOutboundPort;
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::rust_targets::types::Platform;

/// Canonical spellings for the condition contract and literal platform names.
pub(crate) struct ConditionsFake;
impl ConditionsOutboundPort for ConditionsFake {
    fn show(&self, platform: &Platform) -> PlatformCondition {
        let source = platform.0.trim();
        if !source.starts_with("cfg(") || !source.ends_with(')') {
            return PlatformCondition(source.into());
        }
        let mut normalized = String::new();
        let mut quoted = false;
        let mut depth = 0_i32;
        // Cargo reads a quoted value up to the next quote, with no escape processing.
        let mut value_closed = false;
        for (offset, token) in source.char_indices() {
            if value_closed && !token.is_whitespace() && !matches!(token, ',' | ')') {
                return PlatformCondition(source.into());
            }
            match token {
                '"' => {
                    value_closed = quoted;
                    quoted = !quoted;
                    normalized.push(token);
                }
                _ if quoted => normalized.push(token),
                '(' => {
                    depth += 1_i32;
                    normalized.push(token);
                }
                ')' => {
                    depth -= 1_i32;
                    if depth < 0_i32 || (depth == 0_i32 && offset + 1 != source.len()) {
                        return PlatformCondition(source.into());
                    }
                    normalized.push(token);
                }
                ',' => {
                    value_closed = false;
                    normalized.push_str(", ");
                }
                '=' => normalized.push_str(" = "),
                _ if token.is_whitespace() => {}
                _ => normalized.push(token),
            }
        }
        if quoted || depth != 0_i32 {
            return PlatformCondition(source.into());
        }
        PlatformCondition(normalized.into_boxed_str())
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
