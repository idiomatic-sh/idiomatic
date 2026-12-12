//! The syntax port, implemented with `tree_sitter_go`, the Go grammar of tree-sitter. The library's tree is a concrete one: every
//! keyword, bracket and comma is a node of it, and the groups it makes are not the ones `go/ast` makes. The adapter reads it into plain
//! data, in the words of Go's own syntax, and the domain finds in it the nodes of `go/ast` and the tokens of `go/token`; they are then
//! written into the element table in the order of the file: a token is under the innermost node that holds it, and the text between
//! two tokens is a `whitespace` token under the node that holds it, so the tokens of the table spell the file.
//!
//! What the library says of the file is the text it could not read, the text it expected, and what it reads where Go does not allow
//! it: each a diagnostic. The library's names stop here; what leaves is the language's own `Kind`.

use ryo_language::{ByteSlice, Count, FileTreeWriter, NameText, Offset, Trees as _, TreesService};
use tree_sitter::{Node as Library, Parser, TreeCursor};

use crate::domain::extras::types::Extra;
use crate::domain::grammar::types::{
    ByteIndex, Concrete, GoText, GrammarForm, Index, Naming, NodeLink, NodePresence, Raw,
};
use crate::domain::modfile::types::GoTreeWriter;
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::Pieces as _;
use crate::domain::pieces::service::PiecesService;
use crate::domain::pieces::types::AstPieces;
use crate::domain::syntax::interface::Output;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::tree_shapes::interface::TreeShapes as _;
use crate::domain::tree_shapes::service::TreeShapesService;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::SyntaxSource;

use super::constants::{
    BYTE_ORDER_MARK, MISSING, NEEDS_COMMA, NOT_UTF8, OUTSIDE_FUNCTION, UNREADABLE, UNTERMINATED,
    WHITE_SPACE,
};
use super::schemas::{closing, form_of, misreading, role_of};
use super::types::{Base, Misreading, Report, Said, TreeSitterScratch, WriteCursor};

/// The `tree_sitter_go` syntax adapter.
#[derive(Debug)]
pub(crate) struct SyntaxTreeSitterGoAdapter<I> {
    /// The instrument kit supplied by the language composition root.
    pub(crate) instruments: I,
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
    std::num::NonZeroU32::new(at.0.saturating_add(1_u32)).map(NodeLink)
}

/// Decodes a compact 1-based `NodeLink` into a slice position.
fn link_pos(link: NodeLink) -> Count {
    Count::from(usize::try_from(link.0.get().saturating_sub(1_u32)).unwrap_or(usize::MAX))
}

/// A parser for Go.
///
/// # Errors
///
/// What the library says when the grammar and the library disagree on their versions.
pub(super) fn parser() -> Result<Parser, tree_sitter::LanguageError> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into())?;
    Ok(parser)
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
        return match misreading(node) {
            Misreading::Statement => Some(Report {
                start,
                end,
                said: Said::OutsideFunction,
            }),
            Misreading::Comma => {
                let last = closing(node).unwrap_or(*node);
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

/// Puts the node `node` of the library, which the cursor is at, in the table of nodes, under `parent`.
fn push(
    nodes: &mut Vec<Raw>,
    cursor: &TreeCursor<'_>,
    parent: Option<Index>,
    form: GrammarForm,
) -> Index {
    let node = cursor.node();
    let at = Index(u32::try_from(nodes.len()).unwrap_or(u32::MAX));
    let at_link = link_of(at);
    let parent_link = parent.and_then(link_of);
    let previous = parent.and_then(|each| {
        let up = nodes.get(usize::try_from(each.0).unwrap_or(usize::MAX))?;
        up.last
    });
    nodes.push(Raw {
        form,
        role: role_of(cursor.field_name().map(NameText::from)),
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
        parent: parent_link,
        first: None,
        last: None,
        next: None,
        previous,
    });
    if let Some(up) =
        parent.and_then(|each| nodes.get_mut(usize::try_from(each.0).unwrap_or(usize::MAX)))
    {
        up.last = at_link;
        if previous.is_none() {
            up.first = at_link;
        }
    }
    if let Some(before) = previous.and_then(|each| nodes.get_mut(usize::from(link_pos(each)))) {
        before.next = at_link;
    }
    at
}

/// Fills reusable `nodes` and `open` buffers from the library's tree, returning a `Concrete` view
/// over `text` and appending library reports into `reports`.
fn concrete_into<'t>(
    tree: &tree_sitter::Tree,
    text: GoText<'t>,
    nodes: &mut Vec<Raw>,
    open: &mut Vec<Index>,
    reports: &mut Vec<Report>,
) -> Concrete<'t> {
    nodes.clear();
    open.clear();
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        let form = form_of(&node);
        let at = push(nodes, &cursor, open.last().copied(), form);
        reports.extend(report(&node, form));
        // A string holds its content and its escapes in the token of its own.
        if form != GrammarForm::Text && cursor.goto_first_child() {
            open.push(at);
            continue;
        }
        while !cursor.goto_next_sibling() {
            if open.pop().is_none() || !cursor.goto_parent() {
                return Concrete {
                    nodes: std::mem::take(nodes),
                    text,
                };
            }
        }
    }
}

/// The library's tree of a file as plain data in the words of Go, and what the library says of it, in the order it meets the nodes.
#[cfg(test)]
pub(super) fn concrete<'t>(
    tree: &tree_sitter::Tree,
    text: GoText<'t>,
    reports: &mut Vec<Report>,
) -> Concrete<'t> {
    let mut nodes = Vec::new();
    let mut open = Vec::new();
    concrete_into(tree, text, &mut nodes, &mut open, reports)
}

/// Writes the text between two tokens: white space, or text the library could not read, as the tokens it is made of.
fn write_gap<O>(cursor: &WriteCursor<'_>, out: &mut O, from: Offset, to: Offset)
where
    O: Output,
{
    let (mut at, stop) = (
        usize::try_from(u32::from(from)).unwrap_or(usize::MAX),
        usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
    );
    let bytes = cursor.bytes;
    // The byte order mark that opens a file is white space, as `go/scanner` reads it.
    let mark = BYTE_ORDER_MARK.len_utf8();
    if at == 0
        && stop >= mark
        && bytes
            .0
            .starts_with(BYTE_ORDER_MARK.encode_utf8(&mut [0; 4]).as_bytes())
    {
        out.token(
            Kind::Extra(Extra::Whitespace),
            Offset::from(0_u32),
            offset(byte_index(Count::from(mark))),
            None,
        );
        at = mark;
    }
    let readable_usize = usize::try_from(cursor.readable.0).unwrap_or(usize::MAX);
    while at < stop {
        let read = at < readable_usize;
        let limit = if read { stop.min(readable_usize) } else { stop };
        let space = |byte: &_| WHITE_SPACE.contains(byte);
        let first = bytes.0.get(at).copied().unwrap_or(b' ');
        let kind = if !read {
            Kind::Extra(Extra::Error)
        } else if space(&first) {
            Kind::Extra(Extra::Whitespace)
        } else {
            Kind::Token(Token::Illegal)
        };
        let mut next = at + 1;
        if read {
            while next < limit && bytes.0.get(next).is_some_and(space) == space(&first) {
                next += 1;
            }
        } else {
            next = limit;
        }
        out.token(
            kind,
            offset(byte_index(Count::from(at))),
            offset(byte_index(Count::from(next))),
            None,
        );
        at = next;
    }
}

/// Writes the gap from where the last token ends to `to`.
fn fill_to<O>(cursor: &mut WriteCursor<'_>, out: &mut O, to: Offset)
where
    O: Output,
{
    if to > cursor.end {
        let from = cursor.end;
        write_gap(cursor, out, from, to);
        cursor.end = to;
    }
}

/// Opens a node of `kind` at `start`, after the gap before it, or where the last token ends when the event starts before it.
fn enter_written<O>(cursor: &mut WriteCursor<'_>, out: &mut O, kind: Kind, start: Offset)
where
    O: Output,
{
    fill_to(cursor, out, start);
    out.enter(kind, start.max(cursor.end));
}

/// Writes a token of `kind`, after the gap before it; a token that starts before the last one ends starts where it ends.
fn token_written<O>(
    cursor: &mut WriteCursor<'_>,
    out: &mut O,
    kind: Kind,
    start: Offset,
    end: Offset,
    decoded: Option<NameText<'_>>,
) where
    O: Output,
{
    fill_to(cursor, out, start);
    let start = start.max(cursor.end);
    let end = end.max(start);
    out.token(kind, start, end, decoded);
    cursor.end = end;
}

/// Closes the innermost node at `end`, after the gap before it, or where the last token ends when that is later.
fn leave_written<O>(cursor: &mut WriteCursor<'_>, out: &mut O, end: Offset)
where
    O: Output,
{
    fill_to(cursor, out, end);
    out.leave(end.max(cursor.end));
}

/// Closes the open nodes that end at or before `upto`.
fn close_nodes<O>(open: &mut Vec<Offset>, cursor: &mut WriteCursor<'_>, out: &mut O, upto: Offset)
where
    O: Output,
{
    while open.last().is_some_and(|end| *end <= upto) {
        if let Some(end) = open.pop() {
            leave_written(cursor, out, end);
        }
    }
}

/// The file `bytes` as the table of its root and what `found` holds under it, in the order of the file: a token is under the innermost
/// node that holds it, and the text between two tokens, under the node that holds it. `readable` is how many bytes of `bytes` the
/// library read.
fn write_tree<O>(
    found: &AstPieces,
    base: Base,
    bytes: SyntaxSource<'_>,
    readable: ByteIndex,
    open: &mut Vec<Offset>,
    out: &mut O,
) where
    O: Output,
{
    let length = offset(byte_index(Count::from(bytes.0.len())));
    let base = u32::try_from(base.0).unwrap_or(u32::MAX);
    let shifted = |index: ByteIndex| offset(ByteIndex(index.0.saturating_add(base)));
    let mut cursor = WriteCursor {
        end: Offset::from(0_u32),
        readable,
        bytes,
    };
    enter_written(
        &mut cursor,
        out,
        Kind::Node(Node::File),
        Offset::from(0_u32),
    );
    open.clear();
    let (mut next_node, mut next_lexeme) = (0_usize, 0_usize);
    loop {
        let node = found.nodes.get(next_node);
        let lexeme = found.lexemes.get(next_lexeme);
        let nodes_first = match (node, lexeme) {
            (Some(each), Some(other)) => each.start <= other.start,
            (Some(_), None) => true,
            (None, _) => false,
        };
        let start = match (node, lexeme) {
            (Some(each), _) if nodes_first => shifted(each.start),
            (_, Some(each)) => shifted(each.start),
            (_, None) => break,
        };
        // The nodes that end where the last token ended are closed before the white space after it, and those that end where the next
        // element starts before that element.
        let last = cursor.end;
        close_nodes(open, &mut cursor, out, last);
        fill_to(&mut cursor, out, start);
        close_nodes(open, &mut cursor, out, start);
        match (nodes_first, node, lexeme) {
            (true, Some(each), _) => {
                enter_written(&mut cursor, out, Kind::Node(each.kind), shifted(each.start));
                open.push(shifted(each.end));
                next_node += 1;
            }
            (false, _, Some(each)) => {
                let (from, to) = (shifted(each.start), shifted(each.end));
                token_written(
                    &mut cursor,
                    out,
                    Kind::Token(each.kind),
                    from,
                    to,
                    PiecesService.value_of(found, each),
                );
                next_lexeme += 1;
            }
            (true, None, _) | (false, _, None) => break,
        }
    }
    close_nodes(open, &mut cursor, out, Offset::from(u32::MAX));
    fill_to(&mut cursor, out, length);
    leave_written(&mut cursor, out, length);
}

/// Writes what the library said, in the file's own places.
fn say<O>(out: &mut O, base: Base, reports: &[Report])
where
    O: Output,
{
    for each in reports {
        let message = match each.said {
            Said::Unreadable => UNREADABLE,
            Said::Missing => MISSING,
            Said::OutsideFunction => OUTSIDE_FUNCTION,
            Said::NeedsComma => NEEDS_COMMA,
            Said::Unterminated => UNTERMINATED,
        };
        let base_u32 = u32::try_from(base.0).unwrap_or(u32::MAX);
        out.diagnose(
            NameText::from(message),
            offset(ByteIndex(each.start.0.saturating_add(base_u32))),
            offset(ByteIndex(each.end.0.saturating_add(base_u32))),
        );
    }
}

/// Maximum concrete CST node count retained across files in per-worker scratch (~288 KB cap) so
/// giant generated files release intermediate concrete buffers before `FileTreeWriter` allocation.
const RETAINED_CONCRETE_CAP: usize = 8_192;

/// Maximum AST piece count retained across files in per-worker scratch (~400 KB cap) so giant
/// files release `AstPieces` before `FileTree` finalization (`by_kind` CSR build).
const RETAINED_PIECE_CAP: usize = 16_384;

/// Clears all reusable piece vectors while preserving heap capacity across files.
fn clear_pieces(pieces: &mut AstPieces) {
    pieces.nodes.clear();
    pieces.lexemes.clear();
    pieces.decoded.0.clear();
    pieces.consumed.clear();
}

/// Parses `text` using reusable `scratch` buffers and writes the resulting tree and diagnostics through `out`.
fn walk_with_scratch<O>(text: SyntaxSource<'_>, scratch: &mut TreeSitterScratch, out: &mut O)
where
    O: Output,
{
    let readable_text = TreesService.readable_text(ByteSlice::from(text.0));
    let readable = <&str>::from(readable_text.0);
    let (base, content) = match readable.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => (Base(BYTE_ORDER_MARK.len_utf8()), rest),
        None => (Base(0), readable),
    };
    scratch.reports.clear();
    clear_pieces(&mut scratch.pieces);
    let mut refused: Option<String> = None;
    if scratch.parser.is_none() {
        match parser() {
            Ok(initialized) => scratch.parser = Some(initialized),
            Err(error) => refused = Some(error.to_string()),
        }
    }
    if let Some(go_parser) = scratch.parser.as_mut()
        && let Some(tree) = go_parser.parse(content, None)
    {
        let concrete = concrete_into(
            &tree,
            GoText(content),
            &mut scratch.nodes,
            &mut scratch.open_concrete,
            &mut scratch.reports,
        );
        drop(tree);
        TreeShapesService.find_into(&concrete, &mut scratch.pieces, &mut scratch.pending);
        if concrete.nodes.capacity() <= RETAINED_CONCRETE_CAP {
            scratch.nodes = concrete.nodes;
        } else {
            drop(concrete);
        }
        PiecesService.arrange(&mut scratch.pieces);
    }
    let readable_len = byte_index(Count::from(readable.len()));
    write_tree(
        &scratch.pieces,
        base,
        text,
        readable_len,
        &mut scratch.open_write,
        out,
    );
    if scratch.pieces.nodes.capacity() > RETAINED_PIECE_CAP
        || scratch.pieces.lexemes.capacity() > RETAINED_PIECE_CAP
    {
        scratch.pieces = AstPieces::default();
    }
    if let Some(reason) = &refused {
        out.diagnose(
            NameText::from(reason.as_str()),
            offset(ByteIndex(0)),
            offset(readable_len),
        );
    }
    if readable.len() < text.0.len() {
        out.diagnose(
            NameText::from(NOT_UTF8),
            offset(readable_len),
            offset(byte_index(Count::from(text.0.len()))),
        );
    }
    say(out, base, &scratch.reports);
}

/// Maximum decoded-string byte capacity retained in `TreeSitterScratch` across files (`32 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 32 * 1024;

/// Maximum stack capacity retained in `TreeSitterScratch` across files.
const SOFT_CAP_STACK: usize = 1_024;

/// Maximum DFS pending capacity retained in `TreeSitterScratch` across files.
const SOFT_CAP_PENDING: usize = 2_048;

/// Maximum parser diagnostic capacity retained in `TreeSitterScratch` across files.
const SOFT_CAP_REPORTS: usize = 256;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl ryo_language::WalkScratch for TreeSitterScratch {
    fn reset_after_file(&mut self) {
        if let Some(parser) = self.parser.as_mut() {
            parser.reset();
        }
        clear_and_shrink_vec(&mut self.nodes, Count::from(RETAINED_CONCRETE_CAP));
        clear_and_shrink_vec(&mut self.open_concrete, Count::from(SOFT_CAP_STACK));
        clear_and_shrink_vec(&mut self.reports, Count::from(SOFT_CAP_REPORTS));
        clear_and_shrink_vec(&mut self.pieces.nodes, Count::from(RETAINED_PIECE_CAP));
        clear_and_shrink_vec(&mut self.pieces.lexemes, Count::from(RETAINED_PIECE_CAP));
        self.pieces.decoded.0.clear();
        if self.pieces.decoded.0.capacity() > SOFT_CAP_DECODED_BYTES {
            self.pieces.decoded.0.shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        clear_and_shrink_vec(&mut self.pieces.consumed, Count::from(RETAINED_PIECE_CAP));
        clear_and_shrink_vec(&mut self.pending, Count::from(SOFT_CAP_PENDING));
        clear_and_shrink_vec(&mut self.open_write, Count::from(SOFT_CAP_STACK));
    }
}

impl<I: ryo_language::Instruments> SyntaxPort for SyntaxTreeSitterGoAdapter<I> {
    type Scratch = TreeSitterScratch;

    fn read(
        &self,
        text: SyntaxSource<'_>,
        scratch: &mut Self::Scratch,
        builder: &mut FileTreeWriter<'_>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(SyntaxTreeSitterGoAdapter.read)
            )));
        walk_with_scratch(text, scratch, &mut GoTreeWriter { builder });
        self.instruments.leave(mark, &[]);
    }
}
