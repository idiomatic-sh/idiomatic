//! Plain collection of linked `LanguageConnection` values.

use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::LanguageConnection;
use ryo_relations::description::types::LanguageName;
use std::collections::BTreeMap;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Debug)]
pub struct Languages<W, P>(pub Vec<LanguageConnection<W, P>>);

/// Sorted directory skip index mapping each skipped directory to the languages that declare it.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanguageSkippedDirectories<'a>(pub BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>);

impl<'a> From<BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>>
    for LanguageSkippedDirectories<'a>
{
    fn from(value: BTreeMap<SkippedDirectory, Vec<&'a LanguageName>>) -> Self {
        Self(value)
    }
}
