//! The contracts of the language over its own ports, for this provider's own unit tests.
use super::contract::{QuietKit, RelationProbe};
use crate::domain::catalogs::interface::CatalogsServicePort;
use crate::domain::field_holding::interface::FieldHoldingServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ReferenceFact, SemanticFacts, TypeScriptFile};
use crate::domain::links::types::Linked;
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::numbered_fields::interface::NumberedFieldsServicePort;
use crate::domain::packages::interface::ManifestPathsServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::syntax_reading::types::WordSink;
use crate::domain::tokens::types::Token;
use crate::inbound::use_cases::walk::readers::fills::interface::EmbeddedReadersServicePort;
use crate::types::ParserRoles;
use ryo_language::ByteSpan;

use ryo_language::Count;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::RowsServicePort;
use ryo_language::TextBytes;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;

use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::Recognition;

use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;

use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;

use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort as _;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use strum::EnumCount as _;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError> {
    let project_kit = QuietKit;
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(project_kit),
        context: ryo_language::author::concepts::project_context::factory::new(project_kit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: crate::lib_test::wiring::source(observer),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: FlowRoles {
                keys: ryo_language::author::concepts::keys::factory::new(observer),
                flow_source: crate::lib_test::wiring::source(observer),
                decoded: ryo_language::author::concepts::decoded::factory::new(observer),
                flow_words: ryo_language::author::concepts::flow::factory::new(observer),
                terms: ryo_provider_fixtures::terms(observer),
            },
        }
    });
    crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(QuietKit),
        ryo_provider_fixtures::catalog(QuietKit),
        ryo_provider_fixtures::description(QuietKit),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                crate::lib_test::wiring::table(QuietKit),
                QuietKit,
            ),
            trees,
            QuietKit,
        ),
    )
}

/// Link the production worker and dictionary with independently chosen instruments.
fn linked_with<I>(
    kit: I,
    storage: I,
) -> Result<LanguageConnection<impl NumberedServicePort, impl LinkedServicePort>, FixedNamesError>
where
    I: Instruments,
{
    let project_kit = kit.clone();
    let dependencies = move || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(project_kit.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(project_kit.clone()),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(storage.clone());
    let trees = ryo_provider_fixtures::trees(storage);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let selected =
        ryo_language::factory::new(kit.clone(), dependencies, move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: crate::lib_test::wiring::source(observer.clone()),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer.clone()),
            ),
            relations: FlowRoles {
                keys: ryo_language::author::concepts::keys::factory::new(observer.clone()),
                flow_source: crate::lib_test::wiring::source(observer.clone()),
                decoded: ryo_language::author::concepts::decoded::factory::new(observer.clone()),
                flow_words: ryo_language::author::concepts::flow::factory::new(observer.clone()),
                terms: ryo_provider_fixtures::terms(observer.clone()),
            },
        });
    crate::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit.clone()),
        ryo_provider_fixtures::catalog(kit.clone()),
        ryo_provider_fixtures::description(kit.clone()),
        &ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                crate::lib_test::wiring::table(kit.clone()),
                kit.clone(),
            ),
            trees,
            kit,
        ),
    )
}

/// Builds the concrete `WalkProviderServicePort` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    real_worker(QuietKit)
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    crate::factory::build_project(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    )
}

/// A caller that selects two files outside the native extension set.
struct SelectedFile;

impl LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if matches!(path.as_ref(), "selected.probe" | "selected.vue") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk() -> impl WalkProviderServicePort<Instruments = QuietKit> {
    let words = ryo_provider_fixtures::dictionaries(QuietKit);
    let trees = ryo_provider_fixtures::trees(QuietKit);
    let lookup = FileTrees::lookup(&trees);
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: crate::lib_test::wiring::source(QuietKit),
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    words.clone(),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: FlowRoles {
                    keys: ryo_language::author::concepts::keys::factory::new(QuietKit),
                    flow_source: crate::lib_test::wiring::source(QuietKit),
                    flow_words: ryo_language::author::concepts::flow::factory::new(QuietKit),
                    terms: ryo_provider_fixtures::terms(QuietKit),
                    decoded: ryo_language::author::concepts::decoded::factory::new(QuietKit),
                },
            },
            constructors: (
                crate::outbound::syntax::adapters::oxc_parser::factory::new,
                crate::outbound::syntax_tree::adapters::oxc_parser::factory::new,
                |_| SelectedFile,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                (
                    crate::outbound::embedded::adapters::vue::factory::new,
                    crate::outbound::embedded::adapters::svelte::factory::new,
                ),
                crate::outbound::notes::adapters::postcard::factory::new,
                crate::domain::file_view::factory::new,
                crate::domain::syntax_reading::factory::new,
                crate::domain::fields::factory::new,
                crate::domain::model::factory::new,
                crate::domain::field_placing::factory::new,
                crate::domain::field_holding::factory::new,
                crate::domain::numbered_fields::factory::new,
                crate::domain::fact_notes::factory::new,
                crate::domain::buffers::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(
    worker: I,
    storage: I,
) -> RelationProbe<impl NumberedServicePort, impl LinkedServicePort>
where
    I: Instruments,
{
    RelationProbe::new(linked_with(worker, storage).expect("link typescript"))
}

/// A minimal tree with source coordinates specified independently of the parser.
pub(crate) enum Element<'a> {
    /// Node with ordered children.
    Branch(Node, u32, u32, &'a [Self]),
    /// Terminal with a source interval.
    Leaf(Token, u32, u32),
    /// Terminal carrying its parser spelling.
    Decoded(Token, u32, u32, &'a str),
}

/// Tree and scratch backing a single service contract.
pub(crate) struct SyntaxSample<T> {
    source: &'static [u8],
    table: T,
    indexes: ReadIndexes,
}

impl<T: TreeRead> SyntaxSample<T> {
    /// Lend a file view with no optional semantic passes attached.
    pub(crate) fn file(&mut self) -> TypeScriptFile<'_> {
        TypeScriptFile {
            source: self.source.into(),
            table: self.table.as_ref(),
            model: &mut self.indexes,
            file: 0_u32.into(),
            patterns: None,
            semantics: None,
            flow: None,
        }
    }
}

/// Build the same numbered table as a walk, with an implicit program root.
pub(crate) fn sample(
    source: &'static [u8],
    elements: &[Element<'_>],
) -> SyntaxSample<impl TreeRead + use<>> {
    fn emit(writer: &mut impl TreeRead, element: &Element<'_>) {
        match element {
            Element::Branch(node, start, end, children) => {
                writer.enter_node(
                    syntax_types::kind_bits(Kind::Node(*node)),
                    0.into(),
                    (*start).into(),
                );
                for child in *children {
                    emit(writer, child);
                }
                writer.leave_node((*end).into());
            }
            Element::Decoded(token, start, end, text) => {
                writer.node_property(
                    crate::domain::syntax::constants::COOKED_VALUE,
                    (*text).into(),
                );
                writer.token(
                    syntax_types::kind_bits(Kind::Token(*token)),
                    0.into(),
                    (*start).into(),
                    (*end).into(),
                );
            }
            Element::Leaf(token, start, end) => writer.token(
                syntax_types::kind_bits(Kind::Token(*token)),
                0.into(),
                (*start).into(),
                (*end).into(),
            ),
        }
    }
    let mut table = ryo_provider_fixtures::trees(QuietKit).empty();
    let writer = TreeRead::writer(&mut table, Count::from(Node::COUNT + Token::COUNT));
    emit(
        writer,
        &Element::Branch(
            Node::Program,
            0,
            u32::try_from(source.len()).expect("fixture length"),
            elements,
        ),
    );
    let _tree = TreeRead::finished(writer).as_ref();
    SyntaxSample {
        source,
        table,
        indexes: ReadIndexes::default(),
    }
}

/// Populate a fresh dictionary in known order so the oracle can specify symbol numbers.
pub(crate) fn dictionary<I>(storage: I, spellings: &[&str]) -> Dictionary
where
    I: Instruments,
{
    let dictionaries = ryo_provider_fixtures::dictionaries(storage);
    let mut words = dictionaries.layer(&FrozenDictionary::default());
    for (index, text) in spellings.iter().enumerate() {
        let id = dictionaries.intern(&mut words, TextBytes::from(text.as_bytes()));
        assert_eq!(
            u32::from(id),
            u32::try_from(index).expect("fixture symbol index")
        );
    }
    words
}

/// Capture relation rows and incomplete answers in emission order.
#[derive(Debug, PartialEq)]
pub(crate) struct Written<Row> {
    /// The rows written, in order.
    pub(crate) rows: Vec<Row>,
    /// How many times the relation said its answer was partial.
    pub(crate) partial: usize,
    /// Exact cause, file scope when known, and missing-row classification, in emission order.
    pub(crate) reports: Vec<(Option<u32>, String, Missing)>,
}

impl<Row> RowsServicePort<Row> for Written<Row> {
    fn write(&mut self, row: Row) {
        self.rows.push(row);
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.reports.push((
            Some(u32::from(file)),
            <&str>::from(report).to_owned(),
            missing,
        ));
        self.partial += 1;
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.reports
            .push((None, <&str>::from(report).to_owned(), missing));
        self.partial += 1;
    }
}

/// An expected sequence of rows with no incomplete answers.
pub(crate) fn rows<R, const N: usize>(entries: [R; N]) -> Written<R> {
    Written {
        rows: entries.into(),
        partial: 0,
        reports: Vec::new(),
    }
}

/// Expected source span in bytes.
pub(crate) fn span(start: u32, end: u32) -> ByteSpan {
    ByteSpan {
        start: start.into(),
        end: end.into(),
    }
}

/// Bind the syntax, file and name readers once for a contract fixture.
pub(crate) fn names() -> (
    impl FileViewServicePort<Instruments = QuietKit>,
    impl SyntaxReadingServicePort<Instruments = QuietKit>,
    impl NameFactsServicePort<Instruments = QuietKit>,
) {
    let (views, syntax) = tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let names = crate::domain::name_facts::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        crate::domain::word_assembly::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
        ),
        ryo_provider_fixtures::terms(QuietKit),
    );
    (views, syntax, names)
}

/// Read a fixture's interned symbols using a separate scratch buffer.
pub(crate) fn sink<'a>(words: &'a mut Dictionary, buf: &'a mut WordBuffer) -> WordSink<'a> {
    WordSink { words, built: buf }
}

/// A declaration and its use with their semantic link.
pub(crate) fn linked_type() -> (SyntaxSample<impl TreeRead>, SemanticFacts) {
    let tree = sample(
        b"class X{}; type A = X",
        &[
            Element::Branch(
                Node::ClassDeclaration,
                0,
                9,
                &[Element::Branch(Node::Identifier, 6, 7, &[])],
            ),
            Element::Branch(
                Node::TSTypeAliasDeclaration,
                11,
                21,
                &[
                    Element::Branch(Node::Identifier, 16, 17, &[]),
                    Element::Branch(
                        Node::TSTypeReference,
                        20,
                        21,
                        &[Element::Branch(Node::Identifier, 20, 21, &[])],
                    ),
                ],
            ),
        ],
    );
    (
        tree,
        SemanticFacts {
            references: vec![ReferenceFact {
                at: 6_u32.into(),
                declaration: Some(6_u32.into()),
                flags: "type".into(),
            }],
            ..SemanticFacts::default()
        },
    )
}

/// Package rules shared by manifest readers and project fixtures.
pub(crate) fn packages() -> impl ManifestPathsServicePort + Clone {
    let manifests = crate::domain::manifests::factory::new(QuietKit);
    crate::domain::packages::factory::new(QuietKit, manifests)
}

/// Construct both embedded-host readers through production's worker assembly.
pub(crate) fn real_worker<I>(
    kit: I,
) -> impl WalkProviderServicePort<Instruments = I> + EmbeddedReadersServicePort
where
    I: Instruments,
{
    let dictionaries = ryo_provider_fixtures::dictionaries(kit.clone());
    let trees = ryo_provider_fixtures::trees(kit.clone());
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let dependencies = move |observer: I| TextRoles {
        dictionaries: words.clone(),
        lookup: lookup.clone(),
        cells: ryo_provider_fixtures::cells(observer.clone()),
        source: crate::lib_test::wiring::source(observer.clone()),
        diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
            observer.clone(),
            words.clone(),
            ryo_provider_fixtures::cells(observer.clone()),
        ),
        relations: FlowRoles {
            keys: ryo_language::author::concepts::keys::factory::new(observer.clone()),
            flow_source: crate::lib_test::wiring::source(observer.clone()),
            decoded: ryo_language::author::concepts::decoded::factory::new(observer.clone()),
            flow_words: ryo_language::author::concepts::flow::factory::new(observer.clone()),
            terms: ryo_provider_fixtures::terms(observer.clone()),
        },
    };
    crate::factory::build_walk(kit, dependencies).worker()
}
/// Bind a single file view for both opening the tree and reading it.
pub(crate) fn tree_readers<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    lookup: impl TreeLookup,
) -> (
    impl FileViewServicePort<Instruments = I>,
    impl SyntaxReadingServicePort<Instruments = I>,
)
where
    I: Instruments,
{
    let views = crate::domain::file_view::factory::new(
        instruments.clone(),
        dictionaries.clone(),
        ryo_language::author::concepts::diagnostics::factory::new(
            instruments.clone(),
            dictionaries.clone(),
            ryo_provider_fixtures::cells(instruments.clone()),
        ),
        ryo_provider_fixtures::cells(instruments.clone()),
    );
    let syntax = crate::domain::syntax_reading::factory::new(
        instruments.clone(),
        ryo_language::author::concepts::decoded::factory::new(instruments),
        dictionaries,
        lookup,
        views.clone(),
    );
    (views, syntax)
}

/// Bind child placement and holder classification once for the worker.
pub(crate) fn parser_fields<I>(
    instruments: I,
) -> ParserRoles<
    impl NumberedFieldsServicePort<Instruments = I>,
    impl FieldHoldingServicePort<Instruments = I>,
>
where
    I: Instruments,
{
    let placing = crate::domain::field_placing::factory::new(instruments.clone());
    let holding = crate::domain::field_holding::factory::new(instruments.clone(), placing.clone());
    ParserRoles {
        numbered: crate::domain::numbered_fields::factory::new(
            instruments,
            placing,
            holding.clone(),
        ),
        holding,
    }
}

/// Construct the normal catalog resolver for manifest adapter checks.
pub(crate) fn catalogs() -> impl CatalogsServicePort + Clone {
    crate::domain::catalogs::factory::new(
        QuietKit,
        packages(),
        crate::domain::requirements::factory::new(QuietKit, packages()),
    )
}
