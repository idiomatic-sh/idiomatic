//! Stateless service implementing `Shapes` bottom-up expression-shape indexing.

use super::interface::Shapes;
use super::types::{
    KeyGrowth, PreparedShapes, ShapeClass, ShapeClasses, ShapeExtent, ShapeIndex, ShapeKey,
    ShapeStep,
};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::{
    ElementReadsService, has_incomplete_syntax, real_count,
};
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::keys::interface::Keys as _;
use crate::author::concepts::keys::service::{KeysService, key_class_at};
use crate::author::concepts::keys::types::{
    InternedKey, KeyState, KeyWordPush, RetainedKeyIndex, ShapeWord,
};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_table::{Count, Position};
use ryo_tree::TOKEN;
use std::cell::{Ref, RefCell};

impl ShapeIndex {
    /// Borrows the internal `RefCell` for service operations inside this concept.
    #[inline]
    pub(super) const fn cell(&self) -> &RefCell<RetainedKeyIndex<Position, ShapeWord>> {
        &self.0
    }

    /// Borrows the inner `RetainedKeyIndex` mutably when the caller owns `&mut ShapeIndex`.
    #[inline]
    pub(super) fn get_mut(&mut self) -> &mut RetainedKeyIndex<Position, ShapeWord> {
        self.0.get_mut()
    }
}

impl<'a> ShapeClasses<'a> {
    /// Wraps a borrowed `Ref` over a complete key index.
    #[inline]
    pub(super) const fn from_ref(held: Ref<'a, RetainedKeyIndex<Position, ShapeWord>>) -> Self {
        Self(held)
    }

    /// Borrows the underlying key index for class lookup.
    #[inline]
    pub(super) fn index(&self) -> &RetainedKeyIndex<Position, ShapeWord> {
        &self.0
    }
}

impl<'a> ShapeKey<'a> {
    /// Creates a fresh `ShapeKey` borrowing `index`.
    #[inline]
    pub(super) const fn new(index: &'a mut RetainedKeyIndex<Position, ShapeWord>) -> Self {
        Self {
            index,
            growth: KeyGrowth::Whole,
        }
    }

    /// Borrows the underlying key index for reading child classes.
    #[inline]
    pub(super) const fn index(&self) -> &RetainedKeyIndex<Position, ShapeWord> {
        self.index
    }

    /// Borrows the underlying key index mutably.
    #[inline]
    pub(super) const fn index_mut(&mut self) -> &mut RetainedKeyIndex<Position, ShapeWord> {
        self.index
    }

    /// Records that a key word push failed due to allocation refusal.
    #[inline]
    pub(super) const fn mark_refused(&mut self) {
        self.growth = KeyGrowth::Refused;
    }

    /// Returns whether all pushes into this key succeeded.
    #[inline]
    pub(super) const fn growth(&self) -> KeyGrowth {
        self.growth
    }
}

/// Stateless unit service for `Shapes` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShapesService;

impl Shapes for ShapesService {
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass {
        key_class_at(key.index(), child).map_or(ShapeClass::Unclassed, ShapeClass::Class)
    }

    fn clear_shapes(&self, index: &mut ShapeIndex) {
        KeysService.clear_keys(index.get_mut());
    }

    fn prepare_shapes<'a, Build>(
        &self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
        build: Build,
    ) -> PreparedShapes<'a>
    where
        Build: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
    {
        if let Some(count) = pending(index, elements, extent) {
            build_classes(&mut index.cell().borrow_mut(), elements, count, build);
        }
        prepared(index)
    }

    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord) {
        if KeysService.push_key_word(key.index_mut(), word) == KeyWordPush::IndexPartial {
            key.mark_refused();
        }
    }

    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        key_class_at(classes.index(), at).map_or(ShapeClass::Unclassed, ShapeClass::Class)
    }
}

/// Rewrites the active key's words in place and truncates to the compacted length (test-only).
#[cfg(test)]
pub(super) fn rewrite_shape_words<Compact>(key: &mut ShapeKey<'_>, compact: Compact)
where
    Compact: FnOnce(&mut [ShapeWord]) -> super::types::KeptShapeWords,
{
    let kept = compact(key.index_mut().scratch.as_mut_slice());
    key.index_mut().scratch.truncate(usize::from(kept.0));
}

/// Binds a shape-index request to its worker.
#[derive(Debug)]
pub struct ShapePreparationService<'i, I: Instruments> {
    /// Records the cold scan when a complete tree needs an index.
    instruments: &'i I,
}

impl<'i, I: Instruments> ShapePreparationService<'i, I> {
    /// Borrow the kit selected for this file.
    #[must_use = "use the bound service to prepare shapes"]
    pub fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> Shapes for ShapePreparationService<'_, I> {
    fn child_class(&self, key: &ShapeKey<'_>, child: Position) -> ShapeClass {
        ShapesService.child_class(key, child)
    }
    fn clear_shapes(&self, index: &mut ShapeIndex) {
        ShapesService.clear_shapes(index);
    }
    fn push_shape_word(&self, key: &mut ShapeKey<'_>, word: ShapeWord) {
        ShapesService.push_shape_word(key, word);
    }
    fn shape_class_at(&self, classes: &ShapeClasses<'_>, at: Position) -> ShapeClass {
        ShapesService.shape_class_at(classes, at)
    }
    fn prepare_shapes<'a, Build>(
        &self,
        index: &'a ShapeIndex,
        elements: &Elements,
        extent: ShapeExtent,
        build: Build,
    ) -> PreparedShapes<'a>
    where
        Build: FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
    {
        if let Some(count) = pending(index, elements, extent) {
            let start = self
                .instruments
                .enter(PointName::from(LanguagePoint::ShapeIndex));
            build_classes(&mut index.cell().borrow_mut(), elements, count, build);
            self.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(LanguageCount::Elements),
                    value: CountAmount::from(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
                }],
            );
        }
        prepared(index)
    }
}

/// Resolve cached and incomplete trees before dispatching a nonempty cold pass.
fn pending(index: &ShapeIndex, elements: &Elements, extent: ShapeExtent) -> Option<Count> {
    if index.cell().borrow().state != KeyState::Fresh {
        return None;
    }
    if has_incomplete_syntax(elements) == SyntaxCompleteness::Incomplete {
        index.cell().borrow_mut().state = KeyState::IncompleteSyntax;
        return None;
    }
    let end = match extent {
        ShapeExtent::Table => u32::from(ElementReadsService.end_of(elements)),
        ShapeExtent::OwnTree => {
            u32::try_from(usize::from(real_count(elements))).unwrap_or(u32::MAX)
        }
    };
    let Ok(count) = usize::try_from(end) else {
        index.cell().borrow_mut().state = KeyState::Partial;
        return None;
    };
    if count == 0 {
        index.cell().borrow_mut().state = KeyState::Complete;
        return None;
    }
    Some(Count::from(count))
}

/// Borrow the completed index or propagate its retained refusal.
fn prepared(index: &ShapeIndex) -> PreparedShapes<'_> {
    let held = index.cell().borrow();
    match held.state {
        KeyState::Complete => PreparedShapes::Ready(ShapeClasses::from_ref(held)),
        KeyState::IncompleteSyntax => PreparedShapes::IncompleteSyntax,
        KeyState::Fresh | KeyState::Partial => PreparedShapes::Partial,
    }
}

/// Construct classes from descendants to ancestors, preserving partial states.
fn build_classes(
    held: &mut RetainedKeyIndex<Position, ShapeWord>,
    elements: &Elements,
    count: Count,
    mut build: impl FnMut(Position, &mut ShapeKey<'_>) -> ShapeStep,
) {
    let count = usize::from(count);
    let missing = count.saturating_sub(held.classes.len());
    if held.classes.try_reserve(missing).is_err() {
        held.state = KeyState::Partial;
        return;
    }
    held.classes.resize(count, None);
    let token_bit = u16::from(TOKEN);
    for raw in (0_usize..count).rev() {
        let Ok(position) = u32::try_from(raw) else {
            held.state = KeyState::Partial;
            continue;
        };
        let at = Position::from(position);
        if u16::from(ElementReadsService.flags_at(elements, at)) & token_bit != 0_u16 {
            continue;
        }
        held.scratch.clear();
        let mut key = ShapeKey::new(held);
        let step = build(at, &mut key);
        let growth = key.growth();
        let class = match (step, growth) {
            (ShapeStep::Skipped, KeyGrowth::Whole | KeyGrowth::Refused) => continue,
            (ShapeStep::Unbuilt, KeyGrowth::Whole | KeyGrowth::Refused)
            | (ShapeStep::Built, KeyGrowth::Refused) => {
                held.state = KeyState::Partial;
                continue;
            }
            (ShapeStep::SameAs(inner), KeyGrowth::Whole | KeyGrowth::Refused) => {
                key_class_at(held, inner)
            }
            (ShapeStep::Built, KeyGrowth::Whole) => match KeysService.intern_key(held, at) {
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
