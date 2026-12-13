//! Recognition, skipped paths and ordered vocabulary export for linked languages.

use super::interface::LinkedVocabularies;
use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::language_connection::interface::Connected as _;
use crate::connection::concepts::language_selection::interface::LanguageSelection;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::vocabulary::interface::VocabularyExport;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{KindVocabularies, LanguageName};
use std::collections::BTreeMap;

impl<I> Default for Languages<I> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<I: Instruments> LanguageSelection for Languages<I> {
    fn reads(&self, path: SourcePath<'_>) -> Recognition {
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

    fn skipped(&self) -> BTreeMap<SkippedDirectory, Vec<&LanguageName>> {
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
#[derive(Clone, Debug)]
pub struct LanguagesService<I, E> {
    /// Observer of the full collection.
    instruments: I,
    /// Bound projection of a single language.
    export: E,
}

impl<I: Instruments, E: VocabularyExport> LanguagesService<I, E> {
    /// Bind the vocabulary projection and the recorder to the collection.
    #[must_use = "use this service to collect linked vocabularies"]
    pub const fn new(export: E, instruments: I) -> Self {
        Self {
            instruments,
            export,
        }
    }
}

impl<I: Instruments, E: VocabularyExport> LinkedVocabularies<I> for LanguagesService<I, E> {
    fn collect(&self, languages: &Languages<I>) -> KindVocabularies {
        if languages.0.is_empty() {
            return KindVocabularies(Vec::new());
        }
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::LinkedVocabularies));
        let vocabularies = KindVocabularies(
            languages
                .0
                .iter()
                .map(|connection| {
                    self.export
                        .project(connection.name(), connection.walk().vocabulary())
                })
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
