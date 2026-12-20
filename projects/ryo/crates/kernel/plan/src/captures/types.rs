//! Plain data types for source-match capture bindings.
use ryo_operators::operands::types::CapturedText;

/// Ordered capture group to output column bindings.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapturedTexts(pub Vec<CapturedText>);
