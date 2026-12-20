//! Implementation of `DecorationsServicePort`: reads arguments passed by a TypeScript decorator.
use super::interface::DecoratesRowsServicePort;
use super::interface::DecorationsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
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
use ryo_language::DecoratesRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::author::types::ByteSlice;

/// Reads decorations with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct DecorationsService<Owner, V = (), S = (), N = (), A = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    decorator_names: N,
    /// Composite name operations for this worker.
    assembly: A,
}

impl<I, V, S, N, A> DecorationsService<I, V, S, N, A>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, assembly: A) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            decorator_names: names,
            assembly,
        }
    }
}

impl<I, V, S, N, A> DecorationsServicePort for DecorationsService<I, V, S, N, A>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    type DecoratesRows<'a, Out: RowsServicePort<DecoratesRow> + 'a>
        = DecorationsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn arguments(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> Symbol {
        let call = self
            .decorator_names
            .nodes(tree, at)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Node(Node::CallExpression));
        let between = call.and_then(|call| {
            let mut parts = self.decorator_names.nodes(tree, call);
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
                Offset::from(ryo_language::Count::from(open.checked_add(1)?).ordinal()),
                Offset::from(ryo_language::Count::from(close).ordinal()),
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
            return Some(Offset::from(
                ryo_language::Count::from(at).checked_fit::<u32>()?,
            ));
        } else {
            at += 1;
        }
    }
    None
}

impl<I, V, S, N, A, Out: RowsServicePort<DecoratesRow>> DecoratesRowsServicePort
    for DecorationsService<&DecorationsService<I, V, S, N, A>, (), (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn decorates_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DecorationsService.decorates_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(file, &[Kind::Node(Node::Decorator)]) {
                let declaration = reader.syntax.parent(file, at);
                rows.write(DecoratesRow {
                    occurrence: reader.views.node_cell(file, at),
                    declaration: reader.views.node_cell(file, declaration),
                    ordinal: Integer::from(
                        ryo_language::Count::from(
                            reader
                                .decorator_names
                                .nodes(file, declaration)
                                .take_while(|child| *child != at)
                                .filter(|child| {
                                    reader.syntax.kind(file, *child) == Kind::Node(Node::Decorator)
                                })
                                .count(),
                        )
                        .integer(),
                    ),
                    target: reader.decorator_names.target(file, &mut words, at),
                    arguments: reader.arguments(file, &mut words, at),
                    file: file.file,
                    span: reader.views.span_at(file, at),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for DecorationsService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            decorator_names: (),
            assembly: (),
        }
    }
}
