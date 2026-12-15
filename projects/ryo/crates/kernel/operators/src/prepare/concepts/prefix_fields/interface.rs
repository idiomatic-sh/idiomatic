//! Bind the checks for every register of one syntax pattern.
use crate::prepare::concepts::prefix::schema::RegState;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::NodeCheck;

/// Compile field, kind, and text constraints in register order.
pub trait PrefixFieldsServicePort {
    /// Reject the entire pattern if any register cannot match.
    fn bind_nodes(&self, registers: &[RegState]) -> Lowering<Vec<NodeCheck>>;
}
