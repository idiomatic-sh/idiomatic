//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::links::types::Linked;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::WalkFactoryServicePort as _;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{FileId, Missing, ReportText, Rows};

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked() -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError> {
    linked_with(QuietKit, QuietKit)
}

/// Link the production worker and dictionary with independently chosen instruments.
fn linked_with<I>(
    worker: I,
    storage: I,
) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>
where
    I: ryo_language::Instruments,
{
    let dictionaries = ryo_language::testing::dictionaries::factory::new(storage.clone());
    let trees = ryo_language::testing::trees::factory::new(storage);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project_kit = worker.clone();
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: worker.clone(),
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project_kit.clone()).files(),
            context: ryo_language::factory::new(project_kit.clone()).context(),
        },
        worker: move |observer: I| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer.clone()),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::FlowRoles {
                keys: ryo_language::KeysService,
                flow_source: ryo_language::LosslessTreesService,
            },
        },
    })
    .registration();

    crate::factory::new(
        worker,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )
}

/// Builds the concrete `WalkProviderServicePort` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    real_worker(QuietKit)
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// A caller that selects two files outside the native extension set.
struct SelectedFile;

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if matches!(path.as_ref(), "selected.probe" | "selected.vue") {
            ryo_language::Recognition::Reads
        } else {
            ryo_language::Recognition::Declines
        }
    }
}

/// Keep the production walk's parser, file views and instruments while replacing recognition.
pub(crate) fn selected_walk()
-> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = QuietKit> {
    let words = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let trees = ryo_language::testing::trees::factory::new(QuietKit);
    let lookup = ryo_language::FileTrees::lookup(&trees);
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: words.clone(),
                lookup: lookup.clone(),
                cells: ryo_language::CellsService,
                source: ryo_language::SourceTextService::owned(QuietKit),
                diagnostics: ryo_language::DiagnosticRowsService::new(QuietKit, words.clone()),
                relations: ryo_language::FlowRoles {
                    keys: ryo_language::KeysService,
                    flow_source: ryo_language::LosslessTreesService,
                },
            },
            constructors: (
                crate::outbound::syntax::adapters::oxc_parser::factory::new,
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
                crate::factory::build_readers,
            ),
        },
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(worker: I, storage: I) -> super::contract::RelationProbe
where
    I: ryo_language::Instruments,
{
    super::contract::RelationProbe::new(linked_with(worker, storage).expect("link typescript"))
}

/// A minimal tree with source coordinates specified independently of the parser.
pub(crate) enum Element<'a> {
    /// Node with ordered children.
    Branch(crate::domain::nodes::types::Node, u32, u32, &'a [Self]),
    /// Terminal with a source interval.
    Leaf(crate::domain::tokens::types::Token, u32, u32),
}

/// Tree and scratch backing a single service contract.
pub(crate) struct SyntaxSample<T> {
    source: &'static [u8],
    table: T,
    indexes: crate::domain::model::types::ReadIndexes,
    /// The parser's decoded spellings, indexed by token ordinal.
    pub(crate) decoded: crate::domain::file_view::types::TokenSpellings,
}

impl<T: ryo_language::TreeRead> SyntaxSample<T> {
    /// Lend a file view with no optional semantic passes attached.
    pub(crate) fn file(&mut self) -> crate::domain::file_view::types::TypeScriptFile<'_> {
        crate::domain::file_view::types::TypeScriptFile {
            source: self.source.into(),
            table: self.table.as_ref(),
            model: &mut self.indexes,
            decoded: &self.decoded,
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
) -> SyntaxSample<impl ryo_language::TreeRead + use<>> {
    use crate::domain::{
        nodes::types::Node,
        syntax::types::{Kind, kind_bits},
        tokens::types::Token,
    };
    use ryo_language::FileTrees as _;
    use strum::EnumCount as _;
    fn emit(writer: &mut impl ryo_language::TreeRead, element: &Element<'_>) {
        match element {
            Element::Branch(node, start, end, children) => {
                writer.enter_node(kind_bits(Kind::Node(*node)), 0.into(), (*start).into());
                for child in *children {
                    emit(writer, child);
                }
                writer.leave_node((*end).into());
            }
            Element::Leaf(token, start, end) => writer.token(
                kind_bits(Kind::Token(*token)),
                0.into(),
                (*start).into(),
                (*end).into(),
            ),
        }
    }
    let mut table = ryo_language::testing::trees::factory::new(QuietKit).empty();
    let writer = ryo_language::TreeRead::writer(
        &mut table,
        ryo_language::Count::from(Node::COUNT + Token::COUNT),
    );
    emit(
        writer,
        &Element::Branch(
            Node::Program,
            0,
            u32::try_from(source.len()).expect("fixture length"),
            elements,
        ),
    );
    let _tree = ryo_language::TreeRead::finished(writer).as_ref();
    SyntaxSample {
        source,
        table,
        indexes: crate::domain::model::types::ReadIndexes::default(),
        decoded: crate::domain::file_view::types::TokenSpellings::default(),
    }
}

/// Populate a fresh dictionary in known order so the oracle can specify symbol numbers.
pub(crate) fn dictionary<I>(storage: I, spellings: &[&str]) -> ryo_language::Dictionary
where
    I: ryo_language::Instruments,
{
    use ryo_language::{Dictionaries as _, FrozenDictionary, TextBytes};
    let dictionaries = ryo_language::testing::dictionaries::factory::new(storage);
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

impl<Row> Rows<Row> for Written<Row> {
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
pub(crate) fn span(start: u32, end: u32) -> ryo_language::ByteSpan {
    ryo_language::ByteSpan {
        start: start.into(),
        end: end.into(),
    }
}

/// Bind the syntax, file and name readers once for a contract fixture.
pub(crate) fn names() -> (
    impl crate::domain::file_view::interface::FileViewServicePort<Instruments = QuietKit>,
    impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = QuietKit>,
    impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = QuietKit>,
) {
    let (views, syntax) = tree_readers(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
            .clone(),
    );
    let names = crate::domain::name_facts::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        crate::domain::word_assembly::factory::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
    );
    (views, syntax, names)
}

/// Read a fixture's interned symbols using a separate scratch buffer.
pub(crate) fn sink<'a>(
    words: &'a mut ryo_language::Dictionary,
    buf: &'a mut crate::domain::model::types::WordBuffer,
) -> crate::domain::syntax_reading::types::WordSink<'a> {
    crate::domain::syntax_reading::types::WordSink { words, built: buf }
}

/// A declaration and its use with their semantic link.
pub(crate) fn linked_type() -> (
    SyntaxSample<impl ryo_language::TreeRead>,
    crate::domain::file_view::types::SemanticFacts,
) {
    use crate::domain::{
        file_view::types::{ReferenceFact, SemanticFacts},
        nodes::types::Node,
    };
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
pub(crate) fn packages() -> impl crate::domain::packages::interface::ManifestPathsServicePort + Clone
{
    let manifests = crate::domain::manifests::factory::new(QuietKit);
    crate::domain::packages::factory::new(QuietKit, manifests)
}

/// Construct both embedded-host readers through production's worker assembly.
pub(crate) fn real_worker<I>(
    kit: I,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>
+ crate::inbound::use_cases::walk::use_case::EmbeddedReadersServicePort
where
    I: ryo_language::Instruments,
{
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit.clone());
    let trees = ryo_language::testing::trees::factory::new(kit.clone());
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project_kit = kit.clone();
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit.clone(),
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project_kit.clone()).files(),
            context: ryo_language::factory::new(project_kit.clone()).context(),
        },
        worker: move |observer: I| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer.clone()),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::FlowRoles {
                keys: ryo_language::KeysService,
                flow_source: ryo_language::LosslessTreesService,
            },
        },
    })
    .registration();

    crate::factory::build_walk(kit, dependencies).worker()
}
/// Bind a single file view for both opening the tree and reading it.
pub(crate) fn tree_readers<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
) -> (
    impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort<Instruments = I>,
)
where
    I: ryo_language::Instruments,
{
    let views = crate::domain::file_view::factory::new(
        instruments.clone(),
        dictionaries.clone(),
        ryo_language::DiagnosticRowsService::new(instruments.clone(), dictionaries.clone()),
    );
    let syntax = crate::domain::syntax_reading::factory::new(
        instruments,
        dictionaries,
        lookup,
        views.clone(),
    );
    (views, syntax)
}

/// Bind child placement and holder classification once for the worker.
pub(crate) fn numbered_fields<I>(
    instruments: I,
) -> impl crate::domain::numbered_fields::interface::NumberedFieldsServicePort<Instruments = I>
where
    I: ryo_language::Instruments,
{
    let placing = crate::domain::field_placing::factory::new(instruments.clone());
    let holding = crate::domain::field_holding::factory::new(instruments.clone(), placing.clone());
    crate::domain::numbered_fields::factory::new(instruments, placing, holding)
}
