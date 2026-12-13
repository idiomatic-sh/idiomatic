//! Unit tests for the `walk` use case over fake ports and lazy-pass isolation over a counting spy.

use super::fixtures::{TokenChildrenOnly, fake_walk};
use super::use_case::{EmbeddedReaders, TypeScriptScratch, WalkPorts};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::OpenFile;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{
    FlowFacts, OpenedTree, PatternFacts, SemanticFacts, TokenSpellings, TypeScriptWalk,
};
use crate::domain::syntax::types::{Dialect, Stretch};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesOutboundPort as _;
use crate::outbound::syntax::composition::build_oxc_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource, WalkBuffers};
use ryo_language::Connected as _;
use ryo_language::FileSources as _;
use ryo_language::walk::interface::WalkUseCase as _;
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, ColumnNumber, ColumnSet, Count, Demand, FactAnswer,
    FactSource, FieldRequest, FileFacts, FileId, FileTree, FileTreeWriter, FileVisit,
    FrozenDictionary, LanguageNaming, NoteRequest, ProjectUse, Recognition, Relation, SourcePath,
    SourceWords, WalkError, WalkRequest, writer,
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
    /// Compare parameters and import notes with and without child nodes in the name reader.
    SelectedNames,
    /// Swap the syntax reader while keeping the same name reader.
    SelectedSyntax,
    /// Verifies every declared `SourceWords` column's emitted identifiers appear in TypeScript's token words.
    SourceWordsDeclaredColumns,
}

/// Case outcome on success.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Recognition verdict returned by `recognizes` / `uses_project`.
    Recognized(Recognition),
    /// Invocation counts `(reads, semantics, flow_graphs, flow_nodes, patterns)` and whether all filled relations were non-empty.
    LazyCounts {
        /// Count of syntax-only `read()` calls.
        reads: usize,
        /// Count of lazy `read_semantics()` calls (`with_cfg(false)`).
        semantics: usize,
        /// Count of lazy `FlowScope::GraphOnly` `read_flow()` calls.
        flow_graphs: usize,
        /// Count of lazy `FlowScope::NodesOnly` or `FlowScope::Full` `read_flow()` calls.
        flow_nodes: usize,
        /// Count of lazy `read_patterns()` calls.
        patterns: usize,
        /// Whether every requested relation returned at least one row.
        all_non_empty: bool,
    },
    /// Parameter row counts with normal and token-only child traversal.
    ParameterCounts(usize, usize),
    /// Directive counts before and after filtering AST children.
    DirectiveCounts(usize, usize),
    /// Every declared `SourceWords` column's emitted identifiers matched raw token words.
    SourceWordsVerified,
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
        name: CaseName("directive_rows_follow_the_registered_syntax_reader"),
        word: Word::Succeeds,
        input: || Given::SelectedSyntax,
        expect: Expect::Value(Outcome::DirectiveCounts(1, 0)),
    },
    Case {
        name: CaseName("parameter_rows_follow_the_registered_name_reader"),
        word: Word::Succeeds,
        input: || Given::SelectedNames,
        expect: Expect::Value(Outcome::ParameterCounts(1, 0)),
    },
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
            flow_graphs: 0,
            flow_nodes: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("binding_fills_run_lightweight_semantics_without_cfg"),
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
            flow_graphs: 0,
            flow_nodes: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_graph_fills_skip_second_arena_and_node_mapping"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_SAMPLE, &[Relation::FlowBlock, Relation::FlowEdge]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flow_graphs: 1,
            flow_nodes: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_member_first_fills_all_flow_relations_in_one_pass"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::FlowMember,
                    Relation::FlowStep,
                    Relation::FlowBlock,
                    Relation::FlowEdge,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flow_graphs: 0,
            flow_nodes: 1,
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
            flow_graphs: 0,
            flow_nodes: 0,
            patterns: 1,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("regexp_constructor_triggers_semantics_only_without_cfg"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(REGEXP_CALL_SAMPLE, &[Relation::PatternParse]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 1,
            flow_graphs: 0,
            flow_nodes: 0,
            patterns: 1,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_graph_then_resolves_piggybacks_semantics_without_second_arena"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_SAMPLE, &[Relation::FlowBlock, Relation::Resolves]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flow_graphs: 1,
            flow_nodes: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("resolves_then_flow_block_keeps_semantics_and_flow_graph_decoupled"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_SAMPLE, &[Relation::Resolves, Relation::FlowBlock]),
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 1,
            flow_graphs: 1,
            flow_nodes: 0,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName(
            "semantics_then_flow_graph_then_flow_nodes_and_repeat_fills_stay_idempotent",
        ),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::BindingUse,
                    Relation::FlowBlock,
                    Relation::FlowStep,
                    Relation::FlowMember,
                    Relation::FlowEdge,
                    Relation::BindingUse,
                    Relation::FlowBlock,
                    Relation::FlowMember,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 1,
            flow_graphs: 1,
            flow_nodes: 1,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_nodes_first_piggybacks_graph_and_semantics_in_one_pass"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::FlowMember,
                    Relation::FlowBlock,
                    Relation::Resolves,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flow_graphs: 0,
            flow_nodes: 1,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("flow_graph_then_flow_nodes_then_semantics_uses_piggybacked_semantics"),
        word: Word::Succeeds,
        input: || {
            Given::LazyProbe(
                LAZY_SAMPLE,
                &[
                    Relation::FlowBlock,
                    Relation::FlowStep,
                    Relation::BindingUse,
                ],
            )
        },
        expect: Expect::Value(Outcome::LazyCounts {
            reads: 1,
            semantics: 0,
            flow_graphs: 1,
            flow_nodes: 1,
            patterns: 0,
            all_non_empty: true,
        }),
    },
    Case {
        name: CaseName("source_words_declared_columns_present_in_token_words"),
        word: Word::Succeeds,
        input: || Given::SourceWordsDeclaredColumns,
        expect: Expect::Value(Outcome::SourceWordsVerified),
    },
    Case {
        name: CaseName("walking_unowned_extension_is_refused"),
        word: Word::Refuses,
        input: || Given::WalkDeclined("src/main.rs"),
        expect: Expect::Error(WalkError::Unsupported),
    },
];

/// Check that directive projection observes the selected syntax traversal independently of names.
fn selected_syntax() -> Result<Value, Failure> {
    let source = "'use strict'; function identity(value: string) { return value; }";
    let relations = &[Relation::Directive, Relation::Parameter];
    let names = crate::fixtures::name_facts(QuietKit);
    let (_, normal) = probe_lazy_walk(
        source,
        relations,
        names.clone(),
        crate::fixtures::syntax(QuietKit),
        NoteRequest::Unwanted,
    )?;
    let (_, filtered) = probe_lazy_walk(
        source,
        relations,
        names,
        TokenChildrenOnly::new(QuietKit),
        NoteRequest::Unwanted,
    )?;
    let ([normal_directives, 1], [filtered_directives, 1]) =
        (normal.counts.as_slice(), filtered.counts.as_slice())
    else {
        panic!("both walks must retain the independently selected parameter reader")
    };
    Ok(Outcome::DirectiveCounts(
        *normal_directives,
        *filtered_directives,
    ))
}

/// Runs one `walk` use-case row.
fn subject(given: Input) -> Result<Value, Failure> {
    let walk = fake_walk();
    match given {
        Given::Recognizes(path) => Ok(Outcome::Recognized(walk.recognizes(SourcePath::from(path)))),
        Given::UsesProject => {
            assert_eq!(walk.uses_project(), ProjectUse::Ignores);
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::WalkDeclined(path) => {
            let linked = crate::linked(QuietKit).map_err(|_err| WalkError::Library)?;
            let mut reader = linked.walk().open();
            let (mut tree, mut symbols) = (
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
                ryo_language::Symbols::default(),
            );
            reader.visit(
                ryo_language::VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from(path),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(b"fn main() {}".as_slice()),
                        fields: FieldRequest::Unwanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: ryo_language::WordRequest::Unwanted,
                },
                &mut tree,
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::LazyProbe(source, relations) => probe_lazy_walk(
            source,
            relations,
            crate::fixtures::name_facts(QuietKit),
            crate::fixtures::syntax(QuietKit),
            NoteRequest::Unwanted,
        )
        .map(|(outcome, _)| outcome),
        Given::SelectedSyntax => selected_syntax(),
        Given::SelectedNames => {
            let source = "import './module'; require('dep'); const text = 'plain'; function identity(value: string) { return value; }";
            let relations = &[Relation::Parameter, Relation::StringLiteral];
            let (_, normal) = probe_lazy_walk(
                source,
                relations,
                crate::fixtures::name_facts(QuietKit),
                crate::fixtures::syntax(QuietKit),
                NoteRequest::Wanted,
            )?;
            let names = crate::domain::name_facts::service::NameFactsService::new(
                TokenChildrenOnly::new(QuietKit),
                FileViewService::new(QuietKit, ryo_language::CellsService),
                ryo_language::TermsService,
                QuietKit,
            );
            let (_, substituted) = probe_lazy_walk(
                source,
                relations,
                names,
                crate::fixtures::syntax(QuietKit),
                NoteRequest::Wanted,
            )?;
            let ([normal_parameters, 3], [substituted_parameters, 3]) =
                (normal.counts.as_slice(), substituted.counts.as_slice())
            else {
                panic!("each walk must answer both requests and retain all three strings")
            };
            assert_eq!(normal.imports, ["./module"]);
            assert_eq!(substituted.imports, Vec::<String>::new());
            // Import syntax alone identifies the first string. Only the normal reader sees
            // the require callee. An ordinary string never identifies a module.
            assert_eq!(normal.import_flags, [1, 1, 0]);
            assert_eq!(substituted.import_flags, [1, 0, 0]);
            Ok(Outcome::ParameterCounts(
                *normal_parameters,
                *substituted_parameters,
            ))
        }
        Given::SourceWordsDeclaredColumns => {
            check_source_words_declared_columns();
            Ok(Outcome::SourceWordsVerified)
        }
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
    /// Count of lazy `FlowScope::GraphOnly` `read_flow()` calls.
    flow_graphs: AtomicUsize,
    /// Count of lazy `FlowScope::NodesOnly` or `FlowScope::Full` `read_flow()` calls.
    flow_nodes: AtomicUsize,
    /// Count of lazy `read_patterns()` calls.
    patterns: AtomicUsize,
}

impl<S, I: ryo_language::Instruments> SyntaxOutboundPort<I> for CountingSyntax<S>
where
    S: SyntaxOutboundPort<I>,
{
    type Scratch = S::Scratch;

    fn read(
        &self,
        text: SyntaxSource<'_>,
        dialect: Dialect,
        builder: &mut FileTreeWriter<'_, I>,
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
        tree: &FileTree<I>,
        scratch: &mut Self::Scratch,
        out: &mut SemanticFacts,
    ) {
        let _prev = self.semantics.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.read_semantics(text, dialect, tree, scratch, out);
    }

    fn read_flow(
        &self,
        input: FlowInput<SyntaxSource<'_>>,
        tree: &FileTree<I>,
        scratch: &mut Self::Scratch,
        out: &mut FlowFacts,
        semantics_out: Option<&mut SemanticFacts>,
    ) {
        match input.scope {
            FlowScope::GraphOnly => {
                let _prev = self.flow_graphs.fetch_add(1_usize, Ordering::Relaxed);
            }
            FlowScope::NodesOnly | FlowScope::Full => {
                let _prev = self.flow_nodes.fetch_add(1_usize, Ordering::Relaxed);
            }
        }
        self.inner
            .read_flow(input, tree, scratch, out, semantics_out);
    }

    fn read_patterns(
        &self,
        text: SyntaxSource<'_>,
        tree: &FileTree<I>,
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
    /// Whether this case also exercises project notes.
    notes: NoteRequest,
    /// Module names decoded from the actual note bytes.
    imports: Vec<String>,
    /// Values of `string_literal.import` in source order.
    import_flags: Vec<u64>,
}

impl FileVisit for FillListVisit<'_> {
    type Instruments = QuietKit;
    fn visit<F>(&mut self, file: FileFacts<'_, QuietKit, F>)
    where
        F: FactSource<Instruments = QuietKit>,
    {
        let frozen = FrozenDictionary::default();
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &frozen,
        );
        if matches!(self.notes, NoteRequest::Wanted) {
            let mut encoded = ryo_language::Bytes::default();
            file.facts.notes(file.tree, file.source, &mut encoded);
            let note = postcard(QuietKit)
                .note_in(encoded.as_slice())
                .expect("project note");
            self.imports = note
                .imports
                .into_iter()
                .map(|entry| String::from(entry.specifier.0))
                .collect();
        }
        for &rel in self.relations {
            let mut sink = ColumnSink::default();
            let demand = all_columns(rel);
            let answer = file.facts.fill(rel, &demand, &mut words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "expected Answered for {rel:?}, got {answer:?}"
            );
            if rel == Relation::StringLiteral {
                let index = CatalogService
                    .columns(rel)
                    .iter()
                    .position(|column| {
                        *column
                            == ryo_language::Column::StringLiteral(
                                ryo_language::StringLiteralColumn::Import,
                            )
                    })
                    .expect("string_literal.import column");
                self.import_flags = sink
                    .columns
                    .get(index)
                    .expect("import column")
                    .iter()
                    .copied()
                    .map(u64::from)
                    .collect();
            }
            self.counts
                .push(sink.columns.first().map_or(0_usize, Vec::len));
        }
    }
}

/// Check that every lazy relation shares the opener supplied at link time.
struct CountingOpener<V> {
    /// Delegates finalization to the real opener.
    inner: V,
    /// Count file openings independently of the syntax passes.
    calls: AtomicUsize,
}

impl<V: OpenFile<QuietKit>> OpenFile<QuietKit> for CountingOpener<V> {
    fn open<'f>(&self, writer: &'f mut FileTreeWriter<'_, QuietKit>) -> OpenedTree<'f, QuietKit> {
        let _previous = self.calls.fetch_add(1, Ordering::Relaxed);
        self.inner.open(writer)
    }
}

/// Runs `walk()` on `source` with `CountingSyntax`, fills `relations`, and returns pass counts.
fn probe_lazy_walk<'a, S>(
    source: &str,
    relations: &'a [Relation],
    names: impl crate::domain::name_facts::interface::NameFacts + Clone + Send + Sync + 'static,
    traversal: S,
    notes: NoteRequest,
) -> Result<(Outcome, FillListVisit<'a>), WalkError>
where
    S: crate::domain::syntax_reading::interface::SyntaxReading + Clone + Send + Sync + 'static,
    S::Numbers: Send + Sync,
{
    let syntax = CountingSyntax {
        inner: build_oxc_parser(
            QuietKit,
            crate::domain::fields::service::FieldsService::new(QuietKit),
            crate::numbered_fields(QuietKit),
            ryo_language::DecodedService,
            ryo_language::TreesService,
            ryo_language::SourceTextService::owned(QuietKit),
        ),
        reads: AtomicUsize::new(0_usize),
        semantics: AtomicUsize::new(0_usize),
        flow_graphs: AtomicUsize::new(0_usize),
        flow_nodes: AtomicUsize::new(0_usize),
        patterns: AtomicUsize::new(0_usize),
    };
    let walk = TypeScriptWalk {
        ports: WalkPorts {
            grammar: crate::domain::syntax::service::SyntaxService::new(QuietKit),
            carriers: crate::domain::patterns::types::CarrierReader {
                trees: ryo_language::TreesService,
            },
            fields: crate::domain::fields::service::FieldsService::new(QuietKit),
            fills: ryo_language::FillService::with_readers(
                CatalogService,
                QuietKit,
                crate::relation_readers(
                    QuietKit,
                    names.clone(),
                    traversal.clone(),
                    FileViewService::new(QuietKit, ryo_language::CellsService),
                    crate::domain::model::service::ModelService::new(
                        QuietKit,
                        ryo_language::KeysService,
                    ),
                ),
            ),
            scripts: super::service::ScriptSelectionService::new(
                QuietKit,
                crate::domain::language::service::LanguageService::new(QuietKit),
                NoEmbedded,
            ),
            views: CountingOpener {
                inner: FileViewService::new(QuietKit, ryo_language::CellsService),
                calls: AtomicUsize::new(0),
            },
            model: crate::domain::model::service::ModelService::new(
                QuietKit,
                ryo_language::KeysService,
            ),
            syntax,
            notes: WalkNotes {
                facts: FactNotesService::new(QuietKit, names, traversal),
                codec: postcard(QuietKit),
            },
            instruments: QuietKit,
        },
    };
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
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
        notes,
        imports: Vec::new(),
        import_flags: Vec::new(),
    };
    walk.walk(
        WalkRequest {
            path: SourcePath::from("lazy.ts"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        &mut tree_writer,
        &mut scratch,
        &mut ryo_language::WalkFiles::new(&walk, &QuietKit).bind(&mut visit),
    )?;
    assert_eq!(walk.ports.views.calls.load(Ordering::Relaxed), 1);
    Ok((
        Outcome::LazyCounts {
            reads: walk.ports.syntax.reads.load(Ordering::Relaxed),
            semantics: walk.ports.syntax.semantics.load(Ordering::Relaxed),
            flow_graphs: walk.ports.syntax.flow_graphs.load(Ordering::Relaxed),
            flow_nodes: walk.ports.syntax.flow_nodes.load(Ordering::Relaxed),
            patterns: walk.ports.syntax.patterns.load(Ordering::Relaxed),
            all_non_empty: visit.counts.iter().all(|&rows| rows > 0_usize),
        },
        visit,
    ))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

fn verify_ts_declared_columns(
    file: &mut ryo_language::NumberedFile<'_, QuietKit>,
    syms: &ryo_language::Symbols,
    src_bytes: ByteSlice<'_>,
    identifier: &dyn ryo_language::IdentifierTest,
    columns: &[ryo_language::DeclaredColumn],
) -> usize {
    use ryo_language::{
        Lookup as _, NO_SYMBOL, NameText, Spelling, SymbolTable as _, SymbolTableService,
        SymbolText, TextId, TextLookup, WordForm,
    };
    use std::collections::HashSet;

    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != NO_SYMBOL
            && let SymbolText::Text(name) = SymbolTableService.text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = CatalogService
            .all()
            .iter()
            .copied()
            .find(|&candidate| CatalogService.name(candidate) == decl.relation)
            .expect("unknown declared relation");
        let col_idx = CatalogService
            .columns(rel)
            .iter()
            .position(|&col| CatalogService.column_name(col) == decl.column)
            .expect("declared column must exist in relation");
        let mut sink = ColumnSink::default();
        let demand = all_columns(rel);
        let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "declared relation {rel:?} must answer"
        );
        let col_cells = sink.columns.get(col_idx).expect("filled column cells");
        for &cell in col_cells {
            let Ok(id_u32) = u32::try_from(u64::from(cell)) else {
                continue;
            };
            let id = TextId::from(id_u32);
            let bytes: &[u8] = file.fact_words.text(id).into();
            if file.fact_words.find(file.fact_words.text(id)) != TextLookup::Found(id) {
                continue;
            }
            let Ok(raw) = core::str::from_utf8(bytes) else {
                continue;
            };
            let spelling = match decl.spelling {
                Spelling::Whole => raw,
                Spelling::LastSegment(sep) => raw.rsplit(char::from(sep)).next().unwrap_or(raw),
            };
            let mut form = [WordForm::NotIdentifier];
            identifier.classify(&[NameText::from(spelling)], &mut form);
            if form[0] == WordForm::Identifier {
                checked_rows += 1;
                assert!(
                    token_words.contains(spelling),
                    "TS SourceWords violation: {rel:?}.{:?} emitted {raw:?} -> {spelling:?}, missing from token_words",
                    decl.column
                );
            }
        }
    }
    checked_rows
}

fn check_source_words_declared_columns() {
    use ryo_language::WordRequest;

    let linked = crate::linked(QuietKit).expect("link typescript");
    let SourceWords::Declared {
        identifier,
        columns,
    } = linked.walk().source_words()
    else {
        panic!("TypeScript must declare SourceWords::Declared");
    };
    assert!(
        !columns.is_empty(),
        "TypeScript must declare source-word columns"
    );

    let source = concat!(
        "import fs, { readFile as rf } from 'fs';\n",
        "import * as pathMod from 'path';\n",
        "const modReq = require('os');\n",
        "type Alias = number;\n",
        "interface Base { x: Alias }\n",
        "function dec(t: unknown) { return t; }\n",
        "@dec\n",
        "class Derived extends Base {\n",
        "  #priv = 1;\n",
        "  method(param: Alias, { a: b }: { a: number }) {\n",
        "    const \\u0066oo = 'hello';\n",
        "    const tmpl = `world`;\n",
        "    console.log(fs, rf, pathMod.join, modReq, foo, tmpl, this.#priv, param, b);\n",
        "  }\n",
        "}\n",
    );
    let mut reader = linked.walk().open();
    let (mut tree, mut symbols) = (
        ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit)),
        ryo_language::Symbols::default(),
    );
    let mut checked_rows = 0_usize;
    let src_bytes = ByteSlice::from(source.as_bytes());
    reader
        .visit(
            ryo_language::VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from("contract.ts"),
                    file: FileId::from(0_u32),
                    source: src_bytes,
                    fields: FieldRequest::Wanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            },
            &mut tree,
            &mut symbols,
            &mut |mut file, syms| {
                checked_rows +=
                    verify_ts_declared_columns(&mut file, syms, src_bytes, identifier, columns);
            },
        )
        .expect("visit contract.ts");
    assert!(
        checked_rows > 0_usize,
        "contract test must verify emitted identifier rows"
    );
}
