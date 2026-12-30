//! Position-independent typed canonical YAML expression-key serialization over flat nodes.

use super::super::constants::{
    EXPR_BOOL_FALSE, EXPR_BOOL_PREFIX, EXPR_BOOL_TRUE, EXPR_CLOSE_PAREN, EXPR_COLON,
    EXPR_FLOAT_PREFIX, EXPR_INT_PREFIX, EXPR_INT_RAW_PREFIX, EXPR_NULL_LIT, EXPR_OUT_RETAIN_BYTES,
    EXPR_PAIR_OPEN, EXPR_STACK_RETAIN_CAP, EXPR_TAG_PREFIX, YAML_FALSE_LIT, YAML_TRUE_LIT,
};
use super::super::schemas;
use super::super::types::{
    ByteLen, CanonicalMapEntry, CanonicalScratch, CanonicalStep, ChildHit, EntryIndex,
    ExprKeyScratch, FactMiss, FlagBits, KeySpan, OptionalIdx, SeqPos, SourceText, SpanError,
    YamlBytePos, YamlNode, YamlSlice,
};
use super::{scalar, scalar_schema};
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;
use ryo_parser::FlatNode;
use ryo_parser_yaml::{YamlBlockScalarInfo, YamlField, YamlNodeKind};

/// Clear all reusable expression-key scratch buffers and cap their retained capacities.
pub(in super::super) fn clear_and_cap_scratch(scratch: &mut ExprKeyScratch) {
    scalar_schema::clear_and_cap(&mut scratch.canonical, ByteLen(EXPR_OUT_RETAIN_BYTES));
    scratch.stack.clear();
    if scratch.stack.capacity() > EXPR_STACK_RETAIN_CAP {
        scratch.stack.shrink_to(EXPR_STACK_RETAIN_CAP);
    }
    scratch.active_key_start.clear();
    if scratch.active_key_start.capacity() > EXPR_STACK_RETAIN_CAP {
        scratch.active_key_start.shrink_to(EXPR_STACK_RETAIN_CAP);
    }
}

/// Write a position-independent canonical YAML expression key into reusable `scratch` and return its slice.
pub(in super::super) fn write_expression_key<'s>(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &'s mut ExprKeyScratch,
) -> Result<YamlSlice<'s>, FactMiss> {
    clear_and_cap_scratch(scratch);
    let mut writer = CanonicalWriter {
        nodes,
        node_flag_bits,
        block_scalars,
        source,
        scratch: &mut scratch.canonical,
        stack: &mut scratch.stack,
        active_key_start: &mut scratch.active_key_start,
    };
    writer.stack.push(CanonicalStep::Node(node));
    writer.run()?;
    if scratch.canonical.out.0.is_empty() {
        Err(FactMiss::Inapplicable)
    } else {
        Ok(YamlSlice(scratch.canonical.out.0.as_str()))
    }
}

/// Position-independent canonical YAML value key for `ExpressionKey` comparison.
pub(in super::super) fn expression_key(
    nodes: &[FlatNode<YamlNodeKind, YamlField>],
    node_flag_bits: FlagBits<'_>,
    block_scalars: &[YamlBlockScalarInfo],
    node: YamlNode,
    source: SourceText<'_>,
    scratch: &mut ExprKeyScratch,
) -> Result<SyntaxValue, FactMiss> {
    let slice = write_expression_key(nodes, node_flag_bits, block_scalars, node, source, scratch)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: slice.0.into(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Cohesive iterative serializer writing a typed canonical YAML expression key.
struct CanonicalWriter<'a, 'buf> {
    /// Flat preorder AST node slice.
    nodes: &'a [FlatNode<YamlNodeKind, YamlField>],
    /// Dense 1-bit-per-node auxiliary flag bitset for O(1) scalar decode gating.
    node_flag_bits: FlagBits<'a>,
    /// Precomputed block-scalar side table.
    block_scalars: &'a [YamlBlockScalarInfo],
    /// UTF-8 YAML source text.
    source: SourceText<'a>,
    /// Reusable output, entry-range, and reorder scratch buffers.
    scratch: &'buf mut CanonicalScratch,
    /// Explicit iterative LIFO step stack.
    stack: &'buf mut Vec<CanonicalStep>,
    /// Stack of active key byte ranges for currently open nested mapping entries.
    active_key_start: &'buf mut Vec<KeySpan>,
}

impl CanonicalWriter<'_, '_> {
    /// Emit scalar or alias leaf canonical representation.
    fn emit_scalar_or_alias(
        &mut self,
        node: YamlNode,
        flat: FlatNode<YamlNodeKind, YamlField>,
    ) -> Result<(), FactMiss> {
        match flat.kind() {
            YamlNodeKind::DoubleQuoteScalar
            | YamlNodeKind::SingleQuoteScalar
            | YamlNodeKind::BlockScalar
            | YamlNodeKind::StringScalar => {
                let decoded = scalar::decode_scalar(
                    self.nodes,
                    self.node_flag_bits,
                    self.block_scalars,
                    node,
                    self.source,
                )?;
                scalar_schema::write_quoted(self.scratch, scalar::scalar_slice(&decoded));
                Ok(())
            }
            YamlNodeKind::IntegerScalar => {
                let raw = YamlSlice(
                    schemas::flat_text(flat, self.source)
                        .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?
                        .0
                        .trim(),
                );
                match scalar_schema::parse_yaml_int(raw) {
                    Ok(value) => {
                        self.scratch.out.0.push_str(EXPR_INT_PREFIX);
                        if write!(self.scratch.out.0, "{}", value.0).is_err() {
                            return Err(FactMiss::Overflow);
                        }
                    }
                    Err(FactMiss::Overflow | FactMiss::Inapplicable | FactMiss::Invariant) => {
                        self.scratch.out.0.push_str(EXPR_INT_RAW_PREFIX);
                        self.scratch.out.0.push_str(raw.0);
                    }
                }
                Ok(())
            }
            YamlNodeKind::FloatScalar => {
                let raw = YamlSlice(
                    schemas::flat_text(flat, self.source)
                        .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?
                        .0
                        .trim(),
                );
                self.scratch.out.0.push_str(EXPR_FLOAT_PREFIX);
                scalar_schema::push_ascii_lowercase(self.scratch, raw);
                Ok(())
            }
            YamlNodeKind::BooleanScalar => {
                let raw = YamlSlice(
                    schemas::flat_text(flat, self.source)
                        .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?
                        .0
                        .trim(),
                );
                if raw.0.eq_ignore_ascii_case(YAML_TRUE_LIT) {
                    self.scratch.out.0.push_str(EXPR_BOOL_TRUE);
                } else if raw.0.eq_ignore_ascii_case(YAML_FALSE_LIT) {
                    self.scratch.out.0.push_str(EXPR_BOOL_FALSE);
                } else {
                    self.scratch.out.0.push_str(EXPR_BOOL_PREFIX);
                    scalar_schema::push_ascii_lowercase(self.scratch, raw);
                }
                Ok(())
            }
            YamlNodeKind::NullScalar => {
                self.scratch.out.0.push_str(EXPR_NULL_LIT);
                Ok(())
            }
            YamlNodeKind::Alias => {
                let raw = schemas::flat_text(flat, self.source)
                    .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
                self.scratch.out.0.push('*');
                self.scratch.out.0.push_str(raw.0.trim_start_matches('*'));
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
    fn emit_node(&mut self, node: YamlNode) -> Result<(), FactMiss> {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
            return Err(FactMiss::Invariant);
        };
        let end = YamlNode(u32::from(flat.subtree_end()));
        match flat.kind() {
            YamlNodeKind::BlockValue | YamlNodeKind::FlowValue => self.emit_wrapper(node),
            YamlNodeKind::PlainScalar => match schemas::first_value_child(self.nodes, node) {
                ChildHit::Found {
                    node: child_node, ..
                } => {
                    self.stack.push(CanonicalStep::Node(child_node));
                    Ok(())
                }
                ChildHit::Absent => {
                    let decoded = scalar::decode_scalar(
                        self.nodes,
                        self.node_flag_bits,
                        self.block_scalars,
                        node,
                        self.source,
                    )?;
                    scalar_schema::write_quoted(self.scratch, scalar::scalar_slice(&decoded));
                    Ok(())
                }
            },
            YamlNodeKind::BlockSequenceItem => {
                let Some(first_child) = node.0.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                if first_child < end.0 {
                    self.stack.push(CanonicalStep::Node(YamlNode(first_child)));
                } else {
                    self.scratch.out.0.push_str(EXPR_NULL_LIT);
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
            | YamlNodeKind::Alias => self.emit_scalar_or_alias(node, flat),
            YamlNodeKind::BlockSequence | YamlNodeKind::FlowSequence => {
                let Some(first_child) = node.0.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                self.scratch.out.0.push('[');
                self.stack.push(CanonicalStep::SeqNext {
                    child: YamlNode(first_child),
                    subtree_end: end,
                    pos: SeqPos::First,
                });
                Ok(())
            }
            YamlNodeKind::BlockMapping | YamlNodeKind::FlowMapping => {
                let Some(first_child) = node.0.checked_add(1_u32) else {
                    return Err(FactMiss::Invariant);
                };
                let out_start = ByteLen(self.scratch.out.0.len());
                let entry_base = EntryIndex(self.scratch.entries.len());
                self.stack.push(CanonicalStep::MapNext {
                    child: YamlNode(first_child),
                    subtree_end: end,
                    out_start,
                    entry_base,
                });
                Ok(())
            }
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair => {
                self.emit_standalone_pair(node);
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
    fn emit_standalone_pair(&mut self, node: YamlNode) {
        self.scratch.out.0.push_str(EXPR_PAIR_OPEN);
        self.stack
            .push(CanonicalStep::Literal(YamlSlice(EXPR_CLOSE_PAREN)));
        match schemas::pair_field_child(self.nodes, node, YamlField::Value) {
            FieldChild::Single(val_node) => self.stack.push(CanonicalStep::Node(val_node)),
            FieldChild::Absent | FieldChild::Multiple => {
                self.stack
                    .push(CanonicalStep::Literal(YamlSlice(EXPR_NULL_LIT)));
            }
        }
        self.stack
            .push(CanonicalStep::Literal(YamlSlice(EXPR_COLON)));
        match schemas::pair_field_child(self.nodes, node, YamlField::Key) {
            FieldChild::Single(key_node) => self.stack.push(CanonicalStep::Node(key_node)),
            FieldChild::Absent | FieldChild::Multiple => {
                self.stack
                    .push(CanonicalStep::Literal(YamlSlice(EXPR_NULL_LIT)));
            }
        }
    }

    /// Serialize a `BlockValue`/`FlowValue` wrapper, preserving any explicit YAML `!tag`.
    fn emit_wrapper(&mut self, wrap: YamlNode) -> Result<(), FactMiss> {
        let tag_opt = schemas::wrapper_tag_child(self.nodes, wrap);
        let value_hit = schemas::first_value_child(self.nodes, wrap);
        if let OptionalIdx::At(tag_node) = tag_opt {
            let Some(&tag_flat) = self.nodes.get(schemas::u32_to_usize(tag_node.0)) else {
                return Err(FactMiss::Invariant);
            };
            let tag_text = schemas::flat_text(tag_flat, self.source)
                .map_err(|SpanError::OutOfBounds| FactMiss::Invariant)?;
            self.scratch.out.0.push_str(EXPR_TAG_PREFIX);
            self.scratch.out.0.push_str(tag_text.0);
            self.scratch.out.0.push('(');
            self.stack
                .push(CanonicalStep::Literal(YamlSlice(EXPR_CLOSE_PAREN)));
        }
        match value_hit {
            ChildHit::Found {
                node: content_node, ..
            } => {
                self.stack.push(CanonicalStep::Node(content_node));
            }
            ChildHit::Absent => {
                self.scratch.out.0.push_str(EXPR_NULL_LIT);
            }
        }
        Ok(())
    }

    /// Push serialization steps for one direct entry inside a mapping (pair OR lone flow-mapping key `{a}`).
    fn step_map_next(
        &mut self,
        child: YamlNode,
        subtree_end: YamlNode,
        out_start: ByteLen,
        entry_base: EntryIndex,
    ) -> Result<(), FactMiss> {
        if child.0 >= subtree_end.0 {
            return scalar_schema::finish_mapping(self.scratch, entry_base, out_start);
        }
        let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child.0)) else {
            return Err(FactMiss::Invariant);
        };
        self.stack.push(CanonicalStep::MapNext {
            child: YamlNode(u32::from(child_flat.subtree_end())),
            subtree_end,
            out_start,
            entry_base,
        });
        self.stack.push(CanonicalStep::FinishEntry {
            out_start,
            source_start: YamlBytePos(u32::from(child_flat.start())),
        });
        if matches!(
            child_flat.kind(),
            YamlNodeKind::BlockMappingPair | YamlNodeKind::FlowPair
        ) {
            match schemas::pair_field_child(self.nodes, child, YamlField::Value) {
                FieldChild::Single(val_node) => {
                    self.stack.push(CanonicalStep::Node(val_node));
                }
                FieldChild::Absent | FieldChild::Multiple => {
                    self.stack
                        .push(CanonicalStep::Literal(YamlSlice(EXPR_NULL_LIT)));
                }
            }
            self.stack.push(CanonicalStep::MarkKeyEnd { out_start });
            match schemas::pair_field_child(self.nodes, child, YamlField::Key) {
                FieldChild::Single(key_node) => {
                    self.stack.push(CanonicalStep::Node(key_node));
                }
                FieldChild::Absent | FieldChild::Multiple => {
                    self.stack
                        .push(CanonicalStep::Literal(YamlSlice(EXPR_NULL_LIT)));
                }
            }
            self.stack.push(CanonicalStep::MarkKeyStart { out_start });
        } else {
            self.stack
                .push(CanonicalStep::Literal(YamlSlice(EXPR_NULL_LIT)));
            self.stack.push(CanonicalStep::MarkKeyEnd { out_start });
            self.stack.push(CanonicalStep::Node(child));
            self.stack.push(CanonicalStep::MarkKeyStart { out_start });
        }
        Ok(())
    }

    /// Drain the iterative worklist into `self.scratch.out`.
    fn run(&mut self) -> Result<(), FactMiss> {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::Literal(text) => self.scratch.out.0.push_str(text.0),
                CanonicalStep::MarkKeyStart { out_start } => {
                    let rel_start = ByteLen(self.scratch.out.0.len().saturating_sub(out_start.0));
                    self.active_key_start.push(KeySpan {
                        start: rel_start,
                        end: rel_start,
                    });
                }
                CanonicalStep::MarkKeyEnd { out_start } => {
                    let rel_end = ByteLen(self.scratch.out.0.len().saturating_sub(out_start.0));
                    let Some(top) = self.active_key_start.last_mut() else {
                        return Err(FactMiss::Invariant);
                    };
                    top.end = rel_end;
                    self.scratch.out.0.push(':');
                }
                CanonicalStep::FinishEntry {
                    out_start,
                    source_start,
                } => {
                    let Some(span) = self.active_key_start.pop() else {
                        return Err(FactMiss::Invariant);
                    };
                    let entry_rel_end =
                        ByteLen(self.scratch.out.0.len().saturating_sub(out_start.0));
                    self.scratch.entries.push(CanonicalMapEntry {
                        key_rel_start: span.start,
                        key_rel_end: span.end,
                        entry_rel_end,
                        source_start,
                    });
                }
                CanonicalStep::SeqNext {
                    child,
                    subtree_end,
                    pos,
                } => {
                    if child.0 >= subtree_end.0 {
                        self.scratch.out.0.push(']');
                    } else {
                        let Some(&child_flat) = self.nodes.get(schemas::u32_to_usize(child.0))
                        else {
                            return Err(FactMiss::Invariant);
                        };
                        if pos == SeqPos::Rest {
                            self.scratch.out.0.push(',');
                        }
                        self.stack.push(CanonicalStep::SeqNext {
                            child: YamlNode(u32::from(child_flat.subtree_end())),
                            subtree_end,
                            pos: SeqPos::Rest,
                        });
                        self.stack.push(CanonicalStep::Node(child));
                    }
                }
                CanonicalStep::MapNext {
                    child,
                    subtree_end,
                    out_start,
                    entry_base,
                } => {
                    self.step_map_next(child, subtree_end, out_start, entry_base)?;
                }
                CanonicalStep::Node(node) => self.emit_node(node)?,
            }
        }
        Ok(())
    }
}
