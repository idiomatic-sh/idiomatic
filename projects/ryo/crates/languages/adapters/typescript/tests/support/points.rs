//! Instrumentation points integration checks: verifies every TypeScript point is entered and left
//! in LIFO pairs across TypeScript, embedded Vue/Svelte, project resolution, and declined walks.
use super::contract;
use super::contract::QuietKit;
use super::observe::Observe as _;
use super::tables_fake::Cell;
use super::tables_fake::CheckFile;
use super::tables_fake::ColumnSink;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::project_rows::types::Delivery;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::project::concepts::linked::interface::LinkedServicePort as _;

use ryo_language::CatalogServicePort as _;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::Relation::BindingRead;
use ryo_language::Relation::BindingUse;
use ryo_language::Relation::Defines;
use ryo_language::Relation::Resolves;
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
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// Expected TypeScript measurement point names.
const EXPECTED_POINTS: &[&str] = &[
    "typescript.walk.recognize",
    "typescript.walk.syntax",
    "typescript.walk.finished",
];

/// One instrumentation lifecycle event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Event {
    /// Entered a point.
    Enter(PointName),
    /// Left a point.
    Leave(PointName),
}

/// Thread-safe instrumentation recorder verifying LIFO balance and point coverage.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Recorded enter/leave sequence.
    events: Arc<Mutex<Vec<Event>>>,
}

impl PointLog {
    /// Returns a snapshot of all recorded events.
    fn snapshot(&self) -> Result<Vec<Event>, String> {
        self.events
            .lock()
            .map(|guard| guard.clone())
            .map_err(|err| format!("point log mutex poisoned: {err}"))
    }
}

impl Instruments for PointLog {
    type Start = PointName;

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure(point, operation)
    }

    fn enter(&self, point: PointName) -> Self::Start {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Enter(point));
        }
        point
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.events.lock() {
            guard.push(Event::Leave(start));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Asserts that `events` forms properly nested LIFO enter/leave pairs with zero dangling spans.
fn assert_all_points_paired(events: &[Event]) {
    let mut stack: Vec<PointName> = Vec::new();
    for event in events {
        match event {
            Event::Enter(point) => stack.push(*point),
            Event::Leave(point) => {
                let popped = stack.pop();
                assert_eq!(
                    popped,
                    Some(*point),
                    "instrumentation leave({point:?}) mismatched open stack top {popped:?}"
                );
            }
        }
    }
    assert!(
        stack.is_empty(),
        "unclosed instrumentation points left on stack: {stack:?}"
    );
}

/// Verifies that a declined/error walk path leaves zero unbalanced instrument spans.
fn check_declined_walk_balanced<R>(
    reader: &mut R,

    symbols: &mut Symbols,
    log: &PointLog,
) -> Result<(), String>
where
    R: NumberedReader,
{
    let before = syntax_reads(&log.snapshot()?);
    let bad_visit = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("unsupported.rs"),
            file: FileId::from(99_u32),
            source: ByteSlice::from(&b"fn main() {}\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let declined = reader.visit(bad_visit, symbols, &mut |_file, _syms| {});
    assert!(
        declined.is_err(),
        "non-TypeScript file must return Err from walk"
    );
    let after_error = log.snapshot()?;
    assert_all_points_paired(&after_error);
    assert_eq!(
        syntax_reads(&after_error),
        before,
        "declined path must not start the parser"
    );
    Ok(())
}

/// Count live parser visits, including visits triggered by relation fills.
fn syntax_reads(events: &[Event]) -> usize {
    let read = PointName::from(
        "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.read",
    );
    events
        .iter()
        .filter(|ev| matches!(ev, Event::Enter(point) if *point == read))
        .count()
}

/// A host dispatches its own extractor once, and ordinary TypeScript dispatches neither.
fn assert_embedded_blocks(events: &[Event]) {
    let blocks = events
        .iter()
        .filter_map(|event| match event {
            Event::Enter(point) if <&str>::from(*point).ends_with(".blocks") => {
                Some(<&str>::from(*point))
            }
            Event::Enter(_) | Event::Leave(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        blocks,
        [
            "ryo_typescript::outbound::embedded::adapters::vue::adapter::EmbeddedVueAdapter.blocks",
            "ryo_typescript::outbound::embedded::adapters::svelte::adapter::EmbeddedSvelteAdapter.blocks",
        ],
        "each embedded host must dispatch exactly once on the linked kit"
    );
}

/// Each file starts cold. The first consumer builds the shared index and later reads reuse it.
fn check_binding_index_lifetime() -> Result<(), String> {
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let point =
        PointName::from("ryo_typescript::domain::bindings::service::BindingsService.indexed");
    let source = include_bytes!("../fixtures/relations/binding_use/input.ts");
    for (file_id, order, counts) in [
        (0_u32, [Defines, Defines, Defines], [0, 0, 0]),
        (1, [BindingUse, Resolves, BindingRead], [1, 1, 1]),
        (2, [Resolves, BindingRead, BindingUse], [2, 2, 2]),
        (3, [BindingRead, BindingUse, Resolves], [3, 3, 3]),
    ] {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("bindings.ts"),
                file: FileId::from(file_id),
                source: ByteSlice::from(source.as_slice()),
                fields: FieldRequest::Wanted,
                fills: if order.iter().any(|&relation| {
                    linked.as_ref().walk.as_ref().fill_demand(relation) == FillDemand::Wanted
                }) {
                    FillDemand::Wanted
                } else {
                    FillDemand::Unwanted
                },
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut observed = Vec::new();
        super::tables_fake::check_file(
            &mut reader,
            visit,
            &mut symbols,
            IndexLifetime {
                order,
                counts,
                observed: &mut observed,
                log: &log,
            },
        )
        .map_err(|err| format!("binding walk failed: {err:?}"))?;
        assert_eq!(observed.len(), 6, "one complete walk for file {file_id}");
        for (relation, expected, snapshot) in observed {
            let events = snapshot?;
            for event in [Event::Enter(point), Event::Leave(point)] {
                assert_eq!(
                    events.iter().filter(|item| **item == event).count(),
                    expected,
                    "file {file_id}, {relation:?}, {event:?}"
                );
            }
        }
    }
    assert_all_points_paired(&log.snapshot()?);
    Ok(())
}

/// Runs the TypeScript instrumentation check across TypeScript, Vue, Svelte, project, and declined walks.
pub(super) fn run(_manifest_dir: &str) -> Result<(), String> {
    check_binding_index_lifetime()?;
    check_field_projections()?;
    check_writer_rounds()?;
    let log = PointLog::default();
    let linked = contract::provider(log.clone())
        .map_err(|err| format!("ryo_typescript::factory::new failed: {err}"))?;

    let mut reader = linked.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    // The project linker binary-searches the inventory. Keep notes in matching path order.
    let sources: [(&str, &[u8]); 4] = [
        ("src/App.vue", b"<template><p>hi</p></template>\n<script lang=\"ts\">\nexport const x: number = 1;\n</script>\n"),
        ("src/Card.svelte", include_bytes!("../fixtures/relations/embedded/input.svelte")),
        ("src/helper.ts", b"export function helper(): number { return 1; }\n"),
        ("src/index.ts", b"import { helper } from './helper';\nexport function run(): number { return helper(); }\n"),
    ];
    let mut notes = Vec::with_capacity(sources.len() + 1);
    notes.push(Bytes::default());
    for (idx, (path, bytes)) in sources.iter().enumerate() {
        let file_id = FileId::from(u32::try_from(idx + 1).unwrap_or(u32::MAX));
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
        let mut captured = Bytes::default();
        reader
            .visit(visit, &mut symbols, &mut |file, _syms| {
                captured = file.notes.clone();
            })
            .map_err(|err| format!("walk of {path} failed: {err:?}"))?;
        assert_eq!(
            syntax_reads(&log.snapshot()?),
            idx + 1,
            "one parser visit per file through {path}"
        );
        notes.push(captured);
    }

    let manifest_text = r#"{"name":"demo"}"#;
    let root = RootPath::from(String::new());
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let manifests = [ManifestFile {
        path: FilePath::from("package.json".to_owned()),
        text: ManifestText::from(manifest_text.to_owned()),
    }];
    let files = [
        FilePath::from("package.json".to_owned()),
        FilePath::from("src/App.vue".to_owned()),
        FilePath::from("src/Card.svelte".to_owned()),
        FilePath::from("src/helper.ts".to_owned()),
        FilePath::from("src/index.ts".to_owned()),
    ];
    let note_slices: Vec<ByteSlice<'_>> = notes.iter().map(ByteSlice::from).collect();
    let wanted = [
        Relation::SourceDependency,
        Relation::FilePackage,
        Relation::AnalyzedSource,
    ];
    let req = ProjectRequest {
        root: &root,
        repository: Repository::Disk,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        manifests: &manifests,
        files: &files,
        notes: &note_slices,
        wanted: &wanted,
    };
    check_link_demand(&req)?;
    let mut proj_symbols = Symbols::default();
    let mut rows = ProjectFileRows::default();
    let mut out = ryo_provider_fixtures::collect(QuietKit);
    let resolved = linked
        .as_ref()
        .project
        .as_ref()
        .project(&req, &mut proj_symbols, &mut rows)
        .map_err(|err| format!("project resolution failed: {err}"))?;
    let _delivered = Delivery::from((&mut rows, &mut out));
    assert!(
        resolved.refused.is_empty(),
        "demo package.json must not be refused: {:?}",
        resolved.refused
    );

    let events = log.snapshot()?;
    assert_all_points_paired(&events);
    assert_embedded_blocks(&events);
    assert_walk_points(&events);
    check_declined_walk_balanced(&mut reader, &mut symbols, &log)?;
    Ok(())
}

/// Check all three stages of the linked walk.
fn assert_walk_points(events: &[Event]) {
    for &name in EXPECTED_POINTS {
        let expected = PointName::from(name);
        assert!(
            events
                .iter()
                .any(|event| matches!(event, Event::Enter(point) if *point == expected)),
            "expected TypeScript point {expected:?} to be entered during walks"
        );
    }
}

/// Compare repeated ordered rows on a populated document and a file without matching syntax.
fn check_writer_rounds() -> Result<(), String> {
    check_flow_words()?;
    let writers = [
        (
            Relation::StaticImport,
            PointName::from(
                "ryo_typescript::domain::imports::service::ImportsService.static_import_rows",
            ),
        ),
        (
            Relation::CallArgument,
            PointName::from(
                "ryo_typescript::domain::call_argument_reader::service::CallArgumentReaderService.call_argument_rows",
            ),
        ),
        (
            Relation::Decorates,
            PointName::from(
                "ryo_typescript::domain::decorations::service::DecorationsService.decorates_rows",
            ),
        ),
        (
            Relation::Visibility,
            PointName::from(
                "ryo_typescript::domain::visibilities::service::VisibilitiesService.visibility_rows",
            ),
        ),
    ];
    let cases = [
        (
            "import { a,b } from 'pkg'; @one @two class C { public run() {} } f(a,b);",
            [2, 2, 2, 1],
        ),
        ("const x = 7;", [0, 0, 0, 0]),
    ];
    check_writer_batches(writers, cases)?;
    check_syntax_readers()?;
    check_pattern_readers()?;
    let declarations = [
        (
            Relation::Scope,
            PointName::from("ryo_typescript::domain::scopes::service::ScopeWriter.scope_rows"),
        ),
        (
            Relation::Function,
            PointName::from("ryo_typescript::domain::scopes::service::ScopeWriter.function_rows"),
        ),
        (
            Relation::Parameter,
            PointName::from(
                "ryo_typescript::domain::name_facts::service::NameWriter.parameter_rows",
            ),
        ),
        (
            Relation::Annotates,
            PointName::from(
                "ryo_typescript::domain::name_facts::service::NameWriter.annotates_rows",
            ),
        ),
        (
            Relation::Inherits,
            PointName::from(
                "ryo_typescript::domain::name_facts::service::NameWriter.inherits_rows",
            ),
        ),
    ];
    check_writer_batches(
        declarations,
        [
            (
                "class Child extends Base {} function f(a: string,b: number) {}",
                // Program, class, function, and the function body each open a scope.
                [4, 1, 2, 2, 1],
            ),
            ("", [1, 0, 0, 0, 0]),
        ],
    )
}

/// A carrier with one root and eight edges, then a file without patterns.
fn check_pattern_readers() -> Result<(), String> {
    let writers = [
        (
            Relation::PatternParse,
            PointName::from(
                "ryo_typescript::domain::patterns::service::PatternsService.pattern_parse_rows",
            ),
        ),
        (
            Relation::PatternSyntax,
            PointName::from(
                "ryo_typescript::domain::patterns::service::PatternsService.pattern_syntax_rows",
            ),
        ),
        (
            Relation::PatternChild,
            PointName::from(
                "ryo_typescript::domain::patterns::service::PatternsService.pattern_child_rows",
            ),
        ),
    ];
    check_writer_batches(
        writers,
        [
            ("const a = /a|[b-c]/;", [1, 9, 8]),
            ("const a = 7;", [0, 0, 0]),
        ],
    )
}

/// Exercise both contributing and empty files for the syntax-based projections.
fn check_syntax_readers() -> Result<(), String> {
    let readers = [
        (
            Relation::Directive,
            PointName::from(
                "ryo_typescript::domain::prologues::service::ProloguesService.directive_rows",
            ),
        ),
        (
            Resolves,
            PointName::from(
                "ryo_typescript::domain::resolutions::service::ResolutionsService.resolves_rows",
            ),
        ),
    ];
    check_writer_batches(
        readers,
        [
            (
                "'use client'; 'use strict'; interface A {} let value: A;",
                [2, 1],
            ),
            ("let value: Missing; 'not a directive';", [0, 0]),
        ],
    )?;
    let literals = [(
        Relation::NumericLiteral,
        PointName::from(
            "ryo_typescript::domain::syntax_reading::service::NumericWriter.numeric_literal_rows",
        ),
    )];
    check_writer_batches(
        literals,
        [("const a = [123,1.5,2n];", [3]), ("const a = '123';", [0])],
    )?;
    let errors = [(
        Relation::SyntaxError,
        PointName::from(
            "ryo_typescript::domain::file_view::service::DiagnosticWriter.syntax_error_rows",
        ),
    )];
    check_writer_batches(errors, [("const = ;", [1]), ("const a = 1;", [0])])?;
    let lines = [(
        Relation::SourceLocation,
        PointName::from("ryo_typescript::domain::model::service::LineIndexer.line_starts"),
    )];
    check_writer_batches(lines, [("foo.bar();\n", [13]), ("", [1])])?;
    let shapes = [(
        Relation::ExpressionShape,
        PointName::from(
            "ryo_typescript::domain::expression_shapes::service::ExpressionShapesService.expression_shape_rows",
        ),
    )];
    check_writer_batches(shapes, [("f(a.b); f((a.b));", [12]), ("", [0])])
}

/// Every read produces the same ordered rows in exactly one service operation.
fn check_writer_batches<const N: usize>(
    writers: [(Relation, PointName); N],
    cases: [(&str, [usize; N]); 2],
) -> Result<(), String> {
    for (source, expected) in cases {
        let log = PointLog::default();
        let linked =
            contract::provider(log.clone()).map_err(|err| format!("writer link: {err}"))?;
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("text.ts"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: if writers.iter().any(|&(relation, _)| {
                    linked.as_ref().walk.as_ref().fill_demand(relation) == FillDemand::Wanted
                }) {
                    FillDemand::Wanted
                } else {
                    FillDemand::Unwanted
                },
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        super::tables_fake::check_file(
            &mut linked.as_ref().walk.as_ref().open(),
            request,
            &mut Symbols::default(),
            WriterBatches {
                writers,
                expected,
                source,
            },
        )
        .map_err(|err| format!("writer walk failed: {err:?}"))?;
        let events = log.snapshot()?;
        assert_all_points_paired(&events);
        let actual: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Enter(name) if writers.iter().any(|(_, point)| point == name) => Some(*name),
                Event::Enter(_) | Event::Leave(_) => None,
            })
            .collect();
        let ordered: Vec<_> = writers
            .into_iter()
            .flat_map(|(_, point)| [point, point])
            .collect();
        assert_eq!(actual, ordered, "one writer per request for {source}");
    }
    Ok(())
}

/// Only source readers should trigger the import linker, after a single demand check.
fn check_link_demand(request: &ProjectRequest<'_>) -> Result<(), String> {
    let demand = PointName::from(
        "ryo_typescript::domain::manifests::service::ManifestsService.links_demand",
    );
    let link = PointName::from("ryo_typescript::domain::links::service::LinksService.linked");
    let mut batch = ProjectFileRows::default();
    for (relation, points) in [
        (Relation::FilePackage, &[demand][..]),
        (Relation::SourceDependency, &[demand, link][..]),
        (Relation::AnalyzedSource, &[demand, link][..]),
    ] {
        let log = PointLog::default();
        let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
        let req = ProjectRequest {
            wanted: &[relation],
            ..*request
        };
        let mut out = ryo_provider_fixtures::collect(QuietKit);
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
                let (Event::Enter(point) | Event::Leave(point)) = event;
                *point == demand || *point == link
            })
            .collect();
        let expected: Vec<_> = points
            .iter()
            .flat_map(|&point| [Event::Enter(point), Event::Leave(point)])
            .collect();
        assert_eq!(observed, expected, "project phases for {relation:?}");
    }
    Ok(())
}

/// Each numbered field scan runs only for the corresponding child inside a tree write.
fn check_field_projections() -> Result<(), String> {
    let log = PointLog::default();
    let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
    let mut reader = linked.as_ref().walk.as_ref().open();
    let write = PointName::from(
        "ryo_typescript::outbound::syntax::adapters::oxc_parser::passes::writer::SyntaxOxcWriterReader.classify",
    );
    let operator = PointName::from(
        "ryo_typescript::domain::field_placing::service::OperatorFinder.operator_of",
    );
    let parameter = PointName::from(
        "ryo_typescript::domain::field_holding::service::FieldHoldingService.type_parameter",
    );
    let invocation = PointName::from(
        "ryo_typescript::domain::numbered_fields::service::NumberedFieldsService.invocation",
    );
    for source in [
        "const x = 1;",
        "function f<T extends V = W>(x:T){ return !x || x; }",
        "new C<T>(x); f()",
    ] {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("fields.ts"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        reader
            .visit(request, &mut Symbols::default(), &mut |_, _| {})
            .map_err(|err| format!("field walk failed {err:?}"))?;
    }
    let events = log
        .snapshot()?
        .into_iter()
        .filter(|event| {
            let (Event::Enter(name) | Event::Leave(name)) = event;
            [write, operator, parameter, invocation].contains(name)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            Event::Enter(write),
            Event::Leave(write),
            Event::Enter(write),
            Event::Enter(parameter),
            Event::Leave(parameter),
            Event::Enter(parameter),
            Event::Leave(parameter),
            Event::Enter(parameter),
            Event::Leave(parameter),
            Event::Enter(operator),
            Event::Leave(operator),
            Event::Enter(operator),
            Event::Leave(operator),
            Event::Leave(write),
            Event::Enter(write),
            Event::Enter(invocation),
            Event::Leave(invocation),
            Event::Enter(invocation),
            Event::Leave(invocation),
            Event::Enter(invocation),
            Event::Leave(invocation),
            Event::Leave(write),
        ],
        "type parameters and operators belong to the second write, two callees and one argument to the third"
    );
    Ok(())
}

/// A single expression contributes one statement and one implicit error edge.
/// Each vocabulary call must belong to the matching worker's relation fill.
fn check_flow_words() -> Result<(), String> {
    let number = |value: i64| Cell::Number(Integer::from(value));
    let file = Cell::File("call.ts".to_owned());
    for (relation, item, word, row) in [
        (
            Relation::FlowStep,
            "ryo_typescript::domain::relations::collections::relations::flow_step::item::FlowStepItem.fill",
            "ryo_language::author::concepts::flow::service::FlowService.flow_step_word",
            [
                number(1),
                number(0),
                Cell::Name("statement".to_owned()),
                Cell::Node(1),
                file.clone(),
            ],
        ),
        (
            Relation::FlowEdge,
            "ryo_typescript::domain::relations::collections::relations::flow_edge::item::FlowEdgeItem.fill",
            "ryo_language::author::concepts::flow::service::FlowService.flow_edge_word",
            [
                number(1),
                number(0),
                Cell::Name("error-implicit".to_owned()),
                number(0),
                file,
            ],
        ),
    ] {
        let log = PointLog::default();
        let linked = contract::provider(log.clone()).map_err(|err| err.to_string())?;
        let reading = super::conformance::read_relation_file(
            &linked,
            relation,
            "call.ts",
            b"f();",
            &mut BTreeSet::new(),
        )?;
        assert_eq!(reading.rows, [row], "{relation:?}");
        let item = PointName::from(item);
        let word = PointName::from(word);
        let events: Vec<_> = log
            .snapshot()?
            .into_iter()
            .filter(|event| {
                let (Event::Enter(point) | Event::Leave(point)) = event;
                *point == item
                    || <&str>::from(*point).starts_with("ryo_language::author::concepts::flow::")
            })
            .collect();
        assert_eq!(
            events,
            [
                Event::Enter(item),
                Event::Enter(word),
                Event::Leave(word),
                Event::Leave(item)
            ],
            "{relation:?}"
        );
    }
    Ok(())
}

/// Inspect one accepted file and its selected relation readers.
struct IndexLifetime<'a> {
    /// Order in which to request the relations.
    order: [Relation; 3],
    /// Counters collected during this visit.
    counts: [usize; 3],
    /// Readings from the measured visits.
    observed: &'a mut Vec<Observation>,
    /// Ordered entry and exit events.
    log: &'a PointLog,
}
impl CheckFile for IndexLifetime<'_> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            order,
            counts,
            observed,
            log,
        } = self;
        for (relation, expected) in order.into_iter().zip(counts) {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut first = ColumnSink::default();
            let mut repeated = ColumnSink::default();
            for sink in [&mut first, &mut repeated] {
                let answer =
                    super::tables_fake::fill(facts, relation, &demand, file.fact_words, sink);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Asked),
                    "{relation:?}"
                );
                observed.push((relation, expected, log.snapshot()));
            }
            assert!(
                first.columns.first().is_some_and(|rows| !rows.is_empty()),
                "empty {relation:?}"
            );
            assert_eq!(first.columns, repeated.columns, "repeated {relation:?}");
        }
    }
}

/// Inspect one accepted file and its selected relation readers.
struct WriterBatches<'a, const N: usize> {
    /// Measurement point for each selected relation.
    writers: [(Relation, PointName); N],
    /// Expected call counts in writer order.
    expected: [usize; N],
    /// Unmodified input for this visit.
    source: &'a str,
}
impl<const N: usize> CheckFile for WriterBatches<'_, N> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            writers,
            expected,
            source,
        } = self;
        for ((relation, _), count) in writers.into_iter().zip(expected) {
            let demand = contract::all_columns(
                ryo_provider_fixtures::catalog(QuietKit)
                    .kinds(relation)
                    .len(),
            );
            let mut first = ColumnSink::default();
            let mut again = ColumnSink::default();
            for rows in [&mut first, &mut again] {
                let answer =
                    super::tables_fake::fill(facts, relation, &demand, file.fact_words, rows);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(FillExtent::Asked),
                    "{relation:?} on {source}"
                );
                assert_eq!(
                    rows.columns.first().map(Vec::len),
                    Some(count),
                    "{relation:?} on {source}"
                );
            }
            assert_eq!(
                first.columns, again.columns,
                "repeat {relation:?} on {source}"
            );
        }
    }
}

/// Per-relation expected index count and measured events.
type Observation = (Relation, usize, Result<Vec<Event>, String>);
