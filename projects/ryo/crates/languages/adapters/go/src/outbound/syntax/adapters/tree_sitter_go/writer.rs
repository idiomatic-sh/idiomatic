//! Translate the library's cursor into grammar records and stream ordered Go elements into the file writer.

use super::constants::{
    BYTE_ORDER_MARK, MISSING, NEEDS_COMMA, NOT_UTF8, OUTSIDE_FUNCTION, UNREADABLE, UNTERMINATED,
    WHITE_SPACE,
};
use super::schemas;
use super::types::{Base, Misreading, Report, Said, WriteCursor};
use crate::domain::extras::types::Extra;
use crate::domain::grammar::types::{
    ByteIndex, GrammarForm, Index, Naming, NodeLink, NodePresence, Raw,
};
use crate::domain::modfile::interface::TreeOutputServicePort as Output;
use crate::domain::nodes::types::Node;
use crate::domain::pieces::types::AstPieces;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Count;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::author::types::ByteSlice;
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
fn offset(index: ByteIndex) -> Offset {
    Offset::from(index.0)
}

/// Converts a `Count` byte position to a compact `ByteIndex`.
fn byte_index(at: Count) -> ByteIndex {
    ByteIndex(u32::try_from(usize::from(at)).unwrap_or(u32::MAX))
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

/// The output and reusable stack belong to a single visit.
pub(super) struct GoWriter<'visit, 'source, O> {
    /// Selected output for this file.
    out: &'visit mut O,
    /// Reused offsets of nodes waiting to close.
    open: &'visit mut Vec<Offset>,
    /// Last emitted byte and readable prefix.
    cursor: WriteCursor<'source>,
}

impl<'visit, 'source, O: Output> GoWriter<'visit, 'source, O> {
    /// Bind the numbered writer and the worker's storage for this traversal.
    pub(super) fn new(
        out: &'visit mut O,
        open: &'visit mut Vec<Offset>,
        bytes: ByteSlice<'source>,
        readable: Count,
    ) -> Self {
        open.clear();
        Self {
            out,
            open,
            cursor: WriteCursor {
                end: Offset::from(0_u32),
                readable,
                bytes,
            },
        }
    }

    /// Writes the text between two tokens: white space, or text the library could not read, as the tokens it is made of.
    fn write_gap(&mut self, from: Offset, to: Offset) {
        let (mut at, stop) = (
            usize::try_from(u32::from(from)).unwrap_or(usize::MAX),
            usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
        );
        let bytes: &[u8] = self.cursor.bytes.into();
        // The byte order mark that opens a file is white space, as `go/scanner` reads it.
        let mark = BYTE_ORDER_MARK.len_utf8();
        if at == 0
            && stop >= mark
            && bytes.starts_with(BYTE_ORDER_MARK.encode_utf8(&mut [0; 4]).as_bytes())
        {
            self.out.emit_token(
                Kind::Extra(Extra::Whitespace),
                Offset::from(0_u32),
                offset(byte_index(Count::from(mark))),
                None,
            );
            at = mark;
        }
        let readable_usize = usize::from(self.cursor.readable);
        while at < stop {
            let read = at < readable_usize;
            let limit = if read { stop.min(readable_usize) } else { stop };
            let space = |byte: &_| WHITE_SPACE.contains(byte);
            let first = bytes.get(at).copied().unwrap_or(b' ');
            let kind = if !read {
                Kind::Extra(Extra::Error)
            } else if space(&first) {
                Kind::Extra(Extra::Whitespace)
            } else {
                Kind::Token(Token::Illegal)
            };
            let mut next = at + 1;
            if read {
                while next < limit && bytes.get(next).is_some_and(space) == space(&first) {
                    next += 1;
                }
            } else {
                next = limit;
            }
            self.out.emit_token(
                kind,
                offset(byte_index(Count::from(at))),
                offset(byte_index(Count::from(next))),
                None,
            );
            at = next;
        }
    }

    /// Writes the gap from where the last token ends to `to`.
    fn fill_to(&mut self, to: Offset) {
        if to > self.cursor.end {
            let from = self.cursor.end;
            self.write_gap(from, to);
            self.cursor.end = to;
        }
    }

    /// Opens a node of `kind` at `start`, after the gap before it, or where the last token ends when the event starts before it.
    fn enter_written(&mut self, kind: Kind, start: Offset) {
        self.fill_to(start);
        self.out.enter(kind, start.max(self.cursor.end));
    }

    /// Writes a token of `kind`, after the gap before it; a token that starts before the last one ends starts where it ends.
    fn token_written(&mut self, kind: Kind, start: Offset, end: Offset) {
        self.fill_to(start);
        let start = start.max(self.cursor.end);
        let end = end.max(start);
        self.out.emit_token(kind, start, end, None);
        self.cursor.end = end;
    }

    /// Closes the innermost node at `end`, after the gap before it, or where the last token ends when that is later.
    fn leave_written(&mut self, end: Offset) {
        self.fill_to(end);
        self.out.leave(end.max(self.cursor.end));
    }

    /// Closes the open nodes that end at or before `upto`.
    fn close_nodes(&mut self, upto: Offset) {
        while self.open.last().is_some_and(|end| *end <= upto) {
            if let Some(end) = self.open.pop() {
                self.leave_written(end);
            }
        }
    }

    /// The file as the table of its root and what `found` holds under it, in the order of the file: a token is under the innermost
    /// node that holds it, and the text between two tokens, under the node that holds it.
    pub(super) fn write_tree(&mut self, found: &AstPieces, base: Base) {
        let length = offset(byte_index(Count::from(
            <&[u8]>::from(self.cursor.bytes).len(),
        )));
        let base = u32::try_from(base.0).unwrap_or(u32::MAX);
        let shifted = |index: ByteIndex| offset(ByteIndex(index.0.saturating_add(base)));
        self.enter_written(Kind::Node(Node::File), Offset::from(0_u32));

        let (mut next_node, mut next_lexeme) = (0_usize, 0_usize);
        loop {
            let node = found.nodes.get(next_node);
            let lexeme = found.lexemes.get(next_lexeme);
            let nodes_first = match (node, lexeme) {
                (Some(each), Some(other)) => each.start <= other.span.start,
                (Some(_), None) => true,
                (None, _) => false,
            };
            let start = match (node, lexeme) {
                (Some(each), _) if nodes_first => shifted(each.start),
                (_, Some(each)) => shifted(each.span.start),
                (_, None) => break,
            };
            // The nodes that end where the last token ended are closed before the white space after it, and those that end where the next
            // element starts before that element.
            let last = self.cursor.end;
            self.close_nodes(last);
            self.fill_to(start);
            self.close_nodes(start);
            match (nodes_first, node, lexeme) {
                (true, Some(each), _) => {
                    self.enter_written(Kind::Node(each.kind), shifted(each.start));
                    self.open.push(shifted(each.end));
                    next_node += 1;
                }
                (false, _, Some(each)) => {
                    let (from, to) = (shifted(each.span.start), shifted(each.span.end));
                    self.token_written(Kind::Token(each.kind), from, to);
                    next_lexeme += 1;
                }
                (true, None, _) | (false, _, None) => break,
            }
        }
        self.close_nodes(Offset::from(u32::MAX));
        self.fill_to(length);
        self.leave_written(length);
    }

    /// Writes what the library said, in the file's own places.
    fn say(&mut self, base: Base, reports: &[Report]) {
        for each in reports {
            let message = match each.said {
                Said::Unreadable => UNREADABLE,
                Said::Missing => MISSING,
                Said::OutsideFunction => OUTSIDE_FUNCTION,
                Said::NeedsComma => NEEDS_COMMA,
                Said::Unterminated => UNTERMINATED,
            };
            let base_u32 = u32::try_from(base.0).unwrap_or(u32::MAX);
            self.out.report(
                NameText::from(message),
                offset(ByteIndex(each.start.0.saturating_add(base_u32))),
                offset(ByteIndex(each.end.0.saturating_add(base_u32))),
            );
        }
    }

    /// Publish the parser's reports after the numbered tree is complete.
    pub(super) fn diagnostics(
        &mut self,
        base: Base,
        reports: &[Report],
        refused: Option<NameText<'_>>,
    ) {
        let readable_len = byte_index(self.cursor.readable);
        let bytes: &[u8] = self.cursor.bytes.into();
        if let Some(reason) = refused {
            self.out
                .report(reason, offset(ByteIndex(0)), offset(readable_len));
        }
        if usize::from(self.cursor.readable) < bytes.len() {
            self.out.report(
                NameText::from(NOT_UTF8),
                offset(readable_len),
                offset(byte_index(Count::from(bytes.len()))),
            );
        }
        self.say(base, reports);
    }
}
