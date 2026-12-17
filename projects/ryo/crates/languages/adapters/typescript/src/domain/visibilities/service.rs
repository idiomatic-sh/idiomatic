//! Implementation of `VisibilitiesServicePort`: reads `export` and class member accessibility modifiers.
use super::constants::{ACCESSIBILITIES, SPACE};
use super::interface::VisibilitiesServicePort;
use super::interface::VisibilityRowsServicePort;
use super::types::{Declaring, Visible};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use crate::domain::word_assembly::interface::WordAssemblyServicePort;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort;
use ryo_language::Symbol;
use ryo_language::VisibilityRow;

/// Reads visibilities with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct VisibilitiesService<Owner, V = (), S = (), N = (), A = (), Output = ()> {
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
    /// Composite name operations for this worker.
    assembly: A,
}

impl<I, V, S, N, A> VisibilitiesService<I, V, S, N, A>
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
            names,
            assembly,
        }
    }
}

impl<I, V, S, N, A> VisibilitiesService<I, V, S, N, A>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    /// Whether node `at` produces a `defines` row of its own.
    fn defined(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaring {
        if self.names.declared(tree, at).next().is_some() {
            Declaring::Declares
        } else {
            Declaring::Silent
        }
    }

    /// Whether node `at` is a declaration an export can hold with its own `defines` row.
    fn declaration(&self, tree: &TypeScriptFile<'_>, at: Position) -> Declaring {
        let is_decl = matches!(
            self.syntax.kind(tree, at),
            Kind::Node(
                Node::FunctionDeclaration
                    | Node::TSDeclareFunction
                    | Node::ClassDeclaration
                    | Node::TSInterfaceDeclaration
                    | Node::TSTypeAliasDeclaration
                    | Node::TSEnumDeclaration
                    | Node::TSModuleDeclaration
            )
        );
        if is_decl {
            self.defined(tree, at)
        } else {
            Declaring::Silent
        }
    }

    /// Declarations held by an export statement.
    fn exported<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let held = self
            .names
            .nodes(tree, at)
            .find(|child| self.syntax.kind(tree, *child) != Kind::Node(Node::Decorator));
        let variables = held
            .filter(|each| self.syntax.kind(tree, *each) == Kind::Node(Node::VariableDeclaration));
        let own = held.filter(|each| {
            variables.is_none() && self.declaration(tree, *each) == Declaring::Declares
        });
        own.into_iter()
            .chain(variables.into_iter().flat_map(move |list| {
                self.names.nodes(tree, list).filter(move |each| {
                    self.syntax.kind(tree, *each) == Kind::Node(Node::VariableDeclarator)
                        && self.defined(tree, *each) == Declaring::Declares
                })
            }))
    }

    /// Keyword tokens forming the visibility modifier(s) of `at`.
    fn keywords<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Position> + 'a {
        let export = matches!(
            self.syntax.kind(tree, at),
            Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
        );
        let held = self
            .names
            .nodes(tree, at)
            .find(|child| self.syntax.kind(tree, *child) != Kind::Node(Node::Decorator))
            .map_or_else(
                || self.syntax.end_of(tree, at),
                |child| self.syntax.start_of(tree, child),
            );
        self.syntax.children(tree, at).filter(move |child| {
            self.syntax.kind(tree, *child) == Kind::Token(Token::Keyword)
                && if export {
                    self.syntax.end_of(tree, *child) <= held
                } else {
                    ACCESSIBILITIES.contains(&self.names.text(tree, *child).0)
                }
        })
    }
}
impl<I, V, S, N, A> VisibilitiesServicePort for VisibilitiesService<I, V, S, N, A>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;

    type VisibilityRows<'a, Out: RowsServicePort<VisibilityRow> + 'a>
        = VisibilitiesService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn visible<'a>(
        &'a self,
        tree: &'a TypeScriptFile<'_>,
        at: Position,
    ) -> impl Iterator<Item = Visible> + 'a {
        let first = self.keywords(tree, at).next();
        let last = self.keywords(tree, at).last();
        let export = matches!(
            self.syntax.kind(tree, at),
            Kind::Node(Node::ExportNamedDeclaration | Node::ExportDefaultDeclaration)
        );
        let member = (!export && self.defined(tree, at) == Declaring::Declares).then_some(at);
        let declarations = export
            .then(|| self.exported(tree, at))
            .into_iter()
            .flatten()
            .chain(member);
        let pair = first.zip(last);
        declarations.filter_map(move |declaration| {
            pair.map(|(opening, closing)| Visible {
                holder: at,
                occurrence: opening,
                declaration,
                from: self.syntax.start_of(tree, opening),
                to: self.syntax.end_of(tree, closing),
            })
        })
    }

    fn span(&self, visible: &Visible) -> ByteSpan {
        ByteSpan {
            start: visible.from,
            end: visible.to,
        }
    }

    fn written(
        &self,
        tree: &TypeScriptFile<'_>,
        symbols: &mut WordSink<'_>,
        visible: &Visible,
    ) -> Symbol {
        let begun = self.assembly.begin_name(symbols);
        for (place, keyword) in self.keywords(tree, visible.holder).enumerate() {
            if place > 0 {
                self.assembly.push_text(symbols, NameText::from(SPACE));
            }
            self.assembly.push_span(
                symbols,
                tree.source,
                self.syntax.start_of(tree, keyword),
                self.syntax.end_of(tree, keyword),
            );
        }
        self.assembly.end_name(symbols, begun)
    }
}

impl<I, V, S, N, A, Out: RowsServicePort<VisibilityRow>> VisibilityRowsServicePort
    for VisibilitiesService<&VisibilitiesService<I, V, S, N, A>, (), (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    A: WordAssemblyServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
{
    fn visibility_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(VisibilitiesService.visibility_rows)
        )));
        {
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader.views.of_kinds(
                file,
                &[
                    Kind::Node(Node::ExportNamedDeclaration),
                    Kind::Node(Node::ExportDefaultDeclaration),
                    Kind::Node(Node::MethodDefinition),
                    Kind::Node(Node::PropertyDefinition),
                    Kind::Node(Node::AccessorProperty),
                ],
            ) {
                for visible in reader.visible(file, at) {
                    rows.write(VisibilityRow {
                        occurrence: reader.views.node_cell(file, visible.occurrence),
                        declaration: reader.views.node_cell(file, visible.declaration),
                        text: reader.written(file, &mut words, &visible),
                        file: file.file,
                        span: reader.span(&visible),
                    });
                }
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for VisibilitiesService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            names: (),
            assembly: (),
        }
    }
}
