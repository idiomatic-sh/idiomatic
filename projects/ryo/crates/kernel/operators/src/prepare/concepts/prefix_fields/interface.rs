//! Bind the checks for every register of one syntax pattern.
use crate::compare::types::Scalar;
use crate::prepare::concepts::prefix::schema::FieldBinding;
use crate::prepare::concepts::prefix::schema::PrefixColMap;
use crate::prepare::concepts::prefix::schema::RegState;
use crate::prepare::concepts::prefix::types::Lowering;
use crate::prepare::concepts::prefix::types::NodeCheck;
use ryo_symbols::lookup::types::TextLookup;

/// Compile field, kind, and text constraints in register order.
pub trait PrefixFieldsServicePort {
    /// Refine the field constraint of a single register, distinguishing non-fields from contradictions.
    fn bind_field(
        &self,
        registers: &mut [RegState],
        scalar: &Scalar,
        cols: PrefixColMap<'_>,
        empty: TextLookup,
    ) -> FieldBinding;
    /// Reject the entire pattern if any register cannot match.
    fn bind_nodes(&self, registers: &[RegState]) -> Lowering<Vec<NodeCheck>>;
}
