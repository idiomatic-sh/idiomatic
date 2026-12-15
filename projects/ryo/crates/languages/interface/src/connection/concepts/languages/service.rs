//! Recognition, skipped paths and ordered vocabulary export for linked languages.

use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::vocabulary::service::VocabularyExport;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::description::types::{KindVocabularies, LanguageName};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;

impl<Tree> Default for Languages<Tree> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<Tree: TreeReadServicePort> Languages<Tree> {
    /// Reports whether any linked language detects and reads `path`.
    #[must_use = "discarding the recognition drops the path check result"]
    pub fn reads(&self, path: SourcePath<'_>) -> Recognition {
        if self
            .0
            .iter()
            .any(|language| language.walk().recognizes(path) == Recognition::Reads)
        {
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

/// Exports the grammar tables for all registered languages in registration order.
pub(crate) struct LinkedVocabularies<'i, I: Instruments> {
    /// The kit selected for the linked language port.
    instruments: &'i I,
}

impl<'i, I: Instruments> LinkedVocabularies<'i, I> {
    /// Bind the worker that requested the vocabulary set.
    pub(crate) fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Preserve each grammar's names and their exact slot positions.
    pub(crate) fn collect(
        &self,
        languages: &Languages<impl TreeReadServicePort>,
    ) -> KindVocabularies {
        if languages.0.is_empty() {
            return KindVocabularies(Vec::new());
        }
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::LinkedVocabularies));
        let export = VocabularyExport::new(self.instruments);
        let vocabularies = KindVocabularies(
            languages
                .0
                .iter()
                .map(|connection| export.project(connection.name(), connection.walk().vocabulary()))
                .collect(),
        );
        let amount = CountAmount::from(u64::try_from(vocabularies.0.len()).unwrap_or(u64::MAX));
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Languages),
                value: amount,
            }],
        );
        vocabularies
    }
}
