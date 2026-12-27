//! Grammar lookup table builders, span conversion, and error span collection for `ts_yaml`.

use super::types::{CommentKindId, MappedNode, MappedTsField, SourceText, YamlGrammarTables};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::num::{NonZeroU16, NonZeroUsize};
use rustc_hash::FxHashMap;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use strum::IntoEnumIterator as _;
use tree_sitter::{Language, Node as TsNode, TreeCursor};

/// Checked coordinate conversion failure when a byte offset plus BOM exceeds `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OffsetOverflow;

/// Load the compiled `tree-sitter-yaml` grammar handle.
pub(super) fn yaml_language() -> Language {
    Language::new(tree_sitter_yaml::LANGUAGE)
}

/// Validate that the complete original source length (including BOM) fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a post-BOM `usize` byte offset into a checked BOM-shifted `Offset`.
#[inline]
pub(super) fn checked_offset(byte_pos: usize, bom: Offset) -> Result<Offset, OffsetOverflow> {
    let Ok(local) = u32::try_from(byte_pos) else {
        return Err(OffsetOverflow);
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow),
    }
}

/// Convert a post-BOM `usize` byte offset into a BOM-shifted `Offset` after `validate_source_len`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    if let Ok(offset) = checked_offset(byte_pos, bom) {
        offset
    } else {
        let max_local = usize::try_from(u32::MAX - u32::from(bom)).unwrap_or(0_usize);
        assert!(
            byte_pos <= max_local,
            "YAML offset {byte_pos} plus BOM {} exceeded u32::MAX despite open_tree length check",
            u32::from(bom)
        );
        Offset::from(0_u32)
    }
}

/// Half-open UTF-8 byte span of a non-root `node` shifted by `bom`, checked against `u32::MAX`.
#[inline]
pub(super) fn checked_child_span(
    node: TsNode<'_>,
    bom: Offset,
) -> Result<ByteSpan, OffsetOverflow> {
    Ok(ByteSpan {
        start: checked_offset(node.start_byte(), bom)?,
        end: checked_offset(node.end_byte(), bom)?,
    })
}

/// Raw `tree-sitter-yaml` byte range paired with the file's leading BOM offset.
pub(super) struct TsRangeSpanSchema {
    /// Start byte offset relative to the post-BOM slice.
    pub(super) start: usize,
    /// Exclusive end byte offset relative to the post-BOM slice.
    pub(super) end: usize,
    /// Byte length of the optional leading UTF-8 BOM.
    pub(super) bom: Offset,
}

impl From<TsRangeSpanSchema> for ByteSpan {
    fn from(schema: TsRangeSpanSchema) -> Self {
        Self {
            start: to_offset(schema.start, schema.bom),
            end: to_offset(schema.end, schema.bom),
        }
    }
}

/// Half-open UTF-8 byte span of a non-root `node` shifted by `bom`.
#[inline]
pub(super) fn child_span(node: TsNode<'_>, bom: Offset) -> ByteSpan {
    ByteSpan::from(TsRangeSpanSchema {
        start: node.start_byte(),
        end: node.end_byte(),
        bom,
    })
}

/// Half-open UTF-8 byte span of `node` shifted by `bom` (`0..source_len` for the root `stream`).
#[inline]
pub(super) fn node_span(
    node: TsNode<'_>,
    root: TsNode<'_>,
    bom: Offset,
    source_len: Offset,
) -> ByteSpan {
    if node.id() == root.id() {
        return ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        };
    }
    child_span(node, bom)
}

/// Borrow the source slice spanned by `node`.
#[inline]
pub(super) fn node_text<'a>(node: TsNode<'_>, source: SourceText<'a>) -> &'a str {
    source
        .0
        .get(node.start_byte()..node.end_byte())
        .unwrap_or_default()
}

/// Resolve the incoming `FieldCode` at `cursor`'s current child edge in O(1).
#[inline]
pub(super) fn cursor_field_code(cursor: &TreeCursor<'_>, tables: &YamlGrammarTables) -> FieldCode {
    cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
        tables
            .field_by_ts_id
            .get(NonZeroUsize::from(fid).get())
            .copied()
            .unwrap_or(FieldCode::NO_FIELD)
    })
}

/// Resolve the AST `Node` kind of `node` in O(1).
#[inline]
pub(super) fn kind_of(node: TsNode<'_>, tables: &YamlGrammarTables) -> MappedNode {
    match tables.node_by_id.get(usize::from(node.kind_id())) {
        Some(&mapped) => mapped,
        None => MappedNode::NotNode,
    }
}

/// Whether `node` is guaranteed to have zero child AST productions in `tree-sitter-yaml`.
const fn node_is_leaf(node: Node) -> Flag {
    if matches!(
        node,
        Node::BlockScalar
            | Node::BooleanScalar
            | Node::FloatScalar
            | Node::IntegerScalar
            | Node::NullScalar
            | Node::StringScalar
            | Node::TimestampScalar
            | Node::EscapeSequence
            | Node::AliasName
            | Node::AnchorName
            | Node::Tag
            | Node::YamlVersion
            | Node::TagHandle
            | Node::TagPrefix
            | Node::DirectiveName
            | Node::DirectiveParameter
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Map an unnamed `tree-sitter-yaml` token spelling to its `Token` variant.
fn map_unnamed_token(spelling: &str) -> Token {
    match spelling {
        "---" => Token::DocStart,
        "..." => Token::DocEnd,
        "{" => Token::LBrace,
        "}" => Token::RBrace,
        "[" => Token::LBracket,
        "]" => Token::RBracket,
        ":" => Token::Colon,
        "," => Token::Comma,
        "-" => Token::Dash,
        "?" => Token::Question,
        "&" => Token::Ampersand,
        "*" => Token::Star,
        "|" => Token::Pipe,
        ">" => Token::Greater,
        "'" => Token::SingleQuote,
        "\"" => Token::DoubleQuote,
        _ => Token::PunctLex,
    }
}

/// Build the O(1) symbol and field lookup tables once from `tree_sitter_yaml::LANGUAGE`.
pub(super) fn build_tables(language: &Language) -> YamlGrammarTables {
    let node_by_kebab: FxHashMap<&'static str, Node> = Node::iter()
        .map(|node| (<&'static str>::from(node), node))
        .collect();
    let sym_count = language.node_kind_count();
    let mut node_by_id = vec![MappedNode::NotNode; sym_count];
    let mut leaf_by_id = vec![Flag::Lowered; sym_count];
    let mut token_by_id = vec![Token::ErrorLex; sym_count];
    let mut comment_kind_id = u16::MAX;

    for sym_idx in 0_usize..sym_count {
        let Ok(sym_id) = u16::try_from(sym_idx) else {
            break;
        };
        let Some(name) = language.node_kind_for_id(sym_id) else {
            continue;
        };
        if language.node_kind_is_named(sym_id) {
            if name == "comment" {
                comment_kind_id = sym_id;
                if let Some(slot) = token_by_id.get_mut(sym_idx) {
                    *slot = Token::Comment;
                }
                continue;
            }
            let kebab = name.replace('_', "-");
            if let Some(&node) = node_by_kebab.get(kebab.as_str()) {
                if let Some(slot) = node_by_id.get_mut(sym_idx) {
                    *slot = MappedNode::Known(node);
                }
                if let Some(slot) = leaf_by_id.get_mut(sym_idx) {
                    *slot = node_is_leaf(node);
                }
            }
        } else if let Some(slot) = token_by_id.get_mut(sym_idx) {
            *slot = map_unnamed_token(name);
        } else {
            // Symbol index beyond table length cannot occur.
        }
    }

    let ts_field_count = language.field_count();
    let mut field_by_ts_id = vec![FieldCode::NO_FIELD; ts_field_count.saturating_add(1_usize)];
    let mut ts_field_by_code = vec![MappedTsField::Absent; Field::iter().count()];
    for field in Field::iter() {
        if field == Field::None {
            continue;
        }
        let kebab: &'static str = field.into();
        let snake = kebab.replace('-', "_");
        if let Some(ts_id) = language.field_id_for_name(&snake) {
            let raw_id = ts_id.get();
            let code = FieldCode::from(field);
            if let Some(slot) = field_by_ts_id.get_mut(usize::from(raw_id)) {
                *slot = code;
            }
            if let Some(slot) = ts_field_by_code.get_mut(usize::from(code.0)) {
                *slot = MappedTsField::Present(ts_id);
            }
        }
    }
    let key_field_id = language
        .field_id_for_name("key")
        .map_or(0_u16, NonZeroU16::get);
    let value_field_id = language
        .field_id_for_name("value")
        .map_or(0_u16, NonZeroU16::get);

    YamlGrammarTables {
        node_by_id: node_by_id.into_boxed_slice(),
        leaf_by_id: leaf_by_id.into_boxed_slice(),
        token_by_id: token_by_id.into_boxed_slice(),
        field_by_ts_id: field_by_ts_id.into_boxed_slice(),
        ts_field_by_code: ts_field_by_code.into_boxed_slice(),
        comment_kind_id: CommentKindId(comment_kind_id),
        key_field_id,
        value_field_id,
    }
}

/// Push children of `node` that carry syntax errors onto `stack` in reverse order.
fn push_error_children<'a>(
    node: TsNode<'a>,
    cursor: &mut TreeCursor<'a>,
    stack: &mut Vec<TsNode<'a>>,
) {
    cursor.reset(node);
    if cursor.goto_first_child() {
        let base = stack.len();
        loop {
            let child = cursor.node();
            if child.has_error() || child.is_error() || child.is_missing() {
                stack.push(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
        if let Some(pushed) = stack.get_mut(base..) {
            pushed.reverse();
        }
    }
}

/// Collect syntax error spans from `root` when `root.has_error()` is true.
pub(super) fn collect_parse_errors(
    root: TsNode<'_>,
    bom: Offset,
    out: &mut Vec<ByteSpan>,
) -> Result<(), WalkError> {
    if !root.has_error() {
        return Ok(());
    }
    let mut cursor = root.walk();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            let Ok(span) = checked_child_span(node, bom) else {
                return Err(WalkError::Library);
            };
            out.push(span);
            continue;
        }
        if !node.has_error() {
            continue;
        }
        push_error_children(node, &mut cursor, &mut stack);
    }
    Ok(())
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
