//! Error vocabulary returned by pure query-DSL evaluation operations.

use core::fmt::{Display, Formatter, Result as FmtResult};

/// Owned UTF-8 diagnostic message explaining why a DSL call was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DslFaultMessage(pub(crate) Box<str>);

impl Display for DslFaultMessage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_ref())
    }
}

/// Pure query-DSL evaluation fault independent of any host script VM.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum DslError {
    /// Invalid arguments, disallowed construct, or budget overflow during DSL execution.
    #[error("{0}")]
    Fault(DslFaultMessage),
}
