//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownScratch;
use crate::domain::file_view::types::ParserScratch;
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
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Diagnostics,
    Items,
    Constructors,
    Targets,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Text, Diagnostics, Targets>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = MarkdownScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    G: ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<Instruments = I>,
    Cells: ryo_language::Cells + Clone,
    Constructors: Into<(Parser, Language, Syntax, Fills, View, Readers)>,
    Parser: FnOnce(I, F, Text) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(
        I,
        Words,
        Cells,
        fn(&Cells, ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId,
        Targets,
    ) -> F,
    Readers: FnOnce(I, Diagnostics, F) -> Items,
{
    let (parser, recognize, vocabulary, dispatch, view, build_readers) = parts.constructors.into();
    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let grammar = vocabulary(instruments.clone(), cells.clone(), lookup);
    let views = view(
        instruments.clone(),
        dictionaries,
        cells,
        Cells::node_id,
        relations,
    );
    let syntax = parser(instruments.clone(), views.clone(), source);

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
