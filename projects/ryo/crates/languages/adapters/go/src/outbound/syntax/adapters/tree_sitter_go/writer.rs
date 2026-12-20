//! Translate the library's cursor into grammar records.

use super::schemas;
use super::types::{Misreading, Report, Said};
use crate::domain::grammar::types::{
    ByteIndex, GrammarForm, Index, Naming, NodeLink, NodePresence, Raw,
};
use ryo_language::Count;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::TableOrdinal;
use std::num::NonZeroU32;
use tree_sitter::{LanguageError, Node as Library, Parser, Tree as SyntaxTree};
/// A parser for Go.
///
/// # Errors
///
/// What the library says when the grammar and the library disagree on their versions.
pub(super) fn parser() -> Result<Parser, LanguageError> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into())?;
    Ok(parser)
}

/// The offset of a byte index of the file.
pub(super) fn offset(index: ByteIndex) -> Offset {
    Offset::from(index.0)
}

/// Converts a `Count` byte position to a compact `ByteIndex`.
pub(super) fn byte_index(at: Count) -> ByteIndex {
    ByteIndex(TableOrdinal::from_index(usize::from(at)).0)
}

/// Encodes a 0-based `Index` as a compact 1-based `NodeLink`.
fn link_of(at: Index) -> Option<NodeLink> {
    NonZeroU32::new(at.0.saturating_add(1_u32)).map(NodeLink)
}

/// What the library says of the node `node`, besides what it is.
fn report(node: &Library<'_>, form: GrammarForm) -> Option<Report> {
    let (start, end) = (
        byte_index(Count::from(node.start_byte())),
        byte_index(Count::from(node.end_byte())),
    );
    let said = if node.is_missing() {
        Said::Missing
    } else if node.is_error() {
        Said::Unreadable
    } else if form == GrammarForm::Text && node.has_error() {
        Said::Unterminated
    } else {
        return match schemas::misreading(node) {
            Misreading::Statement => Some(Report {
                start,
                end,
                said: Said::OutsideFunction,
            }),
            Misreading::Comma => {
                let last = schemas::closing(node).unwrap_or(*node);
                Some(Report {
                    start: byte_index(Count::from(last.start_byte())),
                    end: byte_index(Count::from(last.end_byte())),
                    said: Said::NeedsComma,
                })
            }
            Misreading::Fits => None,
        };
    };
    Some(Report { start, end, said })
}

/// Adapt the library cursor to preorder grammar records, without a second tree allocation.
pub(super) fn records<'a>(
    tree: &'a SyntaxTree,
    open: &'a mut Vec<Index>,
    reports: &'a mut Vec<Report>,
) -> impl Iterator<Item = Raw> + 'a {
    open.clear();
    let mut cursor = tree.walk();
    let mut complete = false;
    // map_while emits exactly one record per cursor position until traversal ends.
    // Only the parent links need a position here. The assembler owns table offsets.
    let positions = std::iter::successors(Some(Index(0)), |at| Some(Index(at.0.saturating_add(1))));
    positions.map_while(move |at| {
        if complete {
            return None;
        }
        let node = cursor.node();
        let form = schemas::form_of(&node);
        let record = Raw {
            form,
            role: schemas::role_of(cursor.field_name().map(NameText::from)),
            naming: if node.is_named() {
                Naming::Named
            } else {
                Naming::Anonymous
            },
            presence: if node.is_missing() {
                NodePresence::Missing
            } else {
                NodePresence::Read
            },
            start: byte_index(Count::from(node.start_byte())),
            end: byte_index(Count::from(node.end_byte())),
            parent: open.last().copied().and_then(link_of),
            first: None,
            last: None,
            next: None,
            previous: None,
        };
        reports.extend(report(&node, form));
        // A string holds its content and escapes in its own token.
        if form != GrammarForm::Text && cursor.goto_first_child() {
            open.push(at);
        } else {
            while !cursor.goto_next_sibling() {
                if open.pop().is_none() || !cursor.goto_parent() {
                    complete = true;
                    break;
                }
            }
        }
        Some(record)
    })
}
