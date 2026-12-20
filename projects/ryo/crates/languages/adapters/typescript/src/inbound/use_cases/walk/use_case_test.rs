//! Unit tests for the `walk` use case over fake ports and lazy-pass isolation over a counting spy.
use super::fixtures;
use super::fixtures::WalkQuietInstruments;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::buffers::constants::{SOFT_CAP_TEXT_BYTES, SOFT_CAP_WALK_ITEMS};
use crate::domain::file_view::types::FlowSemanticsOutput;
use crate::domain::file_view::types::PatternSemantics;
use crate::domain::file_view::types::{
    FlowFacts, FlowInput, FlowScope, PatternFacts, ScriptInput, SemanticFacts, TokenSpellings,
};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::{ReadIndexes, ShapeTable};
use crate::domain::syntax::types::ScriptStretches;
use crate::domain::syntax::types::{Dialect, Stretch, Written};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::lib_test::observe::Observe as _;
use crate::outbound::embedded::adapters::{svelte, vue};
use crate::outbound::embedded::fixtures::fake::EmbeddedFake;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::embedded::types::Markup;
use crate::outbound::syntax::adapters::oxc_parser;
use crate::outbound::syntax::fixtures::fake::SyntaxFake;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Dictionary;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort,
    WorkerFactsServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;

use ryo_language::CatalogServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::LookupServicePort as Lookup;
use ryo_language::NameText;
use ryo_language::Relation;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::TextLookup;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;

use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::Spelling;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::ProjectUse;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;

use crate::domain::model::types::LineStarts;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use strum::EnumCount as _;

/// Case inputs exercised against the `walk` use case.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Walk consecutive embedded files with the same engine scratch.
    WarmHost,
    /// Both real adapters feed aligned TypeScript and TSX to the parser.
    MixedHosts,
    /// An injected adapter reports a second block outside the host.
    BadRange(usize, usize),
    /// The caller can select a file that the native language would skip.
    SelectedRecognition(&'static str),
    /// Checks `recognizes` on `path`.
    Recognizes(&'static str),
    /// Checks `uses_project` returns `ProjectUse::Ignores`.
    UsesProject,
    /// The worker publishes its injected field vocabulary and the complete kind set.
    SelectedVocabulary,
    /// Attempts to walk an unowned path, expecting `WalkError::Unsupported`.
    WalkDeclined(&'static str),
    /// Walks TypeScript source through `CountingSyntax` and fills the given relations.
    LazyProbe(&'static str, &'static [Relation]),
    /// Verifies every declared `SourceWords` column's emitted identifiers appear in TypeScript's token words.
    SourceWordsDeclaredColumns,
}

/// Case outcome on success.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Number of embedded visits that reached the consumer.
    Visits(usize),
    /// Native and selected verdicts, followed by whether the selected worker produced binding rows.
    Selected(Recognition, Recognition, bool),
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
    /// Every declared `SourceWords` column's emitted identifiers matched raw token words.
    SourceWordsVerified,
    /// Both the field order and kind count match the selected grammar.
    VocabularyVerified,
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
        name: CaseName("vue_and_svelte_preserve_host_offsets_and_select_tsx"),
        word: Word::Succeeds,
        input: || Given::MixedHosts,
        expect: Expect::Value(Outcome::Visits(2)),
    },
    Case {
        name: CaseName("overlapping_script_ranges_fail_the_walk"),
        word: Word::Refuses,
        input: || Given::BadRange(1, 3),
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("inverted_script_range_fails_the_walk"),
        word: Word::Refuses,
        input: || Given::BadRange(3, 2),
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("script_range_past_the_host_fails_the_walk"),
        word: Word::Refuses,
        input: || Given::BadRange(2, 5),
        expect: Expect::Error(WalkError::Library),
    },
    Case {
        name: CaseName("embedded_walk_reuses_ranges_and_masked_bytes_across_files"),
        word: Word::Succeeds,
        input: || Given::WarmHost,
        expect: Expect::Value(Outcome::Visits(2)),
    },
    Case {
        name: CaseName("worker_publishes_the_selected_fields_and_every_kind"),
        word: Word::Succeeds,
        input: || Given::SelectedVocabulary,
        expect: Expect::Value(Outcome::VocabularyVerified),
    },
    Case {
        name: CaseName("the_walk_uses_the_injected_recognition_policy"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition("selected.probe"),
        expect: Expect::Value(Outcome::Selected(
            Recognition::Declines,
            Recognition::Reads,
            true,
        )),
    },
    Case {
        name: CaseName("a_native_claim_wins_when_an_embedded_reader_finds_no_blocks"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition("selected.vue"),
        expect: Expect::Value(Outcome::Selected(
            Recognition::Reads,
            Recognition::Reads,
            true,
        )),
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
        name: CaseName("the_injected_embedded_reader_claims_its_host"),
        word: Word::Succeeds,
        input: || Given::Recognizes("src/App.component"),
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
        name: CaseName("source_locations_index_syntax_and_patterns_through_the_walk_model"),
        word: Word::Succeeds,
        input: || Given::LazyProbe(LAZY_SAMPLE, &[Relation::SourceLocation]),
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

/// Runs one `walk` use-case row.
fn subject(given: Input) -> Result<Value, Failure> {
    let walk = fixtures::fake_walk();
    match given {
        Given::WarmHost => warm_host(),
        Given::MixedHosts => mixed_hosts(),
        Given::BadRange(start, end) => bad_range(start, end),
        Given::SelectedRecognition(name) => {
            let path = SourcePath::from(name);
            let selected = crate::fixtures::contracts::selected_walk();
            let verdict = selected.recognizes(path);
            let counts = visit_counts(&selected, path, LAZY_SAMPLE, &[Relation::BindingRead])?;
            let non_empty = matches!(counts.as_slice(), [rows] if *rows > 0);
            Ok(Outcome::Selected(
                crate::fixtures::contracts::walk().recognizes(path),
                verdict,
                non_empty,
            ))
        }
        Given::Recognizes(path) => Ok(Outcome::Recognized(walk.recognizes(SourcePath::from(path)))),
        Given::SelectedVocabulary => {
            let vocabulary = walk.vocabulary();
            assert_eq!(vocabulary.fields.0, [NameText::from("selected-field")]);
            assert_eq!(
                vocabulary.kinds.0.len(),
                crate::domain::nodes::types::Node::COUNT
                    + crate::domain::tokens::types::Token::COUNT
                    + crate::domain::extras::types::Extra::COUNT
                    + crate::domain::syntax::types::PatternNode::COUNT
            );
            Ok(Outcome::VocabularyVerified)
        }
        Given::UsesProject => {
            assert_eq!(walk.uses_project(), ProjectUse::Ignores);
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::WalkDeclined(path) => {
            let linked = crate::fixtures::contracts::linked().map_err(|_err| WalkError::Library)?;
            let mut reader = linked.as_ref().walk.as_ref().open();
            let mut symbols = Symbols::default();
            reader.visit(
                VisitRequest {
                    request: WalkRequest {
                        path: SourcePath::from(path),
                        file: FileId::from(0_u32),
                        source: ByteSlice::from(b"fn main() {}".as_slice()),
                        fields: FieldRequest::Unwanted,
                    },
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Unwanted,
                    words: WordRequest::Unwanted,
                },
                &mut symbols,
                &mut |_, _| {},
            )?;
            Ok(Outcome::Recognized(Recognition::Reads))
        }
        Given::LazyProbe(source, relations) => probe_lazy_walk(source, relations),
        Given::SourceWordsDeclaredColumns => {
            check_source_words_declared_columns();
            Ok(Outcome::SourceWordsVerified)
        }
    }
}

/// Records each host that made it past extraction and parsing.
struct HostVisits {
    /// Expected path for the current walk.
    path: &'static str,
    /// Successful walks observed by this visitor.
    count: usize,
}

impl<W: FillersServicePort> ParsedVisitServicePort<W> for HostVisits {
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        assert_eq!(file.request.path.as_ref(), self.path);
        assert_eq!(
            usize::from(ryo_language::FileSummary::from(file.tree).errors),
            0
        );
        self.count += 1;
    }
}

/// The TS declaration and JSX expression require the TSX dialect together.
fn mixed_hosts() -> Result<Outcome, WalkError> {
    let walk = fixtures::host_walk(
        oxc_parser::factory::new(
            WalkQuietInstruments,
            ryo_language::author::concepts::decoded::factory::new(WalkQuietInstruments),
            crate::fixtures::contracts::numbered_fields(WalkQuietInstruments),
            crate::lib_test::wiring::source(WalkQuietInstruments),
            crate::lib_test::wiring::source(QuietKit),
        ),
        vue::factory::new(WalkQuietInstruments),
        svelte::factory::new(WalkQuietInstruments),
    );
    let kinds = Count::from(walk.vocabulary().kinds.0.len());
    let host = concat!(
        "é\r\n<script lang=\"ts\">const n: number = 2;</script>",
        "\r\n界\n<script lang=\"tsx\">const x = <p>é{n}</p>;</script>\r\n🌊"
    );
    let masked = concat!(
        "  \r\n                  const n: number = 2;         ",
        "\r\n   \n                   const x = <p>é{n}</p>;         \r\n    "
    );
    let mut scratch = walk.parser_scratch();
    let mut count = 0;
    for path in ["view.vue", "view.svelte"] {
        let mut visits = HostVisits { path, count: 0 };
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(WalkQuietInstruments));
        bind_walk(
            &walk,
            TreeRead::writer(&mut tree, kinds),
            &mut scratch,
            &mut visits,
        )
        .walk(WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(0_u32),
            source: ByteSlice::from(host.as_bytes()),
            fields: FieldRequest::Wanted,
        })?;
        assert_eq!(scratch.as_mut().script.0, masked.as_bytes());
        assert_eq!(
            scratch
                .as_mut()
                .blocks
                .0
                .iter()
                .map(|block| block.written)
                .collect::<Vec<_>>(),
            [Written::TypeScript, Written::Tsx]
        );
        assert_eq!(visits.count, 1);
        count += visits.count;
        scratch.reset_after_file();
    }
    Ok(Outcome::Visits(count))
}

/// Simulates an adapter bug after a valid first block.
struct InvalidHost(Stretch);

impl EmbeddedOutboundPort for InvalidHost {
    fn claims(&self, path: SourcePath<'_>) -> Recognition {
        EmbeddedFake.claims(path)
    }

    fn blocks(&self, text: Markup<'_>, out: &mut ScriptStretches) {
        assert_eq!(text.0, "x;y;");
        out.0.clear();
        out.0.push(Stretch {
            start: 0_usize.into(),
            end: 2_usize.into(),
            written: Written::Script,
        });
        out.0.push(self.0);
    }
}

/// A corrupt range must never result in a partial visit.
fn bad_range(start: usize, end: usize) -> Result<Outcome, WalkError> {
    let walk = fixtures::host_walk(
        SyntaxFake,
        InvalidHost(Stretch {
            start: start.into(),
            end: end.into(),
            written: Written::Script,
        }),
        EmbeddedFake,
    );
    let kinds = Count::from(walk.vocabulary().kinds.0.len());
    let mut visits = HostVisits {
        path: "view.component",
        count: 0,
    };
    let mut scratch = walk.parser_scratch();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(WalkQuietInstruments));
    let result = bind_walk(
        &walk,
        TreeRead::writer(&mut tree, kinds),
        &mut scratch,
        &mut visits,
    )
    .walk(WalkRequest {
        path: SourcePath::from("view.component"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"x;y;".as_slice()),
        fields: FieldRequest::Wanted,
    });
    assert_eq!(visits.count, 0);
    scratch.reset_after_file();
    assert_eq!(scratch.as_mut().blocks.0, []);
    assert_eq!(scratch.as_mut().script.0, b"");
    result.map(|()| Outcome::Visits(visits.count))
}

/// Exercise the worker scratch used by the real walk, including the unsupported-host path.
fn warm_host() -> Result<Outcome, WalkError> {
    let walk = fixtures::fake_walk();
    let kinds = Count::from(walk.vocabulary().kinds.0.len());
    let mut scratch = walk.parser_scratch();
    let mut visits = HostVisits {
        path: "view.component",
        count: 0,
    };
    let mut read = |source: &[u8], buffers: &mut _| {
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(WalkQuietInstruments));
        bind_walk(
            &walk,
            TreeRead::writer(&mut tree, kinds),
            buffers,
            &mut visits,
        )
        .walk(WalkRequest {
            path: SourcePath::from("view.component"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source),
            fields: FieldRequest::Wanted,
        })
    };
    read(b"<script lang=\"ts\">long;\r\n</script>", &mut scratch)?;
    assert_eq!(
        scratch.as_mut().script.0,
        b"                  long;\r\n         "
    );
    assert_eq!(scratch.as_mut().blocks.0.len(), 1);
    let ranges = scratch.as_mut().blocks.0.as_ptr();
    let bytes = scratch.as_mut().script.0.as_ptr();
    scratch.reset_after_file();
    assert_eq!(scratch.as_mut().blocks.0, []);
    assert_eq!(scratch.as_mut().script.0, b"");
    read(b"<script>x;</script>", &mut scratch)?;
    assert_eq!(scratch.as_mut().script.0, b"        x;         ");
    assert_eq!(scratch.as_mut().blocks.0.len(), 1);
    assert_eq!(scratch.as_mut().blocks.0.as_ptr(), ranges);
    assert_eq!(scratch.as_mut().script.0.as_ptr(), bytes);
    scratch.reset_after_file();
    assert_eq!(
        read(b"<script>bad</script>\xff", &mut scratch),
        Err(WalkError::Unsupported)
    );
    scratch.reset_after_file();
    assert_eq!(scratch.as_mut().blocks.0, []);
    assert_eq!(scratch.as_mut().script.0, b"");
    assert_eq!(scratch.as_mut().blocks.0.as_ptr(), ranges);
    assert_eq!(scratch.as_mut().script.0.as_ptr(), bytes);
    scratch.as_mut().script.0.reserve(4 * SOFT_CAP_TEXT_BYTES);
    scratch.as_mut().blocks.0.reserve(4 * SOFT_CAP_WALK_ITEMS);
    scratch.reset_after_file();
    assert!(scratch.as_mut().script.0.capacity() <= SOFT_CAP_TEXT_BYTES);
    assert!(scratch.as_mut().blocks.0.capacity() <= SOFT_CAP_WALK_ITEMS);
    Ok(Outcome::Visits(visits.count))
}

/// Counting spy wrapping `SyntaxOxcParserAdapter` to assert exact lazy invocation counts.
#[derive(Default)]
struct CountingSyntax<S> {
    /// Underlying real syntax adapter.
    inner: S,
    /// The test retains a handle while the worker owns the adapter.
    counts: Arc<PassCounts>,
}

/// Model and lazy pass invocations observed through the worker ports.
#[derive(Default)]
struct PassCounts {
    /// Per-file index resets by the selected model.
    clears: AtomicUsize,
    /// Line indexes produced through the same model as the resets.
    lines: AtomicUsize,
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

impl<S: SyntaxReadServicePort<I>, I: Instruments> SyntaxReadServicePort<I> for CountingSyntax<S> {
    type Scratch = S::Scratch;
    fn scratch(&self) -> Self::Scratch {
        self.inner.scratch()
    }
    type Reader<'a, Tree: TreeRead> = CountingReader<'a, S::Reader<'a, Tree>>;
}

/// Counts actual reads through the bound reader.
struct CountingReader<'a, R> {
    /// Selected parser's bound reader.
    inner: R,
    /// Shared pass counts.
    counts: &'a PassCounts,
}

impl<'a, Tree, S, R, B> From<(&'a CountingSyntax<S>, &'a mut Tree, &'a mut B)>
    for CountingReader<'a, R>
where
    R: From<(&'a S, &'a mut Tree, &'a mut B)>,
{
    fn from((parser, writer, scratch): (&'a CountingSyntax<S>, &'a mut Tree, &'a mut B)) -> Self {
        Self {
            inner: R::from((&parser.inner, writer, scratch)),
            counts: &parser.counts,
        }
    }
}

impl<'a, Tree, S, R, B> From<(&'a CountingSyntax<S>, &'a mut Tree, &'a mut B, Dialect)>
    for CountingReader<'a, R>
where
    R: From<(&'a S, &'a mut Tree, &'a mut B, Dialect)>,
{
    fn from(
        (parser, writer, buffers, dialect): (
            &'a CountingSyntax<S>,
            &'a mut Tree,
            &'a mut B,
            Dialect,
        ),
    ) -> Self {
        Self {
            inner: R::from((&parser.inner, writer, buffers, dialect)),
            counts: &parser.counts,
        }
    }
}
impl<R: ReadServicePort> ReadServicePort for CountingReader<'_, R> {
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError> {
        let _prev = self.counts.reads.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.read(request)
    }
}

impl<S> SyntaxOutboundPort for CountingSyntax<S>
where
    S: SyntaxOutboundPort,
{
    type Projection = S::Projection;
    type Script<'a, Tree: TreeRead> = CountingReader<'a, S::Script<'a, Tree>>;
    fn release(&self) -> fn(&mut Self::Projection) {
        self.inner.release()
    }
    fn readable<'a>(&self, script: ByteSlice<'a>) -> NameText<'a> {
        self.inner.readable(script)
    }

    fn read_semantics(
        &self,
        script: ScriptInput<'_>,
        tree: &FileColumns,
        buffers: &mut Self::Projection,
        out: &mut SemanticFacts,
    ) {
        let _prev = self.counts.semantics.fetch_add(1_usize, Ordering::Relaxed);
        self.inner.read_semantics(script, tree, buffers, out);
    }

    fn read_flow(
        &self,
        input: FlowInput<'_>,
        tree: &FileColumns,
        buffers: &mut Self::Projection,
        out: &mut FlowFacts,
        semantics_out: FlowSemanticsOutput<'_>,
    ) {
        match input.scope {
            FlowScope::GraphOnly => {
                let _prev = self
                    .counts
                    .flow_graphs
                    .fetch_add(1_usize, Ordering::Relaxed);
            }
            FlowScope::NodesOnly | FlowScope::Full => {
                let _prev = self.counts.flow_nodes.fetch_add(1_usize, Ordering::Relaxed);
            }
        }
        self.inner
            .read_flow(input, tree, buffers, out, semantics_out);
    }

    fn read_patterns(
        &self,
        text: ByteSlice<'_>,
        tree: &FileColumns,
        decoded: &TokenSpellings,
        semantics: PatternSemantics<'_>,
        out: &mut PatternFacts,
    ) {
        let _prev = self.counts.patterns.fetch_add(1_usize, Ordering::Relaxed);
        self.inner
            .read_patterns(text, tree, decoded, semantics, out);
    }

    fn source_words(&self) -> SourceWords {
        self.inner.source_words()
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        self.inner.classify_source_words(texts, out);
    }
}

/// Builds a `Demand::Columns` requesting every column of `relation`.
fn all_columns(relation: Relation) -> Demand {
    let width = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(relation)
        .len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// Visitor filling a slice of relations and returning the row count of each.
struct FillListVisit<'a, W> {
    /// Same worker that owns the parsed model.
    pub(super) worker: &'a W,
    /// Relations to fill in order.
    relations: &'a [Relation],
    /// Row counts recorded for each relation.
    counts: Vec<usize>,
}

impl<W: FillersServicePort<Instruments = QuietKit>> ParsedVisitServicePort<W>
    for FillListVisit<'_, W>
{
    fn visit<'file>(&mut self, file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let policies = ryo_language::connection::concepts::facts::factory::new(
            ryo_language::connection::concepts::filler_writer::factory::new(
                ryo_provider_fixtures::cells(QuietKit),
                QuietKit,
            ),
            QuietKit,
        );
        let bound = bind_facts(&policies, self.worker);
        let mut facts = bound.open(file.model);
        let frozen = FrozenDictionary::default();
        let mut words =
            Dictionaries::layer(&ryo_provider_fixtures::dictionaries(QuietKit), &frozen);
        for &rel in self.relations {
            let mut sink = ColumnSink::default();
            let demand = all_columns(rel);
            let answer = fill(&mut facts, rel, &demand, &mut words, &mut sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "expected Answered for {rel:?}, got {answer:?}"
            );
            self.counts
                .push(sink.columns.first().map_or(0_usize, Vec::len));
        }
    }
}

/// Request the selected relations with the worker's own scratch and grammar size.
fn visit_counts<W>(
    walk: &W,
    path: SourcePath<'_>,
    source: &str,
    relations: &[Relation],
) -> Result<Vec<usize>, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let mut scratch = walk.parser_scratch();
    scratch.reset_after_file();
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut visitor = FillListVisit {
        worker: walk,
        relations,
        counts: Vec::new(),
    };
    bind_walk(
        walk,
        TreeRead::writer(&mut tree, W::KIND_COUNT),
        &mut scratch,
        &mut visitor,
    )
    .walk(WalkRequest {
        path,
        file: FileId::from(0_u32),
        source: ByteSlice::from(source.as_bytes()),
        fields: FieldRequest::Wanted,
    })?;
    scratch.reset_after_file();
    Ok(visitor.counts)
}

/// Runs `walk()` on `source` with `CountingSyntax`, fills `relations`, and returns pass counts.
fn probe_lazy_walk(source: &str, relations: &[Relation]) -> Result<Outcome, WalkError> {
    let counts = Arc::new(PassCounts::default());
    let syntax = CountingSyntax {
        inner: oxc_parser::factory::new(
            QuietKit,
            ryo_language::author::concepts::decoded::factory::new(QuietKit),
            crate::fixtures::contracts::numbered_fields(QuietKit),
            crate::lib_test::wiring::source(QuietKit),
            crate::lib_test::wiring::source(QuietKit),
        ),
        counts: Arc::clone(&counts),
    };
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    let indexes = CountingModel {
        inner: crate::domain::model::factory::new(QuietKit, keys),
        counts: Arc::clone(&counts),
    };
    let walk = fixtures::selected_worker(
        QuietKit,
        syntax,
        EmbeddedFake,
        EmbeddedFake,
        crate::domain::fields::factory::new(QuietKit),
        indexes,
    );
    let row_counts = visit_counts(&walk, SourcePath::from("lazy.ts"), source, relations)?;
    assert_eq!(
        counts.clears.load(Ordering::Relaxed),
        2,
        "the worker clears indexes before and after the visit"
    );
    assert_eq!(
        counts.lines.load(Ordering::Relaxed),
        usize::from(relations.contains(&Relation::SourceLocation))
    );
    Ok(Outcome::LazyCounts {
        reads: counts.reads.load(Ordering::Relaxed),
        semantics: counts.semantics.load(Ordering::Relaxed),
        flow_graphs: counts.flow_graphs.load(Ordering::Relaxed),
        flow_nodes: counts.flow_nodes.load(Ordering::Relaxed),
        patterns: counts.patterns.load(Ordering::Relaxed),
        all_non_empty: row_counts.iter().all(|&rows| rows > 0_usize),
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

fn verify_ts_declared_columns<W>(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    syms: &Symbols,
    src_bytes: ByteSlice<'_>,
    walk: &W,
    columns: &[DeclaredColumn],
) -> usize
where
    W: WalkEngineServicePort,
{
    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != Symbol::NO_SYMBOL
            && let SymbolText::Text(name) =
                crate::lib_test::wiring::table(QuietKit).text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = ryo_provider_fixtures::catalog(QuietKit)
            .all()
            .iter()
            .copied()
            .find(|&candidate| {
                ryo_provider_fixtures::catalog(QuietKit).name(candidate) == decl.relation
            })
            .expect("unknown declared relation");
        let col_idx = ryo_provider_fixtures::catalog(QuietKit)
            .columns(rel)
            .iter()
            .position(|&col| {
                ryo_provider_fixtures::catalog(QuietKit).column_name(col) == decl.column
            })
            .expect("declared column must exist in relation");
        let mut sink = ColumnSink::default();
        let demand = all_columns(rel);
        let answer = fill(facts, rel, &demand, file.fact_words, &mut sink);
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
            let bytes: &[u8] = TextBytes::from(&file.fact_words[id]).into();
            if Lookup::find(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &*file.fact_words,
                TextBytes::from(&file.fact_words[id]),
            ) != TextLookup::Found(id)
            {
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
            walk.classify_source_words(&[NameText::from(spelling)], &mut form);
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
    let linked = crate::fixtures::contracts::linked().expect("link typescript");
    let SourceWords::Declared { columns } = linked.as_ref().walk.as_ref().source_words() else {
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
    let mut reader = linked.as_ref().walk.as_ref().open();
    let mut symbols = Symbols::default();
    let mut checked_rows = 0_usize;
    let src_bytes = ByteSlice::from(source.as_bytes());
    check_columns(
        &mut reader,
        VisitRequest {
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
        &mut symbols,
        SpellingProbe {
            checked_rows: &mut checked_rows,
            src_bytes,
            walk: linked.as_ref().walk.as_ref(),
            columns,
        },
    )
    .expect("visit contract.ts");
    assert!(
        checked_rows > 0_usize,
        "contract test must verify emitted identifier rows"
    );
}

/// Observe the worker's model resets without changing what it stores.
#[derive(Clone)]
struct CountingModel<M> {
    /// Real model bound at worker construction.
    inner: M,
    /// Counters shared with the parser spy.
    counts: Arc<PassCounts>,
}

impl<M> ModelServicePort for CountingModel<M>
where
    M: ModelServicePort,
{
    type Instruments = M::Instruments;
    fn clear(&self, indexes: &mut ReadIndexes) {
        let _previous = self.counts.clears.fetch_add(1, Ordering::Relaxed);
        self.inner.clear(indexes);
    }
    fn release_shapes(&self, shapes: &mut ShapeTable) {
        self.inner.release_shapes(shapes);
    }
    fn release_lines(&self, lines: &mut LineStarts) {
        self.inner.release_lines(lines);
    }
    fn line_starts(&self, source: ByteSlice<'_>, starts: &mut LineStarts) {
        let _previous = self.counts.lines.fetch_add(1, Ordering::Relaxed);
        self.inner.line_starts(source, starts);
    }
}

/// Borrow the existing worker for one file.
fn bind_walk<'a, W, T, V>(
    walk: &'a W,
    tree: &'a mut T,
    scratch: &'a mut W::Scratch,
    visitor: &'a mut V,
) -> W::UseCase<'a, T, V>
where
    W: WalkProviderServicePort,
    T: TreeRead,
    V: ParsedVisitServicePort<W>,
{
    W::UseCase::from((walk, tree, scratch, visitor))
}
/// Borrow one set of deferred facts.
fn bind_facts<'a, W, F>(factory: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((factory, worker))
}
/// Request all selected columns with the collector bound once.
fn fill<F>(
    facts: &mut F,
    rel: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    sink: &mut ColumnSink,
) -> FactAnswer
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink)).fill(rel, demand, words)
}

/// Identifier spellings and columns declared by the selected parser.
struct SpellingProbe<'a, W> {
    /// Number of checked rows.
    checked_rows: &'a mut usize,
    /// Original file bytes used to resolve source-backed symbols.
    src_bytes: ByteSlice<'a>,
    /// Parser-owned identifier classifier.
    walk: &'a W,
    /// Columns that promise identifier spellings.
    columns: &'a [DeclaredColumn],
}
/// Deferred facts held only for the numbered-file callback.
struct Checked<'a, 'b, W, F>(&'a mut SpellingProbe<'b, W>, &'a mut F);
impl<'b, W> NumberedConsumerServicePort for SpellingProbe<'b, W>
where
    W: WalkEngineServicePort,
{
    type Session<'a, F: FileFactsServicePort + 'a>
        = Checked<'a, 'b, W, F>
    where
        Self: 'a;
}
impl<'a, 'b, W, F> From<(&'a mut SpellingProbe<'b, W>, &'a mut F)> for Checked<'a, 'b, W, F> {
    fn from((columns, facts): (&'a mut SpellingProbe<'b, W>, &'a mut F)) -> Self {
        Self(columns, facts)
    }
}
impl<W, F> ConsumeServicePort for Checked<'_, '_, W, F>
where
    W: WalkEngineServicePort,
    F: FileFactsServicePort,
{
    fn consume(self, mut file: NumberedFile<'_>, symbols: &mut Symbols) {
        let Self(probe, facts) = self;
        *probe.checked_rows += verify_ts_declared_columns(
            facts,
            &mut file,
            symbols,
            probe.src_bytes,
            probe.walk,
            probe.columns,
        );
    }
}
/// Deliver the accepted file and deferred rows together.
fn check_columns<R, W>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    mut columns: SpellingProbe<'_, W>,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
    W: WalkEngineServicePort,
{
    R::Session::from((reader, &mut columns)).visit(request, symbols)
}
