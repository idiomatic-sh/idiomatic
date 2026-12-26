//! Data for assigning grammar roles to Rust syntax elements.
use crate::domain::labels::types::{Closing, Following, Precedence};

/// Context required to assign a role independently of parser storage.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SiblingContext {
    /// Position among non-attribute grammar nodes.
    pub(crate) prior: Precedence,
    /// Position among token trees in a macro definition.
    pub(crate) trees: Precedence,
    /// Position relative to the last grammar child.
    pub(crate) closing: Closing,
    /// Position relative to an operator or branch keyword.
    pub(crate) separator: Following,
}
