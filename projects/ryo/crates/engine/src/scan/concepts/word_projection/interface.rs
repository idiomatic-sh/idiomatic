//! Per-file grouping and grammar word projection.
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::file_visit::types::{FrozenScan, GroupKey};
use crate::scan::concepts::screening_pass::types::{FieldVocabulary, FileLend};
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use crate::scan::types::ScanFile;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_symbols::intern::types::Dictionary;
use std::collections::BTreeMap;

/// Group admitted file entries by load and language.
pub trait FileEntryGrouperServicePort: Send + Sync {
    /// Preserve binding order within each group.
    fn group<H>(
        &self,
        shared: &FrozenScan<'_, H>,
        file: &ScanFile<'_>,
    ) -> BTreeMap<GroupKey, Vec<GroupRuleEntry>>;
}

/// Project file-specific grammar field names.
pub trait FieldWordsServicePort: Send + Sync {
    /// Preserve fixed vocabulary and refresh dynamic fields on the current loan.
    fn refresh_file_fields<F: FactAccess>(
        &self,
        lend: &FileLend<'_, '_, F>,
        vocab: FieldVocabulary,
        dict: &mut Dictionary,
        buf: &mut WordSlice,
    );
}
