//! Verifies that the instrumented provider enters and leaves
//! every Go point in strict LIFO pairs across
//! Go source walks, `go.mod` walks, and declined walks.

use super::contract;
use super::observe::Observe as _;
use super::observe::QuietKit;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;
use std::sync::{Arc, Mutex};
/// Expected Go measurement point names.
const EXPECTED_POINTS: &[&str] = &["go.walk.syntax", "go.walk.tree", "go.walk.finished"];

/// One recorded enter or leave event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Entered `point`.
    Enter(&'static str),
    /// Left `point` with recorded count total.
    Leave(&'static str, usize),
}

/// Thread-safe `Instruments` recorder capturing point enter/leave events.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared event log.
    events: Arc<Mutex<Vec<Event>>>,
    /// Classified element counts in walk order.
    classified: Arc<Mutex<Vec<u64>>>,
}

impl PointLog {
    /// Returns a snapshot of recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log poisoned: {err}"))
    }
}

impl Instruments for PointLog {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(name));
        }
        name
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if start == "go.walk.tree"
            && let [elements] = counts
            && <&str>::from(elements.name) == "elements"
            && let Ok(mut classified) = self.classified.lock()
        {
            classified.push(u64::from(elements.value));
        }
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start, counts.len()));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure(point, operation)
    }
}

/// Verifies strict LIFO nesting and that every Go point was entered and left in pairs.
fn assert_all_points_paired(events: &[Event]) {
    const PREFIX: &str = "language.source.prefix";
    const GRAMMAR: &str = "ryo_go::domain::grammar::service::GrammarAssembler.assemble";
    const DISCOVER: &str = "ryo_go::domain::tree_shapes::service::TreeShapesService.find_into";
    const ORDER: &str = "ryo_go::domain::pieces::service::PieceArranger.arrange";
    let passes: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(name) if matches!(*name, PREFIX | GRAMMAR | DISCOVER | ORDER) => {
                Some(*name)
            }
            Event::Enter(_) | Event::Leave(..) => None,
        })
        .collect();
    assert_eq!(
        passes,
        [
            PREFIX, GRAMMAR, DISCOVER, ORDER, PREFIX, GRAMMAR, DISCOVER, ORDER
        ],
        "one prefix read, grammar assembly, discovery and ordering per Go source, none for manifests or declined paths"
    );
    let mut stack: Vec<&'static str> = Vec::new();
    for event in events {
        match event {
            Event::Enter(name) => {
                if *name == "ryo_go::domain::roles::service::RoleClassifier.classify" {
                    assert_eq!(stack.last(), Some(&"go.walk.tree"), "time classification");
                    assert!(
                        !stack.contains(&"go.walk.syntax"),
                        "syntax already complete"
                    );
                }
                stack.push(name);
            }
            Event::Leave(name, _) => {
                let popped = stack.pop();
                assert_eq!(
                    popped,
                    Some(*name),
                    "LIFO point balance violated: left {name}, expected {popped:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrument points remained open: {stack:?}"
    );

    for &name in EXPECTED_POINTS {
        let enters = events
            .iter()
            .filter(|ev| matches!(ev, Event::Enter(recorded) if *recorded == name))
            .count();
        let leaves = events
            .iter()
            .filter(|ev| {
                matches!(ev, Event::Leave(recorded, count) if *recorded == name && *count < usize::MAX)
            })
            .count();
        assert!(
            enters > 0,
            "expected point {name} to be entered at least once"
        );
        assert_eq!(
            enters, leaves,
            "point {name} had {enters} enters vs {leaves} leaves"
        );
    }
}

/// Check ordinary and keyed requests against production writers.
fn check_file_demands() -> Result<(), String> {
    let batches = [
        (
            Relation::Defines,
            "ryo_go::domain::definitions::service::DefinitionsService.defines_rows",
            "ryo_go::domain::relations::collections::relations::defines::item::DefinesItem.fill",
        ),
        (
            Relation::Assigns,
            "ryo_go::domain::definitions::service::DefinitionsService.assigns_rows",
            "ryo_go::domain::relations::collections::relations::assigns::item::AssignsItem.fill",
        ),
        (
            Relation::Annotates,
            "ryo_go::domain::definitions::service::DefinitionsService.annotates_rows",
            "ryo_go::domain::relations::collections::relations::annotates::item::AnnotatesItem.fill",
        ),
    ];
    check_batches(
        b"package p\nvar first string = \"x\"\nvar second string = \"y\"\n",
        batches,
        [2, 2, 2],
    )?;
    let signatures = [
        (
            Relation::Function,
            "ryo_go::domain::signatures::service::SignatureWriter.function_rows",
            "ryo_go::domain::relations::collections::relations::function::item::FunctionItem.fill",
        ),
        (
            Relation::Parameter,
            "ryo_go::domain::signatures::service::SignatureWriter.parameter_rows",
            "ryo_go::domain::relations::collections::relations::parameter::item::ParameterItem.fill",
        ),
    ];
    check_batches(
        b"package p\nfunc f(x int){}\nfunc g(y string){}\n",
        signatures,
        [2, 2],
    )?;
    check_batches(b"package p\n", signatures, [0; 2])?;
    let go_names = [
        (
            Relation::StaticImport,
            "ryo_go::domain::go_names::service::NameWriter.static_import_rows",
            "ryo_go::domain::relations::collections::relations::static_import::item::StaticImportItem.fill",
        ),
        (
            Relation::StaticCall,
            "ryo_go::domain::go_names::service::NameWriter.static_call_rows",
            "ryo_go::domain::relations::collections::relations::static_call::item::StaticCallItem.fill",
        ),
        (
            Relation::CallArgument,
            "ryo_go::domain::go_names::service::NameWriter.call_argument_rows",
            "ryo_go::domain::relations::collections::relations::call_argument::item::CallArgumentItem.fill",
        ),
        (
            Relation::StringLiteral,
            "ryo_go::domain::go_names::service::NameWriter.string_literal_rows",
            "ryo_go::domain::relations::collections::relations::string_literal::item::StringLiteralItem.fill",
        ),
    ];
    check_batches(
        b"package p\nimport \"fmt\"\nfunc f(){ fmt.Println(\"hello\") }\n",
        go_names,
        [1, 1, 1, 2],
    )?;
    check_batches(b"package p\n", go_names, [0; 4])?;
    check_directives()?;
    check_statements()?;
    check_literals()?;
    check_locations()?;
    let lookups = [
        (
            Relation::Scope,
            "ryo_go::domain::scopes::service::ScopeWriter.scope_rows",
            "ryo_go::domain::relations::collections::relations::scope::item::ScopeItem.fill",
        ),
        (
            Relation::Reference,
            "ryo_go::domain::slots::service::SlotsService.reference_rows",
            "ryo_go::domain::relations::collections::relations::reference::item::ReferenceItem.fill",
        ),
        (
            Relation::Resolves,
            "ryo_go::domain::specs::service::ResolutionWriter.resolves_rows",
            "ryo_go::domain::relations::collections::relations::resolves::item::ResolvesItem.fill",
        ),
    ];
    check_batches(
        b"package p\ntype Local struct{}\nfunc f(x Local){ use(x) }\n",
        lookups,
        [2, 3, 1],
    )?;
    check_batches(b"package p\n", lookups, [1, 0, 0])?;
    Ok(())
}

/// One statement batch nested inside each whole assignment stream, even with only initializers.
fn check_statements() -> Result<(), String> {
    let statements = [(
        Relation::Assigns,
        "ryo_go::domain::assignments::service::StatementWriter.statement_rows",
        "ryo_go::domain::definitions::service::DefinitionsService.assigns_rows",
    )];
    check_batches(
        b"package p\nfunc f(){ a,b := 1, \"x\"; b = \"y\"; a += 3 }\n",
        statements,
        [2],
    )?;
    check_batches(b"package p\nvar a = \"x\"\n", statements, [1])
}

/// All 67 pinned syntax elements must be projected on full and keyed reads.
fn check_locations() -> Result<(), String> {
    let locations = [(
        Relation::SourceLocation,
        "ryo_go::domain::file_view::service::LocationWriter.source_location_rows",
        "ryo_go::domain::relations::collections::relations::source_location::item::SourceLocationItem.fill",
    )];
    check_batches(
        include_bytes!("../fixtures/relations/source_location/input.go"),
        locations,
        [67],
    )
}

/// Only directives in the header count, even for a full-key fallback.
fn check_directives() -> Result<(), String> {
    let directives = [(
        Relation::Directive,
        "ryo_go::domain::constraints::service::DirectiveWriter.directive_rows",
        "ryo_go::domain::relations::collections::relations::directive::item::DirectiveItem.fill",
    )];
    check_batches(
        b"//go:build linux\n// +build linux\n\npackage p\n",
        directives,
        [2],
    )?;
    check_batches(b"package p\n//go:build linux\n", directives, [0])
}

/// Key requests fall back to the same complete streamed batches as ordinary fills.
fn check_batches<const N: usize>(
    source: &[u8],
    batches: [(Relation, &'static str, &'static str); N],
    counts: [usize; N],
) -> Result<(), String> {
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("definitions.go"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };

    super::tables_fake::check_file(
        &mut linked.as_ref().walk.open(),
        request,
        &mut Symbols::default(),
        Batches { batches, counts },
    )
    .map_err(|err| format!("file batch walk failed: {err:?}"))?;
    let events = log.snapshot()?;
    for ((relation, point, item), count) in batches.into_iter().zip(counts) {
        assert_batch_boundaries(&events, point, item);
        if count > 0 {
            assert_lookup_boundaries(&events, relation, point);
        }
    }
    Ok(())
}

/// An observer that opts into fine-grained lookups sees them within both writer calls.
fn assert_lookup_boundaries(events: &[Event], relation: Relation, writer: &str) {
    let lookups = [
        (
            Relation::Scope,
            "ryo_go::domain::scope_lookup::service::ScopeLookupService.scope_owner",
        ),
        (
            Relation::Function,
            "ryo_go::domain::signature_lookup::service::SignatureLookupService.signature",
        ),
        (
            Relation::Resolves,
            "ryo_go::domain::spec_lookup::service::SpecLookupService.holder",
        ),
        (
            Relation::Reference,
            "ryo_go::domain::fields::service::FieldsService.field_type",
        ),
        (
            Relation::StringLiteral,
            "ryo_go::domain::string_token::service::StringTokenService.string_token",
        ),
    ];
    let Some((_, leaf)) = lookups
        .into_iter()
        .find(|(observed, _)| *observed == relation)
    else {
        return;
    };
    let mut stack = Vec::new();
    let mut calls = 0_usize;
    for event in events {
        match *event {
            Event::Enter(point) => {
                if point == writer {
                    calls = 0;
                }
                if point == leaf && stack.contains(&writer) {
                    calls += 1;
                }
                stack.push(point);
            }
            Event::Leave(point, _) => {
                assert_eq!(stack.pop(), Some(point), "lookup stack in {writer}");
                if point == writer {
                    assert!(calls > 0, "missing {leaf} under {writer}");
                }
            }
        }
    }
    assert!(stack.is_empty(), "unclosed clock in {writer}");
}

/// Both the ordinary request and keyed fallback execute one complete writer.
fn assert_batch_boundaries(events: &[Event], point: &'static str, item: &'static str) {
    let seen: Vec<_> = events
        .iter()
        .filter(|event| {
            let (Event::Enter(name) | Event::Leave(name, _)) = event;
            *name == point || *name == item
        })
        .cloned()
        .collect();
    let boundary = [
        Event::Enter(item),
        Event::Enter(point),
        Event::Leave(point, 0),
        Event::Leave(item, 0),
    ];
    assert_eq!(
        seen,
        [boundary.clone(), boundary].concat(),
        "one nested batch per demand for {point}"
    );
}

/// Runs the Go instrumentation check across `.go`, `go.mod`, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    check_file_demands()?;
    check_shape_productions()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_go::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let sources: [(&str, &[u8]); 3] = [
        (
            "go.mod",
            b"module example.com/demo\n\nrequire example.com/lib v1.0.0\n",
        ),
        ("helper/helper.go", b"package helper\n\nfunc Run() {}\n"),
        (
            "main.go",
            b"package main\n\nimport \"example.com/demo/helper\"\n\nfunc main() { helper.Run() }\n",
        ),
    ];
    let mut notes = Vec::new();
    let mut expected = Vec::new();
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(*path),
                file: file_id,
                source: ByteSlice::from(*bytes),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(visit, &mut symbols, &mut |file, _syms| {
                notes.push(file.notes.clone());
                expected.push(
                    u64::try_from(usize::from(FileSummary::from(file.tree).elements))
                        .unwrap_or(u64::MAX),
                );
            })
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
    }

    assert_eq!(
        *log.classified.lock().map_err(|err| err.to_string())?,
        expected,
        "each walk reports the number of classified elements"
    );
    check_link_demand(&sources, &notes)?;
    let events = log.snapshot()?;
    assert_all_points_paired(&events);

    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.py"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"def f(): pass\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, &mut symbols, &mut |_file, _syms| {});
    assert!(declined.is_err(), "non-Go file must return Err from walk");
    let after_error = log.snapshot()?;
    assert_all_points_paired(&after_error);
    Ok(())
}

/// Package-only projections must skip source linking, including per-file note decoding.
fn check_link_demand(sources: &[(&str, &[u8]); 3], notes: &[Bytes]) -> Result<(), String> {
    const DEMAND: &str = "ryo_go::domain::manifests::service::ManifestsService.links_demand";
    const LINK: &str = "ryo_go::domain::links::service::LinkResolver.linked";
    let paths: Vec<_> = sources
        .iter()
        .map(|(path, _)| FilePath::from((*path).to_owned()))
        .collect();
    let manifest = ManifestFile {
        path: FilePath::from(sources[0].0.to_owned()),
        text: ManifestText::from(
            std::str::from_utf8(sources[0].1)
                .map_err(|err| err.to_string())?
                .to_owned(),
        ),
    };
    let slices: Vec<_> = notes.iter().map(ByteSlice::from).collect();
    let mut batch = ProjectFileRows::default();
    for (relation, points) in [
        (Relation::FilePackage, &[DEMAND][..]),
        (Relation::SourceDependency, &[DEMAND, LINK][..]),
        (Relation::AnalyzedSource, &[DEMAND, LINK][..]),
    ] {
        let log = PointLog::default();
        let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
        let req = ProjectRequest {
            wanted: &[relation],
            manifests: std::slice::from_ref(&manifest),
            files: &paths,
            notes: &slices,
            root: &RootPath::from(String::new()),
            repository: Repository::Disk,
            given_inventory: &GivenProjectInventory::default(),
            search_scope: &ProjectSearchScope::default(),
            observed_entries: &ObservedEntries::default(),
        };
        let mut out = super::tables_fake::collect();
        let resolved = linked
            .as_ref()
            .project
            .as_ref()
            .project(&req, &mut Symbols::default(), &mut batch)
            .map_err(|err| format!("select {relation:?}: {err}"))?;
        let _delivered = Delivery::from((&mut batch, &mut out));
        assert!(
            resolved.refused.is_empty(),
            "unexpected project refusal for {relation:?}"
        );
        assert!(
            out.rows()
                .get(&relation)
                .is_some_and(|rows| !rows.is_empty()),
            "missing {relation:?} rows"
        );
        let observed: Vec<_> = log
            .snapshot()?
            .into_iter()
            .filter(|event| {
                let (Event::Enter(point) | Event::Leave(point, _)) = event;
                matches!(*point, DEMAND | LINK)
            })
            .collect();
        let expected: Vec<_> = points
            .iter()
            .flat_map(|&point| [Event::Enter(point), Event::Leave(point, 0)])
            .collect();
        assert_eq!(observed, expected, "project phases for {relation:?}");
    }
    Ok(())
}

/// Literal decoding is one nested stream, including for files with only numeric literals.
fn check_literals() -> Result<(), String> {
    let literals = [(
        Relation::StringLiteral,
        "ryo_go::domain::literals::service::StringDecoder.decode_strings",
        "ryo_go::domain::go_names::service::NameWriter.string_literal_rows",
    )];
    check_batches(
        include_bytes!("../fixtures/relations/string_literal/input.go"),
        literals,
        [6],
    )?;
    check_batches(b"package p\nvar n=3\n", literals, [0])
}

/// Discovery and field classification visit only their own matching constructs.
fn check_shape_productions() -> Result<(), String> {
    const PASS: &str = "ryo_go::domain::tree_shapes::service::TreeShapesService.find_into";
    const CLASSIFY: &str = "ryo_go::domain::roles::service::RoleClassifier.classify";
    const PART: &str = "ryo_go::domain::siblings::service::DeclarationReader.name_or_type";
    const FUNCTION: &str = "ryo_go::domain::declarations::service::DeclarationsService.function";
    const INTERFACE: &str = "ryo_go::domain::expressions::service::ExpressionsService.interface";
    const SWITCH: &str = "ryo_go::domain::statements::service::StatementsService.type_switch";
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    let mut worker = linked.as_ref().walk.as_ref().open();
    let sources = [
        &b"package p\nvar x, /* second */ y int = 3, 4\n"[..],
        &b"package p\ntype I interface{ M() }\nfunc (r T) F(x any){switch t:=x.(type){case int: _=t}}\nfunc G(){}\n"[..]
    ];
    for source in sources {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("shapes.go"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        worker
            .visit(request, &mut Symbols::default(), &mut |_, _| {})
            .map_err(|err| format!("shape walk failed {err:?}"))?;
    }
    let events = log
        .snapshot()?
        .into_iter()
        .filter(|event| {
            let (Event::Enter(name) | Event::Leave(name, _)) = event;
            matches!(
                *name,
                PASS | FUNCTION | INTERFACE | SWITCH | CLASSIFY | PART
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            Event::Enter(PASS),
            Event::Leave(PASS, 0),
            Event::Enter(CLASSIFY),
            Event::Enter(PART),
            Event::Leave(PART, 0),
            Event::Enter(PART),
            Event::Leave(PART, 0),
            Event::Enter(PART),
            Event::Leave(PART, 0),
            Event::Leave(CLASSIFY, 0),
            Event::Enter(PASS),
            Event::Enter(INTERFACE),
            Event::Leave(INTERFACE, 0),
            Event::Enter(FUNCTION),
            Event::Leave(FUNCTION, 0),
            Event::Enter(SWITCH),
            Event::Leave(SWITCH, 0),
            Event::Enter(FUNCTION),
            Event::Leave(FUNCTION, 0),
            Event::Leave(PASS, 0),
            Event::Enter(CLASSIFY),
            Event::Leave(CLASSIFY, 0),
        ],
        "two names and a type before the initializers, then only the matching syntax constructs"
    );
    Ok(())
}

/// Inputs and observations for a single batches visit.
struct Batches<const N: usize> {
    /// Relation and expected instrumentation names.
    batches: [(Relation, &'static str, &'static str); N],
    /// Expected counts per operation.
    counts: [usize; N],
}
impl<const N: usize> CheckFile for Batches<N> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self { batches, counts } = self;

        for ((relation, ..), count) in batches.into_iter().zip(counts) {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut ordinary = ColumnSink::default();
            let answer =
                super::tables_fake::fill(facts, relation, &demand, file.fact_words, &mut ordinary);
            assert_eq!(
                answer,
                FactAnswer::Answered(FillExtent::Asked),
                "ordinary {relation:?}"
            );
            assert_eq!(
                ordinary.columns.first().map(Vec::len),
                Some(count),
                "all sites for {relation:?}"
            );
            // A module key must still return every row for these whole-only readers.
            let key = Demand::Key {
                column: ColumnNumber::from(0_u32),
                key: CellWord::from(0_u64),
            };
            let mut keyed = ColumnSink::default();
            let fallback =
                super::tables_fake::fill(facts, relation, &key, file.fact_words, &mut keyed);
            assert_eq!(
                fallback,
                FactAnswer::Answered(FillExtent::Whole),
                "keyed fallback for {relation:?}"
            );
            assert_eq!(
                ordinary.columns, keyed.columns,
                "keyed rows differ for {relation:?}"
            );
        }
    }
}
