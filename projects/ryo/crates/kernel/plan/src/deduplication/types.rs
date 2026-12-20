//! Plain data types for deduplicated call arguments.
use ryo_ryoql::query_syntax::types::Argument;

/// Deduplicated call arguments in first-name order, keeping each name's last value.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeduplicatedArgs<'a>(pub Vec<&'a Argument>);
