//! Position-independent canonical YAML expression-key serialization over flat nodes.

use super::super::schemas;
use super::super::types::{
    BlockScalarInfo, FactMiss, FlatField, FlatKind, FlatYamlNode, ScalarText, SourceText,
};
use super::{facts, scalar_schema};
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::FieldChild;

/// Position-independent canonical YAML value key for `ExpressionKey` comparison.
pub(super) fn expression_key(
    nodes: &[FlatYamlNode],
    block_scalars: &[BlockScalarInfo],
    node_idx: u32,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut writer = CanonicalWriter {
        nodes,
        block_scalars,
        source,
        out: String::with_capacity(32_usize),
        stack: vec![CanonicalStep::Node(node_idx)],
        map_entries: Vec::with_capacity(16_usize),
    };
    writer.run();
    if writer.out.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: writer.out.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Whether a sequence element is the first element emitted inside `[...]`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeqPos {
    /// First element inside `[...]`, no leading comma.
    First,
    /// Subsequent element inside `[...]`, emit leading `,`.
    Rest,
}

/// One pending work item for iterative canonical YAML serialization.
enum CanonicalStep<'a> {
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
    /// Emit a literal delimiter or null marker.
    Literal(&'static str),
    /// Emit a quoted mapping key followed by `:`.
    Key(ScalarText<'a>),
}

/// Cohesive iterative serializer writing a canonical YAML expression key.
struct CanonicalWriter<'a> {
    /// Flat preorder AST node slice.
    nodes: &'a [FlatYamlNode],
    /// Precomputed block-scalar side table.
    block_scalars: &'a [BlockScalarInfo],
    /// Post-BOM UTF-8 YAML source text.
    source: SourceText<'a>,
    /// Output canonical buffer.
    out: String,
    /// Iterative LIFO step stack.
    stack: Vec<CanonicalStep<'a>>,
    /// Reusable buffer sorting mapping pair keys without per-mapping `Vec` allocations.
    map_entries: Vec<(ScalarText<'a>, u32, u32)>,
}

impl<'a> CanonicalWriter<'a> {
    /// Decode a mapping pair's key scalar text, defaulting to empty text on missing/non-scalar keys.
    fn pair_key(&self, pair_idx: u32) -> ScalarText<'a> {
        match schemas::pair_field_child(self.nodes, pair_idx, FlatField::Key) {
            FieldChild::Single(key_node) => {
                match facts::decode_scalar(self.nodes, self.block_scalars, key_node.0, self.source)
                {
                    Ok(val) => val,
                    Err(FactMiss::Inapplicable | FactMiss::Overflow) => ScalarText::Borrowed(""),
                }
            }
            FieldChild::Absent | FieldChild::Multiple => ScalarText::Borrowed(""),
        }
    }

    /// Append a quoted escaped string into `self.out`.
    fn write_quoted(&mut self, text: &str) {
        self.out.push('"');
        for ch in text.chars() {
            match ch {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    /// Append `text` folded to ASCII lowercase without allocating an intermediate `String`.
    fn push_ascii_lowercase(&mut self, text: &str) {
        for ch in text.chars() {
            self.out.push(ch.to_ascii_lowercase());
        }
    }

    /// Push canonical serialization steps for a YAML mapping sorted by decoded key onto `self.stack`.
    fn push_mapping(&mut self, map_idx: u32, subtree_end: u32) {
        self.map_entries.clear();
        self.map_entries.shrink_to(256_usize);
        scalar_schema::collect_sorted_mapping_entries(
            self.nodes,
            self.block_scalars,
            map_idx,
            subtree_end,
            self.source,
            &mut self.map_entries,
        );
        self.stack.push(CanonicalStep::Literal("}"));
        for (idx, (key_text, _, pair_idx)) in self.map_entries.drain(..).enumerate().rev() {
            match schemas::pair_field_child(self.nodes, pair_idx, FlatField::Value) {
                FieldChild::Single(val_node) => self.stack.push(CanonicalStep::Node(val_node.0)),
                FieldChild::Absent | FieldChild::Multiple => {
                    self.stack.push(CanonicalStep::Literal("null"));
                }
            }
            self.stack.push(CanonicalStep::Key(key_text));
            if idx > 0_usize {
                self.stack.push(CanonicalStep::Literal(","));
            }
        }
    }

    /// Emit one unwrapped AST node step.
    fn emit_node(&mut self, node_idx: u32) {
        let Ok((inner_idx, inner_flat)) = facts::unwrap_value_node(self.nodes, node_idx) else {
            return;
        };
        match inner_flat.kind {
            FlatKind::BlockSequenceItem => {
                let first_child = inner_idx.saturating_add(1_u32);
                if first_child < inner_flat.subtree_end {
                    self.stack.push(CanonicalStep::Node(first_child));
                } else {
                    self.out.push_str("null");
                }
            }
            FlatKind::DoubleQuoteScalar
            | FlatKind::SingleQuoteScalar
            | FlatKind::BlockScalar
            | FlatKind::StringScalar
            | FlatKind::PlainScalar => {
                if let Ok(decoded) =
                    facts::decode_scalar(self.nodes, self.block_scalars, inner_idx, self.source)
                {
                    self.write_quoted(decoded.as_str());
                }
            }
            FlatKind::IntegerScalar | FlatKind::FloatScalar => {
                self.out.push_str("n:");
                self.out
                    .push_str(schemas::flat_text(inner_flat, self.source).trim());
            }
            FlatKind::BooleanScalar => {
                let raw = schemas::flat_text(inner_flat, self.source).trim();
                if raw.eq_ignore_ascii_case("true") {
                    self.out.push_str("b:true");
                } else if raw.eq_ignore_ascii_case("false") {
                    self.out.push_str("b:false");
                } else {
                    self.out.push_str("b:");
                    self.push_ascii_lowercase(raw);
                }
            }
            FlatKind::NullScalar => self.out.push_str("null"),
            FlatKind::BlockSequence | FlatKind::FlowSequence => {
                self.out.push('[');
                self.stack.push(CanonicalStep::SeqNext {
                    child_idx: inner_idx.saturating_add(1_u32),
                    subtree_end: inner_flat.subtree_end,
                    pos: SeqPos::First,
                });
            }
            FlatKind::BlockMapping | FlatKind::FlowMapping => {
                self.out.push('{');
                self.push_mapping(inner_idx, inner_flat.subtree_end);
            }
            FlatKind::BlockMappingPair | FlatKind::FlowPair => {
                let key_text = self.pair_key(inner_idx);
                self.write_quoted(key_text.as_str());
                self.out.push(':');
                match schemas::pair_field_child(self.nodes, inner_idx, FlatField::Value) {
                    FieldChild::Single(val_node) => {
                        self.stack.push(CanonicalStep::Node(val_node.0));
                    }
                    FieldChild::Absent | FieldChild::Multiple => self.out.push_str("null"),
                }
            }
            FlatKind::Alias => {
                self.out.push('*');
                self.out
                    .push_str(schemas::flat_text(inner_flat, self.source).trim_start_matches('*'));
            }
            FlatKind::Stream
            | FlatKind::Document
            | FlatKind::BlockValue
            | FlatKind::FlowValue
            | FlatKind::EscapeSequence
            | FlatKind::AliasName
            | FlatKind::Anchor
            | FlatKind::AnchorName
            | FlatKind::Tag
            | FlatKind::YamlDirective
            | FlatKind::YamlVersion
            | FlatKind::TagDirective
            | FlatKind::TagHandle
            | FlatKind::TagPrefix
            | FlatKind::ReservedDirective
            | FlatKind::DirectiveName
            | FlatKind::DirectiveParameter => {
                self.out
                    .push_str(schemas::flat_text(inner_flat, self.source));
            }
        }
    }

    /// Drain the iterative worklist into `self.out`.
    fn run(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::Literal(text) => self.out.push_str(text),
                CanonicalStep::Key(key_text) => {
                    self.write_quoted(key_text.as_str());
                    self.out.push(':');
                }
                CanonicalStep::SeqNext {
                    child_idx,
                    subtree_end,
                    pos,
                } => {
                    if child_idx >= subtree_end {
                        self.out.push(']');
                    } else if let Some(&child_flat) =
                        self.nodes.get(schemas::u32_to_usize(child_idx))
                    {
                        if pos == SeqPos::Rest {
                            self.out.push(',');
                        }
                        self.stack.push(CanonicalStep::SeqNext {
                            child_idx: child_flat.subtree_end,
                            subtree_end,
                            pos: SeqPos::Rest,
                        });
                        self.stack.push(CanonicalStep::Node(child_idx));
                    } else {
                        self.out.push(']');
                    }
                }
                CanonicalStep::Node(node_idx) => self.emit_node(node_idx),
            }
        }
    }
}
