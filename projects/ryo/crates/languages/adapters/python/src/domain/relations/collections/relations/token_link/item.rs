//! Optional lexical token metadata over the completed native tree only.

use super::constants::TOKEN_LINK_INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::model_view::types::PartState;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::token_links::interface::TokenLinksServicePort;
use crate::domain::token_links::types::{Pairing, TokenLink};
use crate::types::IndexedFile;
use ryo_language::Instruments;

/// Reads the optional lexical links between physical native tokens.
pub(super) struct TokenLinkItem<I, G, L, A, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
    /// Token positions and source spans.
    nodes: G,
    /// Interned vocabulary of the current file.
    /// Lexical link vocabulary.
    links: L,
    /// Worker layout projection.
    layout: A,
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    L: TokenLinksServicePort,
    A: LayoutFactsServicePort,
> TokenLinkItem<I, G, L, A, Voc>
{
    /// Bind the reader at worker construction.
    pub(super) const fn new(spelling: Voc, instruments: I, nodes: G, links: L, layout: A) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
            links,
            layout,
        }
    }

    /// One row of the relation: a link between two tokens, its kind written by its handle.
    fn link_row(
        &self,
        syntax: &SyntaxFile<'_, I>,
        words: &mut ryo_language::Dictionary,
        memo: &mut FixedWords,
        link: TokenLink,
    ) -> ryo_language::TokenLinkRow {
        ryo_language::TokenLinkRow {
            source: self.nodes.node_cell(syntax, link.source),
            target: self.nodes.node_cell(syntax, link.target),
            link_kind: self
                .spelling
                .fixed_word(words, memo, self.links.link_kind(link.kind)),
            file: syntax.file,
            span: self.nodes.span_at(syntax, link.source),
        }
    }

    /// What each token of the file is linked to, made by the first fill of the links of one token; none, with the relation said
    /// partly read when the pairing of the brackets was lost, for a key that names no element of this file.
    fn indexed(
        &self,
        file: &mut IndexedFile<'_, I>,
        key: ryo_language::CellWord,
    ) -> Option<ryo_language::Position> {
        if file.analysed.links == PartState::Pending {
            self.layout.link_index(
                &file.syntax,
                &mut file.buffers.brackets,
                &mut file.buffers.links,
            );
            file.analysed.links = PartState::Ready;
        }
        self.nodes.keyed_id(file.syntax.file, key)
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    L: TokenLinksServicePort,
    A: LayoutFactsServicePort,
> ryo_language::FillItem for TokenLinkItem<I, G, L, A, Voc>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::TokenLink;

    ryo_language::fills! {
        method TokenLinkItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<ryo_language::TokenLinkRow>,
        ) {
            let syntax = file.syntax;
            let memo = &mut file.model.words.get_mut().fixed;
            let pairing = self.layout.token_links(&syntax, &mut file.buffers.brackets, &mut |link| {
                rows.write(self.link_row(&syntax, words, memo, link));
            });
            if pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
        }
    }
}

impl<
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
    G: NodeServicePort,
    L: TokenLinksServicePort,
    A: LayoutFactsServicePort,
> ryo_language::KeyedFillItem for TokenLinkItem<I, G, L, A, Voc>
{
    ryo_language::fills! {
        method TokenLinkItem, self, kit = &self.instruments;
        keys(ryo_language::TokenLink);
        key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Source)) |file, words, key, rows| {
            let indexed = self.indexed(file, key);
            if file.buffers.links.pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
            let Some(id) = indexed else {
                return;
            };
            let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
            for link in self.layout.links_from(&file.buffers.links, id) {
                rows.write(self.link_row(&syntax, words, memo, link));
            }
        }
        key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Target)) |file, words, key, rows| {
            let indexed = self.indexed(file, key);
            if file.buffers.links.pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
            let Some(id) = indexed else {
                return;
            };
            let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
            for link in self.layout.links_to(&file.buffers.links, id) {
                rows.write(self.link_row(&syntax, words, memo, link));
            }
        }
    }
}
