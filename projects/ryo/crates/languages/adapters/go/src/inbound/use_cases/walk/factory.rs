//! Bind the worker to the ports selected at the provider edge.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{GoScratch, WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::roles::interface::RolesServicePort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<
    S,
    L,
    Y,
    R,
    N,
    Decoder,
    Tokens,
    Fields,
    Scopes,
    Signatures,
    Specs,
    Siblings,
    K,
    B,
    Grammar,
    Pieces,
    Declarations,
    Expressions,
    Statements,
    Shapes,
    M,
    F,
    Items,
    ParserFactory,
    LanguageFactory,
    SyntaxFactory,
    FillsFactory,
    CodecFactory,
    TokensFactory,
    FieldsFactory,
    ScopesFactory,
    SignaturesFactory,
    SpecsFactory,
    SiblingsFactory,
    ClassifierFactory,
    ViewsFactory,
    GrammarFactory,
    PiecesFactory,
    DeclarationsFactory,
    ExpressionsFactory,
    StatementsFactory,
    ShapesFactory,
    ModfileFactory,
    LiteralFactory,
    FactsFactory,
    ReadersFactory,
    I,
    Source,
    Cells,
    Lookup,
    Words,
    Terms,
    Diagnostics,
    Constructors,
>(
    instruments: I,
    parts: ryo_language::WalkParts<
        ryo_language::TextRoles<Words, Lookup, Cells, Source, Diagnostics, Terms>,
        Constructors,
    >,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = GoScratch<S::Scratch>>
where
    Constructors: Into<(
        ParserFactory,
        LanguageFactory,
        SyntaxFactory,
        FillsFactory,
        CodecFactory,
        TokensFactory,
        FieldsFactory,
        ScopesFactory,
        SignaturesFactory,
        SpecsFactory,
        SiblingsFactory,
        ClassifierFactory,
        ViewsFactory,
        GrammarFactory,
        PiecesFactory,
        DeclarationsFactory,
        ExpressionsFactory,
        StatementsFactory,
        ShapesFactory,
        ModfileFactory,
        LiteralFactory,
        FactsFactory,
        ReadersFactory,
    )>,
    ParserFactory: FnOnce(I, Source, Grammar, Shapes, Pieces) -> S,
    LanguageFactory: FnOnce(I) -> L,
    SyntaxFactory: FnOnce(I, Cells, Lookup, K, fn(&K) -> ryo_language::FieldNames) -> Y,
    FillsFactory: FnOnce(I, Items) -> R,
    CodecFactory: FnOnce(I) -> N,
    TokensFactory: FnOnce(I) -> Tokens,
    FieldsFactory: FnOnce(I) -> Fields,
    ScopesFactory: FnOnce(I) -> Scopes,
    SignaturesFactory: FnOnce(I) -> Signatures,
    SpecsFactory: FnOnce(I) -> Specs,
    SiblingsFactory: FnOnce(I) -> Siblings,
    ClassifierFactory: FnOnce(I, Siblings) -> K,
    ViewsFactory: FnOnce(
        I,
        Y,
        fn(&Y, ryo_language::FileId, ryo_language::Position) -> ryo_language::NodeId,
    ) -> B,
    GrammarFactory: FnOnce(I) -> Grammar,
    PiecesFactory: FnOnce(I, Grammar) -> Pieces,
    DeclarationsFactory: FnOnce(I, Grammar, Pieces) -> Declarations,
    ExpressionsFactory: FnOnce(I, Grammar, Pieces, Declarations) -> Expressions,
    StatementsFactory: FnOnce(I, Grammar, Pieces) -> Statements,
    ShapesFactory: FnOnce(I, Grammar, Pieces, Declarations, Expressions, Statements) -> Shapes,
    ModfileFactory: FnOnce(I) -> M,
    LiteralFactory: FnOnce(I) -> Decoder,
    Decoder: Clone,
    FactsFactory: FnOnce(Tokens, Decoder, I) -> F,
    ReadersFactory: FnOnce(
        (I, I),
        Words,
        crate::types::GoStringReaders<'_, Tokens, Decoder>,
        Terms,
        B,
        DeclarationReaders<Fields, Scopes, Signatures, Specs>,
        Diagnostics,
    ) -> Items,
    Grammar: Clone,
    Pieces: Clone,
    Declarations: Clone,
    M: crate::domain::modfile::interface::ModfileServicePort + Send + Sync + 'static,
    Y: ryo_language::walk::interface::SyntaxServicePort + Clone + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch: ryo_language::WalkScratch>,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    K: RolesServicePort + Clone + Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    let (
        parser,
        language,
        syntax,
        fills,
        codec,
        tokens,
        field_reader,
        scopes,
        signatures,
        specs,
        siblings,
        classifier,
        views,
        grammar,
        pieces,
        declarations,
        expressions,
        statements,
        shapes,
        modfile,
        literals,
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
    let kit = || instruments.clone();
    let traversal = DeclarationReaders {
        fields: field_reader(kit()),
        scopes: scopes(kit()),
        signatures: signatures(kit()),
        specs: specs(kit()),
    };
    let fields = classifier(kit(), siblings(kit()));
    let vocabulary = syntax(kit(), cells, lookup, fields.clone(), K::vocabulary);
    let views = views(kit(), vocabulary.clone(), Y::node);
    let tokens = tokens(kit());
    let literals = literals(kit());
    let items = readers(
        (kit(), kit()),
        dictionaries,
        crate::types::GoStringReaders {
            tokens: &tokens,
            literals: literals.clone(),
        },
        relations,
        views.clone(),
        traversal,
        diagnostics,
    );
    let grammar = grammar(kit());
    let pieces = pieces(kit(), grammar.clone());
    let declarations = declarations(kit(), grammar.clone(), pieces.clone());
    let expressions = expressions(kit(), grammar.clone(), pieces.clone(), declarations.clone());
    let statements = statements(kit(), grammar.clone(), pieces.clone());
    let shapes = shapes(
        kit(),
        grammar.clone(),
        pieces.clone(),
        declarations,
        expressions,
        statements,
    );
    WalkProviderService::new(WalkPorts {
        fields,
        language: language(kit()),
        modfile: modfile(kit()),
        vocabulary,
        views,
        syntax: parser(kit(), source, grammar, shapes, pieces),
        fills: fills(kit(), items),
        notes: WalkNotes {
            facts: facts(tokens, literals, kit()),
            codec: codec(kit()),
        },
        instruments,
    })
}
