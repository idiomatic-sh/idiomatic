//! Zero-per-witness-`Vec` collection item expansion and flow-path witness row materialization.

use super::super::constants::EMPTY_STR;
use super::super::schema::{BindingSlotPos, BoundLookup, RenderedItem};
use super::super::types::{FactEntry, FactRow, RowBindings, RowFacts};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use compact_str::CompactString;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    CharacterEscape, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Count, KindBits, NameText, Offset, SyntaxProperty};
use std::fmt::Write as _;
use std::rc::Rc;

/// Render one collection item's typed key into an inline-capable `CompactString` with zero heap alloc for short keys.
fn render_collection_item(
    property: SyntaxProperty,
    item: &SyntaxItem,
) -> Result<RenderedItem, WalkError> {
    let name: NameText<'static> = match (property, &item.key) {
        (SyntaxProperty::PatternReference, SyntaxItemKey::PatternReference(val)) => (*val).into(),
        (SyntaxProperty::PatternIssue, SyntaxItemKey::PatternIssue(val)) => (*val).into(),
        (SyntaxProperty::PatternSequence, SyntaxItemKey::PatternSequence(val)) => (*val).into(),
        (SyntaxProperty::PatternClass, SyntaxItemKey::PatternClass(val)) => (*val).into(),
        (
            SyntaxProperty::PatternCharacter,
            SyntaxItemKey::PatternCharacter { escape, code_point },
        ) => {
            let notation = NameText::from(*escape);
            let mut buf = CompactString::const_new(EMPTY_STR);
            buf.push_str(notation.0.as_ref());
            if let CharacterEscape::Octal(digits) = escape {
                buf.push(' ');
                if write!(buf, "{digits}").is_err() {
                    // Writing to an in-memory CompactString is infallible.
                }
            }
            buf.push(' ');
            buf.push('U');
            buf.push('+');
            if write!(buf, "{code_point:04X}").is_err() {
                // Writing to an in-memory CompactString is infallible.
            }
            return Ok(RenderedItem(buf));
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
fn project_item_binding<N>(
    property: SyntaxProperty,
    parent_binding: BoundSlot<N>,
    base: BoundSlot<N>,
    item: &SyntaxItem,
) -> Result<BoundSlot<N>, WalkError>
where
    N: Copy,
{
    let mut updated = base;
    if matches!(
        property,
        SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
    ) {
        updated.start = item.span.start;
        updated.end = item.span.end;
        if property == SyntaxProperty::BindingDeclaration {
            updated.id = NodeIdentity {
                start: updated.start,
                end: updated.end,
                kind: KindBits(0),
            };
        }
        return Ok(updated);
    }
    updated.start = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.start.0)
            .ok_or(WalkError::Library)?,
    );
    updated.end = Offset(
        parent_binding
            .start
            .0
            .checked_add(item.span.end.0)
            .ok_or(WalkError::Library)?,
    );
    if updated.start > updated.end || updated.end > parent_binding.end {
        return Err(WalkError::Library);
    }
    Ok(updated)
}

impl<N> FactRow<N>
where
    N: Copy,
{
    /// Expand one collection-valued syntax property into per-item candidate rows without per-item `Vec` copies.
    pub(super) fn expand_collection_items(
        mut self,
        slot: Count,
        property: SyntaxProperty,
        parent_binding: BoundSlot<N>,
        items: &[SyntaxItem],
        work: &mut Vec<Self>,
    ) -> Result<(), WalkError> {
        let Some((first, rest)) = items.split_first() else {
            return Ok(());
        };
        let slot_pos = self.bindings.slot_pos(slot);
        if rest.is_empty() {
            if let BindingSlotPos::At(idx) = slot_pos
                && let BoundLookup::Found(entry) = self.bindings.get_at(idx)
            {
                let updated = project_item_binding(property, parent_binding, entry, first)?;
                self.bindings.set_at(idx, updated);
            }
            let rendered = render_collection_item(property, first)?;
            self.facts.push_entry(FactEntry {
                slot,
                prop: property,
                val: Rc::new(SyntaxValue::Text(rendered.0)),
            });
            work.push(self);
            return Ok(());
        }
        let base_entry = match slot_pos {
            BindingSlotPos::At(idx) => self.bindings.get_at(idx),
            BindingSlotPos::Absent => BoundLookup::Absent,
        };
        let base_bindings = self.bindings.into_shared();
        let prefix_facts = self.facts.into_shared();
        let anc_counts = self.anc_counts;
        work.reserve(items.len());
        for item in items.iter().rev() {
            let rendered = render_collection_item(property, item)?;
            let bindings = match (slot_pos, base_entry) {
                (BindingSlotPos::At(patch_idx), BoundLookup::Found(entry)) => {
                    let patch = project_item_binding(property, parent_binding, entry, item)?;
                    RowBindings::Overlay {
                        base: Rc::clone(&base_bindings),
                        patch_idx,
                        patch,
                    }
                }
                _ => RowBindings::Shared(Rc::clone(&base_bindings)),
            };
            work.push(Self {
                bindings,
                facts: RowFacts::Appended {
                    prefix: Rc::clone(&prefix_facts),
                    tail: FactEntry {
                        slot,
                        prop: property,
                        val: Rc::new(SyntaxValue::Text(rendered.0)),
                    },
                },
                anc_counts: Rc::clone(&anc_counts),
            });
        }
        Ok(())
    }

    /// Materialize one candidate row per flow-path witness span without per-witness `Vec` copies.
    pub(super) fn push_path_rows(
        mut self,
        slot: Count,
        property: SyntaxProperty,
        val: &Rc<SyntaxValue>,
        mut spans: Vec<ByteSpan>,
        next: &mut Vec<Self>,
    ) {
        let Some(last_span) = spans.pop() else {
            return;
        };
        let slot_pos = self.bindings.slot_pos(slot);
        if spans.is_empty() {
            if let BindingSlotPos::At(idx) = slot_pos
                && let BoundLookup::Found(mut entry) = self.bindings.get_at(idx)
            {
                entry.start = last_span.start;
                entry.end = last_span.end;
                self.bindings.set_at(idx, entry);
            }
            self.facts.push_entry(FactEntry {
                slot,
                prop: property,
                val: Rc::clone(val),
            });
            next.push(self);
            return;
        }
        spans.push(last_span);
        let base_entry = match slot_pos {
            BindingSlotPos::At(idx) => self.bindings.get_at(idx),
            BindingSlotPos::Absent => BoundLookup::Absent,
        };
        let base_bindings = self.bindings.into_shared();
        let prefix_facts = self.facts.into_shared();
        let anc_counts = self.anc_counts;
        next.reserve(spans.len());
        for span in spans {
            let bindings = match (slot_pos, base_entry) {
                (BindingSlotPos::At(patch_idx), BoundLookup::Found(mut patch)) => {
                    patch.start = span.start;
                    patch.end = span.end;
                    RowBindings::Overlay {
                        base: Rc::clone(&base_bindings),
                        patch_idx,
                        patch,
                    }
                }
                _ => RowBindings::Shared(Rc::clone(&base_bindings)),
            };
            next.push(Self {
                bindings,
                facts: RowFacts::Appended {
                    prefix: Rc::clone(&prefix_facts),
                    tail: FactEntry {
                        slot,
                        prop: property,
                        val: Rc::clone(val),
                    },
                },
                anc_counts: Rc::clone(&anc_counts),
            });
        }
    }
}
