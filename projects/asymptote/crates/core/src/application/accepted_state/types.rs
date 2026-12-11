//! The types of the `accepted_state` application operation: plain data, public fields and derives, with no constructor
//! and no inherent impl.

use std::collections::BTreeSet;

use asymptote_values::domain::violations::types::ToolId;

/// What a lock diff between a base revision and the working tree requires to run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LockChanges {
    /// No accepted records, origins, or performance records changed.
    #[default]
    None,
    /// Only these tools' accepted records, origins, or performance records changed.
    Tools(BTreeSet<ToolId>),
    /// Every eligible tool must run because the base lock could not be compared.
    All,
}
