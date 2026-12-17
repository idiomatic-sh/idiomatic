//! Implementation of `Documents`: classifying TOML key-part element kinds.
use super::interface::DocumentsServicePort;
use super::types::{DocumentStep, Header, Keyness};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlSyntax;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Worker operations for documents.
#[derive(Clone, Debug)]
pub(super) struct DocumentsService<I, V> {
    /// Measurements for this worker.
    instruments: I,
    /// Bound view operations.
    view: V,
}
impl<I: Instruments, V> DocumentsService<I, V> {
    /// Bind the inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

impl<I, V> DocumentsServicePort<I> for DocumentsService<I, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    fn keyness(&self, kind: Kind) -> Keyness {
        if matches!(
            kind,
            Kind::Token(Token::UnquotedKey | Token::BasicString | Token::LiteralString)
        ) {
            Keyness::Part
        } else {
            Keyness::Other
        }
    }
    fn visit_document<'a>(
        &'a self,
        tree: &'a TomlSyntax<'_>,
        root: Position,
    ) -> impl Iterator<Item = DocumentStep> + 'a {
        let steps = self
            .view
            .children(tree, root)
            .iter()
            .copied()
            .filter_map(move |each| {
                let header = match self.view.kind(tree, each) {
                    Kind::Node(Node::Keyval) => return Some((DocumentStep::Pair(each), &[][..])),
                    Kind::Node(Node::StdTable) => Header::Table(each),
                    Kind::Node(Node::ArrayTable) => Header::Member(each),
                    Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => return None,
                };
                Some((DocumentStep::Open(header), self.view.children(tree, each)))
            })
            .flat_map(move |(step, children)| {
                let pairs = children
                    .iter()
                    .copied()
                    .filter(move |&at| self.view.kind(tree, at) == Kind::Node(Node::Keyval))
                    .map(DocumentStep::Pair);
                [step].into_iter().chain(pairs)
            });
        self.instruments.measure_pulls(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DocumentReader.visit_document)
            )),
            steps,
        )
    }
}
