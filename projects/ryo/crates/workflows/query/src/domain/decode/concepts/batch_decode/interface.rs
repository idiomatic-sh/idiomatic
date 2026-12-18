//! Contract for batched decoding of per-file and cross-file engine answer tables.

use super::types::{DecodeRefusal, FileOutcomes};
use crate::domain::admit::types::AdmittedRuleSpec;
use crate::domain::decode::types::DecodedAnswer;
use instrumentation::Instruments;
use ryo_engine::cross_file::types::CrossFileAnswer;
use ryo_language::author::types::FilePath;
use ryo_programs::load::types::Programs;
use ryo_table::stored_read::interface::StoredReadServicePort;

/// Pure batched decoding of per-file rule outcomes and cross-file answers for a request slot.
pub(crate) trait BatchDecodeServicePort: Send + Sync {
    /// Measurement recorder bound to this batch decoder.
    type Kit: Instruments;

    /// Borrow the measurement recorder bound to this batch decoder.
    fn decode_observer(&self) -> &Self::Kit;

    /// Bind one slot's per-file and cross-file engine answers for decoding.
    type Session<'a, A>: From<(&'a Self, &'a [FileOutcomes<A>], &'a [CrossFileAnswer<A>])>
        + SlotDecodeServicePort
    where
        Self: 'a,
        A: StoredReadServicePort + 'a;
}

/// Decodes a single bound slot's per-file and cross-file answers.
pub(crate) trait SlotDecodeServicePort {
    /// Decodes all bound per-file outcomes and cross-file answers for one slot into a single
    /// [`DecodedAnswer`], returning [`DecodeRefusal`] if any rule answered `RuleAnswer::Refused`.
    ///
    /// # Errors
    ///
    /// Returns [`DecodeRefusal`] when the engine emitted `RuleAnswer::Refused` for any rule.
    fn decode_slot_answers(
        self,
        canonical_paths: &[FilePath],
        specs: &[AdmittedRuleSpec],
        programs: &Programs,
    ) -> Result<DecodedAnswer, DecodeRefusal>;
}
