//! Recognition, skipped paths and ordered vocabulary export for linked languages.

use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{
    FieldWord, FixedName, KindVocabularies, KindVocabulary, KindWord, LanguageName,
};
use std::collections::BTreeMap;

impl Languages {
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
    pub(crate) fn collect(&self, languages: &Languages) -> KindVocabularies {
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
                    let names = connection.walk().vocabulary();
                    KindVocabulary {
                        language: connection.name().clone(),
                        kinds: names
                            .kinds
                            .0
                            .into_iter()
                            .map(|name| KindWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fields: names
                            .fields
                            .0
                            .into_iter()
                            .map(|name| FieldWord::from(<&str>::from(name).to_owned()))
                            .collect(),
                        fixed: names
                            .fixed
                            .0
                            .into_iter()
                            .map(|name| FixedName::from(<&str>::from(name).to_owned()))
                            .collect(),
                    }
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
