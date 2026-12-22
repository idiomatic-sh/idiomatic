//! Per-file grouping and grammar word projection.
use super::types::GroupedRuleEntries;
use crate::file_visit::types::{FileDemand, PreparedGroups};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::screening_pass::types::FieldVocabulary;
use crate::scan::types::{ScanBinding, ScanFile};
use ryo_language::NameText;
use ryo_symbols::intern::types::Dictionary;

/// Group admitted file entries by load and language and project per-file grammar field names.
pub trait WordProjectionServicePort: Send + Sync {
    /// Preserve binding order within each prepared `(load, language)` group.
    fn group(
        &self,
        bindings: &[ScanBinding],
        groups: &PreparedGroups,
        file: &ScanFile<'_>,
        demand: &FileDemand,
    ) -> GroupedRuleEntries;
    /// Preserve fixed vocabulary and refresh dynamic fields for the current file.
    fn refresh_file_fields(
        &self,
        fields: &[NameText<'_>],
        vocab: FieldVocabulary,
        dict: &mut Dictionary,
        buf: &mut WordSlice,
    );
}
