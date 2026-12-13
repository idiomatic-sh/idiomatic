//! Optional lexical token metadata over the completed native tree only.
use super::constants::TOKEN_LINK_INCOMPLETE;
use crate::domain::layout_facts::interface::LayoutFacts as _;
use crate::domain::model_view::types::PartState;
use crate::domain::node::interface::NodeIdentity as _;
use crate::domain::relations::types::PythonFile;
use crate::domain::token_links::interface::TokenLinks as _;
use crate::domain::token_links::types::Pairing;

/// Reads the optional lexical links between physical native tokens.
pub(crate) struct TokenLinkItem<I>(core::marker::PhantomData<I>);

/// Index lookups borrow the same layout policy as whole-file scans.
struct IndexedLinks<'a, L>(&'a L);

impl<L: crate::domain::layout_facts::interface::LayoutFacts> IndexedLinks<'_, L> {
    /// What each token of the file is linked to, made by the first fill of the links of one token; none, with the relation said
    /// partly read when the pairing of the brackets was lost, for a key that names no element of this file.
    fn indexed(
        &self,
        file: &mut PythonFile<
            '_,
            impl ryo_language::Instruments,
            impl crate::domain::model_view::interface::BuildModel,
        >,
        key: ryo_language::CellWord,
        rows: &mut impl ryo_language::Rows<ryo_language::TokenLinkRow>,
    ) -> Option<ryo_language::Position> {
        if file.analysed.links == PartState::Pending {
            self.0.link_index(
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
        file.nodes.keyed_id(file.syntax.file, key)
    }
}

// The engine fills `token-link` from the walked file: every row of the file in one pass over its tokens, or the links from or
// to one token, read from what each token is linked to.
ryo_language::fills! {
    TokenLinkItem<I> => ryo_language::TokenLink, file('f, PythonFile<'f, I>) readers(readers: crate::domain::keyed_rows::interface::ReadLayout) |file, words, rows| {
        let syntax = file.syntax;
        let memo = &mut file.model.words.get_mut().fixed;
        let pairing = readers.layout().token_links(&syntax, &mut file.buffers.brackets, &mut |link| {
            rows.write(readers.layout().links().link_row(&syntax, words, memo, link));
        });
        if pairing == Pairing::Lost {
            rows.partial(ryo_language::ReportText::from(TOKEN_LINK_INCOMPLETE), ryo_language::Missing::Any);
        }
    }
    key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Source)) |file, words, key, rows| {
        let Some(id) = IndexedLinks(readers.layout()).indexed(file, key, rows) else {
            return;
        };
        let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
        readers.layout().links_from(&file.buffers.links, id, &mut |link| rows.write(readers.layout().links().link_row(&syntax, words, memo, link)));
    }
    key(ryo_language::Column::TokenLink(ryo_language::TokenLinkColumn::Target)) |file, words, key, rows| {
        let Some(id) = IndexedLinks(readers.layout()).indexed(file, key, rows) else {
            return;
        };
        let (syntax, memo) = (file.syntax, &mut file.model.words.get_mut().fixed);
        readers.layout().links_to(&file.buffers.links, id, &mut |link| rows.write(readers.layout().links().link_row(&syntax, words, memo, link)));
    }
}
