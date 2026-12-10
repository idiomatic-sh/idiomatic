//! Queries over a `Languages` collection: `reads` and `skipped`.

use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::{LanguageNaming, Recognition};
use ryo_relations::LanguageName;
use std::collections::BTreeMap;

impl Languages {
    /// Reports whether any linked language detects and reads `path`.
    #[must_use = "discarding the recognition drops the path check result"]
    pub fn reads(&self, path: SourcePath<'_>) -> Recognition {
        if self.0.iter().any(|language| {
            language.walk().recognizes(path, LanguageNaming::Detected) == Recognition::Reads
        }) {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    /// Maps each skipped directory name in sorted order to the linked languages that declare it.
    #[must_use = "discarding the skip map drops the collected directories"]
    pub fn skipped(&self) -> BTreeMap<SkippedDirectory, Vec<&LanguageName>> {
        let mut skipped: BTreeMap<SkippedDirectory, Vec<&LanguageName>> = BTreeMap::new();
        for language in &self.0 {
            for &directory in language.walk().skips() {
                skipped.entry(directory).or_default().push(language.name());
            }
        }
        skipped
    }
}
