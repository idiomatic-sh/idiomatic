//! Implementation of `Documents`: classifying TOML key-part element kinds.

use super::interface::DocumentsServicePort;
use super::types::Header;
use super::types::Keyness;
use crate::domain::file_view::types::TomlSyntax;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{PointName, Position};

/// Worker operations for documents.
#[derive(Clone, Debug)]
pub(super) struct DocumentsService<I, V> {
    /// Measurements for this worker.
    instruments: I,
    /// Bound view operations.
    view: V,
}
impl<I: ryo_language::Instruments, V> DocumentsService<I, V> {
    /// Bind the inputs selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

impl<I, V> DocumentsServicePort<I> for DocumentsService<I, V>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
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
    fn visit_document<D>(
        &self,
        tree: &TomlSyntax<'_>,
        root: Position,
        document: &mut D,
        mut open: impl FnMut(&mut D, Header) -> Option<Position>,
        mut pair: impl FnMut(&mut D, Position, Position),
    ) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(DocumentReader.visit_document)
        )));
        let mut within = Some(root);
        for &each in self.view.children(tree, root) {
            let found = self.view.kind(tree, each);
            if found == Kind::Node(Node::Keyval) {
                if let Some(owner) = within {
                    pair(document, owner, each);
                }
            } else if found == Kind::Node(Node::StdTable) {
                within = open(document, Header::Table(each));
            } else if found == Kind::Node(Node::ArrayTable) {
                within = open(document, Header::Member(each));
            } else {
                continue;
            }
            // A header's node holds the key-values below it.
            if let Some(owner) = within
                && found != Kind::Node(Node::Keyval)
            {
                for &below in self.view.children(tree, each) {
                    if self.view.kind(tree, below) == Kind::Node(Node::Keyval) {
                        pair(document, owner, below);
                    }
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}
