//! Recognition, skipped paths and ordered vocabulary export for linked languages.

use super::interface::LanguagesServicePort;
use super::types::{LanguageSkippedDirectories, Languages};
use crate::author::types::SourcePath;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::concepts::vocabulary::interface::VocabularyServicePort;
use crate::connection::concepts::vocabulary::types::SkippedDirectory;
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use crate::connection::types::LanguageConnection;
use crate::connection::types::Recognition;
use crate::project::concepts::linked::interface::LinkedServicePort;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::description::types::{KindVocabularies, LanguageName};
use std::collections::BTreeMap;

/// Own the typed registrations for all queries.
pub(super) struct LanguagesService<W, P, V, I> {
    /// Registered workers in their declared order.
    languages: Languages<W, P>,
    /// Projection from local grammar to linked vocabulary.
    export: V,
    /// Recorder shared by this worker.
    instruments: I,
}

impl<
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    V: VocabularyServicePort + Send + Sync,
    I: Instruments,
> LanguagesService<W, P, V, I>
{
    /// Retain the ordered registrations and vocabulary policy.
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
    P: LinkedServicePort,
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
            .any(|language| language.as_ref().walk.recognizes(path) == Recognition::Reads)
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }

    /// Maps each skipped directory name in sorted order to the linked languages that declare it.
    fn skipped(&self) -> LanguageSkippedDirectories<'_> {
        let total_entries: usize = self
            .languages
            .0
            .iter()
            .map(|language| language.as_ref().walk.skips().len())
            .sum();
        let mut pairs: Vec<(SkippedDirectory, usize, &LanguageName)> =
            Vec::with_capacity(total_entries);
        for (order, language) in self.languages.0.iter().enumerate() {
            let name = &language.as_ref().identity.name;
            pairs.extend(
                language
                    .as_ref()
                    .walk
                    .skips()
                    .iter()
                    .map(move |&dir| (dir, order, name)),
            );
        }
        pairs.sort_unstable_by(|left, right| {
            left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1))
        });
        let mut ranges: BTreeMap<SkippedDirectory, (usize, usize)> = BTreeMap::new();
        let owners: Vec<&LanguageName> = pairs
            .into_iter()
            .enumerate()
            .map(|(pos, (dir, _, name))| {
                if let Some((_, len)) = ranges.get_mut(&dir) {
                    *len = len.saturating_add(1_usize);
                } else {
                    let previous = ranges.insert(dir, (pos, 1_usize));
                    debug_assert!(previous.is_none(), "sorted skipped directory must be new");
                }
                name
            })
            .collect();
        LanguageSkippedDirectories { ranges, owners }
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
                    export.project(
                        &connection.as_ref().identity.name,
                        connection.as_ref().walk.vocabulary(),
                    )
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

impl<W, P> Clone for Languages<W, P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<W, P> Languages<W, P> {
    /// Create an empty list of linked languages.
    #[must_use]
    pub const fn empty() -> Self {
        Self(Vec::new())
    }
}
