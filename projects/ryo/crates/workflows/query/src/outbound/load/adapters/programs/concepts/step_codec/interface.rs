//! Contract for binary wire encoding and decoding of prepared step recipes and scalar expressions.

use super::super::pack_wire::types::{WireBytes, WireOwnedBytes};
use crate::outbound::load::adapters::programs::types::PackDecodeFault;
use instrumentation::Instruments;
use ryo_operators::snapshot::types::{NodeProfileSnapshot, PreparedStepSnapshot};

/// Checked wire codecs for prepared step recipes and scalar expressions.
pub(crate) trait StepCodecServicePort: Send + Sync {
    /// Recorder selected by the composition root.
    type Instruments: Instruments;

    /// Pack the physical node's execution flags.
    fn enc_profile(&self, encoded: &mut WireOwnedBytes, profile: &NodeProfileSnapshot);

    /// Restore and validate a node profile.
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown flag bits or truncated input.
    fn dec_profile(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<NodeProfileSnapshot, PackDecodeFault>;

    /// Write [`PreparedStepSnapshot`].
    fn enc_prepared_step(&self, encoded: &mut WireOwnedBytes, step: &PreparedStepSnapshot);

    /// Read [`PreparedStepSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`PackDecodeFault`] on unknown tags, excessive depth, or truncated input.
    fn dec_prepared_step(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<PreparedStepSnapshot, PackDecodeFault>;
}
