//! Implementation of `CallArgumentReaderServicePort`: reads call arguments from a TypeScript syntax tree.
use super::interface::CallArgumentReaderServicePort;
use super::interface::CallArgumentRowsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::CallArgumentRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::SignedCellCount;
use ryo_language::Symbol;

/// Reads call argument reader with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct CallArgumentReaderService<Owner, V = (), S = (), N = (), Output = ()> {
    /// The worker owns its recorder. A projection borrows the entire worker.
    owner: Owner,
    /// A bound projection borrows one concrete destination for its entire lifetime.
    output: Output,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, V, S, N> CallArgumentReaderService<I, V, S, N>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            names,
        }
    }
}

impl<I, V, S, N> CallArgumentReaderServicePort for CallArgumentReaderService<I, V, S, N>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    type CallArgumentRows<'a, Out: RowsServicePort<CallArgumentRow> + 'a>
        = CallArgumentReaderService<&'a Self, (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn arguments_of<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.names.nodes(tree, call).skip(1).filter(move |each| {
            self.syntax.kind(tree, *each) != Kind::Node(Node::TSTypeParameterInstantiation)
        })
    }

    fn passed(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        argument: Position,
    ) -> Symbol {
        let mut current = argument;
        while self.syntax.kind(tree, current) == Kind::Node(Node::SpreadElement) {
            match self.names.nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return Symbol::NO_SYMBOL,
            }
        }
        if self.syntax.kind(tree, current) == Kind::Node(Node::Identifier) {
            self.names.identifier(tree, symbols, current)
        } else {
            Symbol::NO_SYMBOL
        }
    }
}

impl<I, V, S, N, Out: RowsServicePort<CallArgumentRow>> CallArgumentRowsServicePort
    for CallArgumentReaderService<&CallArgumentReaderService<I, V, S, N>, (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn call_argument_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(CallArgumentReaderService.call_argument_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                for (position, argument) in reader.arguments_of(file, at).enumerate() {
                    rows.write(CallArgumentRow {
                        call: reader.views.node_cell(file, at),
                        position: Integer::from(SignedCellCount::from_index(position).0),
                        expression: reader.views.node_cell(file, argument),
                        passes: reader.passed(file, &mut words, argument),
                        file: file.file,
                        span: reader.views.span_at(file, argument),
                    });
                }
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for CallArgumentReaderService<&'a Worker, (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            names: (),
        }
    }
}
