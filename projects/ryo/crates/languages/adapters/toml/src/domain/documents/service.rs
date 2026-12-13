//! Implementation of `Documents`: classifying TOML key-part element kinds.

use super::interface::{Documents, VisitDocument};
use super::types::DocumentReader;
use super::types::Header;
use super::types::Keyness;
use crate::domain::file_view::{
    interface::FileView as _, service::FileViewService, types::TomlSyntax,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Instruments, PointName, Position};

/// Stateless service implementing `Documents`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DocumentsService;

impl Documents for DocumentsService {
    type Reader<'i, I: Instruments + 'i> = DocumentReader<'i, I>;
    fn reader<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: Instruments,
    {
        DocumentReader { instruments }
    }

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

impl<I: Instruments> VisitDocument for DocumentReader<'_, I> {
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
        for each in FileViewService.children(tree, root) {
            let found = FileViewService.kind(tree, each);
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
                for below in FileViewService.children(tree, each) {
                    if FileViewService.kind(tree, below) == Kind::Node(Node::Keyval) {
                        pair(document, owner, below);
                    }
                }
            }
        }
        self.instruments.leave(start, &[]);
    }
}
