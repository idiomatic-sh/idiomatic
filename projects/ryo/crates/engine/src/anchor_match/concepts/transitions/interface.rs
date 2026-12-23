//! Transition scheduling on a balanced stream.
use crate::anchor_match::schema::{AnchorEntry, LeafEntry, WitnessDelivery};
use ryo_language::connection::errors::WalkError;
/// Open reachable states and deliver their complete witnesses.
pub trait TransitionsServicePort {
    /// Activate the current node.
    /// # Errors
    /// Reject missing frames and invalid program indices.
    fn enter(&self, entry: AnchorEntry<'_>) -> Result<(), WalkError>;
    /// Select incoming subscriptions and evaluate sibling edges on a leaf.
    /// # Errors
    /// Reject invalid routes.
    fn leaf(&self, entry: LeafEntry<'_, '_>) -> Result<(), WalkError>;
    /// Reduce a completed match into waiting scopes.
    /// # Errors
    /// Reject expired subscriptions.
    fn deliver(&self, result: WitnessDelivery<'_>) -> Result<(), WalkError>;
}
