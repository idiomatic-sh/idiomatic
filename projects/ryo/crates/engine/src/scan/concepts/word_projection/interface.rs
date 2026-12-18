//! Per-file grouping and grammar word projection.
use crate::file_visit::types::{GroupKey, PreparedGroup};
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::screening_pass::types::FieldVocabulary;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use crate::scan::types::{ScanBinding, ScanFile};
use ryo_language::NameText;
use ryo_symbols::intern::types::Dictionary;
use std::collections::BTreeMap;

/// Group admitted file entries by load and language and project per-file grammar field names.
pub trait WordProjectionServicePort: Send + Sync {
    /// Preserve binding order within each prepared `(load, language)` group.
    fn group(
        &self,
        bindings: &[ScanBinding],
        groups: &BTreeMap<GroupKey, PreparedGroup>,
        file: &ScanFile<'_>,
    ) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>>;
    /// Preserve fixed vocabulary and refresh dynamic fields for the current file.
    fn refresh_file_fields(
        &self,
        fields: &[NameText<'_>],
        vocab: FieldVocabulary,
        dict: &mut Dictionary,
        buf: &mut WordSlice,
    );
}
