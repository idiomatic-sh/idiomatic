//! Bind the worker to the ports selected at the provider edge.

use super::use_case::{RustScratch, WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::FieldsServicePort;
use ryo_language::walk::interface::WalkProviderServicePort;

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
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, (), (), Policies>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = RustScratch>
where
    I: ryo_language::Instruments,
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
    ParserFactory: FnOnce(
        crate::domain::syntax::types::OpaqueMacros<'static>,
        I,
        Decoded,
    ) -> crate::types::RustParser<S>,
    LanguageFactory: FnOnce(I) -> L,
    VocabularyFactory:
        FnOnce(I, Cells, Lookup, Fields, fn(&Fields) -> ryo_language::FieldNames) -> Y,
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
        crate::types::RustReaderInputs<
            Elements,
            Cells,
            ScopeReader,
            Decoded,
            Refinements,
            Names,
            Index,
            D,
        >,
    ) -> Items,
    Lookup: Clone,
    V: Clone,
    Cells: Copy,
    Elements: Copy,
    Decoded: Clone,
    ScopeReader: Clone,
    D: Clone,
    Fields: FieldsServicePort<Instruments = I> + Clone,
    Policies: Into<
        ryo_language::ExpansionRoles<
            Elements,
            Decoded,
            Symbols,
            Names,
            Builders,
            Marks,
            Shapes,
            Index,
        >,
    >,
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

    let ryo_language::TextRoles {
        dictionaries,
        lookup,
        cells,
        source: (),
        diagnostics: (),
        relations,
    } = parts.roles;
    let ryo_language::ExpansionRoles {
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
    let crate::types::RustParser {
        syntax,
        source_words,
    } = parser(
        crate::domain::syntax::types::OpaqueMacros(
            &crate::domain::syntax::constants::OPAQUE_MACROS,
        ),
        kit(),
        decoded.clone(),
    );
    let items = readers(
        kit(),
        files.clone(),
        crate::types::RustReaderInputs {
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
