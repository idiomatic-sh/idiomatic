//! Contract for binary wire encoding and decoding of [`SyntaxPrefixSnapshot`].

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use instrumentation::Instruments;
use ryo_operators::snapshot::schema::SyntaxPrefixSnapshot;

/// Binary wire codec for [`SyntaxPrefixSnapshot`].
pub(crate) trait PrefixCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Write [`SyntaxPrefixSnapshot`].
    fn enc_prefix(&self, encoded: &mut WireOwnedBytes, prefix: &SyntaxPrefixSnapshot);

    /// Read [`SyntaxPrefixSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, excessive depth, or truncated input.
    fn dec_prefix(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SyntaxPrefixSnapshot, PackDecodeFault>;
}
