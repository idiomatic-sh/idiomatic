//! Implementation of `Documents`: classifying TOML key-part element kinds.

use super::interface::{Documents, VisitDocument};
use super::types::Header;
use super::types::Keyness;
use crate::domain::file_view::{interface::FileView, types::TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Instruments, PointName, Position};

/// Classifies keys and traverses documents with the selected syntax reader.
#[derive(Clone, Debug)]
pub(crate) struct DocumentsService<I, V> {
    /// The provider's kit.
    instruments: I,
    /// Syntax access for document traversal.
    view: V,
}

impl<I: Instruments, V: FileView> DocumentsService<I, V> {
    /// Bind shared dependencies once at the provider.
    pub(crate) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

impl<I: Instruments, V: FileView> Documents for DocumentsService<I, V> {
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
}

impl<I: Instruments, V: FileView> VisitDocument for DocumentsService<I, V> {
    fn visit_document<D>(
        &self,
        tree: &TomlSyntax<'_, impl Instruments>,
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
        for each in self.view.children(tree, root) {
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
                for below in self.view.children(tree, each) {
                    if self.view.kind(tree, below) == Kind::Node(Node::Keyval) {
                        pair(document, owner, below);
                    }
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}
