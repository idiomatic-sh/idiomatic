//! Implementation of `CallArgumentReader`: reads call arguments from a TypeScript syntax tree.

use super::interface::CallArgumentReader;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use ryo_language::Integer;

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NO_SYMBOL, Position, Symbol};

/// Whole-file call argument writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct CallArgumentReaderService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> CallArgumentReaderService<'i, I, N> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> CallArgumentReader
    for CallArgumentReaderService<'_, I, N>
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
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                for (position, argument) in self.arguments_of(file, at).enumerate() {
                    rows.write(ryo_language::CallArgumentRow {
                        call: FileViewService.node_cell(file, at),
                        position: Integer::from(i64::try_from(position).unwrap_or(i64::MAX)),
                        expression: FileViewService.node_cell(file, argument),
                        passes: self.passed(file, &mut words, argument),
                        file: file.file,
                        span: FileViewService.span_at(file, argument),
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
            SyntaxReadingService.kind(tree, *each) != Kind::Node(Node::TSTypeParameterInstantiation)
        })
    }

    fn passed(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        argument: Position,
    ) -> Symbol {
        let mut current = argument;
        while SyntaxReadingService.kind(tree, current) == Kind::Node(Node::SpreadElement) {
            match self.names.nodes(tree, current).next() {
                Some(inner) => current = inner,
                None => return NO_SYMBOL,
            }
        }
        if SyntaxReadingService.kind(tree, current) == Kind::Node(Node::Identifier) {
            self.names.identifier(tree, symbols, current)
        } else {
            NO_SYMBOL
        }
    }
}
