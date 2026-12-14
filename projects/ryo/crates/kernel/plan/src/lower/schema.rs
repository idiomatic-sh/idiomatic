//! Checked rule identifiers.
use super::errors::RuleIdSchemaError;
use super::types::WrittenText;

/// Private backing storage for [`RuleId`].
#[derive(Clone, Debug, PartialOrd, Ord, PartialEq, Eq, Hash)]
pub(crate) struct RuleIdText(String);

impl From<String> for RuleIdText {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl AsRef<str> for RuleIdText {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// A validated non-blank rule identifier.
#[derive(Clone, Debug, PartialOrd, Ord, PartialEq, Eq, Hash)]
pub struct RuleId(RuleIdText);

impl From<RuleIdText> for RuleId {
    fn from(value: RuleIdText) -> Self {
        Self(value)
    }
}

impl AsRef<RuleIdText> for RuleId {
    fn as_ref(&self) -> &RuleIdText {
        &self.0
    }
}

impl TryFrom<WrittenText> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(value: WrittenText) -> Result<Self, Self::Error> {
        let text = String::from(value);
        if text.trim().is_empty() {
            Err(RuleIdSchemaError::Blank)
        } else {
            Ok(Self(RuleIdText::from(text)))
        }
    }
}
