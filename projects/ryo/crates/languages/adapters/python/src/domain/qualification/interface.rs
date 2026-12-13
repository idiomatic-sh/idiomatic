//! The `qualification` concept's interface.

use super::types::Version;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::types::FixedWords;
use ryo_language::NameText;

/// The `qualification` concept interface.
pub(crate) trait Qualification {
    /// Batch writer bound to the requesting worker.
    type Writer<N: ModelNames, I: ryo_language::Instruments>: WriteQualification;

    /// Bind the kit once for the worker.
    fn writer<N, I>(&self, names: N, instruments: I) -> Self::Writer<N, I>
    where
        N: ModelNames,
        I: ryo_language::Instruments;

    /// Returns the first Python version providing builtin `name`, if it is a known builtin.
    #[must_use = "returns a value that should be used by the caller"]
    fn builtin_named(&self, name: NameText<'_>) -> Option<Version>;
}

/// Stream the versioned builtins in catalog order.
pub(crate) trait WriteQualification {
    /// Emit the complete result of one file request.
    fn builtin_rows(
        &self,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        held: &mut FixedWords,
        emit: impl FnMut(ryo_language::Symbol, Version),
    );
}
