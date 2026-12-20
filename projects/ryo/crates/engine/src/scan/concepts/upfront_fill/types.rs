//! Bundled read-only inputs for up-front relation filling.

use crate::file_visit::types::PreparedGroup;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;

use ryo_plan::lower::types::BindingNumber;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::LanguageName;
use ryo_table::table::types::Count;

/// One enabled rule entry grouped under its target `(load, language)` group.
#[derive(Clone, Copy, Debug)]
pub struct GroupRuleEntry {
    /// Position in `ScanFile.rules.rules`.
    pub rule_index: Count,
    /// Per-group binding ordinal.
    pub binding: BindingNumber,
    /// Selected project layout, if any.
    pub layout: BindingLayout,
}

/// Bundled read-only inputs for `fill_group_upfront`.
pub struct UpfrontFillContext<'a> {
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
    /// Producing language name for provider diagnostics.
    pub language_name: &'a LanguageName,
    /// Source file byte length.
    pub source_bytes: Count,
    /// File request being scanned.
    pub file: &'a ScanFile<'a>,
}

/// Which groups of relations are ready to fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillStage {
    /// Populate witnesses before evaluating checks.
    Upfront,
    /// Populate surviving deferred relations.
    Tail,
}

/// Ordered catalog relations selected for eager upfront filling before screening checks.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpfrontRelations(pub Vec<Relation>);
