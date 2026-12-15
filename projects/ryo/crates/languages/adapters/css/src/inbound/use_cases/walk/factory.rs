//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{CssScratch, ParserScratch};
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, SyntaxServicePort, WalkProviderServicePort,
};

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
    TargetReader,
    Readers,
    Words,
    Lookup,
    Cells,
    Text,
    Diagnostics,
    Targets,
    Encode,
    Items,
    T,
    Policy,
    Constructors,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Text, Diagnostics, Policy>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = CssScratch>
where
    I: ryo_language::Instruments,
    Policy: Into<ryo_language::TargetRoles<Targets, Encode>>,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    L: LanguageServicePort + Send + Sync + 'static,
    G: SyntaxServicePort + Clone + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<Instruments = I> + Clone,
    T: crate::domain::walked_targets::interface::WalkedTargetsServicePort<I> + Clone,
    Constructors: Into<(Parser, Language, Syntax, Fills, View, TargetReader, Readers)>,
    Parser: FnOnce(I, Text, F, T) -> S,
    Language: FnOnce(I) -> L,
    Syntax: FnOnce(I, Cells, Lookup) -> G,
    Fills: FnOnce(I, Items) -> R,
    View: FnOnce(
        I,
        Words,
        G,
        fn(&G, ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId,
    ) -> F,
    TargetReader: FnOnce(I, F, Targets, Encode) -> T,
    Readers: FnOnce(I, Diagnostics, F, T) -> Items,
{
    let (parser, recognize, vocabulary, dispatch, view, target_reader, build_readers) =
        parts.constructors.into();
    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let relations = relations.into();
    let grammar = vocabulary(instruments.clone(), cells, lookup);
    let views = view(instruments.clone(), dictionaries, grammar.clone(), G::node);
    let targets = target_reader(
        instruments.clone(),
        views.clone(),
        relations.targets,
        relations.unknown_symbol,
    );
    let syntax = parser(instruments.clone(), source, views.clone(), targets.clone());
    let readers = build_readers(instruments.clone(), diagnostics, views.clone(), targets);
    let fills = dispatch(instruments.clone(), readers);
    let language = recognize(instruments.clone());
    WalkProviderService::new(WalkPorts {
        language,
        grammar,
        syntax,
        instruments,
        views,
        fills,
    })
}
