//! Contract for binary wire encoding and decoding of [`PreparedSnapshot`].

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use crate::outbound::load::types::PackFrameFault;
use instrumentation::Instruments;
use ryo_operators::prepare::types::{StepScope, SubjectScope};
use ryo_operators::snapshot::types::PreparedSnapshot;

/// Binary wire codec for [`PreparedSnapshot`].
pub(crate) trait PreparedCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write [`StepScope`].
    fn enc_scope(&self, encoded: &mut WireOwnedBytes, scope: StepScope);

    /// Read [`StepScope`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_scope(&self, unread: &mut WireBytes<'_>) -> Result<StepScope, PackDecodeFault>;

    /// Write [`SubjectScope`].
    fn enc_subject(&self, encoded: &mut WireOwnedBytes, scope: SubjectScope);

    /// Read [`SubjectScope`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault::InvalidPayload`] on unknown tags or truncated input.
    fn dec_subject(&self, unread: &mut WireBytes<'_>) -> Result<SubjectScope, PackDecodeFault>;

    /// Write [`PreparedSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackFrameFault::InvalidOrdinal`] if a relation ordinal cannot be represented.
    fn enc_prepared(
        &self,
        encoded: &mut WireOwnedBytes,
        snap: &PreparedSnapshot,
    ) -> Result<(), PackFrameFault>;

    /// Read [`PreparedSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, invalid ordinals, or truncated input.
    fn dec_prepared(&self, unread: &mut WireBytes<'_>)
    -> Result<PreparedSnapshot, PackDecodeFault>;
}
