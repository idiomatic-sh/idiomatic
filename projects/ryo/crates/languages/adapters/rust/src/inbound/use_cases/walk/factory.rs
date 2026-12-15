//! Bind the worker to the ports selected at the provider edge.
use super::use_case::{RustScratch, WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::syntax::types::OpaqueMacros;
use crate::types::{RustParser, RustReaderInputs};
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{ExpansionRoles, FieldNames, Instruments, TextRoles, WalkParts};

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<
    S,
    L,
    Y,
    H,
    N,
    V,
    Fields,
    Labels,
    D,
    ScopeReader,
    M,
    Refinements,
    F,
    Items,
    ParserFactory,
    LanguageFactory,
    VocabularyFactory,
    FillsFactory,
    CodecFactory,
    ViewFactory,
    FieldsFactory,
    LabelsFactory,
    ModelFactory,
    ScopesFactory,
    MentionFactory,
    RefinementsFactory,
    FactsFactory,
    ReadersFactory,
    I,
    Cells,
    Lookup,
    Words,
    Elements,
    Decoded,
    Symbols,
    Names,
    Builders,
    Marks,
    Shapes,
    Index,
    Constructors,
    Policies,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, (), (), Policies>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: Instruments,
    Constructors: Into<(
        ParserFactory,
        LanguageFactory,
        VocabularyFactory,
        FillsFactory,
        CodecFactory,
        ViewFactory,
        FieldsFactory,
        LabelsFactory,
        ModelFactory,
        ScopesFactory,
        MentionFactory,
        RefinementsFactory,
        FactsFactory,
        ReadersFactory,
    )>,
    ParserFactory: FnOnce(OpaqueMacros<'static>, I, Decoded) -> RustParser<S>,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory: FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> FieldNames) -> Y,
    FillsFactory: FnOnce(I, Items) -> H,
    CodecFactory: FnOnce(I) -> N,
    ViewFactory: FnOnce(I, Words, Elements, Symbols) -> V,
    FieldsFactory: FnOnce(I, Labels) -> Fields,
    LabelsFactory: FnOnce(I) -> Labels,
    ModelFactory: FnOnce(I, Shapes) -> D,
    ScopesFactory: FnOnce(I, Cells) -> ScopeReader,
    MentionFactory: FnOnce(I, V, Elements, Cells, ScopeReader) -> M,
    RefinementsFactory: FnOnce(I) -> Refinements,
    FactsFactory: FnOnce(I, Elements, Decoded) -> F,
    ReadersFactory: FnOnce(
        I,
        V,
        RustReaderInputs<Elements, Cells, ScopeReader, Decoded, Refinements, Names, Index, D>,
    ) -> Items,
    Lookup: Clone,
    V: Clone,
    Cells: Copy,
    Elements: Copy,
    Decoded: Clone,
    ScopeReader: Clone,
    D: Clone,
    Fields: FieldsServicePort<Instruments = I> + Clone,
    Policies:
        Into<ExpansionRoles<Elements, Decoded, Symbols, Names, Builders, Marks, Shapes, Index>>,
    WalkProviderService<WalkPorts<S, N, I, F, H, M, Builders, Marks, V, D, L, Fields, Lookup, Y>>:
        WalkProviderServicePort<Instruments = I, Scratch = RustScratch>,
{
    let (
        parser,
        language,
        vocabulary,
        dispatch,
        codec,
        view,
        fields,
        labels,
        model,
        scopes,
        mention,
        refinements,
        facts,
        readers,
    ) = parts.constructors.into();

    let TextRoles {
        dictionaries,
        lookup,
        cells,
        source: (),
        diagnostics: (),
        relations,
    } = parts.roles;
    let ExpansionRoles {
        elements,
        decoded,
        symbols,
        names,
        builders,
        expansion_marks,
        shapes,
        index,
    } = relations.into();
    let kit = || instruments.clone();
    let files = view(kit(), dictionaries, elements, symbols);
    let fields = fields(kit(), labels(kit()));
    let vocabulary = vocabulary(
        kit(),
        cells,
        lookup.clone(),
        fields.clone(),
        Fields::vocabulary,
    );
    let model = model(kit(), shapes);
    let scopes = scopes(kit(), cells);
    let RustParser {
        syntax,
        source_words,
    } = parser(
        OpaqueMacros(&crate::domain::syntax::constants::OPAQUE_MACROS),
        kit(),
        decoded.clone(),
    );
    let items = readers(
        kit(),
        files.clone(),
        RustReaderInputs {
            elements,
            cells,
            scopes: scopes.clone(),
            decoded: decoded.clone(),
            refinements: refinements(kit()),
            names,
            index,
            model: model.clone(),
        },
    );
    let mentions = mention(kit(), files.clone(), elements, cells, scopes);
    WalkProviderService::new(WalkPorts {
        lookup,
        builders,
        expansion_marks,
        files,
        model,
        mentions,
        fills: dispatch(kit(), items),
        fields,
        vocabulary,
        language: language(kit()),
        syntax,
        source_words,
        notes: WalkNotes {
            facts: facts(kit(), elements, decoded),
            codec: codec(kit()),
        },
        instruments,
    })
}
