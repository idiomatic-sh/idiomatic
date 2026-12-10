//! Trait conversions kept beside `compare::types`.
use super::{AliasName, AliasSpelling};

impl From<AliasSpelling> for AliasName {
    fn from(value: AliasSpelling) -> Self {
        Self(value)
    }
}
impl From<AliasName> for AliasSpelling {
    fn from(value: AliasName) -> Self {
        value.0
    }
}
impl AsRef<str> for AliasName {
    fn as_ref(&self) -> &str {
        &self.0.0
    }
}
