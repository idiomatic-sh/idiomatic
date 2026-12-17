//! Recognition, skipped paths and ordered vocabulary export for linked languages.

use super::interface::LanguagesServicePort;
use super::types::Languages;
use crate::author::types::SourcePath;
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort;
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort;
use crate::connection::concepts::vocabulary::interface::VocabularyServicePort;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::types::Recognition;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::description::types::{KindVocabularies, LanguageName};
use std::collections::BTreeMap;

/// Own the typed registrations for all queries.
pub(super) struct LanguagesService<W, P, V, I> {
    languages: Languages<W, P>,
    export: V,
    instruments: I,
}

impl<
    W: WalkEngineServicePort,
    P: ProjectEngineServicePort,
    V: VocabularyServicePort + Send + Sync,
    I: Instruments,
> LanguagesService<W, P, V, I>
{
    pub(super) fn new(languages: Languages<W, P>, export: V, instruments: I) -> Self {
        Self {
            languages,
            export,
            instruments,
        }
    }
}

impl<
    W: WalkEngineServicePort,
    P: ProjectEngineServicePort,
    V: VocabularyServicePort + Send + Sync,
    I: Instruments,
> LanguagesServicePort for LanguagesService<W, P, V, I>
{
    type Walk = W;
    type Project = P;

    fn connections(&self) -> &[LanguageConnection<W, P>] {
        &self.languages.0
    }

    /// Reports whether any linked language detects and reads `path`.
    fn reads(&self, path: SourcePath<'_>) -> Recognition {
        if self
            .languages
            .0
            .iter()
            .any(|language| language.walk.recognizes(path) == Recognition::Reads)
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    /// Maps each skipped directory name in sorted order to the linked languages that declare it.
    fn skipped(&self) -> BTreeMap<SkippedDirectory, Vec<&LanguageName>> {
        let mut skipped: BTreeMap<SkippedDirectory, Vec<&LanguageName>> = BTreeMap::new();
        for language in &self.languages.0 {
            for &directory in language.walk.skips() {
                skipped
                    .entry(directory)
                    .or_default()
                    .push(&language.identity.name);
            }
        }
        skipped
    }
    fn collect(&self) -> KindVocabularies {
        let languages = &self.languages;
        if languages.0.is_empty() {
            return KindVocabularies(Vec::new());
        }
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::LinkedVocabularies));
        let export = &self.export;
        let vocabularies = KindVocabularies(
            languages
                .0
                .iter()
                .map(|connection| {
                    export.project(&connection.identity.name, connection.walk.vocabulary())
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
