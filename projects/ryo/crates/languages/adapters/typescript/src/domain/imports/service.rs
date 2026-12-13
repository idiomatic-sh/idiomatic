//! Implementation of `Imports`: reads TypeScript import bindings and module specifiers.

use super::interface::Imports;
use crate::domain::file_view::interface::FileView;
use crate::domain::scopes::interface::Scopes;

use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::constants::REQUIRE;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Whole-file static import writer and its syntax readers.
#[derive(Debug)]
pub(crate) struct ImportsService<I, N, S, V, L> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
    /// Lexical scope ownership.
    scopes: L,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView, L: Scopes>
    ImportsService<I, N, S, V, L>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>, scopes: L) -> Self {
        Self {
            instruments,
            readers,
            scopes,
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView, L: Scopes> Imports
    for ImportsService<I, N, S, V, L>
{
    fn static_import_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::StaticImportRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ImportsService.static_import_rows)
            )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self.readers.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::ImportDeclaration),
                    Kind::Node(Node::ImportExpression),
                    Kind::Node(Node::CallExpression),
                ],
            ) {
                let Some(target) = self.import_source(file, &mut words, at) else {
                    continue;
                };
                for binding in self.imports(file, at) {
                    rows.write(ryo_language::StaticImportRow {
                        occurrence: self.readers.views.node_cell(file, at),
                        owner: self.scopes.owner(file, at),
                        binding: self.import_name(file, &mut words, binding),
                        target,
                        file: file.file,
                        span: self.readers.views.span_at(file, at),
                    });
                }
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn imports<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let bound = move |child: &Position| {
            matches!(
                self.readers.syntax.kind(tree, *child),
                Kind::Node(
                    Node::ImportSpecifier
                        | Node::ImportDefaultSpecifier
                        | Node::ImportNamespaceSpecifier
                )
            )
        };
        let empty = self.readers.names.nodes(tree, at).find(bound).is_none();
        self.readers
            .names
            .nodes(tree, at)
            .filter(bound)
            .chain(empty.then_some(at))
    }

    fn import_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Symbol {
        if matches!(
            self.readers.syntax.kind(tree, at),
            Kind::Node(Node::ImportExpression | Node::CallExpression)
        ) {
            return self.readers.names.unknown();
        }
        self.readers
            .names
            .nodes(tree, at)
            .filter(|child| self.readers.syntax.kind(tree, *child) == Kind::Node(Node::Identifier))
            .last()
            .map_or_else(
                || self.readers.names.unknown(),
                |name| self.readers.names.identifier(tree, symbols, name),
            )
    }

    fn import_source(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        if self.readers.syntax.kind(tree, at) == Kind::Node(Node::CallExpression) {
            let mut parts = self.readers.names.nodes(tree, at);
            let callee = parts.next()?;
            if self.readers.syntax.kind(tree, callee) != Kind::Node(Node::Identifier)
                || self.readers.names.text(tree, callee).0 != REQUIRE
            {
                return None;
            }
            return Some(
                parts
                    .next()
                    .and_then(|source| self.readers.names.string(tree, symbols, source))
                    .unwrap_or_else(|| self.readers.names.unknown()),
            );
        }
        if self.readers.syntax.kind(tree, at) == Kind::Node(Node::ImportExpression) {
            return Some(
                self.readers
                    .names
                    .nodes(tree, at)
                    .next()
                    .and_then(|source| self.readers.names.string(tree, symbols, source))
                    .unwrap_or_else(|| self.readers.names.unknown()),
            );
        }
        self.readers
            .names
            .nodes(tree, at)
            .find_map(|child| self.readers.names.string(tree, symbols, child))
    }
}
