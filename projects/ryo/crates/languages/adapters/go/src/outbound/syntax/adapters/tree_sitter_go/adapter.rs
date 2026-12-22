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
use super::types::{Base, Container, Said, SourcePiece, TokenRun, TreeSitterBuffers, WriteCursor};
use super::writer;
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{NodeLexemes, WalkedTree};
use crate::domain::grammar::interface::GrammarAssemblyServicePort;
use crate::domain::grammar::types::{ByteIndex, GoText};
use crate::domain::language::constants::COUNT_ELEMENTS;
use crate::domain::roles::interface::RolesServicePort;
use ryo_language::connection::types::FieldRequest;

use crate::domain::nodes::types::Node;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use crate::types::GoPoint;
use ryo_language::CountName;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::WalkRequest;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as BoundSyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::{
    ByteSpan, ChildOrdinal, Count, FieldCode, Position, TokenDemand, TokenProjection, TokenText,
};
/// The `tree_sitter_go` syntax adapter.
pub(super) struct SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q> {
    /// Creates reusable parser state before reading a file.
    scratch: Q,
    /// The instrument kit supplied by the language composition root.
    instruments: I,
    /// Reads the valid UTF-8 prefix of the file.
    source: T,
    /// Resolves fields while native lexical boundaries are live.
    roles: K,
    /// Links the parser records in source order.
    grammar: G,
    /// Concrete-to-Go syntax discovery.
    shapes: S,
    /// Final nesting order of the completed file.
    order: A,
}

impl<I, T, G, S, A, K, Q> SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q> {
    /// Bind the parser inputs selected by the provider.
    pub(super) const fn new(
        instruments: I,
        source: T,
        grammar: G,
        shapes: S,
        order: A,
        roles: K,
        scratch: Q,
    ) -> Self {
        Self {
            scratch,
            instruments,
            source,
            roles,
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
    clear_and_shrink_vec(&mut buffers.ranges, Count::from(SOFT_CAP_STACK));
    clear_and_shrink_vec(&mut buffers.illegal, Count::from(SOFT_CAP_STACK));
    clear_and_shrink_vec(&mut buffers.runs, Count::from(SOFT_CAP_STACK));
    clear_and_shrink_vec(&mut buffers.counts, Count::from(SOFT_CAP_STACK));
    clear_and_shrink_vec(&mut buffers.open_write, Count::from(SOFT_CAP_STACK));
}

impl<I, T, G, S, A, K, Q> SyntaxReadServicePort<I>
    for SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q>
where
    I: Instruments,
    Q: BuffersServicePort,
    T: Trees + Send + Sync + 'static,
    G: GrammarAssemblyServicePort + Send + Sync + 'static,
    S: TreeShapesServicePort + Send + Sync + 'static,
    K: RolesServicePort + Send + Sync + 'static,
    A: PieceOrderingServicePort + Send + Sync + 'static,
{
    type Scratch = Q::Storage<TreeSitterBuffers>;
    fn scratch(&self) -> Self::Scratch {
        let clear: fn(&mut TreeSitterBuffers) = reset;
        Q::Storage::from((self.scratch.clone(), TreeSitterBuffers::default(), clear))
    }

    type Reader<'a, Tree: TreeRead> = SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, K, Q>;
}

/// The writer and parser scratch are borrowed only for this visit.
pub(super) struct SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, K, Q: BuffersServicePort> {
    /// Parser and collaborators selected by the provider.
    worker: &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q>,
    /// Engine output for this file.
    writer: &'a mut Tree,
    /// Reusable parser and traversal buffers.
    scratch: &'a mut Q::Storage<TreeSitterBuffers>,
}

impl<'a, Tree, I, T, G, S, A, K, Q: BuffersServicePort>
    From<(
        &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q>,
        &'a mut Tree,
        &'a mut Q::Storage<TreeSitterBuffers>,
    )> for SyntaxTreeSitterGoReader<'a, Tree, I, T, G, S, A, K, Q>
{
    fn from(
        (worker, writer, scratch): (
            &'a SyntaxTreeSitterGoAdapter<I, T, G, S, A, K, Q>,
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

impl<Tree: TreeRead, I, T, G, S, A, K, Q: BuffersServicePort>
    SyntaxTreeSitterGoReader<'_, Tree, I, T, G, S, A, K, Q>
{
    /// Group consecutive lexical children without copying the scanner's tokens.
    fn interval(&mut self, cursor: &mut WriteCursor<'_>, end: Offset, first: Count, after: Count) {
        let start = cursor.end;
        cursor.end = start.max(end);
        if start == cursor.end && first == after {
            return;
        }
        let buffers = self.scratch.as_mut();
        if self.writer.token_demand() == TokenDemand::NodesOnly {
            // Only uncovered intervals can contribute siblings missing from the scanner.
            if first == after && !buffers.ranges.is_empty() {
                for piece in gaps(*cursor, start, cursor.end) {
                    if piece.kind == Kind::Token(Token::Illegal) {
                        let index = usize::from(first) + buffers.illegal.len();
                        buffers.illegal.push(Count::from(index));
                    }
                }
            }
            return;
        }
        if let Some(&owner) = buffers.open_write.last() {
            if let Some(previous) = buffers.runs.last_mut()
                && previous.owner.id == owner.id
                && previous.owner.children == owner.children
            {
                previous.span.end = cursor.end;
                previous.tokens.end = after;
            } else {
                buffers.runs.push(TokenRun {
                    owner,
                    span: ByteSpan {
                        start,
                        end: cursor.end,
                    },
                    tokens: first..after,
                });
            }
        }
    }

    /// Never close the file wrapper while processing coincident node ends.
    fn close_nodes(&mut self, cursor: &mut WriteCursor<'_>, upto: Offset, next: Count) {
        while self
            .scratch
            .as_mut()
            .open_write
            .last()
            .is_some_and(|frame| u32::from(frame.id) != 0 && frame.end <= upto)
        {
            if let Some(&frame) = self.scratch.as_mut().open_write.last() {
                self.interval(cursor, frame.end, next, next);
                self.writer.leave_node(cursor.end);
                let buffers = self.scratch.as_mut();
                if let Ok(index) = usize::try_from(u32::from(frame.id))
                    && let Some(range) = buffers.ranges.get_mut(index)
                {
                    range.end = Count::from(usize::from(next) + buffers.illegal.len());
                }
                let _: Option<Container> = buffers.open_write.pop();
            }
        }
    }

    /// Merge native syntax boundaries once. Even a node-only visit needs the
    /// last scanner boundary to clamp overlapping recovered Go constructs.
    /// Only a requested suffix retains the attachment ranges.
    fn write_tree(&mut self, cursor: &mut WriteCursor<'_>, base: Base) {
        let length = writer::offset(writer::byte_index(Count::from(
            <&[u8]>::from(cursor.bytes).len(),
        )));
        let shifted = |at: ByteIndex| shift(base, at);
        self.writer.enter_node(
            syntax_types::kind_bits(Kind::Node(Node::File)),
            FieldCode::from(0_u16),
            Offset::from(0_u32),
        );
        {
            let buffers = self.scratch.as_mut();
            buffers.open_write.clear();
            buffers.runs.clear();
            buffers.open_write.push(Container {
                id: Position::from(0_u32),
                end: length,
                children: ChildOrdinal::from(0),
            });
        }
        let (mut next_node, mut next_lexeme) = (0_usize, 0_usize);
        loop {
            let pieces = &self.scratch.as_mut().pieces;
            let node = pieces.nodes.get(next_node).copied();
            let leaf = pieces
                .lexemes
                .get(next_lexeme)
                .map(|each| (each.span.start, each.span.end));
            let node = node.filter(|each| leaf.is_none_or(|(from, _)| each.start <= from));
            let Some(start) = node
                .map(|each| each.start)
                .or_else(|| leaf.map(|(from, _)| from))
                .map(shifted)
            else {
                break;
            };
            let next = Count::from(next_lexeme);
            self.close_nodes(cursor, cursor.end, next);
            self.interval(cursor, start, next, next);
            self.close_nodes(cursor, start, next);
            if let Some(each) = node {
                let buffers = self.scratch.as_mut();
                if !buffers.ranges.is_empty() {
                    let index = Count::from(next_lexeme + buffers.illegal.len());
                    buffers.ranges.push(index..index);
                }
                let stack = &mut buffers.open_write;
                if let Some(parent) = stack.last_mut() {
                    parent.children =
                        ChildOrdinal::from(u32::from(parent.children).saturating_add(1));
                }
                self.writer.enter_node(
                    syntax_types::kind_bits(Kind::Node(each.kind)),
                    FieldCode::from(0_u16),
                    cursor.end,
                );
                next_node += 1;
                stack.push(Container {
                    id: Position::from(u32::try_from(next_node).unwrap_or(u32::MAX)),
                    end: shifted(each.end),
                    children: ChildOrdinal::from(0),
                });
            } else if let Some((_, end)) = leaf {
                next_lexeme += 1;
                self.interval(cursor, shifted(end), next, Count::from(next_lexeme));
            } else {
                break;
            }
        }
        let next = Count::from(next_lexeme);
        self.close_nodes(cursor, Offset::from(u32::MAX), next);
        self.interval(cursor, length, next, next);
        let buffers = self.scratch.as_mut();
        if let Some(root) = buffers.ranges.first_mut() {
            root.end = Count::from(next_lexeme + buffers.illegal.len());
        }
        self.writer.leave_node(cursor.end);
    }

    /// Project the complete gaps and scanner tokens into the requested suffix.
    fn project(&mut self, cursor: WriteCursor<'_>, base: Base) {
        let buffers = self.scratch.as_mut();
        let lexemes = &buffers.pieces.lexemes;
        let counts = &mut buffers.counts;
        counts.clear();
        counts.resize(buffers.pieces.nodes.len() + 1, ChildOrdinal::from(0));
        let tokens = buffers
            .runs
            .drain(..)
            .flat_map(|run| {
                let mut at = run.span.start;
                let native = lexemes
                    .get(usize::from(run.tokens.start)..usize::from(run.tokens.end))
                    .unwrap_or_default();
                native
                    .iter()
                    .map(Some)
                    .chain(std::iter::once(None))
                    .flat_map(move |leaf| {
                        let start = at;
                        let stop = leaf
                            .map_or(run.span.end, |each| shift(base, each.span.start))
                            .max(at);
                        at = leaf
                            .map_or(stop, |each| shift(base, each.span.end))
                            .max(stop);
                        let token = leaf.map(|each| SourcePiece {
                            kind: Kind::Token(each.kind),
                            span: ByteSpan {
                                start: stop,
                                end: at,
                            },
                        });
                        gaps(cursor, start, stop)
                            .chain(token)
                            .map(move |piece| (run.owner, piece))
                    })
            })
            .map(|(owner, SourcePiece { kind, span })| {
                let index = usize::try_from(u32::from(owner.id)).unwrap_or(usize::MAX);
                let mut ordinal = owner.children;
                if let Some(count) = counts.get_mut(index) {
                    ordinal =
                        ChildOrdinal::from(u32::from(ordinal).saturating_add(u32::from(*count)));
                    *count = ChildOrdinal::from(u32::from(*count).saturating_add(1));
                }
                TokenProjection {
                    parent: owner.id,
                    ordinal,
                    kind: syntax_types::kind_bits(kind),
                    field: FieldCode::from(0_u16),
                    span,
                    text: TokenText::AsWritten,
                }
            });
        let _mixed = self.writer.materialize_tokens(tokens);
    }

    /// Resolve the fields before releasing the scanner's node-only sibling ranges.
    fn classify(&mut self, request: &WalkRequest<'_>) -> Count
    where
        K: RolesServicePort,
    {
        if request.fields == FieldRequest::Unwanted {
            return Count::from(0_usize);
        }
        let buffers = self.scratch.as_mut();
        let mut fields = self.writer.take_fields();
        let tree = WalkedTree {
            table: self.writer.as_ref(),
            source: request.source,
            file: request.file,
            lexical: (!buffers.ranges.is_empty()).then_some(NodeLexemes {
                tokens: &buffers.pieces.lexemes,
                illegal: &buffers.illegal,
                ranges: &buffers.ranges,
            }),
        };
        let count = self.worker.roles.classify(&tree, &mut fields.0);
        self.writer.publish_fields(fields);
        count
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
            self.writer.diagnose(
                writer::offset(ByteIndex(each.start.0.saturating_add(base_u32))),
                writer::offset(ByteIndex(each.end.0.saturating_add(base_u32))),
                NameText::from(message),
            );
        }
    }

    /// Publish the parser's reports after the numbered tree is complete.
    fn diagnostics(&mut self, cursor: &WriteCursor<'_>, base: Base, refused: Option<NameText<'_>>) {
        let readable_len = writer::byte_index(cursor.readable);
        let bytes: &[u8] = cursor.bytes.into();
        if let Some(reason) = refused {
            self.writer.diagnose(
                writer::offset(ByteIndex(0)),
                writer::offset(readable_len),
                reason,
            );
        }
        if usize::from(cursor.readable) < bytes.len() {
            self.writer.diagnose(
                writer::offset(readable_len),
                writer::offset(writer::byte_index(Count::from(bytes.len()))),
                NameText::from(NOT_UTF8),
            );
        }
        self.say(base);
    }
}

impl<Tree: TreeRead, I, T, G, S, A, K, Q> BoundSyntaxServicePort
    for SyntaxTreeSitterGoReader<'_, Tree, I, T, G, S, A, K, Q>
where
    I: Instruments,
    Q: BuffersServicePort,
    T: Trees,
    G: GrammarAssemblyServicePort,
    S: TreeShapesServicePort,
    K: RolesServicePort,
    A: PieceOrderingServicePort,
{
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let instruments = &self.worker.instruments;
        let syntax = instruments.enter(PointName::from(GoPoint::Syntax));
        let demand = self.writer.token_demand();
        self.writer.defer_tokens();
        let text = request.source;
        let mark = instruments.enter(PointName::from(concat!(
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
        let native_fields =
            demand == TokenDemand::NodesOnly && request.fields == FieldRequest::Wanted;
        {
            let buffers = self.scratch.as_mut();
            buffers.ranges.clear();
            buffers.illegal.clear();
            if native_fields {
                buffers.ranges.push(Count::default()..Count::default());
            }
        }
        self.write_tree(&mut cursor, base);
        if demand == TokenDemand::WithTokens {
            self.project(cursor, base);
        }
        self.diagnostics(&cursor, base, refused.as_deref().map(NameText::from));
        instruments.leave(mark, &[]);
        instruments.leave(syntax, &[]);

        let start = instruments.enter(PointName::from(GoPoint::Tree));
        let classified = self.classify(request);
        instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(COUNT_ELEMENTS),
                value: u64::try_from(usize::from(classified))
                    .unwrap_or(u64::MAX)
                    .into(),
            }],
        );
        {
            let buffers = self.scratch.as_mut();
            clear_and_shrink_vec(&mut buffers.ranges, Count::from(SOFT_CAP_STACK));
            clear_and_shrink_vec(&mut buffers.illegal, Count::from(SOFT_CAP_STACK));
            if buffers.pieces.nodes.capacity() > RETAINED_PIECE_CAP
                || buffers.pieces.lexemes.capacity() > RETAINED_PIECE_CAP
            {
                buffers.pieces = AstPieces::default();
            }
        }
        Ok(())
    }
}

/// Translate library offsets after a leading byte order mark.
fn shift(base: Base, at: ByteIndex) -> Offset {
    Offset::from(at.0.saturating_add(u32::try_from(base.0).unwrap_or(u32::MAX)))
}

/// A gap may contain the BOM, whitespace, illegal code, or a malformed UTF-8 tail.
fn gaps(cursor: WriteCursor<'_>, from: Offset, to: Offset) -> impl Iterator<Item = SourcePiece> {
    let bytes = <&[u8]>::from(cursor.bytes);
    let mut at = usize::try_from(u32::from(from)).unwrap_or(usize::MAX);
    let stop = usize::try_from(u32::from(to)).unwrap_or(usize::MAX);
    let readable = usize::from(cursor.readable);
    std::iter::from_fn(move || {
        if at >= stop {
            return None;
        }
        let start = writer::offset(writer::byte_index(Count::from(at)));
        let mark = BYTE_ORDER_MARK.len_utf8();
        let kind = if at == 0
            && stop >= mark
            && bytes.starts_with(BYTE_ORDER_MARK.encode_utf8(&mut [0; 4]).as_bytes())
        {
            at = mark;
            Kind::Extra(Extra::Whitespace)
        } else if at >= readable {
            at = stop;
            Kind::Extra(Extra::Error)
        } else {
            let space = |byte: &_| WHITE_SPACE.contains(byte);
            let blank = bytes.get(at).is_some_and(space);
            at += 1;
            while at < stop.min(readable) && bytes.get(at).is_some_and(space) == blank {
                at += 1;
            }
            if blank {
                Kind::Extra(Extra::Whitespace)
            } else {
                Kind::Token(Token::Illegal)
            }
        };
        Some(SourcePiece {
            kind,
            span: ByteSpan {
                start,
                end: writer::offset(writer::byte_index(Count::from(at))),
            },
        })
    })
}
