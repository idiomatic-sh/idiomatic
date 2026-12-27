//! Collection item expansion and flow-path witness row materialization helpers.

use super::super::super::types::{FactEntry, FactRow, RenderedItem};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Count, KindBits, NameText, Offset, SyntaxProperty};
use std::fmt::Write as _;
use std::rc::Rc;

/// Precomputed position of the target capture slot inside `FactRow::bindings`.
#[derive(Clone, Copy)]
enum BindingSlotPos {
    /// Target slot does not appear in `bindings`.
    Absent,
    /// Zero-based index inside `bindings`.
    At(usize),
}

/// Reusable item-text renderer and row expander sharing immutable `Rc` buffers across expanded rows.
struct CollectionExpander<'a, N> {
    /// Source row being expanded.
    row: &'a FactRow<N>,
    /// Precomputed slot index in `row.bindings`.
    slot_pos: BindingSlotPos,
    /// Target capture slot receiving the expanded item.
    slot: Count,
    /// Collection syntax property being expanded.
    property: SyntaxProperty,
    /// Parent binding providing base span for relative collection items.
    parent_binding: BoundSlot<N>,
    /// Reusable formatting buffer for `PatternCharacter` keys.
    text_buf: String,
}

impl<N> CollectionExpander<'_, N>
where
    N: Copy,
{
    /// Render one collection item's typed key into its canonical comparison text using `self.text_buf`.
    fn render_item(&mut self, item: &SyntaxItem) -> Result<RenderedItem, WalkError> {
        const TEXT_BUF_RETAIN_CAP: usize = 64;
        let name: NameText<'static> = match (self.property, &item.key) {
            (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => {
                (*val).into()
            }
            (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
            (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
            (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
            (
                SyntaxProperty::PatternCharacter,
                SyntaxItemKey::PatternCharacter { escape, code_point },
            ) => {
                let notation = NameText::from(*escape);
                self.text_buf.clear();
                if self.text_buf.capacity() > TEXT_BUF_RETAIN_CAP {
                    self.text_buf.shrink_to(TEXT_BUF_RETAIN_CAP);
                }
                self.text_buf.push_str(notation.0.as_ref());
                if let CharacterEscape::Octal(digits) = escape {
                    self.text_buf.push(' ');
                    if write!(self.text_buf, "{digits}").is_err() {
                        // Writing to an in-memory String is infallible.
                    }
                }
                self.text_buf.push_str(" U+");
                if write!(self.text_buf, "{code_point:04X}").is_err() {
                    // Writing to an in-memory String is infallible.
                }
                return Ok(RenderedItem(self.text_buf.as_str().into()));
            }
            (
                SyntaxProperty::DecorationItem
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::BindingDeclaration,
                SyntaxItemKey::Text(text),
            ) => return Ok(RenderedItem(text.as_ref().into())),
            _ => return Err(WalkError::Library),
        };
        Ok(RenderedItem(name.0.into()))
    }

    /// Compute the updated `BoundSlot` for one expanded collection item.
    fn project_item_binding(
        &self,
        base: BoundSlot<N>,
        item: &SyntaxItem,
    ) -> Result<BoundSlot<N>, WalkError> {
        let mut updated = base;
        if matches!(
            self.property,
            SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
        ) {
            updated.start = item.span.start;
            updated.end = item.span.end;
            if self.property == SyntaxProperty::BindingDeclaration {
                updated.id = NodeIdentity {
                    start: updated.start,
                    end: updated.end,
                    kind: KindBits(0),
                };
            }
            return Ok(updated);
        }
        updated.start = Offset(
            self.parent_binding
                .start
                .0
                .checked_add(item.span.start.0)
                .ok_or(WalkError::Library)?,
        );
        updated.end = Offset(
            self.parent_binding
                .start
                .0
                .checked_add(item.span.end.0)
                .ok_or(WalkError::Library)?,
        );
        if updated.start > updated.end || updated.end > self.parent_binding.end {
            return Err(WalkError::Library);
        }
        Ok(updated)
    }

    /// Materialize one expanded `FactRow` sharing `Rc` facts and `anc_counts` in O(1).
    fn build_item_row(&mut self, item: &SyntaxItem) -> Result<FactRow<N>, WalkError> {
        let mut next_bindings = Vec::from(self.row.bindings.as_slice());
        if let BindingSlotPos::At(idx) = self.slot_pos
            && let Some(entry) = next_bindings.get_mut(idx)
        {
            *entry = self.project_item_binding(*entry, item)?;
        }
        let rendered = self.render_item(item)?;
        let mut next_facts: Vec<FactEntry> = self.row.facts.iter().map(FactEntry::share).collect();
        next_facts.push(FactEntry {
            slot: self.slot,
            prop: self.property,
            val: Rc::new(SyntaxValue::Text(rendered.0)),
        });
        Ok(FactRow {
            bindings: next_bindings,
            facts: next_facts,
            anc_counts: Rc::clone(&self.row.anc_counts),
        })
    }
}

/// Expand one collection-valued syntax property into per-item candidate rows.
pub(in super::super) fn expand_collection_items<N>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    items: &[SyntaxItem],
    work: &mut Vec<FactRow<N>>,
) -> Result<(), WalkError>
where
    N: Copy,
{
    let slot_pos = match row.bindings.iter().position(|bound| bound.slot == slot) {
        Some(idx) => BindingSlotPos::At(idx),
        None => BindingSlotPos::Absent,
    };
    let mut expander = CollectionExpander {
        row,
        slot_pos,
        slot,
        property,
        parent_binding,
        text_buf: String::new(),
    };
    work.reserve(items.len());
    for item in items.iter().rev() {
        work.push(expander.build_item_row(item)?);
    }
    Ok(())
}

/// Build one flow-path witness row sharing `Rc` facts and `anc_counts` in O(1).
fn build_path_witness_row<N>(
    row: &FactRow<N>,
    slot_pos: BindingSlotPos,
    slot: Count,
    property: SyntaxProperty,
    val: &Rc<SyntaxValue>,
    span: ByteSpan,
) -> FactRow<N>
where
    N: Copy,
{
    let mut next_bindings = Vec::from(row.bindings.as_slice());
    if let BindingSlotPos::At(idx) = slot_pos
        && let Some(target) = next_bindings.get_mut(idx)
    {
        target.start = span.start;
        target.end = span.end;
    }
    let mut next_facts: Vec<FactEntry> = row.facts.iter().map(FactEntry::share).collect();
    next_facts.push(FactEntry {
        slot,
        prop: property,
        val: Rc::clone(val),
    });
    FactRow {
        bindings: next_bindings,
        facts: next_facts,
        anc_counts: Rc::clone(&row.anc_counts),
    }
}

/// Materialize one candidate row per flow-path witness span, updating `slot` to the witness span.
pub(in super::super) fn push_path_rows<N>(
    row: &FactRow<N>,
    slot: Count,
    property: SyntaxProperty,
    val: &Rc<SyntaxValue>,
    spans: Vec<ByteSpan>,
    next: &mut Vec<FactRow<N>>,
) where
    N: Copy,
{
    let slot_pos = match row.bindings.iter().position(|bound| bound.slot == slot) {
        Some(idx) => BindingSlotPos::At(idx),
        None => BindingSlotPos::Absent,
    };
    next.reserve(spans.len());
    for span in spans {
        next.push(build_path_witness_row(
            row, slot_pos, slot, property, val, span,
        ));
    }
}
