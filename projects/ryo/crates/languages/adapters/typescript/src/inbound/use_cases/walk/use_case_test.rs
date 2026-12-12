//! Unit tests for the `walk` use case over fake ports and lazy-pass isolation over a counting spy.

use super::fixtures::fake_walk;
use super::use_case::{EmbeddedReaders, TypeScriptScratch, WalkPorts};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{
    FlowFacts, PatternFacts, SemanticFacts, TokenSpellings, TypeScriptWalk,
};
use crate::domain::syntax::types::{Dialect, Stretch};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::outbound::notes::fixtures::fake::NotesFake;
use crate::outbound::syntax::factory::oxc_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use crate::outbound::syntax::types::{SyntaxSource, WalkBuffers};
use ryo_language::walk::interface::WalkUseCase as _;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, ColumnNumber, ColumnSet, Count, Demand, FactAnswer,
    FactSource, FieldRequest, FileFacts, FileId, FileTree, FileTreeWriter, FileVisit,
    FrozenDictionary, LanguageNaming, NoteRequest, ProjectUse, Recognition, Relation, SourcePath,
    SourceWords, WalkError, WalkRequest, layer, writer,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::EnumCount as _;

/// Case inputs exercised against the `walk` use case.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Checks `recognizes` on `path`.
    Recognizes(&'static str),
    /// Checks `uses_project` returns `ProjectUse::Ignores`.
    UsesProject,
    /// Attempts to walk an unowned path, expecting `WalkError::Unsupported`.
    WalkDeclined(&'static str),
    /// Walks TypeScript source through `CountingSyntax` and fills the given relations.
    LazyProbe(&'static str, &'static [Relation]),
}

/// Case outcome on success.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Recognition verdict returned by `recognizes` / `uses_project`.
    Recognized(Recognition),
    /// Invocation counts `(reads, semantics, flows, patterns)` and whether all filled relations were non-empty.
    LazyCounts {
        /// Count of syntax-only `read()` calls.
        reads: usize,
        /// Count of lazy `read_semantics()` calls.
        semantics: usize,
        /// Count of lazy `read_flow()` calls.
        flows: usize,
        /// Count of lazy `read_patterns()` calls.
        patterns: usize,
        /// Whether every requested relation returned at least one row.
        all_non_empty: bool,
    },
}

/// Sample source containing bindings, control flow, and a regex literal.
const LAZY_SAMPLE: &str =
    "type T = number;\nfunction f(x: T) { if (x > 0) return /a+/g.test('a'); return x; }\n";
/// Sample source containing a regex literal and a `new RegExp(...)` constructor call.
const LAZY_CONSTRUCTOR_SAMPLE: &str =
    "function f(x: number) { if (x > 0) return /abc/g.test('a'); return new RegExp('b', 'i'); }\n";
/// Sample source containing a standalone `new RegExp(...)` call.
const REGEXP_CALL_SAMPLE: &str = "const re = new RegExp('foo', 'g');\n";

/// Case input.
type Input = Given;
/// Case outcome on success.
type Value = Outcome;
/// Case error on refusal.
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("typescript_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/index.ts"),
        expect: Expect::Value(Outcome::Recognized(Recognition::Reads)),
    },
    Case {
        name: CaseName("tsx_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/App.tsx"),
        expect: Expect::Value(Outcome::Recognized(Recognition::Reads)),
    },
    Case {
        name: CaseName("javascript_extension_is_recognized"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/legacy.js"),
        expect: Expect::Value(Outcome::Recognized(Recognition::Reads)),
    },
    Case {
        name: CaseName("unowned_extension_is_declined"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/main.rs"),
        expect: Expect::Value(Outcome::Recognized(Recognition::Declines)),
    },
    Case {
        name: CaseName("typescript_walk_ignores_project"),
        word: Word::Succeeds,
        input: || Given::UsesProject,
        expect: Expect::Value(Outcome::Recognized(Recognition::Reads)),
    },
    Case {
        name: CaseName("walk_without_fills_skips_semantics_cfg_and_patterns"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_CONSTRUCTOR_SAMPLE, &[]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flows: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("binding_fills_run_semantics_once_without_cfg_or_patterns"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::BindingRead,
                    Relation::BindingUse,
                    Relation::Resolves,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 1,
            flows: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_fills_run_cfg_once_without_semantics_or_patterns"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::FlowBlock,
                    Relation::FlowEdge,
                    Relation::FlowMember,
                    Relation::FlowStep,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flows: 1,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("regex_literal_pattern_fills_skip_semantics_and_cfg"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::PatternSyntax,
                    Relation::PatternChild,
                    Relation::PatternParse,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flows: 0,
            patterns: 1,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("regexp_constructor_triggers_semantics_once_without_cfg"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(REGEXP_CALL_SAMPLE, &[Relation::PatternParse]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 1,
            flows: 0,
            patterns: 1,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_then_resolves_piggybacks_semantics_in_one_pass"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_SAMPLE, &[Relation::FlowBlock, Relation::Resolves]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flows: 1,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("walking_unowned_extension_is_refused"),
        word: Word::Refuses,
        input: || Given::WalkDeclined("src/main.rs"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// No-op visitor for refusal and zero-fill checks.
struct DiscardVisit;

impl FileVisit for DiscardVisit {
    fn visit<F>(&mut self, _facts: FileFacts<'_, F>)
    where
        F: FactSource,
    {
    }
}

/// Runs one `walk` use-case row.
fn subject(given: Input) -> Result<Value, Failure> {
    let walk = fake_walk();
    match given {
        Given::Recognizes(path) => Ok(Outcome::Recognized(
            walk.recognizes(SourcePath::from(path), LanguageNaming::Detected),
        )),
        Given::UsesProject => {
            assert_eq!(walk.uses_project(), ProjectUse::Ignores);
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::WalkDeclined(path) => {
            let mut tree = FileTree::default();
            let mut tree_writer = writer(&mut tree, Count::from(1_usize));
            let mut scratch = TypeScriptScratch::default();
            let request = WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"fn main() {}".as_slice()),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Unwanted,
            };
            walk.walk(request, &mut tree_writer, &mut scratch, &mut DiscardVisit)?;
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::LazyProbe(source, relations) => probe_lazy_walk(source, relations),
    }
}

/// Empty embedded-script reader used with `CountingSyntax`.
struct NoEmbedded;

impl EmbeddedReaders for NoEmbedded {
    fn claims(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn stretches<'a>(
        &self,
        _path: SourcePath<'_>,
        _source: ByteSlice<'a>,
    ) -> Option<Vec<Stretch<'a>>> {
        None
    }
}

/// Counting spy wrapping `SyntaxOxcParserAdapter` to assert exact lazy invocation counts.
#[derive(Default)]
struct CountingSyntax<S> {
    /// Underlying real syntax adapter.
    inner: S,
    /// Count of syntax-only `read()` calls.
    reads: AtomicUsize,
    /// Count of lazy `read_semantics()` calls.
    semantics: AtomicUsize,
    /// Count of lazy `read_flow()` calls.
    flows: AtomicUsize,
    /// Count of lazy `read_patterns()` calls.
    patterns: AtomicUsize,
}

impl<S> SyntaxPort for CountingSyntax<S>
where
    S: SyntaxPort,
{
    type Scratch = S::Scratch;

    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_>,
        buffers: &mut WalkBuffers,
        scratch: &mut Self::Scratch,
    ) -> Result<(), WalkError> {
        let _prev = self.reads.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.read(text, dialect, builder, buffers, scratch)
    }

    fn read_semantics(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree,
        scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    ) {
        let _prev = self.semantics.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.read_semantics(text, dialect, tree, scratch, out);
    }

    fn read_flow(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        tree: &FileTree,
        scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        let _prev = self.flows.fetch_add(1_usize, Ordering::Relaxed);
        self.inner
            .read_flow(text, dialect, tree, scratch, out, semantics_out);
    }

    fn read_patterns(
        &self,
        text: SyntaxSource<'_>,
        tree: &FileTree,
        decoded: &TokenSpellings,
        semantics: Option<&SemanticFacts>,
        out: &mut PatternFacts,
    ) {
        let _prev = self.patterns.fetch_add(1_usize, Ordering::Relaxed);
        self.inner
            .read_patterns(text, tree, decoded, semantics, out);
    }

    fn source_words(&self) -> SourceWords {
        self.inner.source_words()
    }
}

/// Builds a `Demand::Columns` requesting every column of `relation`.
fn all_columns(relation: Relation) -> Demand {
    let width = CatalogService.kinds(relation).len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Visitor filling a slice of relations and returning the row count of each.
struct FillListVisit<'a> {
    /// Relations to fill in order.
    relations: &'a [Relation],
    /// Row counts recorded for each relation.
    counts: Vec<usize>,
}

impl FileVisit for FillListVisit<'_> {
    fn visit<F>(&mut self, file: FileFacts<'_, F>)
    where
        F: FactSource,
    {
        let frozen = FrozenDictionary::default();
        let mut words = layer(&frozen);
        for &rel in self.relations {
            let mut sink = ColumnSink::default();
            let demand = all_columns(rel);
            let answer = file.facts.fill(rel, &demand, &mut words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "expected Answered for {rel:?}, got {answer:?}"
            );
            self.counts
                .push(sink.columns.first().map_or(0_usize, Vec::len));
        }
    }
}

/// Runs `walk()` on `source` with `CountingSyntax`, fills `relations`, and returns pass counts.
fn probe_lazy_walk(source: &str, relations: &[Relation]) -> Result<Outcome, WalkError> {
    let syntax = CountingSyntax {
        inner: oxc_parser(),
        reads: AtomicUsize::new(0_usize),
        semantics: AtomicUsize::new(0_usize),
        flows: AtomicUsize::new(0_usize),
        patterns: AtomicUsize::new(0_usize),
    };
    let walk = TypeScriptWalk {
        ports: WalkPorts {
            syntax,
            embedded: NoEmbedded,
            notes: NotesFake,
            instruments: QuietKit,
        },
    };
    let mut tree = FileTree::default();
    let kind_count = Count::from(
        crate::domain::nodes::types::Node::COUNT
            + crate::domain::tokens::types::Token::COUNT
            + crate::domain::extras::types::Extra::COUNT
            + crate::domain::syntax::types::PatternNode::COUNT,
    );
    let mut tree_writer = writer(&mut tree, kind_count);
    let mut scratch = TypeScriptScratch::default();
    let mut visit = FillListVisit {
        relations,
        counts: Vec::new(),
    };
    walk.walk(
        WalkRequest {
            path: SourcePath::from("lazy.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Wanted,
        },
        &mut tree_writer,
        &mut scratch,
        &mut visit,
    )?;
    Ok(Outcome::LazyCounts {
        reads: walk.ports.syntax.reads.load(Ordering::Relaxed),
        semantics: walk.ports.syntax.semantics.load(Ordering::Relaxed),
        flows: walk.ports.syntax.flows.load(Ordering::Relaxed),
        patterns: walk.ports.syntax.patterns.load(Ordering::Relaxed),
        all_non_empty: visit.counts.iter().all(|&rows| rows > 0_usize),
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
