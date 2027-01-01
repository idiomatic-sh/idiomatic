//! Transparent representation conversions for `ir_ids` leaf newtypes.

use super::{StarAttr, StarText};

impl AsRef<str> for StarAttr<'_> {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl AsRef<str> for StarText {
    fn as_ref(&self) -> &str {
        self.0.as_ref()
    }
}
