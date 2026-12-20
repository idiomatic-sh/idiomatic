//! Bind the worker to the ports selected at the provider edge.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkNotes, WalkPorts, WalkProviderService};
use crate::domain::buffers::interface::BuffersServicePort;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::language::constants::{POINT_PARSER_RESET, POINT_WORKER_RESET};
use crate::domain::modfile::interface::ModfileServicePort;
use crate::domain::roles::interface::RolesServicePort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::types::GoStringReaders;
use crate::types::ReaderKits;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as WalkScratch;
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
    BindBuffers,
    ReadersFactory,
    I,
    Source,
    Cells,
    Lookup,
    Words,
    Terms,
    Diagnostics,
    Constructors,
    Q,
>(
    instruments: I,
    parts: WalkParts<TextRoles<Words, Lookup, Cells, Source, Diagnostics, Terms>, Constructors>,
) -> impl WalkProviderServicePort<Instruments = I>
where
    Q: BuffersServicePort,
    BindBuffers: Fn(I, PointName) -> Q,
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
        BindBuffers,
        ReadersFactory,
    )>,
    ParserFactory: FnOnce(I, Q, Source, Grammar, Shapes, Pieces, K) -> S,
    LanguageFactory: FnOnce(I) -> L,
    SyntaxFactory: FnOnce(I, Cells, Lookup, K, fn(&K) -> FieldNames) -> Y,
    FillsFactory: FnOnce(I, Items) -> R,
    CodecFactory: FnOnce(I) -> N,
    TokensFactory: FnOnce(I) -> Tokens,
    FieldsFactory: FnOnce(I) -> Fields,
    Cells: Clone,
    ScopesFactory: FnOnce(I, Cells) -> Scopes,
    SignaturesFactory: FnOnce(I) -> Signatures,
    SpecsFactory: FnOnce(I, Cells) -> Specs,
    SiblingsFactory: FnOnce(I) -> Siblings,
    ClassifierFactory: FnOnce(I, Siblings) -> K,
    ViewsFactory: FnOnce(I, Y, fn(&Y, FileId, Position) -> NodeId) -> B,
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
        ReaderKits<I, I>,
        Words,
        GoStringReaders<'_, Tokens, Decoder>,
        Terms,
        B,
        DeclarationReaders<Fields, Scopes, Signatures, Specs>,
        Diagnostics,
    ) -> Items,
    Grammar: Clone,
    Pieces: Clone,
    Declarations: Clone,
    M: ModfileServicePort + Send + Sync + 'static,
    Y: SyntaxServicePort + Clone + Send + Sync + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxReadServicePort<I, Scratch: WalkScratch>,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<I> + Clone + Send + Sync + 'static,
    K: RolesServicePort + Clone + Send + Sync + 'static,
    F: FactNotesServicePort,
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
        buffers,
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
    let kit = || instruments.clone();
    let traversal = DeclarationReaders {
        fields: field_reader(kit()),
        scopes: scopes(kit(), cells.clone()),
        signatures: signatures(kit()),
        specs: specs(kit(), cells.clone()),
    };
    let fields = classifier(kit(), siblings(kit()));
    let vocabulary = syntax(kit(), cells, lookup, fields.clone(), K::vocabulary);
    let views = views(kit(), vocabulary.clone(), Y::node);
    let tokens = tokens(kit());
    let literals = literals(kit());
    let items = readers(
        ReaderKits {
            worker: kit(),
            projection: kit(),
        },
        dictionaries,
        GoStringReaders {
            tokens: &tokens,
            literals: literals.clone(),
        },
        relations,
        views,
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
        fields: fields.clone(),
        language: language(kit()),
        modfile: modfile(kit()),
        vocabulary,

        scratch: buffers(kit(), PointName::from(POINT_WORKER_RESET)),
        syntax: parser(
            kit(),
            buffers(kit(), PointName::from(POINT_PARSER_RESET)),
            source,
            grammar,
            shapes,
            pieces,
            fields,
        ),
        fills: fills(kit(), items),
        notes: WalkNotes {
            facts: facts(tokens, literals, kit()),
            codec: codec(kit()),
        },
        instruments,
    })
}
