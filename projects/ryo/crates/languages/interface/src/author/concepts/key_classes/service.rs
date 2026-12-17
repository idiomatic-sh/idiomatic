//! Child-first classification with all-or-nothing publication.
use super::interface::{KeyClassesServicePort, KeySessionsServicePort};
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::keys::types::{KeyStep, RetainedKeyIndex, StructuralKeySlot};
use ryo_table::table::types::Position;
use std::hash::Hash;

use crate::author::concepts::keys::types::{InternedKey, KeyBatch, KeyState};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_table::table::types::Count;
/// Per-provider retained state and dependencies.
#[derive(Clone, Debug)]
pub(super) struct KeyClassesService<I, K, X = (), C = (), B = ()> {
    /// Selected recorder.
    instruments: I,
    /// Key policy.
    keys: K,
    /// Retained key arena while bound.
    index: X,
    /// Output slots while bound.
    classes: C,
    /// Builds a key from descendants.
    build: B,
}
impl<I: Instruments, K: KeysServicePort> KeyClassesService<I, K> {
    /// Bind worker policies.
    pub(super) fn new(instruments: I, keys: K) -> Self {
        Self {
            instruments,
            keys,
            index: (),
            classes: (),
            build: (),
        }
    }
}
impl<I: Instruments, K: KeysServicePort + Clone> KeySessionsServicePort
    for KeyClassesService<I, K>
{
    fn bind<'a, Word, Builder>(
        &'a self,
        index: &'a mut RetainedKeyIndex<Position, Word>,
        classes: &'a mut Vec<StructuralKeySlot>,
        build: Builder,
    ) -> impl KeyClassesServicePort + 'a
    where
        Word: Clone + Eq + Hash + 'a,
        Builder: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep
            + 'a,
    {
        KeyClassesService {
            instruments: self.instruments.clone(),
            keys: self.keys.clone(),
            index,
            classes,
            build,
        }
    }
}
impl<I, K, Word, B> KeyClassesServicePort
    for KeyClassesService<
        I,
        K,
        &mut RetainedKeyIndex<Position, Word>,
        &mut Vec<StructuralKeySlot>,
        B,
    >
where
    I: Instruments,
    K: KeysServicePort,
    Word: Clone + Eq + Hash,
    B: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep,
{
    fn classify(&mut self, count: Count) -> KeyBatch {
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::KeyClasses));
        self.keys.clear_keys(self.index);
        self.classes.clear();
        let assigned = (|| -> Option<()> {
            let index = &mut *self.index;
            let classes = &mut *self.classes;
            let count = usize::from(count);
            if u32::try_from(count.saturating_sub(1)).is_err()
                || classes.try_reserve(count).is_err()
            {
                return None;
            }
            classes.resize(count, StructuralKeySlot::Skipped);
            for raw in (0..count).rev() {
                let Ok(position) = u32::try_from(raw) else {
                    return None;
                };
                let at = Position::from(position);
                index.scratch.clear();
                let action = (self.build)(at, index, classes);
                if index.state == KeyState::Partial {
                    return None;
                }
                match action {
                    KeyStep::Skipped => {}
                    KeyStep::Refused => return None,
                    KeyStep::Built => {
                        *classes.get_mut(raw)? = match self.keys.intern_key(index, at) {
                            InternedKey::Representative(rep) => StructuralKeySlot::Class(rep),
                            InternedKey::Refused => return None,
                        }
                    }
                }
            }
            Some(())
        })();
        let result = if assigned.is_some() {
            self.index.state = KeyState::Complete;
            KeyBatch::Complete
        } else {
            self.classes.clear();
            self.index.state = KeyState::Partial;
            KeyBatch::Partial
        };
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Elements),
                value: CountAmount::from(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
            }],
        );
        result
    }
}
