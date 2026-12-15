//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::domain::model::interface::ModelServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<
    I,
    S,
    L,
    M,
    R,
    F,
    G,
    Parser,
    Language,
    Syntax,
    Fills,
    View,
    Model,
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Decoded,
    Diagnostics,
    Items,
    Values,
    V,
    Constructors,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Text, Diagnostics, Decoded>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = JsonScratch>
where
    Constructors: Into<(
        Parser,
        Language,
        Syntax,
        Fills,
        View,
        Model,
        Values,
        Readers,
    )>,
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    M: ModelServicePort,
    Parser: FnOnce(I, F, Text) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(I, Words, G) -> F,
    Model: FnOnce(I) -> M,
    Values: FnOnce(I, F, Decoded) -> V,
    Readers: FnOnce(I, Diagnostics, F, V) -> Items,
    G: Clone,
    G: SyntaxServicePort + Send + Sync + 'static,
    F: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    R: FillsServicePort<I>,
{
    let (parser, recognize, vocabulary, dispatch, view, build_model, build_values, build_readers) =
        parts.constructors.into();
    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations: decoded,
    } = parts.roles;
    let grammar = vocabulary(instruments.clone(), cells, lookup);
    let views = view(instruments.clone(), dictionaries, grammar.clone());
    let syntax = parser(instruments.clone(), views.clone(), source);
    let values = build_values(instruments.clone(), views.clone(), decoded);
    let readers = build_readers(instruments.clone(), diagnostics, views.clone(), values);
    let fills = dispatch(instruments.clone(), readers);
    let model = build_model(instruments.clone());
    let language = recognize(instruments.clone());
    WalkProviderService::new(WalkPorts {
        language,
        grammar,
        model,
        syntax,
        instruments,
        views,
        fills,
    })
}
