//! The syntax port, implemented with `tree_sitter_go`, the Go grammar of tree-sitter. The library's tree is a concrete one: every
//! keyword, bracket and comma is a node of it, and the groups it makes are not the ones `go/ast` makes. The adapter reads it into plain
//! data, in the words of Go's own syntax, and the domain finds in it the nodes of `go/ast` and the tokens of `go/token`; they are then
//! written into the element table in the order of the file: a token is under the innermost node that holds it, and the text between
//! two tokens is a `whitespace` token under the node that holds it, so the tokens of the table spell the file.
//!
//! What the library says of the file is the text it could not read, the text it expected, and what it reads where Go does not allow
//! it: each a diagnostic. The library's names stop here; what leaves is the language's own `Kind`.

use super::constants::BYTE_ORDER_MARK;
use super::types::{Base, TreeSitterBuffers};
use super::writer::{self, GoWriter};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::grammar::interface::GrammarAssemblyServicePort;
use crate::domain::grammar::types::GoText;
use crate::domain::pieces::interface::PieceOrderingServicePort;
use crate::domain::pieces::types::AstPieces;
use crate::domain::tree_shapes::interface::TreeShapesServicePort;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::NameText;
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
        let scratch = self.scratch.as_mut();
        let text = request.source;
        let mark = self.worker.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SyntaxTreeSitterGoAdapter.read)
        )));
        let out = &mut *self.writer;
        let readable_text = self.worker.source.readable_text(text);
        let readable = <&str>::from(readable_text.0);
        let (base, content) = match readable.strip_prefix(BYTE_ORDER_MARK) {
            Some(rest) => (Base(BYTE_ORDER_MARK.len_utf8()), rest),
            None => (Base(0), readable),
        };
        scratch.reports.clear();
        clear_pieces(&mut scratch.pieces);
        let mut refused: Option<String> = None;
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
        let mut writer = GoWriter::new(
            out,
            &mut scratch.open_write,
            text,
            Count::from(readable.len()),
        );
        writer.write_tree(&scratch.pieces, base);
        if scratch.pieces.nodes.capacity() > RETAINED_PIECE_CAP
            || scratch.pieces.lexemes.capacity() > RETAINED_PIECE_CAP
        {
            scratch.pieces = AstPieces::default();
        }
        writer.diagnostics(
            base,
            &scratch.reports,
            refused.as_deref().map(NameText::from),
        );
        self.worker.instruments.leave(mark, &[]);
        Ok(())
    }
}
