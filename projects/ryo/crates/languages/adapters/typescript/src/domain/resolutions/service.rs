//! Implementation of `ResolutionsServicePort`: finds plain type names and enclosing declaration holders.
use super::interface::ResolutionsServicePort;
use super::interface::ResolvesRowsServicePort;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ResolvesRow;
use ryo_language::RowsServicePort;

/// Reads resolutions with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ResolutionsService<Owner, V = (), S = (), N = (), B = (), Output = ()> {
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
    /// Worker-bound bindings operations.
    bindings: B,
}

impl<I, V, S, N, B> ResolutionsService<I, V, S, N, B>
where
    I: Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, bindings: B) -> Self {
        Self {
            owner: instruments,
            output: (),
            views,
            syntax,
            names,
            bindings,
        }
    }
}

impl<I, V, S, N, B> ResolutionsServicePort for ResolutionsService<I, V, S, N, B>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    B: BindingsServicePort<Instruments = I>,
{
    type Instruments = I;

    type ResolvesRows<'a, Out: RowsServicePort<ResolvesRow> + 'a>
        = ResolutionsService<&'a Self, (), (), (), (), &'a mut Out>
    where
        Self: 'a;

    fn plain_type_name(
        &self,
        tree: &TypeScriptFile<'_>,
        at: Position,
    ) -> super::types::PlainTypeName {
        if self.syntax.kind(tree, at) != Kind::Node(Node::TSTypeReference) {
            return super::types::PlainTypeName::Absent;
        }
        self.names
            .nodes(tree, at)
            .next()
            .filter(|name| self.syntax.kind(tree, *name) == Kind::Node(Node::Identifier))
            .into()
    }

    fn holder(&self, tree: &TypeScriptFile<'_>, at: Position) -> NodeId {
        let mut above = at;
        while self.syntax.parent(tree, above) != above {
            above = self.syntax.parent(tree, above);
            if matches!(
                self.syntax.kind(tree, above),
                Kind::Node(
                    Node::ClassDeclaration
                        | Node::TSInterfaceDeclaration
                        | Node::TSTypeAliasDeclaration
                        | Node::TSEnumDeclaration
                        | Node::FunctionDeclaration
                        | Node::MethodDefinition
                )
            ) {
                return self.views.node_cell(tree, above);
            }
        }
        self.views.node_cell(tree, above)
    }
}

impl<I, V, S, N, B, Out: RowsServicePort<ResolvesRow>> ResolvesRowsServicePort
    for ResolutionsService<&ResolutionsService<I, V, S, N, B>, (), (), (), (), &mut Out>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    B: BindingsServicePort<Instruments = I>,
{
    fn resolves_rows(&mut self, file: &TypeScriptFile<'_>, words: &mut Dictionary) {
        let reader = self.owner;
        let rows = &mut *self.output;

        let start = reader.owner.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ResolutionsService.resolves_rows)
        )));
        {
            let bindings = &reader.bindings;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = reader.syntax.word_sink(words, &mut word_buf);
            for at in reader
                .views
                .of_kinds(file, &[Kind::Node(Node::TSTypeReference)])
            {
                let super::types::PlainTypeName::Present(written) =
                    reader.plain_type_name(file, at)
                else {
                    continue;
                };
                let name = reader.names.identifier(file, &mut words, written);
                {
                    let mut index = file.model.bindings.borrow_mut();
                    bindings.indexed(file, &mut index);
                }
                let index = file.model.bindings.borrow();
                let crate::domain::bindings::types::ResolvedDeclaration::Present(definition) =
                    bindings.declaration(file, &index, written)
                else {
                    continue;
                };
                rows.write(ResolvesRow {
                    occurrence: reader.views.node_cell(file, at),
                    owner: reader.holder(file, at),
                    name,
                    definition: reader.views.node_cell(file, definition),
                    file: file.file,
                    span: reader.views.span_at(file, at),
                });
            }
        }
        reader.owner.leave(start, &[]);
    }
}

impl<'a, Worker, Out> From<(&'a Worker, &'a mut Out)>
    for ResolutionsService<&'a Worker, (), (), (), (), &'a mut Out>
{
    fn from((owner, output): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            owner,
            output,
            views: (),
            syntax: (),
            names: (),
            bindings: (),
        }
    }
}
