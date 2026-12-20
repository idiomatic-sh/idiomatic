//! Implementation of `ImportsServicePort`: reads TypeScript import bindings and module specifiers.
use super::interface::ImportsServicePort;
use super::interface::StaticImportRowsServicePort;
use super::types::TypeScriptImportSource;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::syntax::constants::REQUIRE;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::StaticImportRow;
use ryo_language::Symbol;

/// Reads imports with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ImportsService<Owner, V = (), S = (), N = (), L = (), Output = ()> {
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
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, V, S, N, L> ImportsService<I, V, S, N, L>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, scopes: L) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            names,
            scopes,
        }
    }
}

impl<I, V, S, N, L> ImportsServicePort for ImportsService<I, V, S, N, L>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;

    type StaticImportRows<'a, Out: RowsServicePort<StaticImportRow> + 'a>
        = ImportsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn imports<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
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
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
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
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        at: Position,
    ) -> TypeScriptImportSource {
        if self.syntax.kind(tree, at) == Kind::Node(Node::CallExpression) {
            let mut parts = self.names.nodes(tree, at);
            let Some(callee) = parts.next() else {
                return TypeScriptImportSource::Absent;
            };
            if self.syntax.kind(tree, callee) != Kind::Node(Node::Identifier)
                || self.names.text(tree, callee).0 != REQUIRE
            {
                return TypeScriptImportSource::Absent;
            }
            return TypeScriptImportSource::Present(
                parts
                    .next()
                    .and_then(|source| Option::from(self.names.string(tree, symbols, source)))
                    .unwrap_or_else(|| self.names.unknown()),
            );
        }
        if self.syntax.kind(tree, at) == Kind::Node(Node::ImportExpression) {
            return TypeScriptImportSource::Present(
                self.names
                    .nodes(tree, at)
                    .next()
                    .and_then(|source| Option::from(self.names.string(tree, symbols, source)))
                    .unwrap_or_else(|| self.names.unknown()),
            );
        }
        self.names
            .nodes(tree, at)
            .find_map(|child| Option::from(self.names.string(tree, symbols, child)))
            .into()
    }
}

impl<I, V, S, N, L, Out: RowsServicePort<StaticImportRow>> StaticImportRowsServicePort
    for ImportsService<&ImportsService<I, V, S, N, L>, (), (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    L: ScopesServicePort<Instruments = I>,
{
    fn static_import_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ImportsService.static_import_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::ImportDeclaration),
                    Kind::Node(Node::ImportExpression),
                    Kind::Node(Node::CallExpression),
                ],
            ) {
                let TypeScriptImportSource::Present(target) =
                    reader.import_source(file, &mut words, at)
                else {
                    continue;
                };
                for binding in reader.imports(file, at) {
                    rows.write(StaticImportRow {
                        occurrence: reader.views.node_cell(file, at),
                        owner: reader.scopes.owner(file, at),
                        binding: reader.import_name(file, &mut words, binding),
                        target,
                        file: file.file,
                        span: reader.views.span_at(file, at),
                    });
                }
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for ImportsService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            names: (),
            scopes: (),
        }
    }
}
