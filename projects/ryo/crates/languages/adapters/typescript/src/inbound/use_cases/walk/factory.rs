//! Bind TypeScript's selected worker ports.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{EmbeddedReadersServicePort, WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Construct the worker with its caller's ports and bound readers.
pub(crate) fn new<
    S,
    L,
    K,
    R,
    E,
    H,
    N,
    T,
    Syntax,
    Fields,
    M,
    Placing,
    Holding,
    Numbered,
    F,
    Items,
    ParserFactory,
    LanguageFactory,
    VocabularyFactory,
    FillsFactory,
    VueFactory,
    SvelteFactory,
    CodecFactory,
    ViewsFactory,
    SyntaxFactory,
    FieldsFactory,
    ModelFactory,
    PlacingFactory,
    HoldingFactory,
    NumberedFactory,
    FactsFactory,
    ReadersFactory,
    I,
    Source,
    Cells,
    Lookup,
    Words,
    Keys,
    Flow,
    Diagnostics,
    Constructors,
    Policies,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Source, Diagnostics, Policies>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = super::use_case::TypeScriptScratch<S::Projection>,
> + EmbeddedReadersServicePort
where
    Constructors: Into<(
        ParserFactory,
        LanguageFactory,
        VocabularyFactory,
        FillsFactory,
        (VueFactory, SvelteFactory),
        CodecFactory,
        ViewsFactory,
        SyntaxFactory,
        FieldsFactory,
        ModelFactory,
        PlacingFactory,
        HoldingFactory,
        NumberedFactory,
        FactsFactory,
        ReadersFactory,
    )>,
    ParserFactory: FnOnce(I, Numbered, Source, Flow) -> S,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory:
        FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> ryo_language::FieldNames) -> K,
    FillsFactory: FnOnce(I, Items) -> R,
    VueFactory: FnOnce(I) -> E,
    SvelteFactory: FnOnce(I) -> H,
    CodecFactory: FnOnce(I) -> N,
    ViewsFactory: FnOnce(I, Words, Diagnostics) -> T,
    SyntaxFactory: FnOnce(I, Words, Lookup, T) -> Syntax,
    FieldsFactory: FnOnce(I) -> Fields,
    ModelFactory: FnOnce(I, Keys) -> M,
    PlacingFactory: FnOnce(I) -> Placing,
    HoldingFactory: FnOnce(I, Placing) -> Holding,
    NumberedFactory: FnOnce(I, Placing, Holding) -> Numbered,
    FactsFactory: FnOnce(Syntax, I) -> F,
    ReadersFactory: FnOnce(&I, Words, (T, Syntax), M, Keys) -> Items,
    Words: Clone,
    Lookup: Clone,
    Placing: Clone,
    Syntax: Clone,
    Fields: FieldsServicePort,
    Policies: Into<ryo_language::FlowRoles<Keys, Flow>>,
    Keys: Clone,
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: crate::domain::model::interface::ModelServicePort<Instruments = I>,
    K: ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    let (
        parser,
        language,
        vocabulary,
        fills,
        (vue, svelte),
        codec,
        views,
        syntax,
        fields,
        model,
        placing,
        holding,
        numbered,
        facts,
        readers,
    ) = parts.constructors.into();

    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let ryo_language::FlowRoles { keys, flow_source } = relations.into();
    let kit = || instruments.clone();
    let views = views(kit(), dictionaries.clone(), diagnostics);
    let syntax = syntax(kit(), dictionaries.clone(), lookup.clone(), views.clone());
    let vocabulary = vocabulary(kit(), cells, lookup, fields(kit()), Fields::names);
    let indexes = model(kit(), keys.clone());
    let items = readers(
        &instruments,
        dictionaries,
        (views.clone(), syntax.clone()),
        indexes.clone(),
        keys,
    );
    let placing = placing(kit());
    let holding = holding(kit(), placing.clone());
    let numbered = numbered(kit(), placing, holding);
    let facts = facts(syntax, kit());
    WalkProviderService::new(WalkPorts {
        vocabulary,
        indexes,
        fills: fills(kit(), items),
        language: language(kit()),
        views,
        syntax: parser(kit(), numbered, source, flow_source),
        vue: vue(kit()),
        svelte: svelte(kit()),
        notes: WalkNotes {
            facts,
            codec: codec(kit()),
        },
        instruments,
    })
}
