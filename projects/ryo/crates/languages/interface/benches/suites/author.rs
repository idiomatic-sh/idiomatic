//! Replay and synthetic growth workloads for `author`.

use crate::author_fixture;
use crate::connection_fake::DiagnosticBatch;
use crate::language_capture;
use crate::language_capture::{AuthorObserved, AuthorPrepared, FixtureEvent, FixtureFile};
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort;
use ryo_language::author::concepts::{
    kind_index::{self, interface::KindIndexServicePort as _},
    token_words::{self, interface::TokenWordsServicePort as _, types::TokenSpelling},
};
use ryo_language::{
    Builders as _, ByteSlice, CellWord, Count, Decoded as _, DecodedText, Dictionaries,
    ElementReads as _, Elements, ExpansionId, ExpansionMarks as _, FieldCode, FileDiagnostics,
    FileId, FilePath, FileTrees, FilesServicePort as _, Flag, FloatBits, FloatBuffer, Flow as _,
    FlowEdgeKind, FlowStepKind, InternedKey, KeyBatch, KeyBatches as _, Keys as _, KindBits,
    ManifestName, NameNote, NameText, Names as _, Noted, Notes as _, ObservedEntries,
    ObservedEntryState, Offset, PlaceLookup, Position, PreparedShapes, PrimaryFileRole,
    ProjectContextServicePort as _, ProjectInputsServicePort as _, PropertyId, ReportText,
    RetainedKeyIndex, ShapeClass, ShapeClassesServicePort as _, ShapeExtent, ShapeIndex, ShapeStep,
    ShapeWord, ShapesServicePort as _, SourcePath, StructuralKeySlot, Symbol, SymbolTable as _,
    SymbolText, Symbols, TableBuilder, TargetReach, Targets as _, Trees as _, WrittenTarget,
};
use ryo_relations::cells::types::{Name, PlaceNumber, TextHash};
use ryo_relations::rows::interface::RowsServicePort;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;

pub(crate) mod keys {
    //! Reverse structural key classification.

    use crate::author_fixture;
    use crate::language_capture;
    use instrumentation::Off;
    use ryo_language::{
        Count, ElementReads as _, Elements, KeyBatch, KeyBatches as _, Position, RetainedKeyIndex,
        ShapeWord, StructuralKeySlot, Symbols,
    };
    use ryo_replay::{
        Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
        ReplayError,
    };
    /// Reverse structural keys of one captured file, checked against the pinned class vector.
    pub(crate) struct KeyReplay<const CLEAR: bool = false>;
    impl<const CLEAR: bool> ReplayCase<RecordingKit> for KeyReplay<CLEAR> {
        const OPERATION: OperationId = OperationId::new(if CLEAR {
            "language.keys.clear"
        } else {
            "language.keys.classify"
        });
        type Prepared = (
            Elements,
            RetainedKeyIndex<Position, ShapeWord>,
            Vec<StructuralKeySlot>,
            Count,
            ComponentKit,
        );
        type Output<'a> = (KeyBatch, &'a [StructuralKeySlot]);
        type Expected = Vec<Option<u32>>;
        fn prepare(
            capture: &Capture,
            kit: RecordingKit,
        ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
            language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
            let (file, expected) = language_capture::shape_input(capture)?;
            let mut elements = Elements::default();
            super::populate_file(&mut elements, &mut Symbols::default(), &file);
            let count = Count::from(author_fixture::reads().positions(&elements).count());
            Ok(Preparation {
                prepared: (
                    elements,
                    RetainedKeyIndex::default(),
                    Vec::new(),
                    count,
                    kit.at_point(if CLEAR {
                        "ryo_language::author::concepts::keys::service::KeysService.clear_keys"
                    } else {
                        "language.keys.classify"
                    }),
                ),
                expected,
            })
        }
        fn run((elements, index, classes, count, kit): &mut Self::Prepared) -> Self::Output<'_> {
            let keys = ryo_language::author::concepts::keys::factory::new(kit.clone());
            let state = ryo_language::author::concepts::key_classes::factory::new(
                kit.clone(),
                keys.clone(),
                index,
                classes,
                |at, index, assigned| {
                    language_capture::describe_key(&keys, elements, at, index, assigned)
                },
            )
            .classify(*count);
            (state, classes)
        }
        fn verify<'a>(
            expected: &Self::Expected,
            (state, classes): Self::Output<'a>,
            checks: &mut OracleChecks,
        ) where
            Self::Prepared: 'a,
        {
            checks.check(
                "complete",
                (state == KeyBatch::Complete)
                    .then_some(())
                    .ok_or_else(|| ReplayError::new("incomplete key pass")),
            );
            checks.check(
                "representatives",
                language_capture::verify_keys(classes, expected),
            );
        }
    }
}
/// Runs `BuildersService` events for one file into `elements` and `symbols`.
fn populate_file(elements: &mut Elements, symbols: &mut Symbols, file: &FixtureFile) {
    let builders = author_fixture::writer(Off);
    builders.clear_elements(elements);
    let mut table =
        builders.table_builder(elements, symbols, ByteSlice::from(file.source.as_slice()));
    for event in &file.events {
        match event {
            FixtureEvent::EnterNode { kind, start } => {
                builders.enter_node(&mut table, KindBits::from(*kind), Offset::from(*start));
            }
            FixtureEvent::Token { kind, start, end } => {
                builders.token(
                    &mut table,
                    KindBits::from(*kind),
                    Offset::from(*start),
                    Offset::from(*end),
                );
            }
            FixtureEvent::DecodedToken {
                kind,
                start,
                end,
                decoded,
            } => {
                builders.decoded_token(
                    &mut table,
                    KindBits::from(*kind),
                    Offset::from(*start),
                    Offset::from(*end),
                    NameText::from(decoded.as_str()),
                );
            }
            FixtureEvent::NodeProperty { property, value } => {
                builders.node_property(
                    &mut table,
                    PropertyId::from(*property),
                    NameText::from(value.as_str()),
                );
            }
            FixtureEvent::LeaveNode { end } => {
                builders.leave_node(&mut table, Offset::from(*end));
            }
            FixtureEvent::Diagnose {
                start,
                end,
                message,
            } => {
                builders.diagnose(
                    &mut table,
                    ReportText::from(message.as_str()),
                    Offset::from(*start),
                    Offset::from(*end),
                );
            }
        }
    }
}

/// Exercises `ShapesService` and `KeysService` over the built `elements` of one file.
pub(crate) fn index_shapes_and_keys(
    elements: &Elements,
    shapes: &mut ShapeIndex,
    keys: &mut RetainedKeyIndex<Position, u32>,
) -> (u64, u64) {
    let reads = author_fixture::reads();
    let shape_svc = ryo_language::factory::new(Off).shapes();
    let key_svc = ryo_language::author::concepts::keys::factory::new(Off);

    shape_svc.clear_shapes(shapes);
    let mut classed = 0_u64;
    let prepared = ryo_language::author::concepts::shape_classes::factory::new(
        Off,
        key_svc.clone(),
        author_fixture::reads(),
        |at, key| {
            let kind = reads.kind_at(elements, at);
            shape_svc.push_shape_word(key, ShapeWord::Kind(kind));
            for child in reads.children(elements, at) {
                if let ShapeClass::Class(rep) = shape_svc.child_class(key, child) {
                    shape_svc.push_shape_word(
                        key,
                        ShapeWord::Child {
                            field: FieldCode::NO_FIELD,
                            child: rep,
                        },
                    );
                } else {
                    let text = reads.text_at(elements, child);
                    if text != Symbol::NO_SYMBOL {
                        shape_svc.push_shape_word(key, ShapeWord::Identifier(text));
                    }
                }
            }
            ShapeStep::Built
        },
    )
    .prepare_shapes(shapes, elements, ShapeExtent::OwnTree);
    if let PreparedShapes::Ready(classes) = prepared {
        for pos in reads.positions(elements) {
            let class = shape_svc.shape_class_at(&classes, pos);
            if matches!(class, ShapeClass::Class(_)) {
                classed = classed.saturating_add(1_u64);
            }
        }
    }

    let mut distinct = 0_u64;
    for pos in reads.positions(elements) {
        key_svc.clear_keys(keys);
        let kind_word = u32::from(u16::from(reads.kind_at(elements, pos)));
        let _push_kind = key_svc.push_key_word(keys, kind_word);
        let text_word = u32::from(reads.text_at(elements, pos));
        let _push_text = key_svc.push_key_word(keys, text_word);
        let rep = key_svc.intern_key(keys, pos);
        if rep == InternedKey::Representative(pos) {
            distinct = distinct.saturating_add(1_u64);
        }
    }
    (classed, distinct)
}

/// Verifies per-element structural reads, composite names, notes, and decoded lookups for one file.
fn verify_file_elements(elements: &Elements, symbols: &mut Symbols, source: ByteSlice<'_>) {
    let reads = author_fixture::reads();
    let sym_svc = author_fixture::table();
    let name_svc = author_fixture::names();
    let note_svc = ryo_language::author::concepts::notes::factory::new(Off);
    let decoded_svc = ryo_language::factory::new(Off).decoded();

    let reports = reads.diagnostics(elements).count();
    let expected = usize::from(reads.diagnostic_count(elements));
    assert_eq!(
        expected, reports,
        "diagnostic_count matches diagnostics iterator length"
    );
    let mut noted_any = false;
    let total_elements = u32::from(reads.end_of(elements));
    for pos in reads.positions(elements) {
        let start = reads.start_at(elements, pos);
        let end = reads.end_at(elements, pos);
        assert!(
            u32::from(start) <= u32::from(end),
            "element span start precedes or equals end"
        );
        let flags = reads.flags_at(elements, pos);
        let last = reads.last_at(elements, pos);
        assert!(
            u32::from(last) >= u32::from(pos) && u32::from(last) <= total_elements,
            "last_at bounds subtree within element table"
        );
        let ordinal = reads.ordinal_at(elements, pos);
        assert!(
            u32::from(ordinal) <= total_elements,
            "ordinal_at stays within element table"
        );
        let parent = reads.parent_at(elements, pos);
        assert!(
            u32::from(parent) <= u32::from(pos),
            "parent_at precedes or equals child position"
        );
        let first_tok = reads.first_token_text(elements, pos);
        assert_eq!(
            (flags, first_tok),
            (
                reads.flags_at(elements, pos),
                reads.first_token_text(elements, pos)
            ),
            "flags_at and first_token_text are deterministic"
        );
        let text = reads.text_at(elements, pos);
        if text != Symbol::NO_SYMBOL {
            let start_name = name_svc.begin_name(symbols);
            name_svc.push_name(symbols, source, text);
            name_svc.push_text(symbols, NameText::from("::ref"));
            let composite = name_svc.end_name(symbols, source, start_name);
            note_svc.note_word(symbols, CellWord::from(u64::from(u32::from(composite))));
            noted_any = true;
            assert!(
                matches!(
                    sym_svc.text_of(symbols, source, composite),
                    SymbolText::Text(spelled) if <&str>::from(spelled).ends_with("::ref")
                ),
                "composite symbol text preserves appended suffix"
            );
        }
        let decoded: DecodedText<'_> = decoded_svc.decoded_at(elements, pos);
        assert!(
            matches!(decoded, DecodedText::Unrecorded | DecodedText::Text(_)),
            "decoded_at yields a valid DecodedText variant"
        );
        let prop: DecodedText<'_> = decoded_svc.property_at(elements, pos, PropertyId::from(8_u16));
        assert!(
            matches!(prop, DecodedText::Unrecorded | DecodedText::Text(_)),
            "property_at yields a valid DecodedText variant"
        );
    }
    if noted_any {
        let noted = note_svc.has_noted_words(symbols);
        assert_eq!(
            noted,
            Noted::Words,
            "has_noted_words reports Words after note_word"
        );
    }
}

/// Exercises `NamesService`, `NotesService`, `SymbolTableService`, `TargetsService`,
/// `DecodedService`, and `FlowService` for one corpus file.
fn exercise_file_services(
    elements: &Elements,
    symbols: &mut Symbols,
    file: &FixtureFile,
    fixed_names: &[String],
) -> (u64, u64, u64) {
    let sym_svc = author_fixture::table();
    let note_svc = ryo_language::author::concepts::notes::factory::new(Off);
    let target_svc = ryo_language::author::concepts::targets::factory::new(Off);
    let decoded_svc = ryo_language::factory::new(Off).decoded();
    let flow_svc = ryo_language::author::concepts::flow::factory::new(Off);
    let source = ByteSlice::from(file.source.as_slice());

    for (idx, fixed) in fixed_names.iter().enumerate() {
        let code = KindBits::from(u16::try_from(idx).unwrap_or(u16::MAX));
        let sym = sym_svc.vocabulary_symbol(symbols, source, code, NameText::from(fixed.as_str()));
        let interned = sym_svc.intern_derived(symbols, source, NameText::from(fixed.as_str()));
        assert_eq!(
            interned, sym,
            "fixed and derived spellings must share a symbol"
        );
        let expected_note = NameNote::from(u32::try_from(idx).unwrap_or(u32::MAX));
        note_svc.set_note(symbols, sym, expected_note);
        let assigned = note_svc.note_of(symbols, sym);
        assert_eq!(
            assigned, expected_note,
            "note_of returns note stored by set_note"
        );
    }

    verify_file_elements(elements, symbols, source);

    let mut inside_targets = 0_u64;
    let located = SourcePath::from(file.path.as_str());
    for target in &file.targets {
        let written = WrittenTarget(NameText::from(target.as_str()));
        if target_svc.reach_of(written) == TargetReach::Inside {
            inside_targets = inside_targets.saturating_add(1_u64);
        }
        let resolved = target_svc.resolve_target(located, written);
        assert!(
            !resolved.as_ref().is_empty(),
            "resolve_target yields non-empty path"
        );
    }

    let mut exact_floats = 0_u64;
    let mut float_buf = FloatBuffer::default();
    for (written, bits_raw) in &file.floats {
        let bits = FloatBits::from(*bits_raw);
        let canonical = decoded_svc.binary64_text(bits, &mut float_buf);
        assert!(
            !<&str>::from(canonical).is_empty(),
            "binary64_text produces non-empty canonical spelling"
        );
        if decoded_svc.exact_digits(NameText::from(written.as_str()), bits) == Flag::Raised {
            exact_floats = exact_floats.saturating_add(1_u64);
        }
    }

    let edge_word = flow_svc.flow_edge_word(FlowEdgeKind::Normal);
    let step_word = flow_svc.flow_step_word(FlowStepKind::Statement);
    let flow_words =
        u64::from(!<&str>::from(edge_word).is_empty() && !<&str>::from(step_word).is_empty());

    (inside_targets, exact_floats, flow_words)
}

/// Emits a filler token across uncovered source gaps for lossless tree coverage.
fn emit_gap(builder: &mut TableBuilder<'_>, from: Offset, to: Offset) {
    author_fixture::writer(Off).token(builder, KindBits::from(3_u16), from, to);
}

/// Builds a scratch lossless tree, attaches a formatted scalar property, and exercises expansion marks.
fn build_lossless_scratch(
    scratch_elements: &mut Elements,
    scratch_symbols: &mut Symbols,
    source: ByteSlice<'_>,
    source_len: usize,
) -> Offset {
    let builders = author_fixture::writer(Off);
    let marks = author_fixture::marks(Off);
    let mut trees_svc = ryo_language::author::concepts::trees::factory::new(
        Off,
        author_fixture::writer(Off),
        emit_gap,
    );
    let end_offset = Offset::from(u32::try_from(source_len).unwrap_or(u32::MAX));
    let mid_offset = Offset::from(u32::from(end_offset).min(1_u32));
    let mut tb = builders.table_builder(scratch_elements, scratch_symbols, source);

    {
        let mut lossless = trees_svc.lossless(&mut tb, Offset::from(0_u32));
        trees_svc.lossless_enter(&mut lossless, KindBits::from(0_u16), Offset::from(0_u32));
        trees_svc.lossless_token(
            &mut lossless,
            KindBits::from(1_u16),
            Offset::from(0_u32),
            mid_offset,
        );
        trees_svc.lossless_decoded_token(
            &mut lossless,
            KindBits::from(2_u16),
            mid_offset,
            end_offset,
            NameText::from("decoded"),
        );
        trees_svc.fill_to(&mut lossless, end_offset);
        trees_svc.lossless_leave(&mut lossless, end_offset);
    }
    builders.enter_node(&mut tb, KindBits::from(0_u16), Offset::from(0_u32));
    let formatted = builders.node_property_fmt(
        &mut tb,
        PropertyId::from(1_u16),
        format_args!("fmt-{source_len}"),
    );
    assert_eq!(formatted, Ok(()), "node_property_fmt succeeds on open node");
    builders.leave_node(&mut tb, mid_offset);
    marks.adopt(&mut tb, Position::from(0_u32));
    builders.token(
        &mut tb,
        KindBits::from(1_u16),
        Offset::from(0_u32),
        mid_offset,
    );
    marks.release(&mut tb);
    marks.mark_expansion(
        &mut tb,
        Position::from(0_u32),
        Position::from(0_u32),
        ExpansionId::from(1_u32),
    );
    mid_offset
}

/// Exercises remaining language author contracts (`Builders::node_property_fmt`, `ExpansionMarks`,
/// `FilesServicePort`, `Names::{derived_of,places_of,push_span}`, `ProjectContextServicePort::{receipt,state}`,
/// `SymbolTable::{clear_symbols,place_of}`, and `Trees`) on scratch buffers without altering
/// oracle counts.
fn exercise_author_contract_coverage(file: &FixtureFile) {
    let decoded_svc = ryo_language::factory::new(Off).decoded();
    let reads = author_fixture::reads();
    let files_svc = ryo_language::factory::new(Off).files();
    let name_svc = author_fixture::names();
    let project_ctx = ryo_language::factory::new(Off).context();
    let sym_svc = author_fixture::table();
    let mut trees_svc = ryo_language::author::concepts::trees::factory::new(
        Off,
        author_fixture::writer(Off),
        emit_gap,
    );

    let source = ByteSlice::from(file.source.as_slice());
    let readable = trees_svc.readable_text(source);
    assert!(
        <&str>::from(readable.0).len() <= file.source.len(),
        "readable_text prefix cannot exceed raw source bytes"
    );
    let role = files_svc.primary_role_from_manifests(
        SourcePath::from(file.path.as_str()),
        [ManifestName::literal(b"Cargo.toml")].into_iter(),
    );
    let expected_role = if file.path.rsplit('/').next() == Some("Cargo.toml") {
        PrimaryFileRole::Configuration
    } else {
        PrimaryFileRole::Source
    };
    assert_eq!(
        role, expected_role,
        "primary_role_from_manifests classifies manifest vs source role"
    );
    let observed_entries = ObservedEntries::default();
    let receipt = project_ctx.receipt(&observed_entries);
    assert_eq!(receipt, [], "empty receipt");
    let unobserved = FilePath::default();
    let state = project_ctx.state(&observed_entries, &unobserved);
    assert_eq!(state, ObservedEntryState::Unknown, "absent path");

    let mut scratch_elements = Elements::default();
    let mut scratch_symbols = Symbols::default();
    sym_svc.clear_symbols(&mut scratch_symbols);
    let mid_offset = build_lossless_scratch(
        &mut scratch_elements,
        &mut scratch_symbols,
        source,
        file.source.len(),
    );
    let scratch_end = reads.end_of(&scratch_elements);
    assert!(
        u32::from(scratch_end) >= 4_u32,
        "lossless scratch build records root, tokens, and property node"
    );
    let expected_prop = format!("fmt-{}", file.source.len());
    let has_formatted_prop = reads.positions(&scratch_elements).any(|pos| {
        decoded_svc.property_at(&scratch_elements, pos, PropertyId::from(1_u16))
            == DecodedText::Text(NameText::from(expected_prop.as_str()))
    });
    assert!(
        has_formatted_prop,
        "node_property_fmt scalar value round-trips via decoded::property_at"
    );
    let start = name_svc.begin_name(&scratch_symbols);
    name_svc.push_span(
        &mut scratch_symbols,
        source,
        Offset::from(0_u32),
        mid_offset,
    );
    name_svc.push_text(&mut scratch_symbols, NameText::from("::span"));
    let span_sym = name_svc.end_name(&mut scratch_symbols, source, start);
    assert_ne!(
        span_sym,
        Symbol::NO_SYMBOL,
        "push_span + push_text interns a non-empty derived symbol"
    );
    assert!(
        matches!(
            sym_svc.text_of(&scratch_symbols, source, span_sym),
            SymbolText::Text(spelled) if <&str>::from(spelled).ends_with("::span")
        ),
        "derived symbol text ends with appended ::span suffix"
    );
    let derived = name_svc.derived_of(&scratch_symbols);
    assert!(
        derived.as_ref().len() >= "::span".len(),
        "derived arena retains pushed span + suffix bytes"
    );
    let places = name_svc.places_of(&scratch_symbols);
    let expected_place = places
        .first()
        .copied()
        .map_or(PlaceLookup::NoFilePlace, PlaceLookup::Found);
    let place = sym_svc.place_of(
        Name {
            hash: TextHash::from(0_u64),
            place: PlaceNumber::from(0_u32),
        },
        places,
        &scratch_symbols,
    );
    assert_eq!(
        place, expected_place,
        "place_of resolves place 0 against places_of slice"
    );
}

/// Replay language author across all files in each of the four standard corpora.
pub(crate) struct AuthorReplay;

impl<I: Instruments> ReplayCase<I> for AuthorReplay {
    const OPERATION: OperationId = OperationId::new("language.author.build_and_index");
    type Prepared = AuthorPrepared;
    type Expected = AuthorObserved;
    type Output<'a> = AuthorObserved;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = language_capture::decode_capture(capture)?;
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
        let expected = AuthorObserved::expected(&fixture);
        Ok(Preparation {
            prepared: AuthorPrepared::from(fixture),
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reads = author_fixture::reads();
        let name_svc = author_fixture::names();

        let kinds = kind_index::factory::new(Off)
            .collect_names(["root", "leaf"].into_iter().map(NameText::from));
        assert_eq!(kinds.0, ["root", "leaf"].map(NameText::from));
        let mut vocabulary = Symbols::default();
        let source = ByteSlice::from(&b"root"[..]);
        let root = author_fixture::table().intern_source(
            &mut vocabulary,
            source,
            Offset::from(0),
            Offset::from(4),
        );
        assert_eq!(root, Symbol::from(0_u32));
        let mut buffer = Vec::new();
        let batch = token_words::factory::new(author_fixture::table(), Off).collect_words(
            &mut vocabulary,
            source,
            kinds.0.iter().copied().map(TokenSpelling::Text),
            &mut buffer,
        );
        assert_eq!(batch, [Symbol::from(0_u32), Symbol::from(1_u32)]);
        let mut observed = AuthorObserved::default();
        for file in &state.fixture.files {
            populate_file(&mut state.elements, &mut state.symbols, file);
            let file_elements = u64::from(u32::from(reads.end_of(&state.elements)));
            observed.elements = observed.elements.saturating_add(file_elements);

            let (classed, distinct) =
                index_shapes_and_keys(&state.elements, &mut state.shapes, &mut state.keys);
            observed.shape_classes = observed.shape_classes.saturating_add(classed);
            observed.keys_distinct = observed.keys_distinct.saturating_add(distinct);

            let (inside, exact, flow) = exercise_file_services(
                &state.elements,
                &mut state.symbols,
                file,
                &state.fixture.fixed_names,
            );
            observed.inside_targets = observed.inside_targets.saturating_add(inside);
            observed.exact_floats = observed.exact_floats.saturating_add(exact);
            observed.flow_words = observed.flow_words.saturating_add(flow);
            let file_symbols =
                u64::try_from(usize::from(name_svc.name_count(&state.symbols))).unwrap_or(u64::MAX);
            observed.symbols = observed.symbols.saturating_add(file_symbols);
        }
        if let Some(first_file) = state.fixture.files.first() {
            exercise_author_contract_coverage(first_file);
        }
        observed
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (name, wanted, observed) in expected.comparisons(actual) {
            checks.check(
                name,
                (wanted == observed).then_some(()).ok_or_else(|| {
                    ReplayError::new(format!(
                        "author {name} mismatch: expected {wanted}, observed {observed}"
                    ))
                }),
            );
        }
    }
}

/// Project the captured parser diagnostic of the last file in each corpus.
pub(crate) struct DiagnosticsReplay;
impl<D: Dictionaries, T: FileTrees> ReplayCase<RecordingKit, (ComponentKit, D, T)>
    for DiagnosticsReplay
{
    const OPERATION: OperationId = OperationId::new("language.diagnostics.rows");
    type Prepared = (
        T::File,
        FileId,
        Dictionary,
        DiagnosticBatch,
        ComponentKit,
        D,
    );
    type Output<'a> = (&'a DiagnosticBatch, &'a Dictionary);
    type Expected = Vec<String>;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            1,
        )?;

        let (tree, id, expected) = crate::connection_fake::diagnostic_input(&trees, capture)?;
        let words = dictionaries.layer(&FrozenDictionary::default());
        Ok(Preparation {
            prepared: (
                tree,
                id,
                words,
                DiagnosticBatch::default(),
                kit,
                dictionaries,
            ),
            expected,
        })
    }
    fn run((tree, file, words, rows, kit, dictionaries): &mut Self::Prepared) -> Self::Output<'_> {
        let service = ryo_language::author::concepts::diagnostics::factory::new(
            kit.clone(),
            dictionaries.clone(),
            ryo_relations::cells::factory::new(Off),
        );
        for row in service.write_diagnostics(FileDiagnostics::from(tree.as_ref()), *file, words) {
            RowsServicePort::write(rows, row);
        }
        (rows, words)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (rows, words) = actual;
        checks.check(
            "diagnostic-rows",
            rows.decoded(words).and_then(|decoded| {
                (decoded == *expected)
                    .then_some(())
                    .ok_or_else(|| ReplayError::new("diagnostic IDs, spans or spellings differ"))
            }),
        );
        checks.check(
            "complete-batch",
            (!rows.incomplete)
                .then_some(())
                .ok_or_else(|| ReplayError::new("unexpected partial report")),
        );
    }
}

/// Build the cold shape index of the largest complete captured event stream.
pub(crate) struct ShapeReplay<const SELECT: bool = false, const CLEAR: bool = false>;
impl<const SELECT: bool, const CLEAR: bool> ReplayCase<RecordingKit>
    for ShapeReplay<SELECT, CLEAR>
{
    const OPERATION: OperationId = OperationId::new(if CLEAR {
        "language.shapes.clear"
    } else if SELECT {
        "language.project_inputs.shapes"
    } else {
        "language.shapes.index"
    });
    type Prepared = (Elements, ShapeIndex, ComponentKit);
    type Output<'a> = (&'a Elements, PreparedShapes<'a>);
    type Expected = Vec<Option<u32>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let (file, expected) = language_capture::shape_input(capture)?;
        let mut elements = Elements::default();
        populate_file(&mut elements, &mut Symbols::default(), &file);
        let point = if CLEAR {
            "ryo_language::author::concepts::shapes::service::ShapesService.clear_shapes"
        } else if SELECT {
            "ryo_language::project::concepts::inputs::service::ProjectInputsService.shapes"
        } else {
            "language.shapes.index"
        };
        let index = ShapeIndex::default();
        if CLEAR {
            let _empty = ryo_language::author::concepts::shape_classes::factory::new(
                Off,
                ryo_language::author::concepts::keys::factory::new(Off),
                author_fixture::reads(),
                |_, _| ShapeStep::Unbuilt,
            )
            .prepare_shapes(&index, &Elements::default(), ShapeExtent::Table);
        }
        Ok(Preparation {
            prepared: (elements, index, kit.at_point(point)),
            expected,
        })
    }
    fn run((elements, index, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let reads = author_fixture::reads();
        let shapes = ryo_language::factory::new(kit.clone()).shapes();
        if CLEAR {
            shapes.clear_shapes(index);
        }
        let classes = ryo_language::author::concepts::shape_classes::factory::new(
            kit.clone(),
            ryo_language::author::concepts::keys::factory::new(Off),
            author_fixture::reads(),
            |at, key| {
                shapes.push_shape_word(key, ShapeWord::Kind(reads.kind_at(elements, at)));
                for child in reads.children(elements, at) {
                    if let ShapeClass::Class(rep) = shapes.child_class(key, child) {
                        shapes.push_shape_word(
                            key,
                            ShapeWord::Child {
                                field: FieldCode::NO_FIELD,
                                child: rep,
                            },
                        );
                    }
                }
                ShapeStep::Built
            },
        )
        .prepare_shapes(index, elements, ShapeExtent::OwnTree);
        (elements, classes)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (elements, classes): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "representatives",
            language_capture::verify_shapes(elements, classes, expected),
        );
    }
}

/// One parser input, including empty files and malformed byte sequences.
pub(crate) struct PrefixReplay<const INPUT: usize>;
impl<const INPUT: usize> ReplayCase<RecordingKit> for PrefixReplay<INPUT> {
    const OPERATION: OperationId = OperationId::new(match INPUT {
        0 => "language.source.complete",
        1 => "language.source.invalid",
        _ => "language.source.empty",
    });
    type Prepared = (Vec<u8>, ComponentKit);
    type Output<'a> = &'a str;
    type Expected = String;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        Ok(Preparation {
            prepared: (
                capture.file("source.bin")?.to_vec(),
                kit.at_point("language.source.prefix"),
            ),
            expected: String::from_utf8(capture.file("prefix.txt")?.to_vec())
                .map_err(|err| ReplayError::new(err.to_string()))?,
        })
    }
    fn run((bytes, kit): &mut Self::Prepared) -> Self::Output<'_> {
        ryo_language::author::concepts::trees::factory::new(
            kit.clone(),
            author_fixture::writer(Off),
            emit_gap,
        )
        .readable_text(ByteSlice::from(bytes.as_slice()))
        .0
        .into()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "prefix-bytes",
            (actual.as_bytes() == expected.as_bytes())
                .then_some(())
                .ok_or_else(|| ReplayError::new("UTF-8 prefix differs")),
        );
    }
}

impl Counterexample<AuthorReplay> for AuthorObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<AuthorReplay>::change(&mut self.elements)
    }
}
