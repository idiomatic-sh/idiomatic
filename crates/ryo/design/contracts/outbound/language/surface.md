# Public surface of outbound/language

Compare the names below with the other crate listings and probes and with checks/dataflow_paths.py.
Each source reference is a build 139 importer move. A declaration reference identifies a public signature,
field, enum case or receiver that requires the name. Implementation tests supply their own doubles.

| Public item | Caller or public declaration that needs it |
|---|---|
| `Asked` | Variant of `FillExtent` at api.txt:218 |
| `Backedge` | Variant of `FlowEdgeKind` at api.txt:578 |
| `BlockNumber` | languages, `crates/ryo/languages/typescript/src/outbound/syntax/adapters/oxc_parser/types.rs:171` |
| `Break` | Variant of `FlowStepKind` at api.txt:591 |
| `BreakLabeled` | Variant of `FlowStepKind` at api.txt:592 |
| `Built` | Variant of `ShapeStep` at api.txt:686 |
| `Configuration` | Variant of `PrimaryFileRole` at api.txt:313 |
| `Continue` | Variant of `FlowStepKind` at api.txt:593 |
| `ContinueLabeled` | Variant of `FlowStepKind` at api.txt:594 |
| `DeclaredColumn` | `Declared` at api.txt:227 |
| `DecodedService` | Receiver for `binary64_text` in languages, `crates/ryo/languages/python/src/domain/literal_facts/service.rs:155` |
| `DecodedText` | `decoded_at` at api.txt:513 |
| `DependencyFingerprint` | `Present` at api.txt:296 |
| `EdgeOrdinal` | languages, `crates/ryo/languages/typescript/src/outbound/syntax/adapters/oxc_parser/flow/service.rs:11` |
| `ElementReadsService` | Receiver for `diagnostic_count` in languages, `crates/ryo/languages/rust/src/domain/fact_extraction/service.rs:58` |
| `ErrorExplicit` | Variant of `FlowEdgeKind` at api.txt:583 |
| `ErrorImplicit` | Variant of `FlowEdgeKind` at api.txt:584 |
| `ExpansionMarksService` | Receiver for `adopt` in languages, `crates/ryo/languages/rust/src/outbound/syntax/adapters/ra_ap_syntax/writer.rs:33` |
| `FLOAT_TEXT_BYTES` | languages, `crates/ryo/languages/rust/src/outbound/syntax/adapters/ra_ap_syntax/writer.rs:73` |
| `FilesService` | Receiver for `primary_role_from_manifests` in languages, `crates/ryo/languages/css/src/inbound/contracts/project/contract.rs:35` |
| `FillExtent` | `Answered` at api.txt:205 |
| `FillerSentence` | `PartialRows` at api.txt:186 |
| `FirstToken` | `first_token_text` at api.txt:539 |
| `FloatBits` | languages, `crates/ryo/languages/typescript/src/domain/syntax/service.rs:128` |
| `FloatBuffer` | languages, `crates/ryo/languages/rust/src/outbound/syntax/adapters/ra_ap_syntax/writer.rs:73` |
| `FlowBlockFact` | languages, `crates/ryo/languages/typescript/src/domain/file_view/types.rs:18` |
| `FlowEdgeFact` | languages, `crates/ryo/languages/typescript/src/domain/file_view/types.rs:20` |
| `FlowEdgeKind` | languages, `crates/ryo/languages/typescript/src/outbound/syntax/adapters/oxc_parser/flow/service.rs:11` |
| `FlowMemberFact` | languages, `crates/ryo/languages/typescript/src/domain/file_view/types.rs:24` |
| `FlowService` | Receiver for `flow_edge_word` in languages, `crates/ryo/languages/typescript/src/domain/relations/collections/relations/flow_edge/item.rs:24` |
| `FlowStepFact` | languages, `crates/ryo/languages/typescript/src/domain/file_view/types.rs:22` |
| `FlowStepKind` | languages, `crates/ryo/languages/typescript/src/outbound/syntax/adapters/oxc_parser/flow/service.rs:11` |
| `Ignores` | Variant of `ProjectUse` at api.txt:243 |
| `IncompleteSyntax` | Variant of `PreparedShapes` at api.txt:671 |
| `IndexPartial` | Variant of `KeyWordPush` at api.txt:621 |
| `IterationIn` | Variant of `FlowStepKind` at api.txt:598 |
| `IterationOf` | Variant of `FlowStepKind` at api.txt:597 |
| `Jump` | Variant of `FlowEdgeKind` at api.txt:577 |
| `KeyWordPush` | `push_key_word` at api.txt:632 |
| `KeysService` | Receiver for `clear_keys` in languages, `crates/ryo/languages/python/src/domain/key_facts/service.rs:15` |
| `LastSegment` | Variant of `Spelling` at api.txt:231 |
| `Library` | Variant of `WalkError` at api.txt:474 |
| `LinkedName` | `LinkedNames` at api.txt:176 |
| `ManifestInput` | languages, `crates/ryo/languages/go/src/domain/links/service.rs:49` |
| `NameNote` | languages, `crates/ryo/languages/rust/src/domain/declarations/constants.rs:27` |
| `NameStart` | languages, `crates/ryo/languages/typescript/src/domain/syntax/reading.rs:82` |
| `NamesService` | Receiver for `begin_name` in languages, `crates/ryo/languages/rust/src/domain/attribute_paths/service.rs:59` |
| `NewFunction` | Variant of `FlowEdgeKind` at api.txt:581 |
| `NoBytes` | Variant of `SymbolText` at api.txt:708 |
| `NoCrossFilePlace` | Variant of `PlaceLookup` at api.txt:704 |
| `NoFilePlace` | Variant of `PlaceLookup` at api.txt:705 |
| `NoToken` | Variant of `FirstToken` at api.txt:532 |
| `NotUtf8` | Variants of `DecodedText` and `SymbolText` |
| `Noted` | languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:301` |
| `NotesService` | Receiver for `has_noted_words` in languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:301` |
| `PartialRows` | `Partial` at api.txt:206 |
| `PlaceLookup` | `place_of` at api.txt:713 |
| `PreparedShapes` | `prepare_shapes` at api.txt:690 |
| `ProjectContextService` | languages, `crates/ryo/languages/python/src/inbound/contracts/project/contract.rs:249` |
| `Pushed` | Variant of `KeyWordPush` at api.txt:620 |
| `READER` | languages, `crates/ryo/languages/go/src/fixtures/projects.rs:254` |
| `ReadableText` | `readable_text` at api.txt:744 |
| `Ready` | Variant of `PreparedShapes` at api.txt:670 |
| `RefusedManifest` | `ProjectAnswer` at api.txt:761 |
| `ResolvedTarget` | languages, `crates/ryo/languages/css/src/outbound/syntax/adapters/cssparser/writer/service.rs:59` |
| `ReturnUndefined` | Variant of `FlowStepKind` at api.txt:590 |
| `SameAs` | Variant of `ShapeStep` at api.txt:685 |
| `SegmentSeparator` | `LastSegment` at api.txt:231 |
| `ShapeClass` | `child_class` at api.txt:688 |
| `ShapeClasses` | `Ready` at api.txt:670 |
| `ShapeExtent` | `prepare_shapes` at api.txt:690 |
| `ShapeKey` | languages, `crates/ryo/languages/typescript/src/domain/shapes/service.rs:12` |
| `ShapeStep` | `prepare_shapes` at api.txt:690 |
| `ShapesService` | Receiver for `child_class` in languages, `crates/ryo/languages/typescript/src/domain/shapes/service.rs:12` |
| `Spelling` | `DeclaredColumn` at api.txt:237 |
| `Statement` | Variant of `FlowStepKind` at api.txt:588 |
| `StepOrdinal` | languages, `crates/ryo/languages/typescript/src/outbound/syntax/adapters/oxc_parser/flow/service.rs:11` |
| `SymbolTableService` | Receiver for `clear_symbols` in inbound/lint, `crates/ryo/crates/executor/src/check_session.rs:1617` |
| `SymbolText` | `text_of` at api.txt:714 |
| `TargetReach` | languages, `crates/ryo/languages/html/src/domain/bases/service.rs:16` |
| `TargetsService` | Receiver for `reach_of` in languages, `crates/ryo/languages/html/src/domain/bases/service.rs:16` |
| `Throw` | Variant of `FlowStepKind` at api.txt:595 |
| `Twice` | Variant of `FixedNamesError` at api.txt:346 |
| `UNAVAILABLE_CAPABILITY` | application/execute, `crates/ryo/crates/executor/src/reader_run/packet.rs:215` |
| `Unbuilt` | Variant of `ShapeStep` at api.txt:684 |
| `Unclassed` | Variant of `ShapeClass` at api.txt:675 |
| `Unreachable` | Variant of `FlowEdgeKind` at api.txt:582 |
| `WRITTEN_DIGITS_BYTES` | languages, `crates/ryo/languages/typescript/src/domain/syntax/service.rs:110` |
| `Why` | languages, `crates/ryo/languages/css/src/fixtures/relations.rs:8` |
| `WrittenTarget` | languages, `crates/ryo/languages/css/src/outbound/syntax/adapters/cssparser/writer/service.rs:89` |
| `adopt` | languages, `crates/ryo/languages/rust/src/outbound/syntax/adapters/ra_ap_syntax/writer.rs:33` |
| `begin_name` | languages, `crates/ryo/languages/rust/src/domain/attribute_paths/service.rs:59` |
| `binary64_text` | languages, `crates/ryo/languages/python/src/domain/literal_facts/service.rs:155` |
| `child_class` | languages, `crates/ryo/languages/typescript/src/domain/shapes/service.rs:12` |
| `clear_keys` | languages, `crates/ryo/languages/python/src/domain/key_facts/service.rs:15` |
| `clear_shapes` | languages, `crates/ryo/languages/rust/src/domain/model/service.rs:8` |
| `clear_symbols` | inbound/lint, `crates/ryo/crates/executor/src/check_session.rs:1617` |
| `decoded_at` | languages, `crates/ryo/languages/rust/src/domain/fact_extraction/service.rs:145` |
| `derived_of` | application/execute, `crates/ryo/crates/execution_domain/src/domain/spelling/service.rs:64` |
| `diagnostic_count` | languages, `crates/ryo/languages/rust/src/domain/fact_extraction/service.rs:58` |
| `end_at` | languages, `crates/ryo/languages/rust/src/domain/file_view/macros.rs:136` |
| `end_name` | languages, `crates/ryo/languages/rust/src/domain/attribute_paths/service.rs:66` |
| `end_of` | languages, `crates/ryo/languages/rust/src/domain/file_view/service.rs:25` |
| `exact_digits` | languages, `crates/ryo/languages/python/src/domain/literal_facts/service.rs:125` |
| `fill_key` | languages, `crates/ryo/languages/python/src/inbound/contracts/walk/fillers.rs:197` |
| `first_token_text` | languages, `crates/ryo/languages/rust/src/domain/syntax/service.rs:302` |
| `flags_at` | languages, `crates/ryo/languages/rust/src/domain/syntax/service.rs:39` |
| `flow_edge_word` | languages, `crates/ryo/languages/typescript/src/domain/relations/collections/relations/flow_edge/item.rs:24` |
| `flow_step_word` | languages, `crates/ryo/languages/typescript/src/domain/relations/collections/relations/flow_step/item.rs:25` |
| `has_noted_words` | languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:301` |
| `intern_derived` | languages, `crates/ryo/languages/go/src/domain/manifests/collections/manifests/source_dependency/item.rs:25` |
| `intern_key` | languages, `crates/ryo/languages/typescript/src/domain/relations/collections/relations/expression_shape/item.rs:40` |
| `kind_at` | languages, `crates/ryo/languages/rust/src/domain/fact_extraction/service.rs:158` |
| `last_at` | languages, `crates/ryo/languages/rust/src/domain/syntax/service.rs:128` |
| `lossless_decoded_token` | languages, `crates/ryo/languages/markdown/src/outbound/syntax/adapters/pulldown_cmark/adapter.rs:346` |
| `lossless_enter` | languages, `crates/ryo/languages/markdown/src/outbound/syntax/adapters/pulldown_cmark/adapter.rs:315` |
| `lossless_leave` | languages, `crates/ryo/languages/toml/src/outbound/syntax/adapters/toml_parser/writer/service.rs:339` |
| `lossless_token` | languages, `crates/ryo/languages/markdown/src/outbound/syntax/adapters/pulldown_cmark/adapter.rs:336` |
| `manifest_names` | application/execute, `crates/ryo/crates/executor/src/check_session/linked.rs:55` |
| `mark_expansion` | languages, `crates/ryo/languages/rust/src/outbound/syntax/adapters/ra_ap_syntax/writer.rs:34` |
| `name_count` | application/execute, `crates/ryo/crates/executor/src/reader_run/packet.rs:443` |
| `note_of` | languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:312` |
| `note_word` | languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:302` |
| `ordinal_at` | languages, `crates/ryo/languages/typescript/src/domain/syntax/reading.rs:162` |
| `parent_at` | languages, `crates/ryo/languages/rust/src/domain/syntax/service.rs:122` |
| `places_of` | application/execute, `crates/ryo/crates/execution_domain/src/domain/spelling/service.rs:55` |
| `primary_role_from_manifests` | languages, `crates/ryo/languages/css/src/inbound/contracts/project/contract.rs:35` |
| `property_at` | languages, `crates/ryo/languages/rust/src/domain/numeric_literals/service.rs:28` |
| `push_key_word` | languages, `crates/ryo/languages/typescript/src/domain/shapes/service.rs:24` |
| `push_name` | languages, `crates/ryo/languages/rust/src/domain/imports/service.rs:29` |
| `push_shape_word` | languages, `crates/ryo/languages/typescript/src/domain/shapes/service.rs:12` |
| `push_span` | languages, `crates/ryo/languages/rust/src/domain/attribute_paths/service.rs:63` |
| `push_text` | languages, `crates/ryo/languages/rust/src/domain/imports/service.rs:32` |
| `reach_of` | languages, `crates/ryo/languages/html/src/domain/bases/service.rs:16` |
| `readable_text` | languages, `crates/ryo/languages/css/src/outbound/syntax/adapters/cssparser/adapter.rs:142` |
| `reads_manifests` | languages, `crates/ryo/languages/go/src/inbound/contracts/project/contract.rs:145` |
| `resolve_target` | languages, `crates/ryo/languages/css/src/outbound/syntax/adapters/cssparser/writer/service.rs:89` |
| `set_note` | languages, `crates/ryo/languages/rust/src/domain/declarations/service.rs:313` |
| `shape_class_at` | languages, `crates/ryo/languages/rust/src/domain/relations/collections/relations/expression_shape/item.rs:24` |
| `start_at` | languages, `crates/ryo/languages/rust/src/domain/file_view/macros.rs:135` |
| `text_at` | languages, `crates/ryo/languages/rust/src/domain/file_view/macros.rs:141` |
| `vocabulary_symbol` | languages, `crates/ryo/languages/typescript/src/domain/syntax/reading.rs:67` |

The manifest declares zero features. All test inputs, cases and mocks are private to the test targets.
