//! Implementation of `CallArgumentReader`: reads call arguments from a TypeScript syntax tree.

use super::interface::CallArgumentReader;
use crate::domain::file_view::interface::FileView;
use ryo_language::Integer;

use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NO_SYMBOL, Position, Symbol};

/// Whole-file call argument writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct CallArgumentReaderService<I, N, S, V> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView>
    CallArgumentReaderService<I, N, S, V>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>) -> Self {
        Self {
            instruments,
            readers,
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView> CallArgumentReader
    for CallArgumentReaderService<I, N, S, V>
{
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
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self.readers.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                for (position, argument) in self.arguments_of(file, at).enumerate() {
                    rows.write(ryo_language::CallArgumentRow {
                        call: self.readers.views.node_cell(file, at),
                        position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                        expression: self.readers.views.node_cell(file, argument),
                        passes: self.passed(file, &mut words, argument),
                        file: file.file,
                        span: self.readers.views.span_at(file, argument),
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
        self.readers
            .names
            .nodes(tree, call)
            .skip(1)
            .filter(move |each| {
                self.readers.syntax.kind(tree, *each)
                    != Kind::Node(Node::TSTypeParameterInstantiation)
            })
    }

    fn passed(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        argument: Position,
    ) -> Symbol {
        let mut current = argument;
        while self.readers.syntax.kind(tree, current) == Kind::Node(Node::SpreadElement) {
            match self.readers.names.nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return NO_SYMBOL,
            }
        }
        if self.readers.syntax.kind(tree, current) == Kind::Node(Node::Identifier) {
            self.readers.names.identifier(tree, symbols, current)
        } else {
            NO_SYMBOL
        }
    }
}
