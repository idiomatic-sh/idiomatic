//! Implementation of `ImportsServicePort`: reads TypeScript import bindings and module specifiers.

use super::interface::ImportsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::scopes::interface::ScopesServicePort;

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::REQUIRE;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{Position, Symbol};

/// Reads imports with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ImportsService<I, V, S, N, L> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, V, S, N, L> ImportsService<I, V, S, N, L>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, scopes: L) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            scopes,
        }
    }
}

impl<I, V, S, N, L> ImportsServicePort for ImportsService<I, V, S, N, L>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;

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
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self.views.of_kinds(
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
                        occurrence: self.views.node_cell(file, at),
                        owner: self.scopes.owner(file, at),
                        binding: self.import_name(file, &mut words, binding),
                        target,
                        file: file.file,
                        span: self.views.span_at(file, at),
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
                self.syntax.kind(tree, *child),
                Kind::Node(
                    Node::ImportSpecifier
                        | Node::ImportDefaultSpecifier
                        | Node::ImportNamespaceSpecifier
                )
            )
        };
        let empty = self.names.nodes(tree, at).find(bound).is_none();
        self.names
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
            self.syntax.kind(tree, at),
            Kind::Node(Node::ImportExpression | Node::CallExpression)
        ) {
            return self.names.unknown();
        }
        self.names
            .nodes(tree, at)
            .filter(|child| self.syntax.kind(tree, *child) == Kind::Node(Node::Identifier))
            .last()
            .map_or_else(
                || self.names.unknown(),
                |name| self.names.identifier(tree, symbols, name),
            )
    }

    fn import_source(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        symbols: &mut WordSink<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Symbol> {
        if self.syntax.kind(tree, at) == Kind::Node(Node::CallExpression) {
            let mut parts = self.names.nodes(tree, at);
            let callee = parts.next()?;
            if self.syntax.kind(tree, callee) != Kind::Node(Node::Identifier)
                || self.names.text(tree, callee).0 != REQUIRE
            {
                return None;
            }
            return Some(
                parts
                    .next()
                    .and_then(|source| self.names.string(tree, symbols, source))
                    .unwrap_or_else(|| self.names.unknown()),
            );
        }
        if self.syntax.kind(tree, at) == Kind::Node(Node::ImportExpression) {
            return Some(
                self.names
                    .nodes(tree, at)
                    .next()
                    .and_then(|source| self.names.string(tree, symbols, source))
                    .unwrap_or_else(|| self.names.unknown()),
            );
        }
        self.names
            .nodes(tree, at)
            .find_map(|child| self.names.string(tree, symbols, child))
    }
}
