//! The syntax port, implemented with `tree_sitter_go`, the Go grammar of tree-sitter. The library's tree is a concrete one: every
//! keyword, bracket and comma is a node of it, and the groups it makes are not the ones `go/ast` makes. The adapter reads it into plain
//! data, in the words of Go's own syntax, and the domain finds in it the nodes of `go/ast` and the tokens of `go/token`; they are then
//! written into the element table in the order of the file: a token is under the innermost node that holds it, and the text between
//! two tokens is a `whitespace` token under the node that holds it, so the tokens of the table spell the file.
//!
//! What the library says of the file is the text it could not read, the text it expected, and what it reads where Go does not allow
//! it: each a diagnostic. The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::{
    BYTE_ORDER_MARK, MISSING, NEEDS_COMMA, NOT_UTF8, OUTSIDE_FUNCTION, UNREADABLE, UNTERMINATED,
    WHITE_SPACE,
};
use super::types::{Base, Said, TreeSitterBuffers, WriteCursor};
use super::writer;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::grammar::interface::GrammarAssemblyServicePort;
use crate::domain::grammar::types::{ByteIndex, GoText};
use crate::domain::modfile::interface::TreeOutputServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
/// The `tree_sitter_go` syntax adapter.
pub(super) struct SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q> {
    /// Creates reusable parser state before reading a file.
    scratch: Q,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Reads the valid UTF-8 prefix of the file.
    source: T,
    /// Links the parser records in source order.
    grammar: G,
    /// Concrete-to-Go syntax discovery.
    shapes: S,
    /// Final nesting order of the completed file.
    order: A,
}

impl<I, T, G, S, A, Q> SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(
        instruments: I,
        source: T,
        grammar: G,
        shapes: S,
        order: A,
        scratch: Q,
    ) -> Self {
        Self {
            scratch,
            instruments,
            source,
            grammar,
            shapes,
            order,
        }
    }
}

/// Maximum concrete CST node count retained across files in per-worker scratch (~288 KB cap) so
/// giant generated files release intermediate concrete buffers before the tree writer reserves storage.
const RETAINED_CONCRETE_CAP: usize = 8_192;

/// Maximum AST piece count retained across files in per-worker scratch (~400 KB cap) so giant
/// files release `AstPieces` before `FileColumns` finalization (`by_kind` CSR build).
const RETAINED_PIECE_CAP: usize = 16_384;

/// Clears all reusable piece vectors while preserving heap capacity across files.
fn clear_pieces(pieces: &mut AstPieces) {
    pieces.nodes.clear();
    pieces.lexemes.clear();
    pieces.consumed.clear();
}

/// Maximum stack capacity retained in `TreeSitterBuffers` across files.
const SOFT_CAP_STACK: usize = 1_024;

/// Maximum DFS pending capacity retained in `TreeSitterBuffers` across files.
const SOFT_CAP_PENDING: usize = 2_048;

/// Maximum parser diagnostic capacity retained in `TreeSitterBuffers` across files.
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

/// Reclaims oversized buffers and resets the parser between files.
fn reset(buffers: &mut TreeSitterBuffers) {
    if let Some(parser) = buffers.parser.as_mut() {
        parser.reset();
    }
    clear_and_shrink_vec(&mut buffers.nodes, Count::from(RETAINED_CONCRETE_CAP));
    clear_and_shrink_vec(&mut buffers.open_concrete, Count::from(SOFT_CAP_STACK));
    clear_and_shrink_vec(&mut buffers.reports, Count::from(SOFT_CAP_REPORTS));
    clear_and_shrink_vec(&mut buffers.pieces.nodes, Count::from(RETAINED_PIECE_CAP));
    clear_and_shrink_vec(&mut buffers.pieces.lexemes, Count::from(RETAINED_PIECE_CAP));
    clear_and_shrink_vec(
        &mut buffers.pieces.consumed,
        Count::from(RETAINED_PIECE_CAP),
    );
    clear_and_shrink_vec(&mut buffers.pending, Count::from(SOFT_CAP_PENDING));
    clear_and_shrink_vec(&mut buffers.open_write, Count::from(SOFT_CAP_STACK));
}

impl<I, T, G, S, A, Q> SyntaxReadServicePort<I> for SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q>
where
    I: Instruments,
    Q: BuffersServicePort,
    T: Trees + Send + Sync + 'static,
    G: GrammarAssemblyServicePort + Send + Sync + 'static,
    S: TreeShapesServicePort + Send + Sync + 'static,
    A: PieceOrderingServicePort + Send + Sync + 'static,
{
    type Scratch = Q::Storage<TreeSitterBuffers>;
    fn scratch(&self) -> Self::Scratch {
        let clear: fn(&mut TreeSitterBuffers) = reset;
        Q::Storage::from((self.scratch.clone(), TreeSitterBuffers::default(), clear))
    }

    type Reader<'a, Tree: TreeRead> = SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, Q>;
}

/// The writer and parser scratch are borrowed only for this visit.
pub(super) struct SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, Q: BuffersServicePort> {
    /// Parser and collaborators selected by the provider.
    worker: &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q>,
    /// Engine output for this file.
    writer: &'a mut Tree,
    /// Reusable parser and traversal buffers.
    scratch: &'a mut Q::Storage<TreeSitterBuffers>,
}

impl<'a, Tree, I, T, G, S, A, Q: BuffersServicePort>
    From<(
        &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q>,
        &'a mut Tree,
        &'a mut Q::Storage<TreeSitterBuffers>,
    )> for SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, Q>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, Q>,
            &'a mut Tree,
            &'a mut Q::Storage<TreeSitterBuffers>,
        ),
    ) -> Self {
        Self {
            worker,
            writer,
            scratch,
        }
    }
}

impl<Tree: TreeRead, I, T, G, S, A, Q: BuffersServicePort>
    SyntaxTreeSitterGoReader<'_, Tree, I, T, G, S, A, Q>
{
    /// Writes the text between two tokens: white space, or text the library could not read, as the tokens it is made of.
    fn write_gap(&mut self, cursor: &WriteCursor<'_>, from: Offset, to: Offset) {
        let (mut at, stop) = (
            usize::try_from(u32::from(from)).unwrap_or(usize::MAX),
            usize::try_from(u32::from(to)).unwrap_or(usize::MAX),
        );
        let bytes: &[u8] = cursor.bytes.into();
        // The byte order mark that opens a file is white space, as `go/scanner` reads it.
        let mark = BYTE_ORDER_MARK.len_utf8();
        if at == 0
            && stop >= mark
            && bytes.starts_with(BYTE_ORDER_MARK.encode_utf8(&mut [0; 4]).as_bytes())
        {
            self.writer.emit_token(
                Kind::Extra(Extra::Whitespace),
                Offset::from(0_u32),
                writer::offset(writer::byte_index(Count::from(mark))),
                crate::domain::modfile::types::DecodedToken::Raw,
            );
            at = mark;
        }
        let readable_usize = usize::from(cursor.readable);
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
            self.writer.emit_token(
                kind,
                writer::offset(writer::byte_index(Count::from(at))),
                writer::offset(writer::byte_index(Count::from(next))),
                crate::domain::modfile::types::DecodedToken::Raw,
            );
            at = next;
        }
    }

    /// Writes the gap from where the last token ends to `to`.
    fn fill_to(&mut self, cursor: &mut WriteCursor<'_>, to: Offset) {
        if to > cursor.end {
            let from = cursor.end;
            self.write_gap(cursor, from, to);
            cursor.end = to;
        }
    }

    /// Opens a node of `kind` at `start`, after the gap before it, or where the last token ends when the event starts before it.
    fn enter_written(&mut self, cursor: &mut WriteCursor<'_>, kind: Kind, start: Offset) {
        self.fill_to(cursor, start);
        self.writer.enter(kind, start.max(cursor.end));
    }

    /// Writes a token of `kind`, after the gap before it; a token that starts before the last one ends starts where it ends.
    fn token_written(
        &mut self,
        cursor: &mut WriteCursor<'_>,
        kind: Kind,
        start: Offset,
        end: Offset,
    ) {
        self.fill_to(cursor, start);
        let start = start.max(cursor.end);
        let end = end.max(start);
        self.writer.emit_token(
            kind,
            start,
            end,
            crate::domain::modfile::types::DecodedToken::Raw,
        );
        cursor.end = end;
    }

    /// Closes the innermost node at `end`, after the gap before it, or where the last token ends when that is later.
    fn leave_written(&mut self, cursor: &mut WriteCursor<'_>, end: Offset) {
        self.fill_to(cursor, end);
        self.writer.leave(end.max(cursor.end));
    }

    /// Closes the open nodes that end at or before `upto`.
    fn close_nodes(&mut self, cursor: &mut WriteCursor<'_>, upto: Offset) {
        while self
            .scratch
            .as_mut()
            .open_write
            .last()
            .is_some_and(|end| *end <= upto)
        {
            if let Some(end) = self.scratch.as_mut().open_write.pop() {
                self.leave_written(cursor, end);
            }
        }
    }

    /// The file as the table of its root and what `scratch.pieces` holds under it, in the order of the file: a token is under the innermost
    /// node that holds it, and the text between two tokens, under the node that holds it.
    fn write_tree(&mut self, cursor: &mut WriteCursor<'_>, base: Base) {
        self.scratch.as_mut().open_write.clear();
        let length = writer::offset(writer::byte_index(Count::from(
            <&[u8]>::from(cursor.bytes).len(),
        )));
        let base = u32::try_from(base.0).unwrap_or(u32::MAX);
        let shifted = |index: ByteIndex| writer::offset(ByteIndex(index.0.saturating_add(base)));
        self.enter_written(cursor, Kind::Node(Node::File), Offset::from(0_u32));

        let (mut next_node, mut next_lexeme) = (0_usize, 0_usize);
        loop {
            let (node, lexeme) = {
                let pieces = &self.scratch.as_mut().pieces;
                (
                    pieces.nodes.get(next_node).copied(),
                    pieces
                        .lexemes
                        .get(next_lexeme)
                        .map(|each| (each.kind, each.span.start, each.span.end)),
                )
            };
            let nodes_first = match (node, lexeme) {
                (Some(each), Some((_, start, _))) => each.start <= start,
                (Some(_), None) => true,
                (None, _) => false,
            };
            let start = match (node, lexeme) {
                (Some(each), _) if nodes_first => shifted(each.start),
                (_, Some((_, start, _))) => shifted(start),
                (_, None) => break,
            };
            // The nodes that end where the last token ended are closed before the white space after it, and those that end where the next
            // element starts before that element.
            let last = cursor.end;
            self.close_nodes(cursor, last);
            self.fill_to(cursor, start);
            self.close_nodes(cursor, start);
            match (nodes_first, node, lexeme) {
                (true, Some(each), _) => {
                    self.enter_written(cursor, Kind::Node(each.kind), shifted(each.start));
                    self.scratch.as_mut().open_write.push(shifted(each.end));
                    next_node += 1;
                }
                (false, _, Some((kind, from, to))) => {
                    let (from, to) = (shifted(from), shifted(to));
                    self.token_written(cursor, Kind::Token(kind), from, to);
                    next_lexeme += 1;
                }
                (true, None, _) | (false, _, None) => break,
            }
        }
        self.close_nodes(cursor, Offset::from(u32::MAX));
        self.fill_to(cursor, length);
        self.leave_written(cursor, length);
    }

    /// Writes what the library said, in the file's own places.
    fn say(&mut self, base: Base) {
        let base_u32 = u32::try_from(base.0).unwrap_or(u32::MAX);
        let report_count = self.scratch.as_mut().reports.len();
        for index in 0..report_count {
            let Some(each) = self.scratch.as_mut().reports.get(index).copied() else {
                break;
            };
            let message = match each.said {
                Said::Unreadable => UNREADABLE,
                Said::Missing => MISSING,
                Said::OutsideFunction => OUTSIDE_FUNCTION,
                Said::NeedsComma => NEEDS_COMMA,
                Said::Unterminated => UNTERMINATED,
            };
            self.writer.report(
                NameText::from(message),
                writer::offset(ByteIndex(each.start.0.saturating_add(base_u32))),
                writer::offset(ByteIndex(each.end.0.saturating_add(base_u32))),
            );
        }
    }

    /// Publish the parser's reports after the numbered tree is complete.
    fn diagnostics(&mut self, cursor: &WriteCursor<'_>, base: Base, refused: Option<NameText<'_>>) {
        let readable_len = writer::byte_index(cursor.readable);
        let bytes: &[u8] = cursor.bytes.into();
        if let Some(reason) = refused {
            self.writer.report(
                reason,
                writer::offset(ByteIndex(0)),
                writer::offset(readable_len),
            );
        }
        if usize::from(cursor.readable) < bytes.len() {
            self.writer.report(
                NameText::from(NOT_UTF8),
                writer::offset(readable_len),
                writer::offset(writer::byte_index(Count::from(bytes.len()))),
            );
        }
        self.say(base);
    }
}

impl<Tree: TreeRead, I, T, G, S, A, Q> BoundSyntaxServicePort
    for SyntaxTreeSitterGoReader<'_, Tree, I, T, G, S, A, Q>
where
    I: Instruments,
    Q: BuffersServicePort,
    T: Trees,
    G: GrammarAssemblyServicePort,
    S: TreeShapesServicePort,
    A: PieceOrderingServicePort,
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let text = request.source;
        let mark = self.worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTreeSitterGoAdapter.read)
        )));
        let readable_text = self.worker.source.readable_text(text);
        let readable = <&str>::from(readable_text.0);
        let (base, content) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (Base(BYTE_ORDER_MARK.len_utf8()), rest),
            None => (Base(0), readable),
        };
        let mut refused: Option<String> = None;
        {
            let scratch = self.scratch.as_mut();
            scratch.reports.clear();
            clear_pieces(&mut scratch.pieces);
            if scratch.parser.is_none() {
                match writer::parser() {
                    Ok(initialized) => scratch.parser = Some(initialized),
                    Err(error) => refused = Some(error.to_string()),
                }
            }
            if let Some(go_parser) = scratch.parser.as_mut()
                && let Some(tree) = go_parser.parse(content, None)
            {
                let concrete = self.worker.grammar.assemble(
                    GoText(content),
                    &mut scratch.nodes,
                    writer::records(&tree, &mut scratch.open_concrete, &mut scratch.reports),
                );
                drop(tree);
                self.worker
                    .shapes
                    .find_into(&concrete, &mut scratch.pieces, &mut scratch.pending);
                if concrete.nodes.capacity() <= RETAINED_CONCRETE_CAP {
                    scratch.nodes = concrete.nodes;
                } else {
                    drop(concrete);
                }
                self.worker.order.arrange(&mut scratch.pieces);
            }
        }
        let mut cursor = WriteCursor {
            end: Offset::from(0_u32),
            readable: Count::from(readable.len()),
            bytes: text,
        };
        self.write_tree(&mut cursor, base);
        {
            let scratch = self.scratch.as_mut();
            if scratch.pieces.nodes.capacity() > RETAINED_PIECE_CAP
                || scratch.pieces.lexemes.capacity() > RETAINED_PIECE_CAP
            {
                scratch.pieces = AstPieces::default();
            }
        }
        self.diagnostics(&cursor, base, refused.as_deref().map(NameText::from));
        self.worker.instruments.leave(mark, &[]);
        Ok(())
    }
}
