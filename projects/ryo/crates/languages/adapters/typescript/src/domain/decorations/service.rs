//! Implementation of `DecorationsServicePort`: reads arguments passed by a TypeScript decorator.

use super::interface::DecorationsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Integer;

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::{
    BLOCK_COMMENT, BLOCK_END, CLOSE_PARAMETERS, LINE_COMMENT, OPEN_PARAMETERS,
};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::word_assembly::interface::WordAssemblyServicePort;
use ryo_language::{ByteSlice, Offset, Position, Symbol};

/// Reads decorations with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct DecorationsService<I, V, S, N, A> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Composite name operations for this worker.
    assembly: A,
}

impl<I, V, S, N, A> DecorationsService<I, V, S, N, A>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, assembly: A) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            assembly,
        }
    }
}

impl<I, V, S, N, A> DecorationsServicePort for DecorationsService<I, V, S, N, A>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    fn decorates_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::DecoratesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DecorationsService.decorates_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(file, &[Kind::Node(Node::Decorator)]) {
                let declaration = self.syntax.parent(file, at);
                rows.write(ryo_language::DecoratesRow {
                    occurrence: self.views.node_cell(file, at),
                    declaration: self.views.node_cell(file, declaration),
                    ordinal: Integer::from(
                        i64::try_from(
                            self.names
                                .nodes(file, declaration)
                                .take_while(|child| *child != at)
                                .filter(|child| {
                                    self.syntax.kind(file, *child) == Kind::Node(Node::Decorator)
                                })
                                .count(),
                        )
                        .unwrap_or(i64::MAX),
                    ),
                    target: self.names.target(file, &mut words, at),
                    arguments: self.arguments(file, &mut words, at),
                    file: file.file,
                    span: self.views.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn arguments(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        let call = self
            .names
            .nodes(tree, at)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Node(Node::CallExpression));
        let between = call.and_then(|call| {
            let mut parts = self.names.nodes(tree, call);
            let callee = parts.next()?;
            let mut after = self.syntax.end_of(tree, callee);
            if let Some(generic) = parts.next()
                && self.syntax.kind(tree, generic) == Kind::Node(Node::TSTypeParameterInstantiation)
            {
                after = self.syntax.end_of(tree, generic);
            }
            let close = usize::try_from(u32::from(self.syntax.end_of(tree, call)))
                .unwrap_or(usize::MAX)
                .checked_sub(1)?;
            let from = usize::try_from(u32::from(after)).unwrap_or(usize::MAX);
            let bytes = <&[u8]>::from(tree.source);
            if bytes.get(close) != CLOSE_PARAMETERS.as_bytes().first() {
                return None;
            }
            let open = usize::try_from(u32::from(open_parenthesis(ByteSlice::from(
                bytes.get(from..close)?,
            ))?))
            .unwrap_or(usize::MAX)
            .checked_add(from)?;
            Some((
                Offset::from(u32::try_from(open.checked_add(1)?).unwrap_or(u32::MAX)),
                Offset::from(u32::try_from(close).unwrap_or(u32::MAX)),
            ))
        });
        let begun = self.assembly.begin_name(symbols);
        if let Some((from, to)) = between {
            self.assembly.push_span(symbols, tree.source, from, to);
        }
        self.assembly.end_name(symbols, begun)
    }
}

/// Byte offset of the first non-comment `(` in `bytes`.
fn open_parenthesis(bytes: ByteSlice<'_>) -> Option<Offset> {
    let raw = <&[u8]>::from(bytes);
    let mut at = 0;
    while at < raw.len() {
        let rest = raw.get(at..)?;
        if let Some(inside) = rest.strip_prefix(BLOCK_COMMENT.as_bytes()) {
            let end = inside
                .windows(BLOCK_END.len())
                .position(|pair| pair == BLOCK_END.as_bytes())?;
            at += BLOCK_COMMENT.len() + end + BLOCK_END.len();
        } else if let Some(inside) = rest.strip_prefix(LINE_COMMENT.as_bytes()) {
            at += LINE_COMMENT.len() + inside.iter().position(|each| *each == b'\n')? + 1;
        } else if rest.starts_with(OPEN_PARAMETERS.as_bytes()) {
            return Some(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
        } else {
            at += 1;
        }
    }
    None
}
