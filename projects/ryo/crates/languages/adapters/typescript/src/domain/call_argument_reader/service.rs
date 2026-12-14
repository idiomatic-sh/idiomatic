//! Implementation of `CallArgumentReaderServicePort`: reads call arguments from a TypeScript syntax tree.

use super::interface::CallArgumentReaderServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use ryo_language::Integer;

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NO_SYMBOL, Position, Symbol};

/// Reads call argument reader with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct CallArgumentReaderService<I, V, S, N> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, V, S, N> CallArgumentReaderService<I, V, S, N>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
        }
    }
}

impl<I, V, S, N> CallArgumentReaderServicePort for CallArgumentReaderService<I, V, S, N>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    fn call_argument_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(CallArgumentReaderService.call_argument_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                for (position, argument) in self.arguments_of(file, at).enumerate() {
                    rows.write(ryo_language::CallArgumentRow {
                        call: self.views.node_cell(file, at),
                        position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                        expression: self.views.node_cell(file, argument),
                        passes: self.passed(file, &mut words, argument),
                        file: file.file,
                        span: self.views.span_at(file, argument),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn arguments_of<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        call: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        self.names.nodes(tree, call).skip(1).filter(move |each| {
            self.syntax.kind(tree, *each) != Kind::Node(Node::TSTypeParameterInstantiation)
        })
    }

    fn passed(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        argument: Position,
    ) -> Symbol {
        let mut current = argument;
        while self.syntax.kind(tree, current) == Kind::Node(Node::SpreadElement) {
            match self.names.nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return NO_SYMBOL,
            }
        }
        if self.syntax.kind(tree, current) == Kind::Node(Node::Identifier) {
            self.names.identifier(tree, symbols, current)
        } else {
            NO_SYMBOL
        }
    }
}
