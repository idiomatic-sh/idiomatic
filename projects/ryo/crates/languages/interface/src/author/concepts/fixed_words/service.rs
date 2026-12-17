//! Freeze validated names into the worker's shared base dictionary.
use super::interface::FixedWordsServicePort;
use crate::author::schema::CheckedNames;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};

use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
/// Creates the immutable base shared by fact and named-relation dictionaries at link time.
pub(super) struct FixedWordsService<I: Instruments, D> {
    /// Opens the shared vocabulary layer.
    dictionaries: D,
    /// Instrument selection of the linking worker.
    instruments: I,
}

impl<I: Instruments, D: Dictionaries<Instruments = I>> FixedWordsService<I, D> {
    /// Borrows the instruments used by the linked language.
    pub(super) fn new(dictionaries: D, instruments: I) -> Self {
        Self {
            dictionaries,
            instruments,
        }
    }
}
impl<I, D> FixedWordsServicePort for FixedWordsService<I, D>
where
    I: Instruments,
    D: Dictionaries<Instruments = I>,
{
    /// Assigns the empty spelling to slot zero, then interns the validated names in order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenDictionary {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::VocabularyFreeze));
        let mut words = self.dictionaries.layer(&FrozenDictionary::default());
        let _empty = self.dictionaries.intern(&mut words, TextBytes::from(&[]));
        for &name in names.as_ref() {
            let text: &str = name.into();
            let _id = self
                .dictionaries
                .intern(&mut words, TextBytes::from(text.as_bytes()));
        }
        let base = self.dictionaries.freeze(words);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: CountAmount::from(u64::from(TextCount::from(&base))),
            }],
        );
        base
    }
}
