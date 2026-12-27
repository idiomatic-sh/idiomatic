//! Position-independent typed canonical YAML expression-key serialization over flat nodes.

use super::super::schemas;
use super::super::types::{ChildHit, FactMiss, FlatYamlNode, OptionalIdx, SourceText, SpanError};
use super::{facts, scalar_schema};
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, FieldChild};
use ryo_parser_yaml::{YamlBlockScalarInfo, YamlField, YamlNodeFlagEntry, YamlNodeKind};
use scalar_schema::{CanonicalMapEntry, CanonicalScratch};

/// Upper bound on retained canonical output scratch bytes between `expression_key` calls.
const EXPR_OUT_RETAIN_BYTES: usize = 4_096_usize;

/// Upper bound on retained iterative stack slots between `expression_key` calls.
const EXPR_STACK_RETAIN_CAP: usize = 256_usize;

/// Reusable per-file scratch buffers for iterative `expression_key` serialization.
pub(in super::super) struct ExprKeyScratch {
    /// Canonical UTF-8 output, entry ranges, and reorder scratch.
    canonical: CanonicalScratch,
    /// Explicit iterative LIFO step stack.
    stack: Vec<CanonicalStep>,
    /// Stack of `(key_rel_start, key_rel_end)` for currently active nested mapping entries.
    active_key_start: Vec<(usize, usize)>,
}

impl ExprKeyScratch {
    /// Allocate empty reusable expression-key scratch with zero upfront heap allocations.
    pub(in super::super) const fn empty() -> Self {
        Self {
            canonical: CanonicalScratch::empty(),
            stack: Vec::new(),
            active_key_start: Vec::new(),
        }
    }

    /// Clear all scratch buffers and shrink any oversized capacities back to bounded caps.
    fn clear_and_cap(&mut self) {
        self.canonical.clear_and_cap(EXPR_OUT_RETAIN_BYTES);
        self.stack.clear();
        if self.stack.capacity() > EXPR_STACK_RETAIN_CAP {
            self.stack.shrink_to(EXPR_STACK_RETAIN_CAP);
        }
        self.active_key_start.clear();
        if self.active_key_start.capacity() > EXPR_STACK_RETAIN_CAP {
            self.active_key_start.shrink_to(EXPR_STACK_RETAIN_CAP);
        }
    }
}

/// Zero-alloc `with_fact_bytes` path for YAML `SyntaxProperty::ExpressionKey` using reusable scratch.
pub(in super::super) fn with_expression_key_bytes<R>(
    nodes: &[FlatYamlNode],
    node_flags: &[YamlNodeFlagEntry],
    block_scalars: &[YamlBlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
    scratch_cell: &RefCell<ExprKeyScratch>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> Result<FactBytesMatch<R>, FactMiss> {
    let mut local = {
        let mut slot = scratch_cell.borrow_mut();
        core::mem::replace(&mut *slot, ExprKeyScratch::empty())
    };
    local.clear_and_cap();
    let result = {
        let mut writer = CanonicalWriter {
            nodes,
            node_flags,
            block_scalars,
            source,
            scratch: &mut local.canonical,
            stack: &mut local.stack,
            active_key_start: &mut local.active_key_start,
        };
        writer.stack.push(CanonicalStep::Node(node_idx));
        match writer.run() {
            Ok(()) if !writer.scratch.out.is_empty() => Ok(FactBytesMatch::Found(inspect(
                writer.scratch.out.as_bytes(),
            ))),
            Ok(()) | Err(FactMiss::Inapplicable | FactMiss::Overflow) => Ok(FactBytesMatch::Absent),
            Err(FactMiss::Invariant) => Err(FactMiss::Invariant),
        }
    };
    local.clear_and_cap();
    let mut slot = scratch_cell.borrow_mut();
    if local.canonical.out.capacity() >= slot.canonical.out.capacity() {
        *slot = local;
    }
    result
}

/// Position-independent canonical YAML value key for `ExpressionKey` comparison.
pub(super) fn expression_key(
    nodes: &[FlatYamlNode],
    node_flags: &[YamlNodeFlagEntry],
    block_scalars: &[YamlBlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
    scratch_cell: &RefCell<ExprKeyScratch>,
) -> Result<SyntaxValue, FactMiss> {
    let mut local = {
        let mut slot = scratch_cell.borrow_mut();
        core::mem::replace(&mut *slot, ExprKeyScratch::empty())
    };
    local.clear_and_cap();
    let result = {
        let mut writer = CanonicalWriter {
            nodes,
            node_flags,
            block_scalars,
            source,
            scratch: &mut local.canonical,
            stack: &mut local.stack,
            active_key_start: &mut local.active_key_start,
        };
        writer.stack.push(CanonicalStep::Node(node_idx));
        writer.run().and_then(|()| {
            if writer.scratch.out.is_empty() {
                Err(FactMiss::Inapplicable)
            } else {
                Ok(SyntaxValue::Expression(ExpressionKey {
                    shape: writer.scratch.out.as_str().into(),
                    literals: Vec::new().into_boxed_slice(),
                }))
            }
        })
    };
    local.clear_and_cap();
    let mut slot = scratch_cell.borrow_mut();
    if local.canonical.out.capacity() >= slot.canonical.out.capacity() {
        *slot = local;
    }
    result
}

/// Whether a sequence element is the first element emitted inside `[...]`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeqPos {
    /// First element inside `[...]`, no leading comma.
    First,
    /// Subsequent element inside `[...]`, emit leading `,`.
    Rest,
}

/// One pending work item for strictly iterative O(1)-stack canonical YAML serialization.
#[derive(Clone, Copy)]
enum CanonicalStep {
    /// Serialize a flat YAML AST node at this preorder index.
    Node(u32),
    /// Stream the next direct child of a sequence (`child_idx < subtree_end`) without allocating.
    SeqNext {
        /// Preorder index of the next direct sequence child.
        child_idx: u32,
        /// Exclusive preorder end index of the enclosing sequence.
        subtree_end: u32,
        /// Whether this is the first emitted element.
        pos: SeqPos,
    },
    /// Stream the next direct entry of a mapping (`child_idx < subtree_end`) without nested loops.
    MapNext {
        /// Preorder index of the next direct child (`BlockMappingPair`, `FlowPair`, or lone `FlowMapping` node).
        child_idx: u32,
        /// Exclusive preorder end index of the enclosing mapping.
        subtree_end: u32,
        /// Mapping's `out` buffer start watermark.
        out_start: usize,
        /// Mapping's `entries` stack watermark.
        entry_base: usize,
    },
    /// Record start of a mapping entry key.
    MarkKeyStart {
        /// Mapping's `out` buffer start watermark.
        out_start: usize,
    },
    /// Record end of a mapping entry key and emit `:`.
    MarkKeyEnd {
        /// Mapping's `out` buffer start watermark.
        out_start: usize,
    },
    /// Record completed `<canonical_key>:<canonical_val>` entry for sorting at mapping close.
    FinishEntry {
        /// Mapping's `out` buffer start watermark.
        out_start: usize,
        /// Original source start byte offset of the entry.
        source_start: u32,
    },
    /// Emit a literal delimiter or typed null marker.
    Literal(&'static str),
}

/// Cohesive iterative serializer writing a typed canonical YAML expression key.
struct CanonicalWriter<'a, 'buf> {
    /// Flat preorder AST node slice.
    nodes: &'a [FlatYamlNode],
    /// Sparse sorted per-node scalar/document auxiliary flags.
    node_flags: &'a [YamlNodeFlagEntry],
    /// Precomputed block-scalar side table.
    block_scalars: &'a [YamlBlockScalarInfo],
    /// UTF-8 YAML source text.
    source: SourceText<'a>,
    /// Reusable output, entry-range, and reorder scratch buffers.
    scratch: &'buf mut CanonicalScratch,
    /// Explicit iterative LIFO step stack.
    stack: &'buf mut Vec<CanonicalStep>,
    /// Stack of `(key_rel_start, key_rel_end)` for currently active nested mapping entries.
    active_key_start: &'buf mut Vec<(usize, usize)>,
}

impl CanonicalWriter<'_, '_> {
    /// Emit scalar or alias leaf canonical representation.
    fn emit_scalar_or_alias(&mut self, node_idx: u32, flat: FlatYamlNode) -> Result<(), FactMiss> {
        match flat.kind() {
            YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::StringScalar => {
                let decoded = facts::decode_scalar(
                    self.nodes,
                    self.node_flags,
                    self.block_scalars,
                    node_idx,
                    self.source,
                )?;
                self.scratch.write_quoted(decoded.as_str());
                Ok(())
            }
            YamlNodeKind::IntegerScalar => {
                let raw = schemas::flat_text(flat, self.source)
                    .map_err(|SpanError| FactMiss::Invariant)?
                    .trim();
                match scalar_schema::parse_yaml_int(raw) {
                    Ok(value) => {
                        if write!(self.scratch.out, "i:{value}").is_err() {
                            return Err(FactMiss::Overflow);
                        }
                    }
                    Err(FactMiss::Overflow | FactMiss::Inapplicable | FactMiss::Invariant) => {
                        self.scratch.out.push_str("i_raw:");
                        self.scratch.out.push_str(raw);
                    }
                }
                Ok(())
            }
            YamlNodeKind::FloatScalar => {
                let raw = schemas::flat_text(flat, self.source)
                    .map_err(|SpanError| FactMiss::Invariant)?
                    .trim();
                self.scratch.out.push_str("f:");
                self.scratch.push_ascii_lowercase(raw);
                Ok(())
            }
            YamlNodeKind::BooleanScalar => {
                let raw = schemas::flat_text(flat, self.source)
                    .map_err(|SpanError| FactMiss::Invariant)?
                    .trim();
                if raw.eq_ignore_ascii_case("true") {
                    self.scratch.out.push_str("b:true");
                } else if raw.eq_ignore_ascii_case("false") {
                    self.scratch.out.push_str("b:false");
                } else {
                    self.scratch.out.push_str("b:");
                    self.scratch.push_ascii_lowercase(raw);
                }
                Ok(())
            }
            YamlNodeKind::NullScalar => {
                self.scratch.out.push_str("null");
                Ok(())
            }
            YamlNodeKind::Alias => {
                let raw = schemas::flat_text(flat, self.source)
                    .map_err(|SpanError| FactMiss::Invariant)?;
                self.scratch.out.push('*');
                self.scratch.out.push_str(raw.trim_start_matches('*'));
                Ok(())
            }
            YamlNodeKind::Stream
            | YamlNodeKind::Document
            | YamlNodeKind::BlockValue
            | YamlNodeKind::FlowValue
            | YamlNodeKind::BlockMapping
            | YamlNodeKind::BlockMappingPair
            | YamlNodeKind::BlockSequence
            | YamlNodeKind::BlockSequenceItem
            | YamlNodeKind::FlowMapping
            | YamlNodeKind::FlowPair
            | YamlNodeKind::FlowSequence
            | YamlNodeKind::PlainScalar
            | YamlNodeKind::EscapeSequence
            | YamlNodeKind::AliasName
            | YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Tag
            | YamlNodeKind::YamlDirective
            | YamlNodeKind::YamlVersion
            | YamlNodeKind::TagDirective
            | YamlNodeKind::TagHandle
            | YamlNodeKind::TagPrefix
            | YamlNodeKind::ReservedDirective
            | YamlNodeKind::DirectiveName
            | YamlNodeKind::DirectiveParameter => Err(FactMiss::Inapplicable),
        }
    }

    /// Emit one AST node preserving full YAML 1.2 typed structural identity (including tags).
    fn emit_node(&mut self, node_idx: u32) -> Result<(), FactMiss> {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node_idx)) else {
            return Err(FactMiss::Invariant);
        };
        let end = u32::from(flat.subtree_end());
        match flat.kind() {
            YamlNodeKind::BlockValue | YamlNodeKind::FlowValue => self.emit_wrapper(node_idx),
            YamlNodeKind::PlainScalar => match schemas::first_value_child(self.nodes, node_idx) {
                ChildHit::Found(child_idx, _) => {
                    self.stack.push(CanonicalStep::Node(child_idx));
                    Ok(())
                }
                ChildHit::Absent => {
                    let decoded = facts::decode_scalar(
                        self.nodes,
                        self.node_flags,
                        self.block_scalars,
                        node_idx,
                        self.source,
                    )?;
                    self.scratch.write_quoted(decoded.as_str());
                    Ok(())
                }
            },
            YamlNodeKind::BlockSequenceItem => {
                let Some(first_child) = node_idx.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                if first_child < end {
                    self.stack.push(CanonicalStep::Node(first_child));
                } else {
                    self.scratch.out.push_str("null");
                }
                Ok(())
            }
            YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::StringScalar
            | YamlNodeKind::IntegerScalar
            | YamlNodeKind::FloatScalar
            | YamlNodeKind::BooleanScalar
            | YamlNodeKind::NullScalar
            | YamlNodeKind::Alias => self.emit_scalar_or_alias(node_idx, flat),
            YamlNodeKind::BlockSequence | YamlNodeKind::FlowSequence => {
                let Some(first_child) = node_idx.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                self.scratch.out.push('[');
                self.stack.push(CanonicalStep::SeqNext {
                    child_idx: first_child,
                    subtree_end: end,
                    pos: SeqPos::First,
                });
                Ok(())
            }
            YamlNodeKind::BlockMapping | YamlNodeKind::FlowMapping => {
                let Some(first_child) = node_idx.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                let out_start = self.scratch.out.len();
                let entry_base = self.scratch.entries.len();
                self.stack.push(CanonicalStep::MapNext {
                    child_idx: first_child,
                    subtree_end: end,
                    out_start,
                    entry_base,
                });
                Ok(())
            }
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair => {
                self.emit_standalone_pair(node_idx);
                Ok(())
            }
            YamlNodeKind::Stream
            | YamlNodeKind::Document
            | YamlNodeKind::EscapeSequence
            | YamlNodeKind::AliasName
            | YamlNodeKind::Anchor
            | YamlNodeKind::AnchorName
            | YamlNodeKind::Tag
            | YamlNodeKind::YamlDirective
            | YamlNodeKind::YamlVersion
            | YamlNodeKind::TagDirective
            | YamlNodeKind::TagHandle
            | YamlNodeKind::TagPrefix
            | YamlNodeKind::ReservedDirective
            | YamlNodeKind::DirectiveName
            | YamlNodeKind::DirectiveParameter => Err(FactMiss::Inapplicable),
        }
    }

    /// Push serialization steps for a standalone `BlockMappingPair` or `FlowPair` node.
    fn emit_standalone_pair(&mut self, node_idx: u32) {
        self.scratch.out.push_str("p(");
        self.stack.push(CanonicalStep::Literal(")"));
        match schemas::pair_field_child(self.nodes, node_idx, YamlField::Value) {
            FieldChild::Single(val_node) => self.stack.push(CanonicalStep::Node(val_node.0)),
            FieldChild::Absent | FieldChild::Multiple => {
                self.stack.push(CanonicalStep::Literal("null"));
            }
        }
        self.stack.push(CanonicalStep::Literal(":"));
        match schemas::pair_field_child(self.nodes, node_idx, YamlField::Key) {
            FieldChild::Single(key_node) => self.stack.push(CanonicalStep::Node(key_node.0)),
            FieldChild::Absent | FieldChild::Multiple => {
                self.stack.push(CanonicalStep::Literal("null"));
            }
        }
    }

    /// Serialize a `BlockValue`/`FlowValue` wrapper, preserving any explicit YAML `!tag`.
    fn emit_wrapper(&mut self, wrap_idx: u32) -> Result<(), FactMiss> {
        let tag_opt = schemas::wrapper_tag_child(self.nodes, wrap_idx);
        let value_hit = schemas::first_value_child(self.nodes, wrap_idx);
        if let OptionalIdx::At(tag_idx) = tag_opt {
            let Some(&tag_flat) = self.nodes.get(schemas::u32_to_usize(tag_idx)) else {
                return Err(FactMiss::Invariant);
            };
            let tag_text = schemas::flat_text(tag_flat, self.source)
                .map_err(|SpanError| FactMiss::Invariant)?;
            self.scratch.out.push_str("t:");
            self.scratch.out.push_str(tag_text);
            self.scratch.out.push('(');
            self.stack.push(CanonicalStep::Literal(")"));
        }
        match value_hit {
            ChildHit::Found(content_idx, _) => {
                self.stack.push(CanonicalStep::Node(content_idx));
            }
            ChildHit::Absent => {
                self.scratch.out.push_str("null");
            }
        }
        Ok(())
    }

    /// Push serialization steps for one direct entry inside a mapping (pair OR lone flow-mapping key `{a}`).
    fn step_map_next(
        &mut self,
        child_idx: u32,
        subtree_end: u32,
        out_start: usize,
        entry_base: usize,
    ) -> Result<(), FactMiss> {
        if child_idx >= subtree_end {
            return self.scratch.finish_mapping(entry_base, out_start);
        }
        let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child_idx)) else {
            return Err(FactMiss::Invariant);
        };
        self.stack.push(CanonicalStep::MapNext {
            child_idx: u32::from(child_flat.subtree_end()),
            subtree_end,
            out_start,
            entry_base,
        });
        self.stack.push(CanonicalStep::FinishEntry {
            out_start,
            source_start: u32::from(child_flat.start()),
        });
        if matches!(
            child_flat.kind(),
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
        ) {
            match schemas::pair_field_child(self.nodes, child_idx, YamlField::Value) {
                FieldChild::Single(val_node) => {
                    self.stack.push(CanonicalStep::Node(val_node.0));
                }
                FieldChild::Absent | FieldChild::Multiple => {
                    self.stack.push(CanonicalStep::Literal("null"));
                }
            }
            self.stack.push(CanonicalStep::MarkKeyEnd { out_start });
            match schemas::pair_field_child(self.nodes, child_idx, YamlField::Key) {
                FieldChild::Single(key_node) => {
                    self.stack.push(CanonicalStep::Node(key_node.0));
                }
                FieldChild::Absent | FieldChild::Multiple => {
                    self.stack.push(CanonicalStep::Literal("null"));
                }
            }
            self.stack.push(CanonicalStep::MarkKeyStart { out_start });
        } else {
            self.stack.push(CanonicalStep::Literal("null"));
            self.stack.push(CanonicalStep::MarkKeyEnd { out_start });
            self.stack.push(CanonicalStep::Node(child_idx));
            self.stack.push(CanonicalStep::MarkKeyStart { out_start });
        }
        Ok(())
    }

    /// Drain the iterative worklist into `self.scratch.out`.
    fn run(&mut self) -> Result<(), FactMiss> {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::Literal(text) => self.scratch.out.push_str(text),
                CanonicalStep::MarkKeyStart { out_start } => {
                    let rel_start = self.scratch.out.len().saturating_sub(out_start);
                    self.active_key_start.push((rel_start, rel_start));
                }
                CanonicalStep::MarkKeyEnd { out_start } => {
                    let rel_end = self.scratch.out.len().saturating_sub(out_start);
                    let Some(top) = self.active_key_start.last_mut() else {
                        return Err(FactMiss::Invariant);
                    };
                    top.1 = rel_end;
                    self.scratch.out.push(':');
                }
                CanonicalStep::FinishEntry {
                    out_start,
                    source_start,
                } => {
                    let Some((key_rel_start, key_rel_end)) = self.active_key_start.pop() else {
                        return Err(FactMiss::Invariant);
                    };
                    let entry_rel_end = self.scratch.out.len().saturating_sub(out_start);
                    self.scratch.entries.push(CanonicalMapEntry {
                        key_rel_start,
                        key_rel_end,
                        entry_rel_end,
                        source_start,
                    });
                }
                CanonicalStep::SeqNext {
                    child_idx,
                    subtree_end,
                    pos,
                } => {
                    if child_idx >= subtree_end {
                        self.scratch.out.push(']');
                    } else {
                        let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child_idx))
                        else {
                            return Err(FactMiss::Invariant);
                        };
                        if pos == SeqPos::Rest {
                            self.scratch.out.push(',');
                        }
                        self.stack.push(CanonicalStep::SeqNext {
                            child_idx: u32::from(child_flat.subtree_end()),
                            subtree_end,
                            pos: SeqPos::Rest,
                        });
                        self.stack.push(CanonicalStep::Node(child_idx));
                    }
                }
                CanonicalStep::MapNext {
                    child_idx,
                    subtree_end,
                    out_start,
                    entry_base,
                } => {
                    self.step_map_next(child_idx, subtree_end, out_start, entry_base)?;
                }
                CanonicalStep::Node(node_idx) => self.emit_node(node_idx)?,
            }
        }
        Ok(())
    }
}
