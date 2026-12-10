//! Bundled read-only inputs for up-front relation filling.

use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;
use ryo_language::FillCompleteness;
use ryo_plan::BindingNumber;
use ryo_relations::LanguageName;
use ryo_table::Count;

/// One enabled rule entry grouped under its target `(load, language)` group.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupRuleEntry {
    /// Position in `ScanFile.rules.rules`.
    pub rule_index: Count,
    /// Per-group binding ordinal.
    pub binding: BindingNumber,
    /// Selected project layout, if any.
    pub layout: BindingLayout,
}

/// Bundled read-only inputs for `fill_group_upfront`.
pub(crate) struct UpfrontFillContext<'a, P, O> {
    /// Captured catalog metadata snapshot.
    pub catalog: &'a CatalogSnapshot,
    /// Prepared immutable group.
    pub group: &'a PreparedGroup,
    /// Active rule entries for this group.
    pub entries: &'a [GroupRuleEntry],
    /// Dense per-group binding numbers matching `entries`.
    pub binding_nums: &'a [BindingNumber],
    /// Contents-pass verdicts matching `entries`.
    pub verdicts: &'a [Verdict],
    /// Whether every fill of this file is guaranteed complete.
    pub fills_complete: FillCompleteness,
    /// Producing language name for provider diagnostics.
    pub language_name: &'a LanguageName,
    /// Source file byte length.
    pub source_bytes: Count,
    /// File request being scanned.
    pub file: &'a ScanFile<'a, P, O>,
}
