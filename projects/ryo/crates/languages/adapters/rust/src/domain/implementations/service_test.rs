//! Unit tests for the `implementations` domain service.
use super::interface::ImplementationsServicePort;
use super::types::{ImplHeader, UniqueDeclaration};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;
use crate::fixtures::contract::QuietKit;

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::{script, trees};
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::types::ByteSlice;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scenarios exercising `ImplementationsService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Extracts the header name of a trait `impl`.
    TraitImplHeader,
    /// A local struct name is indexed once and reused for subsequent lookups.
    Unique,
    /// Two declarations make the target ambiguous.
    Duplicate,
}

/// Case table for `implementations`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_impl_header_name"),
        word: Word::Succeeds,
        input: || Scenario::TraitImplHeader,
        expect: Expect::Value("nonempty"),
    },
    Case {
        name: CaseName("one_struct_resolves_repeatedly"),
        word: Word::Succeeds,
        input: || Scenario::Unique,
        expect: Expect::Value("single"),
    },
    Case {
        name: CaseName("duplicate_local_names_have_no_target"),
        word: Word::Succeeds,
        input: || Scenario::Duplicate,
        expect: Expect::Value("ambiguous"),
    },
];

/// Runs one `implementations` test scenario.
fn subject(service: &impl ImplementationsServicePort, scenario: Input) -> Value {
    match scenario {
        Scenario::Unique | Scenario::Duplicate => {
            let piece = if matches!(scenario, Scenario::Unique) {
                crate::scripted_tree!(SourceFile { Struct { Name {Ident("S")} } })
            } else {
                crate::scripted_tree!(SourceFile { Struct { Name {Ident("S")} }, Enum { Name {Ident("S")} } })
            };
            let (elements, mut symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let Some(at) = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|at| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
                        == Kind::Node(Node::Struct)
                })
            else {
                return "missing struct";
            };
            let Some(name) = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|pos| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *pos)
                        == Kind::Node(Node::Name)
                })
                .and_then(|pos| {
                    Option::from(
                        crate::fixtures::contracts::navigation(QuietKit).name_text(&tree, pos),
                    )
                })
            else {
                return "missing name";
            };
            let log = IndexLog::default();
            let reader = crate::fixtures::contracts::implementations(log.clone());
            let first = reader.declared_once(&tree, &mut symbols, name);
            let next = reader.declared_once(&tree, &mut symbols, name);
            let expected_notes = if matches!(scenario, Scenario::Unique) {
                1
            } else {
                2
            };
            if log.notes.load(Ordering::Relaxed) != expected_notes {
                "unexpected note assignments"
            } else if log.builds.load(Ordering::Relaxed) != 1 {
                "unexpected index builds"
            } else if first != next {
                "changed"
            } else if first == UniqueDeclaration::Unique(at) {
                "single"
            } else if first == UniqueDeclaration::Absent {
                "ambiguous"
            } else {
                "wrong position"
            }
        }
        Scenario::TraitImplHeader => {
            let piece = trees::tree_of("impl A for B {}")
                .or_else(|| trees::tree_of("impl S {}"))
                .unwrap_or_else(|| {
                    crate::scripted_tree!(SourceFile {
                        Impl {
                            ImplKw("impl"),
                            Whitespace(" "),
                            PathType { Path { PathSegment { NameRef { Ident("S") } } } },
                            Whitespace(" "),
                            AssocItemList { LCurly("{"), RCurly("}") }
                        }
                    })
                });
            let (elements, mut symbols, text) = script::table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ryo_language::author::concepts::element_reads::factory::new(QuietKit)
                .positions(&elements)
                .find(|at| {
                    crate::fixtures::contracts::navigation(QuietKit).kind(&tree, *at)
                        == Kind::Node(Node::Impl)
                })
                .is_some_and(|at| match service.implemented(&tree, &mut symbols, at) {
                    ImplHeader::Found(header) => matches!(
                        crate::lib_test::wiring::table(QuietKit)
                            .text_of(&symbols, tree.source, header.name),
                        SymbolText::Text(name) if !<&str>::from(name).is_empty()
                    ),
                    ImplHeader::Absent => false,
                });
            if found { "nonempty" } else { "empty" }
        }
    }
}

#[test]
fn succeeds() {
    let service = crate::fixtures::contracts::implementations(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}
fn check(service: &impl ImplementationsServicePort) {
    assert_eq!(subject(service, Scenario::TraitImplHeader), "nonempty");
}

/// Observe the one index build and its assignment for each declaration.
#[derive(Clone, Debug, Default)]
struct IndexLog {
    /// Completed index builds.
    builds: Arc<AtomicUsize>,
    /// Completed note assignments.
    notes: Arc<AtomicUsize>,
}

impl Instruments for IndexLog {
    type Start = PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        assert_eq!(counts.len(), 0);
        let counter = if <&str>::from(start)
            == "ryo_language::author::concepts::notes::service::NotesService.set_note"
        {
            assert_eq!(
                self.builds.load(Ordering::Relaxed),
                0,
                "all writes belong to the first build"
            );
            &self.notes
        } else {
            assert_eq!(
                <&str>::from(start),
                "ryo_rust::domain::implementations::service::ImplementationNames.index"
            );
            &self.builds
        };
        let _previous = counter.fetch_add(1, Ordering::Relaxed);
    }
    fn outcome(&self, _point: Self::Start, _outcome: OutcomeName) {}
}
