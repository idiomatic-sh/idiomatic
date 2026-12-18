//! Contract for binary wire encoding and decoding of [`OperatorCall`].

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::outbound::load::adapters::programs::types::{CallPool, PackDecodeFault};
use instrumentation::Instruments;
use ryo_operators::operator_catalog::types::OperatorCall;

/// Binary wire codec for [`OperatorCall`].
pub(crate) trait CallCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write the operator calls for a catalog or prepared graph.
    fn enc_calls(&self, encoded: &mut WireOwnedBytes, pool: CallPool, calls: &[OperatorCall]);

    /// Read an [`OperatorCall`] from `unread`.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags or malformed call arguments.
    fn dec_call(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault>;
}
