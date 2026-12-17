//! Lazy expression-shape indexing.
use super::interface::ShapeClassesServicePort;
use crate::author::concepts::element_reads::interface::ElementReads;
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::shapes::types::{ShapeKey, ShapeStep};
use ryo_table::table::types::Position;

use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::element_reads::service as element_reads;
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::keys::types::{InternedKey, KeyState, RetainedKeyIndex, ShapeWord};
use crate::author::concepts::shapes::types::{
    KeyGrowth, PreparedShapes, ShapeClasses, ShapeExtent, ShapeIndex,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Flags;
/// Worker-bound shape classifier.
pub(super) struct ShapeClassesService<I, K, R, B> {
    /// Caller-selected recorder.
    instruments: I,
    /// Structural-key policy.
    keys: K,
    /// Syntax reader.
    reads: R,
    /// Provider's shape description.
    build: B,
}
impl<I, K, R, B> ShapeClassesService<I, K, R, B>
where
    I: Instruments,
    K: KeysServicePort,
    R: ElementReads,
    B: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
{
    pub(super) const fn new(instruments: I, keys: K, reads: R, build: B) -> Self {
        Self {
            instruments,
            keys,
            reads,
            build,
        }
    }
    /// Resolve cached and incomplete trees before dispatching a nonempty cold pass.
    fn pending(
        &self,
        index: &ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
    ) -> Option<Count> {
        if index.0.borrow().state != KeyState::Fresh {
            return None;
        }
        if element_reads::has_incomplete_syntax(elements) == SyntaxCompleteness::Incomplete {
            index.0.borrow_mut().state = KeyState::IncompleteSyntax;
            return None;
        }
        let end = match extent {
            ShapeExtent::Table => u32::from(self.reads.end_of(elements)),
            ShapeExtent::OwnTree => {
                u32::try_from(usize::from(element_reads::real_count(elements))).unwrap_or(u32::MAX)
            }
        };
        let Ok(count) = usize::try_from(end) else {
            index.0.borrow_mut().state = KeyState::Partial;
            return None;
        };
        if count == 0 {
            index.0.borrow_mut().state = KeyState::Complete;
            return None;
        }
        Some(Count::from(count))
    }

    /// Borrow the completed index or propagate its retained refusal.
    fn prepared<'a>(&self, index: &'a ShapeIndex) -> PreparedShapes<'a> {
        let held = index.0.borrow();
        match held.state {
            KeyState::Complete => PreparedShapes::Ready(ShapeClasses(held)),
            KeyState::IncompleteSyntax => PreparedShapes::IncompleteSyntax,
            KeyState::Fresh | KeyState::Partial => PreparedShapes::Partial,
        }
    }

    /// Construct classes from descendants to ancestors, preserving partial states.
    fn build_classes(
        &mut self,
        held: &mut RetainedKeyIndex<Position, ShapeWord>,
        elements: &Elements,
        count: Count,
    ) {
        let count = usize::from(count);
        let missing = count.saturating_sub(held.classes.len());
        if held.classes.try_reserve(missing).is_err() {
            held.state = KeyState::Partial;
            return;
        }
        held.classes.resize(count, None);
        let token_bit = u16::from(Flags::TOKEN);
        for raw in (0_usize..count).rev() {
            let Ok(position) = u32::try_from(raw) else {
                held.state = KeyState::Partial;
                continue;
            };
            let at = Position::from(position);
            if u16::from(self.reads.flags_at(elements, at)) & token_bit != 0_u16 {
                continue;
            }
            held.scratch.clear();
            let mut key = ShapeKey {
                index: held,
                growth: KeyGrowth::Whole,
            };
            let step = (self.build)(at, &mut key);
            let growth = key.growth;
            let class = match (step, growth) {
                (ShapeStep::Skipped, KeyGrowth::Whole | KeyGrowth::Refused) => continue,
                (ShapeStep::Unbuilt, KeyGrowth::Whole | KeyGrowth::Refused)
                | (ShapeStep::Built, KeyGrowth::Refused) => {
                    held.state = KeyState::Partial;
                    continue;
                }
                (ShapeStep::SameAs(inner), KeyGrowth::Whole | KeyGrowth::Refused) => {
                    usize::try_from(u32::from(inner))
                        .map_or(None, |at| held.classes.get(at).copied().flatten())
                }
                (ShapeStep::Built, KeyGrowth::Whole) => match self.keys.intern_key(held, at) {
                    InternedKey::Representative(class) => Some(class),
                    InternedKey::Refused => None,
                },
            };
            if let Some(slot) = held.classes.get_mut(raw) {
                *slot = class;
            }
        }
        if held.state == KeyState::Fresh {
            held.state = KeyState::Complete;
        }
    }
}
impl<I, K, R, B> ShapeClassesServicePort for ShapeClassesService<I, K, R, B>
where
    I: Instruments,
    K: KeysServicePort,
    R: ElementReads,
    B: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
{
    fn prepare_shapes<'a>(
        &mut self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
    ) -> PreparedShapes<'a> {
        if let Some(count) = self.pending(index, elements, extent) {
            let start = self
                .instruments
                .enter(PointName::from(LanguagePoint::ShapeIndex));
            self.build_classes(&mut index.0.borrow_mut(), elements, count);
            self.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Elements),
                    value: CountAmount::from(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
                }],
            );
        }
        self.prepared(index)
    }
}
