//! Optional lexical token metadata over the completed native tree only.
use super::constants::TOKEN_LINK_INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::layout_facts::interface::LayoutScanServicePort as _;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PartState;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::token_links::interface::TokenLinksServicePort;
use crate::domain::token_links::types::Pairing;
use ryo_language::TokenLink as RyoLanguageTokenLink;
use ryo_language::TokenLinkRow;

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

impl<I, G, L, A, Voc> TokenLinkItem<I, G, L, A, Voc> {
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
}

ryo_language::fills! {
    TokenLinkItem<I, G: NodeServicePort, L: TokenLinksServicePort, A: LayoutFactsServicePort, Voc: NameBatchServicePort> => RyoLanguageTokenLink, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            let syntax = file.syntax;
            let memo = &mut file.model.words.get_mut().fixed;
            let pairing = A::Scan::from((&owner.layout,&mut |link: crate::domain::token_links::types::TokenLink| {
                rows.write(TokenLinkRow {
                    source: owner.nodes.node_cell(&syntax, link.source),
                    target: owner.nodes.node_cell(&syntax, link.target),
                    link_kind: owner
                        .spelling
                        .fixed_word(words, memo, owner.links.link_kind(link.kind)),
                    file: syntax.file,
                    span: owner.nodes.span_at(&syntax, link.source),
                });
            })).token_links(&syntax,&mut file.buffers.brackets);
            if pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
        }
        key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Source)) |file, words, key, rows, owner| {
            if file.analysed.links == PartState::Pending {
                owner.layout.link_index(
                    &file.syntax,
                    &mut file.buffers.brackets,
                    &mut file.buffers.links,
                );
                file.analysed.links = PartState::Ready;
            }
            let indexed = owner.nodes.keyed_id(file.syntax.file, key);
            if file.buffers.links.pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
            let crate::domain::node::types::NodePosition::Present(id) = indexed else {
                return;
            };
            let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
            for link in owner.layout.links_from(&file.buffers.links, id) {
                rows.write(TokenLinkRow {
                    source: owner.nodes.node_cell(&syntax, link.source),
                    target: owner.nodes.node_cell(&syntax, link.target),
                    link_kind: owner
                        .spelling
                        .fixed_word(words, memo, owner.links.link_kind(link.kind)),
                    file: syntax.file,
                    span: owner.nodes.span_at(&syntax, link.source),
                });
            }
        }
        key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Target)) |file, words, key, rows, owner| {
            if file.analysed.links == PartState::Pending {
                owner.layout.link_index(
                    &file.syntax,
                    &mut file.buffers.brackets,
                    &mut file.buffers.links,
                );
                file.analysed.links = PartState::Ready;
            }
            let indexed = owner.nodes.keyed_id(file.syntax.file, key);
            if file.buffers.links.pairing == Pairing::Lost {
                rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
            }
            let crate::domain::node::types::NodePosition::Present(id) = indexed else {
                return;
            };
            let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
            for link in owner.layout.links_to(&file.buffers.links, id) {
                rows.write(TokenLinkRow {
                    source: owner.nodes.node_cell(&syntax, link.source),
                    target: owner.nodes.node_cell(&syntax, link.target),
                    link_kind: owner
                        .spelling
                        .fixed_word(words, memo, owner.links.link_kind(link.kind)),
                    file: syntax.file,
                    span: owner.nodes.span_at(&syntax, link.source),
                });
            }
        }
}
