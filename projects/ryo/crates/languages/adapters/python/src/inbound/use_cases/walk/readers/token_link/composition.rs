//! Optional lexical token metadata over the completed native tree only.
use super::constants::TOKEN_LINK_INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;
use crate::types::IndexedFile;

use crate::domain::model_names::types::FixedWords;
use crate::domain::model_view::types::PartState;

use crate::domain::node::types::SyntaxFile;
use crate::domain::token_links::interface::TokenLinks as _;
use crate::domain::token_links::service::TokenLinksService;
use crate::domain::token_links::types::Pairing;
use crate::domain::token_links::types::TokenLink;

/// Reads the optional lexical links between physical native tokens.
pub(crate) struct TokenLinkItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> TokenLinkItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// One row of the relation: a link between two tokens, its kind written by its handle.
fn link_row(
    syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
    words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
    memo: &mut FixedWords,
    link: TokenLink,
) -> ryo_language::TokenLinkRow {
    ryo_language::TokenLinkRow {
        source: NodeService.node_cell(syntax, link.source),
        target: NodeService.node_cell(syntax, link.target),
        link_kind: ModelNamesService.fixed_word(
            words,
            memo,
            TokenLinksService.link_kind(link.kind),
        ),
        file: syntax.file,
        span: NodeService.span_at(syntax, link.source),
    }
}

/// What each token of the file is linked to, made by the first fill of the links of one token; none, with the relation said
/// partly read when the pairing of the brackets was lost, for a key that names no element of this file.
fn indexed(
    file: &mut PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
    >,
    key: ryo_language::CellWord,
    rows: &mut impl ryo_language::Rows<ryo_language::TokenLinkRow>,
) -> Option<ryo_language::Position> {
    if file.analysed.links == PartState::Pending {
        file.layout.link_index(
            &file.syntax,
            &mut file.buffers.brackets,
            &mut file.buffers.links,
        );
        file.analysed.links = PartState::Ready;
    }
    if file.buffers.links.pairing == Pairing::Lost {
        rows.partial(
            ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
    NodeService.keyed_id(file.syntax.file, key)
}

// The engine fills `token-link` from the walked file: every row of the file in one pass over its tokens, or the links from or
// to one token, read from what each token is linked to.
ryo_language::fills! {
    TokenLinkItem<I> => ryo_language::TokenLink, file<'f>(IndexedFile<'f, I>) |file, words, rows| {
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let pairing = file.layout.token_links(&syntax, &mut file.buffers.brackets, &mut |link| {
            rows.write(link_row(&syntax, words, memo, link));
        });
        if pairing == Pairing::Lost {
            rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
        }
    }
    key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Source)) |file, words, key, rows| {
        let Some(id) = indexed(file, key, rows) else {
            return;
        };
        let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
        file.layout.links_from(&file.buffers.links, id, &mut |link| rows.write(link_row(&syntax, words, memo, link)));
    }
    key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Target)) |file, words, key, rows| {
        let Some(id) = indexed(file, key, rows) else {
            return;
        };
        let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
        file.layout.links_to(&file.buffers.links, id, &mut |link| rows.write(link_row(&syntax, words, memo, link)));
    }
}
