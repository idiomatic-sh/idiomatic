//! Unit tests for the `implementations` domain service.

use super::interface::{Implementations as _, Index as _};
use crate::domain::rust_syntax::interface::RustSyntax as _;

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;

use crate::domain::syntax::types::Kind;
use crate::outbound::syntax::fixtures::script::table_of;
use crate::outbound::syntax::fixtures::trees::tree_of;
use ryo_language::{
    ByteSlice, ElementReads as _, ElementReadsService, FileId, SymbolTable as _,
    SymbolTableService, SymbolText, Tree,
};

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
fn subject(scenario: Input) -> Value {
    let syntax = crate::fixtures::contracts::reader();
    match scenario {
        Scenario::Unique | Scenario::Duplicate => {
            let piece = if matches!(scenario, Scenario::Unique) {
                crate::scripted_tree!(SourceFile { Struct { Name {Ident("S")} } })
            } else {
                crate::scripted_tree!(SourceFile { Struct { Name {Ident("S")} }, Enum { Name {Ident("S")} } })
            };
            let (elements, mut symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let Some(at) = ElementReadsService
                .positions(&elements)
                .find(|at| syntax.kind(&tree, *at) == Kind::Node(Node::Struct))
            else {
                return "missing struct";
            };
            let Some(name) = ElementReadsService
                .positions(&elements)
                .find(|pos| syntax.kind(&tree, *pos) == Kind::Node(Node::Name))
                .and_then(|pos| syntax.name_text(&tree, pos))
            else {
                return "missing name";
            };
            let log = IndexLog::default();
            let reader = crate::rust_implementations(
                crate::rust_reader(ElementReadsService, log.clone()),
                log.clone(),
            );
            let first = reader.declared_once(&tree, &mut symbols, name);
            let next = reader.declared_once(&tree, &mut symbols, name);
            let expected_notes = if matches!(scenario, Scenario::Unique) {
                1
            } else {
                2
            };
            if log.notes.load(std::sync::atomic::Ordering::Relaxed) != expected_notes {
                "unexpected note assignments"
            } else if log.builds.load(std::sync::atomic::Ordering::Relaxed) != 1 {
                "unexpected index builds"
            } else if first != next {
                "changed"
            } else if first == Some(at) {
                "single"
            } else if first.is_none() {
                "ambiguous"
            } else {
                "wrong position"
            }
        }
        Scenario::TraitImplHeader => {
            let piece = tree_of("impl A for B {}")
                .or_else(|| tree_of("impl S {}"))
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
            let (elements, mut symbols, text) = table_of(&piece);
            let tree = Tree {
                elements: &elements,
                source: ByteSlice::from(text.as_bytes()),
                file: FileId::from(0_u32),
            };
            let found = ElementReadsService
                .positions(&elements)
                .find(|at| syntax.kind(&tree, *at) == Kind::Node(Node::Impl))
                .and_then(|at| {
                    crate::rust_implementations(
                        crate::fixtures::contracts::reader(),
                        crate::fixtures::contract::QuietKit,
                    )
                    .implemented(&tree, &mut symbols, at)
                })
                .is_some_and(|header| {
                    matches!(
                        SymbolTableService.text_of(&symbols, tree.source, header.name),
                        SymbolText::Text(name) if !<&str>::from(name).is_empty()
                    )
                });
            if found { "nonempty" } else { "empty" }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Observe the one index build and its assignment for each declaration.
#[derive(Clone, Debug, Default)]
struct IndexLog {
    /// Completed index builds.
    builds: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Completed note assignments.
    notes: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl ryo_language::Instruments for IndexLog {
    type Start = ryo_language::PointName;
    fn enter(&self, point: Self::Start) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, counts: &[ryo_language::MeasurementCount]) {
        assert_eq!(counts.len(), 0);
        let counter = if <&str>::from(start)
            == "ryo_language::author::concepts::notes::service::NoteAssignmentService.set_note"
        {
            assert_eq!(
                self.builds.load(std::sync::atomic::Ordering::Relaxed),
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
        let _previous = counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn outcome(&self, _point: Self::Start, _outcome: ryo_language::OutcomeName) {}
}
