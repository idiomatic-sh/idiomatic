//! Services implementing read-only queries over an `Elements` table.

use super::interface::ElementReads;
use super::types::{
    BuilderEngine, ChildCursorState, Children, Elements, ElementsInner, FirstToken, Numbers,
    TableBuilder,
};
#[cfg(test)]
use super::types::{CompletionEngine, ElementCompletion};
use crate::author::concepts::diagnostics::service::{
    clear as clear_diagnostics, count as diagnostic_count_of, incomplete_syntax, listed,
};
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::flow::service::clear_flow;
use ryo_relations::{NO_SYMBOL, terms::types::Symbol};
use ryo_table::table::types::{Count, Offset, Position};
use ryo_tree::tree_read::types::{
    ChildOrdinal, Diagnostic, Extent, Flags, KindBits, SyntaxAcceptance,
};

impl<'a> Children<'a> {
    /// Constructs a direct-child iterator over `[next, last]` in `elements`.
    #[inline]
    pub(crate) const fn new(
        elements: &'a Elements,
        next: Position,
        last: Position,
        state: ChildCursorState,
    ) -> Self {
        Self {
            elements,
            next,
            last,
            state,
        }
    }
}

impl Elements {
    /// Borrows the internal columns and engine state for crate reads.
    #[inline]
    pub(crate) fn inner(&self) -> &ElementsInner {
        self.as_ref()
    }

    /// Borrows the internal columns and engine state mutably for crate writes.
    #[inline]
    pub(crate) fn inner_mut(&mut self) -> &mut ElementsInner {
        self.as_mut()
    }
}

impl<'a> TableBuilder<'a> {
    /// Wraps a `BuilderEngine` inside an opaque `TableBuilder`.
    #[inline]
    pub(crate) fn from_engine(engine: BuilderEngine<'a>) -> Self {
        Self::from(engine)
    }

    /// Borrows the underlying `BuilderEngine` mutably inside the crate.
    #[inline]
    pub(crate) fn engine_mut(&mut self) -> &mut BuilderEngine<'a> {
        self.as_mut()
    }
}

impl<T> Numbers<T> {
    /// Number of elements belonging to the file's own tree (excluding trailing adopted rows).
    #[inline]
    pub(crate) fn own_len(&self) -> Count {
        Count::from(self.values.len().saturating_sub(usize::from(self.added)))
    }
}

#[cfg(test)]
impl<'a> ElementCompletion<'a> {
    /// Wraps a `CompletionEngine` inside an `ElementCompletion`.
    #[inline]
    pub(crate) const fn from_engine(engine: CompletionEngine<'a>) -> Self {
        Self(engine)
    }

    /// Borrows the underlying `CompletionEngine` mutably.
    #[inline]
    pub(crate) const fn engine_mut(&mut self) -> &mut CompletionEngine<'a> {
        &mut self.0
    }
}

/// Stateless unit service for `ElementReads` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct ElementReadsService;

/// Read the first direct token of a syntax node with a worker's kit.
#[derive(Debug)]
pub struct FirstTokenService<'i, I: instrumentation::Instruments> {
    /// The owning walk observes token searches through its selected instruments.
    instruments: &'i I,
}

impl<'i, I: instrumentation::Instruments> FirstTokenService<'i, I> {
    /// Borrow the caller's kit for token searches.
    #[must_use = "use the bound reader to search direct tokens"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }

    /// Return the first token child, skipping entire nested nodes.
    #[must_use = "the token supplies the node's spelling"]
    pub fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        let mark = self
            .instruments
            .enter(instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FirstTokenService.first_token_text)
            )));
        let answer = ElementReadsService.first_token_text(elements, of);
        self.instruments.leave(mark, &[]);
        answer
    }
}

impl ElementReads for ElementReadsService {
    fn children<'e>(&self, elements: &'e Elements, parent: Position) -> Children<'e> {
        let last = self.last_at(elements, parent);
        match u32::from(parent).checked_add(1_u32) {
            Some(next) => Children::new(
                elements,
                Position::from(next),
                last,
                ChildCursorState::Active,
            ),
            None => Children::new(elements, parent, last, ChildCursorState::Exhausted),
        }
    }

    fn diagnostic_count(&self, elements: &Elements) -> Count {
        diagnostic_count_of(&elements.inner().engine.diagnostics)
    }

    fn diagnostics<'e>(&self, elements: &'e Elements) -> impl Iterator<Item = Diagnostic<'e>> + 'e {
        listed(&elements.inner().engine.diagnostics)
    }

    fn end_at(&self, elements: &Elements, position: Position) -> Offset {
        number_or(&elements.inner().end, position, Offset::default())
    }

    fn end_of(&self, elements: &Elements) -> Position {
        Position::from(u32::try_from(elements.inner().kind.values.len()).unwrap_or(u32::MAX))
    }

    fn first_token_text(&self, elements: &Elements, of: Position) -> FirstToken {
        let token_bit = u16::from(Flags::TOKEN);
        self.children(elements, of)
            .find(|each| u16::from(self.flags_at(elements, *each)) & token_bit != 0_u16)
            .map_or(FirstToken::NoToken, |each| {
                FirstToken::Text(self.text_at(elements, each))
            })
    }

    fn flags_at(&self, elements: &Elements, at: Position) -> Flags {
        number_or(&elements.inner().flags, at, Flags::from(0_u16))
    }

    fn kind_at(&self, elements: &Elements, position: Position) -> KindBits {
        number_or(&elements.inner().kind, position, KindBits::default())
    }

    fn last_at(&self, elements: &Elements, at: Position) -> Position {
        let below = size_at(elements, at);
        Position::from(u32::from(at).saturating_add(u32::from(below)))
    }

    fn ordinal_at(&self, elements: &Elements, at: Position) -> ChildOrdinal {
        number_or(&elements.inner().ordinal, at, ChildOrdinal::from(0_u32))
    }

    fn parent_at(&self, elements: &Elements, at: Position) -> Position {
        number_or(&elements.inner().parent, at, Position::from(0_u32))
    }

    fn positions(&self, elements: &Elements) -> impl Iterator<Item = Position> {
        let limit = u32::try_from(usize::from(real_count(elements))).unwrap_or(u32::MAX);
        (0_u32..limit).map(Position::from)
    }

    fn start_at(&self, elements: &Elements, position: Position) -> Offset {
        number_or(&elements.inner().start, position, Offset::default())
    }

    fn text_at(&self, elements: &Elements, at: Position) -> Symbol {
        number_or(&elements.inner().text, at, NO_SYMBOL)
    }
}

/// Reads the column cell at `at`, returning `fallback` when `at` is out of bounds.
#[inline]
fn number_or<T>(column: &Numbers<T>, at: Position, fallback: T) -> T
where
    T: Copy,
{
    let Ok(slot) = usize::try_from(u32::from(at)) else {
        return fallback;
    };
    column.values.get(slot).copied().unwrap_or(fallback)
}

/// Writes `value` into `column` at `at`, doing nothing when `at` is out of bounds.
#[inline]
pub(crate) fn set_number<T>(column: &mut Numbers<T>, at: Position, value: T) {
    let Ok(index) = usize::try_from(u32::from(at)) else {
        return;
    };
    if let Some(slot) = column.values.get_mut(index) {
        *slot = value;
    }
}

/// Number of descendants below `at`, or zero when `at` is out of bounds.
#[inline]
#[must_use = "discarding the subtree size drops the descendant count"]
pub(crate) fn size_at(elements: &Elements, at: Position) -> Extent {
    number_or(&elements.inner().size, at, Extent::default())
}

/// Number of elements belonging to the file's own tree (excluding adopted rows).
#[inline]
#[must_use = "discarding the count drops the native element count"]
pub(crate) fn real_count(elements: &Elements) -> Count {
    elements.inner().kind.own_len()
}

/// Whether any recorded diagnostic marks syntax as incomplete.
#[must_use = "discarding completeness drops the syntax diagnostic verdict"]
pub(crate) fn has_incomplete_syntax(elements: &Elements) -> SyntaxCompleteness {
    incomplete_syntax(&elements.inner().engine.diagnostics)
}

/// Element capacity above which `Elements` columns shrink back to `RETAIN_ELEMENTS` (hysteresis).
const TRIGGER_ELEMENTS: usize = 131_072;

/// Retained element capacity after shrinking an oversized `Elements` table.
const RETAIN_ELEMENTS: usize = 4_096;

/// Sparse auxiliary capacity above which vectors shrink back to `RETAIN_SPARSE`.
const TRIGGER_SPARSE: usize = 4_096;

/// Retained sparse auxiliary capacity after shrinking.
const RETAIN_SPARSE: usize = 512;

/// Arena byte capacity above which text/notes buffers shrink back to `RETAIN_BYTES` (`128 KiB`).
const TRIGGER_BYTES: usize = 128 * 1024;

/// Retained arena byte capacity after shrinking (`16 KiB`).
const RETAIN_BYTES: usize = 16 * 1024;

/// Clears `vec` and shrinks it back to `retain` when its capacity exceeds `trigger`.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, trigger: Count, retain: Count) {
    vec.clear();
    if vec.capacity() > usize::from(trigger) {
        vec.shrink_to(usize::from(retain));
    }
}

/// Resets `elements` for the next file, shrinking buffers that grew past their hysteresis trigger.
pub(crate) fn clear_elements(elements: &mut Elements) {
    let trigger_elem = Count::from(TRIGGER_ELEMENTS);
    let retain_elem = Count::from(RETAIN_ELEMENTS);
    let trigger_sparse = Count::from(TRIGGER_SPARSE);
    let retain_sparse = Count::from(RETAIN_SPARSE);
    let trigger_bytes = Count::from(TRIGGER_BYTES);
    let retain_bytes = Count::from(RETAIN_BYTES);
    let inner = elements.inner_mut();
    #[cfg(test)]
    {
        clear_and_shrink_vec(&mut inner.engine.names, trigger_sparse, retain_sparse);
        inner.engine.vocabulary = super::types::KindSum(0_u64);
        clear_and_shrink_vec(&mut inner.engine.kind_start, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut inner.engine.kind_order, trigger_sparse, retain_sparse);
        clear_and_shrink_vec(&mut inner.engine.field_names, trigger_sparse, retain_sparse);
    }
    clear_flow(&mut inner.engine.flow);
    clear_and_shrink_vec(&mut inner.kind.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.flags.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.start.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.end.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.size.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.parent.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.ordinal.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.field.values, trigger_elem, retain_elem);
    clear_and_shrink_vec(&mut inner.text.values, trigger_elem, retain_elem);
    let zero = Count::from(0_usize);
    inner.kind.added = zero;
    inner.flags.added = zero;
    inner.start.added = zero;
    inner.end.added = zero;
    inner.size.added = zero;
    inner.parent.added = zero;
    inner.ordinal.added = zero;
    inner.field.added = zero;
    inner.text.added = zero;
    inner.engine.source_order = super::types::SourceOrder::Forward;
    clear_and_shrink_vec(&mut inner.engine.expanded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(&mut inner.engine.embedded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(&mut inner.engine.decoded, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(
        inner.engine.decoded_text.as_mut_vec(),
        trigger_bytes,
        retain_bytes,
    );
    clear_and_shrink_vec(&mut inner.engine.open, trigger_sparse, retain_sparse);
    clear_and_shrink_vec(inner.engine.notes.as_mut_vec(), trigger_bytes, retain_bytes);
    clear_diagnostics(&mut inner.engine.diagnostics);
    inner.engine.expanded_from = None;
    inner.engine.syntax_acceptance = SyntaxAcceptance::Undetermined;
}

/// First direct child of `of` matching `kind`, if any.
#[cfg(test)]
#[must_use = "discarding the child lookup drops the matching position"]
pub(crate) fn child_of_kind(elements: &Elements, of: Position, kind: KindBits) -> Option<Position> {
    ElementReadsService
        .children(elements, of)
        .find(|each| ElementReadsService.kind_at(elements, *each) == kind)
}

/// Parser acceptance verdict for the current file.
#[cfg(test)]
#[must_use = "discarding the verdict drops the parser syntax acceptance state"]
pub(crate) fn syntax_acceptance(elements: &Elements) -> SyntaxAcceptance {
    elements.inner().engine.syntax_acceptance
}

/// Whether native preorder preserved non-decreasing source start offsets.
#[cfg(test)]
#[must_use = "discarding source order drops the monotonicity state"]
pub(crate) fn source_order(elements: &Elements) -> super::types::SourceOrder {
    elements.inner().engine.source_order
}

/// Kind vocabulary names indexed by kind code.
#[cfg(test)]
#[must_use = "discarding the kind names drops the borrowed vocabulary slice"]
pub(crate) fn kind_names(elements: &Elements) -> &[Symbol] {
    &elements.inner().engine.names
}

/// Positions of elements adopted after the file's own tree.
#[cfg(test)]
pub(crate) fn expanded_positions(elements: &Elements) -> impl Iterator<Item = Position> + use<> {
    let end = ElementReadsService.end_of(elements);
    let from = elements.inner().engine.expanded_from.unwrap_or(end);
    (u32::from(from)..u32::from(end)).map(Position::from)
}

/// Origin of the element at `at`: file, implied, embedded, or expansion.
#[cfg(test)]
#[must_use = "discarding the origin drops the element provenance"]
pub(crate) fn origin_at(
    elements: &Elements,
    at: Position,
) -> ryo_tree::tree_read::types::ElementOrigin {
    if u16::from(ElementReadsService.flags_at(elements, at))
        & u16::from(ryo_tree::tree_read::types::Flags::IMPLIED)
        != 0_u16
    {
        return ryo_tree::tree_read::types::ElementOrigin::Implied;
    }
    if let Some(embedded) = embedded_source_at(elements, at) {
        return ryo_tree::tree_read::types::ElementOrigin::Embedded {
            host: embedded.host,
        };
    }
    let expanded = &elements.inner().engine.expanded;
    match expanded.binary_search_by(|each| each.element.cmp(&at)) {
        Ok(found) => expanded.get(found),
        Err(_) => None,
    }
    .map_or(ryo_tree::tree_read::types::ElementOrigin::File, |mark| {
        ryo_tree::tree_read::types::ElementOrigin::Expansion {
            call_site: mark.call_site,
            expansion: mark.expansion,
        }
    })
}

/// Embedded source carrier enclosing `at`, if any.
#[cfg(test)]
#[must_use = "discarding the embedded carrier drops the host span lookup"]
pub(crate) fn embedded_source_at(
    elements: &Elements,
    at: Position,
) -> Option<ryo_tree::tree_read::types::EmbeddedSource> {
    let embedded = &elements.inner().engine.embedded;
    if embedded.first().is_none_or(|first| at < first.root) {
        return None;
    }
    holding(embedded, at, |source| source.root..source.end)
}

/// Bisects sorted disjoint embedded carriers to locate the one holding `at`.
#[cfg(test)]
pub(crate) fn holding(
    sources: &[ryo_tree::tree_read::types::EmbeddedSource],
    at: Position,
    mut bounds: impl FnMut(&ryo_tree::tree_read::types::EmbeddedSource) -> core::ops::Range<Position>,
) -> Option<ryo_tree::tree_read::types::EmbeddedSource> {
    let next = sources.partition_point(|source| bounds(source).start <= at);
    next.checked_sub(1_usize)
        .and_then(|index| sources.get(index))
        .filter(|source| at < bounds(source).end)
        .copied()
}
