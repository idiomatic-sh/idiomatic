//! Bundled read-only inputs for up-front relation filling.

use crate::file_visit::types::PreparedGroup;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::types::{BindingLayout, ScanFile};
use crate::screen::types::Verdict;

use ryo_plan::lower::types::BindingNumber;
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
pub struct UpfrontRelations(pub Vec<ryo_relations::catalog::types::Relation>);

impl core::ops::Deref for UpfrontRelations {
    type Target = Vec<ryo_relations::catalog::types::Relation>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for UpfrontRelations {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<[ryo_relations::catalog::types::Relation]> for UpfrontRelations {
    fn as_ref(&self) -> &[ryo_relations::catalog::types::Relation] {
        &self.0
    }
}

impl From<Vec<ryo_relations::catalog::types::Relation>> for UpfrontRelations {
    fn from(value: Vec<ryo_relations::catalog::types::Relation>) -> Self {
        Self(value)
    }
}

impl FromIterator<ryo_relations::catalog::types::Relation> for UpfrontRelations {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = ryo_relations::catalog::types::Relation>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for UpfrontRelations {
    type Item = ryo_relations::catalog::types::Relation;
    type IntoIter = std::vec::IntoIter<ryo_relations::catalog::types::Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a UpfrontRelations {
    type Item = &'a ryo_relations::catalog::types::Relation;
    type IntoIter = core::slice::Iter<'a, ryo_relations::catalog::types::Relation>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<ryo_relations::catalog::types::Relation>> for UpfrontRelations {
    fn eq(&self, other: &Vec<ryo_relations::catalog::types::Relation>) -> bool {
        self.0 == *other
    }
}

impl PartialEq<[ryo_relations::catalog::types::Relation]> for UpfrontRelations {
    fn eq(&self, other: &[ryo_relations::catalog::types::Relation]) -> bool {
        self.0.as_slice() == other
    }
}

impl<const N: usize> PartialEq<[ryo_relations::catalog::types::Relation; N]> for UpfrontRelations {
    fn eq(&self, other: &[ryo_relations::catalog::types::Relation; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
