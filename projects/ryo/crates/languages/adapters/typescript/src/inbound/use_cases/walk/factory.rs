//! Bind TypeScript's selected worker ports.
use super::readers::fills::interface::FillsServicePort;
use super::use_case::{
    EmbeddedReadersServicePort, TypeScriptScratch, WalkNotes, WalkPorts, WalkProviderService,
};
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::{FileViewServicePort, ScriptParserServicePort};
use crate::domain::model::interface::ModelServicePort;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxServicePort, WalkProviderServicePort,
};
use ryo_language::{Decoded, FieldNames, FlowRoles, Instruments, TextRoles, WalkParts};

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
    Decoder,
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
    parts: WalkParts<TextRoles<Words, Lookup, Cells, Source, Diagnostics, Policies>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = TypeScriptScratch<S::Projection>>
+ EmbeddedReadersServicePort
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
    Decoder: Decoded + Clone + Send + Sync + 'static,
    ParserFactory: FnOnce(I, Decoder, Numbered, Source, Flow) -> S,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory: FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> FieldNames) -> K,
    FillsFactory: FnOnce(I, Items) -> R,
    VueFactory: FnOnce(I) -> E,
    SvelteFactory: FnOnce(I) -> H,
    CodecFactory: FnOnce(I) -> N,
    ViewsFactory: FnOnce(I, Words, Diagnostics) -> T,
    SyntaxFactory: FnOnce(I, Decoder, Words, Lookup, T) -> Syntax,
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
    Policies: Into<FlowRoles<Keys, Flow, Decoder>>,
    Keys: Clone,
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
    R: FillsServicePort<I>,
    T: FileViewServicePort<Instruments = I>,
    M: ModelServicePort<Instruments = I>,
    K: SyntaxServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: FactNotesServicePort,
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

    let TextRoles {
        dictionaries,
        lookup,
        cells,
        source,
        diagnostics,
        relations,
    } = parts.roles;
    let FlowRoles {
        keys,
        flow_source,
        decoded,
    } = relations.into();
    let kit = || instruments.clone();
    let views = views(kit(), dictionaries.clone(), diagnostics);
    let syntax = syntax(
        kit(),
        decoded.clone(),
        dictionaries.clone(),
        lookup.clone(),
        views.clone(),
    );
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
        syntax: parser(kit(), decoded, numbered, source, flow_source),
        vue: vue(kit()),
        svelte: svelte(kit()),
        notes: WalkNotes {
            facts,
            codec: codec(kit()),
        },
        instruments,
    })
}
