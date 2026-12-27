//! Child-first classification with all-or-nothing publication.
use super::interface::{ClassifyServicePort, KeyClassesServicePort};
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::keys::types::{
    KeyStep, RetainedKeyIndex, StructuralKeySlot, StructuralKeySlots,
};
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
impl<I: Instruments, K: KeysServicePort> KeyClassesServicePort for KeyClassesService<I, K> {
    type Recorder = I;
    type Keys = K;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    fn keys(&self) -> &K {
        &self.keys
    }
    type Session<'a, Word, Builder>
        = KeyClassesService<
        &'a I,
        &'a K,
        &'a mut RetainedKeyIndex<Position, Word>,
        &'a mut StructuralKeySlots,
        Builder,
    >
    where
        Self: 'a,
        Word: Clone + Eq + Hash + 'a,
        Builder: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep
            + 'a;
}
impl<'a, S: KeyClassesServicePort, Word, B>
    From<(
        &'a S,
        &'a mut RetainedKeyIndex<Position, Word>,
        &'a mut StructuralKeySlots,
        B,
    )>
    for KeyClassesService<
        &'a S::Recorder,
        &'a S::Keys,
        &'a mut RetainedKeyIndex<Position, Word>,
        &'a mut StructuralKeySlots,
        B,
    >
{
    fn from(
        (owner, index, classes, build): (
            &'a S,
            &'a mut RetainedKeyIndex<Position, Word>,
            &'a mut StructuralKeySlots,
            B,
        ),
    ) -> Self {
        Self {
            instruments: owner.instruments(),
            keys: owner.keys(),
            index,
            classes,
            build,
        }
    }
}
impl<I, K, Word, B> ClassifyServicePort
    for KeyClassesService<&I, &K, &mut RetainedKeyIndex<Position, Word>, &mut StructuralKeySlots, B>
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
        self.classes.0.clear();
        self.classes.0.shrink_to(1024_usize);
        let assigned = (|| {
            let index = &mut *self.index;
            let classes = &mut *self.classes;
            let count = usize::from(count);
            if u32::try_from(count.saturating_sub(1)).is_err()
                || classes.0.try_reserve(count).is_err()
            {
                return KeyBatch::Partial;
            }
            classes.0.resize(count, StructuralKeySlot::Skipped);
            for raw in (0..count).rev() {
                let Ok(position) = u32::try_from(raw) else {
                    return KeyBatch::Partial;
                };
                let at = Position::from(position);
                index.scratch.clear();
                let action = (self.build)(at, index, &classes.0);
                if index.state == KeyState::Partial {
                    return KeyBatch::Partial;
                }
                match action {
                    KeyStep::Skipped => {}
                    KeyStep::Refused => return KeyBatch::Partial,
                    KeyStep::Built => {
                        let Some(slot) = classes.0.get_mut(raw) else {
                            return KeyBatch::Partial;
                        };
                        *slot = match self.keys.intern_key(index, at) {
                            InternedKey::Representative(rep) => StructuralKeySlot::Class(rep),
                            InternedKey::Refused => return KeyBatch::Partial,
                        }
                    }
                }
            }
            KeyBatch::Complete
        })();
        let result = if assigned == KeyBatch::Complete {
            self.index.state = KeyState::Complete;
            KeyBatch::Complete
        } else {
            self.classes.0.clear();
            self.classes.0.shrink_to(1024_usize);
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
