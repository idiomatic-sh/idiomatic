//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<
    I,
    S,
    L,
    G,
    R,
    F,
    Parser,
    Language,
    Syntax,
    Fills,
    View,
    Bases,
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Diagnostics,
    Links,
    Base,
    Items,
    T,
    Constructors,
    Policy,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Text, Diagnostics, Policy>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ()>,
    L: LanguageServicePort + Send + Sync + 'static,
    G: ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    Policy: Into<ryo_language::BaseRoles<Links, Base>>,
    Lookup: Clone,
    Constructors: Into<(Parser, Language, Syntax, Fills, View, Bases, Readers)>,
    Parser: FnOnce(I, T, Text) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(
        I,
        Words,
        Lookup,
        G,
        fn(&G, ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId,
    ) -> F,
    Bases: FnOnce(I, Links, Base) -> T,
    Readers: FnOnce(I, Diagnostics, F) -> Items,
{
    let (parser, recognize, vocabulary, dispatch, view, bases, build_readers) =
        parts.constructors.into();
    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let ryo_language::BaseRoles { links, base } = relations.into();
    let grammar = vocabulary(instruments.clone(), cells, lookup.clone());
    let views = view(
        instruments.clone(),
        dictionaries,
        lookup,
        grammar.clone(),
        G::node,
    );
    let resolver = bases(instruments.clone(), links, base);
    let syntax = parser(instruments.clone(), resolver, source);
    let readers = build_readers(instruments.clone(), diagnostics, views.clone());
    let fills = dispatch(instruments.clone(), readers);
    let language = recognize(instruments.clone());
    WalkProviderService::new(WalkPorts {
        language,
        syntax,
        instruments,
        views,
        grammar,
        fills,
    })
}
