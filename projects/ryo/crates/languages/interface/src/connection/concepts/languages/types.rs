//! Plain collection of linked `LanguageConnection` values.

use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::LanguageConnection;
use ryo_relations::description::types::LanguageName;
use std::collections::BTreeMap;

/// Ordered list of linked languages passed to the `LanguagePort` factory.
#[derive(Debug)]
pub struct Languages<W, P>(pub Vec<LanguageConnection<W, P>>);

/// Sorted directory skip index mapping each skipped directory to the languages that declare it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageSkippedDirectories<'a> {
    /// Sorted map from skipped directory to `(start, len)` span into `owners`.
    pub ranges: BTreeMap<SkippedDirectory, (usize, usize)>,
    /// Flat owner list in link order, grouped contiguously per skipped directory.
    pub owners: Vec<&'a LanguageName>,
}
