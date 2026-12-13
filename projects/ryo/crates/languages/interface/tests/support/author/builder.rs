//! Prepare independent author requests, invoke the public author services and check their answers.
use crate::language_capture::check_operation_count;
use ryo_language::author::concepts::derived_symbol::interface::DerivedSymbolServicePort as _;
use ryo_language::author::concepts::project_context::service::ProjectReceiptService;
use ryo_language::author::concepts::symbol_table::service::DerivedSymbolService;
use ryo_language::connection::concepts::project_receipt::interface::ProjectReceiptServicePort as _;
use ryo_language::{
    EntryObservation, FilePath, ObservedEntries, ObservedEntryState, ProjectContextService,
};
use ryo_language::{FirstTokens as _, NameCompletion as _};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

use ryo_language::author::concepts::targets::service::TargetResolutionService;
use ryo_language::{NameText, ResolvedTarget, SourcePath, Targets as _, WrittenTarget};

/// Resolve a written link against the source path, retaining query and fragment exactly.
pub(crate) struct TargetReplay;

impl ReplayCase<RecordingKit> for TargetReplay {
    const OPERATION: OperationId = OperationId::new("language.targets.resolve");
    type Prepared = (String, String, ComponentKit);
    type Expected = Vec<u8>;
    type Output<'a> = ResolvedTarget;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let text = |path: &str| -> Result<String, ReplayError> {
            String::from_utf8(capture.file(path)?.to_vec())
                .map_err(|error| ReplayError::new(error.to_string()))
        };
        let kit = kit.at_point("ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target");
        Ok(Preparation {
            prepared: (
                text("source.txt.capture")?,
                text("target.txt.capture")?,
                kit,
            ),
            expected: capture.file("resolved.txt.capture")?.to_vec(),
        })
    }

    fn run((source, written, kit): &mut Self::Prepared) -> Self::Output<'_> {
        TargetResolutionService::new(kit).resolve_target(
            SourcePath::from(source.as_str()),
            WrittenTarget(NameText::from(written.as_str())),
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "resolved-target",
            (actual.as_ref().as_bytes() == expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("wrong link destination {actual:?}"))),
        );
    }
}

use ryo_language::author::concepts::notes::service::NoteAssignmentService;
use ryo_language::{NameNote, Noted, Notes as _, NotesService, Symbol, Symbols};

/// Assign the second captured note after seeding the first one outside the measured operation.
pub(crate) struct NoteReplay;

impl ReplayCase<RecordingKit> for NoteReplay {
    const OPERATION: OperationId = OperationId::new("language.notes.assign");
    type Prepared = (
        Symbols,
        Symbol,
        NameNote,
        NoteAssignmentService<NotesService, ComponentKit>,
    );
    type Expected = [u8; 6];
    type Output<'a> = &'a Symbols;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let &[seed, initial, index, value] = capture.file("writes.bin")? else {
            return Err(ReplayError::new(
                "expected two byte-sized symbol and note pairs",
            ));
        };
        let mut symbols = Symbols::default();
        NotesService.set_note(
            &mut symbols,
            Symbol::from(u32::from(seed)),
            NameNote::from(u32::from(initial)),
        );
        let expected = capture
            .file("notes.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected six indexed notes {error}")))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::notes::service::NoteAssignmentService.set_note",
        );
        let worker = NoteAssignmentService::new(NotesService, kit);
        Ok(Preparation {
            prepared: (
                symbols,
                Symbol::from(u32::from(index)),
                NameNote::from(u32::from(value)),
                worker,
            ),
            expected,
        })
    }

    fn run((symbols, name, value, worker): &mut Self::Prepared) -> Self::Output<'_> {
        worker.set_note(symbols, *name, *value);
        symbols
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let observed = [0_u32, 1, 2, 3, 4, 5]
            .map(|at| u32::from(NotesService.note_of(actual, Symbol::from(at))));
        checks.check(
            "indexed-notes",
            (observed == expected.map(u32::from))
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("observed indexed notes {observed:?}"))),
        );
        checks.check(
            "listed-words",
            (NotesService.has_noted_words(actual) == Noted::Nothing)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new("indexed note unexpectedly appended a listed word")
                }),
        );
    }
}

use ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService;
use ryo_language::{
    Builders as _, BuildersService, ByteSlice, ElementReads as _, ElementReadsService, Elements,
    ExpansionMarks as _, KindBits, Offset, Position, TableBuilder,
};

/// Host 1 has a nested token under child 2, then two direct tokens. The outer root is 0.
fn authored_host<'a>(
    elements: &'a mut Elements,
    symbols: &'a mut Symbols,
    source: &'a [u8; 3],
) -> TableBuilder<'a> {
    let mut builder =
        BuildersService.table_builder(elements, symbols, ByteSlice::from(source.as_slice()));
    for kind in [1_u16, 2, 3] {
        BuildersService.enter_node(&mut builder, KindBits::from(kind), Offset::from(0_u32));
    }
    let token = KindBits::from(4_u16);
    BuildersService.token(
        &mut builder,
        token,
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(1_u32));
    BuildersService.token(
        &mut builder,
        token,
        Offset::from(1_u32),
        Offset::from(2_u32),
    );
    BuildersService.token(
        &mut builder,
        token,
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(3_u32));
    BuildersService.leave_node(&mut builder, Offset::from(3_u32));
    builder
}

use ryo_language::author::concepts::builders::service::TableBuilderService;
use ryo_language::{Names as _, NamesService, ReportText};

/// Time only opening the new table. A subsequent write exposes retained rows and stale symbol slots.
pub(crate) struct ReopenReplay;

impl ReplayCase<RecordingKit> for ReopenReplay {
    const OPERATION: OperationId = OperationId::new("language.builders.reopen");
    type Prepared = (Elements, Symbols, [u8; 3], ComponentKit);
    type Expected = ([u8; 6], Vec<u8>);
    type Output<'a> = (&'a Elements, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let mut elements = Elements::default();
        let mut symbols = Symbols::default();
        let old = capture
            .file("old.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("old token request {error}")))?;
        let mut previous = authored_host(&mut elements, &mut symbols, old);
        BuildersService.diagnose(
            &mut previous,
            ReportText::from("old error"),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        if usize::from(ElementReadsService.diagnostic_count(&elements)) != 1
            || usize::from(NamesService.name_count(&symbols)) != 3
            || ElementReadsService.positions(&elements).count() != 6
        {
            return Err(ReplayError::new(
                "expected a diagnosed table with three token spellings",
            ));
        }
        let source = capture
            .file("source.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("new token request {error}")))?;
        let expected = capture
            .file("state.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("table state {error}")))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::builders::service::TableBuilderService.table_builder",
        );
        Ok(Preparation {
            prepared: (elements, symbols, source, kit),
            expected: (expected, capture.file("token.txt.capture")?.to_vec()),
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut writer = TableBuilderService::new(kit).table_builder(
            elements,
            symbols,
            ByteSlice::from(source.as_slice()),
        );
        BuildersService.token(
            &mut writer,
            KindBits::from(7_u16),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        (elements, symbols, source.as_slice())
    }
    fn verify<'a>(
        (state, expected): &Self::Expected,
        (elements, symbols, source): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let at = Position::from(0_u32);
        let [rows, diagnostics, names, kind, start, end] = *state;
        checks.check(
            "fresh-table",
            (ElementReadsService.positions(elements).count() == usize::from(rows)
                && usize::from(ElementReadsService.diagnostic_count(elements))
                    == usize::from(diagnostics)
                && usize::from(NamesService.name_count(symbols)) == usize::from(names)
                && ElementReadsService.kind_at(elements, at) == KindBits::from(u16::from(kind))
                && ElementReadsService.start_at(elements, at) == Offset::from(u32::from(start))
                && ElementReadsService.end_at(elements, at) == Offset::from(u32::from(end)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("unexpected retained state or token columns")),
        );
        let text = SymbolTableService.text_of(
            symbols,
            ByteSlice::from(source),
            ElementReadsService.text_at(elements, at),
        );
        checks.check(
            "token-text",
            match text {
                SymbolText::Text(value) if <&str>::from(value).as_bytes() == expected => Ok(()),
                other @ (SymbolText::Text(_) | SymbolText::NoBytes | SymbolText::NotUtf8) => Err(
                    ReplayError::new(format!("unexpected reopened token {other:?}")),
                ),
            },
        );
    }
}

use ryo_language::NameStart;
use ryo_language::author::concepts::names::service::NameCompletionService;

/// Complete a staged composite name after two prior internings.
pub(crate) struct CompleteNameReplay;

impl ReplayCase<RecordingKit> for CompleteNameReplay {
    const OPERATION: OperationId = OperationId::new("language.names.complete");
    type Prepared = (
        Symbols,
        [u8; 5],
        NameStart,
        NameCompletionService<NamesService, ComponentKit>,
    );
    type Expected = ([u8; 2], Vec<u8>, Vec<u8>);
    type Output<'a> = (Symbol, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let mut symbols = Symbols::default();
        let source: [u8; 5] = capture
            .file("source.txt.capture")?
            .try_into()
            .map_err(|error| {
                ReplayError::new(format!(
                    "expected two two-byte pieces and separator {error}"
                ))
            })?;
        let bytes = ByteSlice::from(source.as_slice());
        for member in ["prefix.txt.capture", "existing.txt.capture"] {
            let word = std::str::from_utf8(capture.file(member)?)
                .map_err(|error| ReplayError::new(error.to_string()))?;
            let _prior =
                SymbolTableService.intern_derived(&mut symbols, bytes, NameText::from(word));
        }
        let from = NamesService.begin_name(&symbols);
        NamesService.push_span(
            &mut symbols,
            bytes,
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        NamesService.push_text(&mut symbols, NameText::from("."));
        NamesService.push_span(
            &mut symbols,
            bytes,
            Offset::from(3_u32),
            Offset::from(5_u32),
        );
        let state = capture
            .file("result.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("symbol and count {error}")))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::names::service::NameCompletionService.end_name",
        );
        let worker = NameCompletionService::new(NamesService, kit);
        Ok(Preparation {
            prepared: (symbols, source, from, worker),
            expected: (
                state,
                capture.file("spelling.txt.capture")?.to_vec(),
                capture.file("retained.txt.capture")?.to_vec(),
            ),
        })
    }

    fn run((symbols, source, from, worker): &mut Self::Prepared) -> Self::Output<'_> {
        let symbol = worker.end_name(symbols, ByteSlice::from(source.as_slice()), *from);
        (symbol, symbols, source.as_slice())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_symbol(
            expected,
            actual,
            checks,
            "duplicate spelling must reuse the second symbol",
            "wrong spelling after completion",
            "staging bytes not restored",
        );
    }
}

/// Compare both the returned handle and the contents of the derived arena.
fn verify_symbol(
    (state, expected, retained): &([u8; 2], Vec<u8>, Vec<u8>),
    (symbol, symbols, source): (Symbol, &Symbols, &[u8]),
    checks: &mut OracleChecks,
    handle_error: &str,
    spelling_error: &str,
    arena_error: &str,
) {
    let [slot, count] = *state;
    checks.check(
        "symbol-and-count",
        (symbol == Symbol::from(u32::from(slot))
            && usize::from(NamesService.name_count(symbols)) == usize::from(count))
        .then_some(())
        .ok_or_else(|| ReplayError::new(handle_error)),
    );
    let spelling = SymbolTableService.text_of(symbols, ByteSlice::from(source), symbol);
    checks.check(
        "spelling",
        matches!(spelling,SymbolText::Text(text) if <&str>::from(text).as_bytes()==expected)
            .then_some(())
            .ok_or_else(|| ReplayError::new(spelling_error)),
    );
    checks.check(
        "retained-bytes",
        (<&[u8]>::from(NamesService.derived_of(symbols).as_slice()) == retained)
            .then_some(())
            .ok_or_else(|| ReplayError::new(arena_error)),
    );
}

/// Only adoption is timed. The subsequent write exposes the parent and next child ordinal.
pub(crate) struct AdoptionReplay;

impl ReplayCase<RecordingKit> for AdoptionReplay {
    const OPERATION: OperationId = OperationId::new("language.expansion.adopt");
    type Prepared = (Elements, Symbols, [u8; 3], ComponentKit);
    type Expected = [u8; 4];
    type Output<'a> = &'a Elements;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let source = capture
            .file("source.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected three tokens {error}")))?;
        let expected = capture.file("child.bin")?.try_into().map_err(|error| {
            ReplayError::new(format!("expected parent, ordinal and counts {error}"))
        })?;
        let kit = kit.at_point("ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService.adopt");
        Ok(Preparation {
            prepared: (Elements::default(), Symbols::default(), source, kit),
            expected,
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut builder = authored_host(elements, symbols, source);
        let marks = ExpansionAdoptionService::new(kit);
        marks.adopt(&mut builder, Position::from(1_u32));
        BuildersService.token(
            &mut builder,
            KindBits::from(5_u16),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        marks.release(&mut builder);
        elements
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let child = Position::from(6_u32);
        let observed = [
            u32::from(ElementReadsService.parent_at(actual, child)),
            u32::from(ElementReadsService.ordinal_at(actual, child)),
            u32::try_from(ElementReadsService.positions(actual).count()).unwrap_or(u32::MAX),
            u32::from(ElementReadsService.end_of(actual)),
        ];
        checks.check(
            "adopted-child",
            (observed == expected.map(u32::from))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("observed parent, ordinal and counts {observed:?}"))
                }),
        );
    }
}

use ryo_language::author::concepts::element_reads::service::FirstTokenService;
use ryo_language::{FirstToken, SymbolTable as _, SymbolTableService, SymbolText};

/// Search the same mixed tree shape that an expansion host uses.
pub(crate) struct TokenReplay;

impl ReplayCase<RecordingKit> for TokenReplay {
    const OPERATION: OperationId = OperationId::new("language.elements.first_token");
    type Prepared = (
        Elements,
        Symbols,
        [u8; 3],
        FirstTokenService<ElementReadsService, ComponentKit>,
    );
    type Expected = Vec<u8>;
    type Output<'a> = (FirstToken, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let source = capture
            .file("source.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected three tokens {error}")))?;
        let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
        let _builder = authored_host(&mut elements, &mut symbols, &source);
        let kit = kit.at_point("ryo_language::author::concepts::element_reads::service::FirstTokenService.first_token_text");
        let worker = FirstTokenService::new(ElementReadsService, kit);
        Ok(Preparation {
            prepared: (elements, symbols, source, worker),
            expected: capture.file("token.txt.capture")?.to_vec(),
        })
    }

    fn run((elements, symbols, source, worker): &mut Self::Prepared) -> Self::Output<'_> {
        let token = worker.first_token_text(elements, Position::from(1_u32));
        (token, symbols, source.as_slice())
    }

    fn verify<'a>(
        expected: &Self::Expected,
        (token, symbols, source): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let observed = match token {
            FirstToken::Text(symbol) => {
                Some(SymbolTableService.text_of(symbols, ByteSlice::from(source), symbol))
            }
            FirstToken::NoToken => None,
        };
        checks.check(
            "direct-token",
            match observed {
                Some(SymbolText::Text(text)) if <&str>::from(text).as_bytes() == expected => Ok(()),
                other => Err(ReplayError::new(format!(
                    "unexpected first token {other:?}"
                ))),
            },
        );
    }
}

use ryo_language::author::concepts::flow::service::FlowWordsService;
use ryo_language::{Flow as _, FlowEdgeKind, FlowStepKind};

/// One typed graph cell, as emitted by the one-statement TypeScript point test.
macro_rules! flow_case {
    ($case:ident, $op:literal, $point:literal, $kind:ident, $variant:ident, $method:ident) => {
        /// Resolve one selected graph cell and compare the entire spelling.
        pub(crate) struct $case;
        impl ReplayCase<RecordingKit> for $case {
            const OPERATION: OperationId = OperationId::new($op);
            type Prepared = (
                $kind,
                FlowWordsService<ryo_language::FlowService, ComponentKit>,
            );
            type Expected = Vec<u8>;
            type Output<'a> = NameText<'static>;

            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_operation_count(capture, Self::OPERATION, 1)?;
                if capture.file("kind.txt.capture")? != stringify!($variant).as_bytes() {
                    return Err(ReplayError::new(concat!(
                        "expected a ",
                        stringify!($variant),
                        " graph cell"
                    )));
                }
                Ok(Preparation {
                    prepared: (
                        $kind::$variant,
                        FlowWordsService::new(ryo_language::FlowService, kit.at_point($point)),
                    ),
                    expected: capture.file("word.txt.capture")?.to_vec(),
                })
            }
            fn run((kind, worker): &mut Self::Prepared) -> Self::Output<'_> {
                worker.$method(*kind)
            }
            fn verify<'a>(
                expected: &Self::Expected,
                actual: Self::Output<'a>,
                checks: &mut OracleChecks,
            ) where
                Self::Prepared: 'a,
            {
                checks.check(
                    "word",
                    (<&str>::from(actual).as_bytes() == expected)
                        .then_some(())
                        .ok_or_else(|| {
                            ReplayError::new(format!("unexpected graph spelling {actual:?}"))
                        }),
                );
            }
        }
    };
}

flow_case!(
    FlowStepReplay,
    "language.flow.step_word",
    "ryo_language::author::concepts::flow::service::FlowWordsService.flow_step_word",
    FlowStepKind,
    Statement,
    flow_step_word
);

flow_case!(
    FlowEdgeReplay,
    "language.flow.edge_word",
    "ryo_language::author::concepts::flow::service::FlowWordsService.flow_edge_word",
    FlowEdgeKind,
    ErrorImplicit,
    flow_edge_word
);

use ryo_language::author::concepts::decoded::service::Binary64Writer;
use ryo_language::{FloatBits, FloatBuffer};

/// Format one raw IEEE 754 value, including its sign and the mandatory fractional suffix.
pub(crate) struct Binary64Replay;

impl ReplayCase<RecordingKit> for Binary64Replay {
    const OPERATION: OperationId = OperationId::new("language.decoded.binary64_text");
    type Prepared = (FloatBits, FloatBuffer, ComponentKit);
    type Expected = Vec<u8>;
    type Output<'a> = NameText<'a>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let bits = capture.file("bits.bin")?.try_into().map_err(|error| {
            ReplayError::new(format!("expected eight little-endian bytes: {error}"))
        })?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text",
        );
        Ok(Preparation {
            prepared: (FloatBits::from_le_bytes(bits), FloatBuffer::default(), kit),
            expected: capture.file("spelling.txt.capture")?.to_vec(),
        })
    }
    fn run((bits, buffer, kit): &mut Self::Prepared) -> Self::Output<'_> {
        Binary64Writer::new(kit).binary64_text(*bits, buffer)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let actual = <&str>::from(actual);
        checks.check(
            "spelling",
            (actual.as_bytes() == expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("wrong binary64 spelling {actual:?}"))),
        );
    }
}

/// Copy a stably sorted observation receipt, preserving contradictory observations.
pub(crate) struct ReceiptReplay;

/// Decode both the unsorted input and the independently ordered answer without sorting either.
fn observations(bytes: &[u8]) -> Result<Vec<EntryObservation>, ReplayError> {
    std::str::from_utf8(bytes)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(|line| {
            let (state, path) = line
                .split_once(' ')
                .ok_or_else(|| ReplayError::new("missing path"))?;
            let state = match state {
                "file" => ObservedEntryState::File,
                "directory" => ObservedEntryState::Directory,
                "missing" => ObservedEntryState::Missing,
                _ => return Err(ReplayError::new(format!("unknown observation {state}"))),
            };
            Ok(EntryObservation {
                path: FilePath::from(path.to_owned()),
                state,
            })
        })
        .collect()
}

impl ryo_replay::Counterexample<ReceiptReplay> for EntryObservation {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.state = match self.state {
            ObservedEntryState::File => ObservedEntryState::Missing,
            ObservedEntryState::Directory
            | ObservedEntryState::Other
            | ObservedEntryState::Missing
            | ObservedEntryState::Unknown => ObservedEntryState::File,
        };
        Ok(())
    }
}

impl ReplayCase<RecordingKit> for ReceiptReplay {
    const OPERATION: OperationId = OperationId::new("language.project_context.receipt");
    type Prepared = (
        ObservedEntries,
        ProjectReceiptService<ProjectContextService, ComponentKit>,
    );
    type Expected = Vec<EntryObservation>;
    type Output<'a> = Vec<EntryObservation>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let kit = kit.at_point("ryo_language::author::concepts::project_context::service::ProjectReceiptService.receipt");
        Ok(Preparation {
            prepared: (
                ObservedEntries::new(observations(capture.file("entries.txt.capture")?)?),
                ProjectReceiptService::new(ProjectContextService, kit),
            ),
            expected: observations(capture.file("receipt.txt.capture")?)?,
        })
    }

    fn run((entries, reader): &mut Self::Prepared) -> Self::Output<'_> {
        reader.receipt(entries)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-observations",
            (actual == *expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("wrong project receipt {actual:?}"))),
        );
    }
}

/// Intern a fresh spelling after one existing derived name.
pub(crate) struct DerivedSymbolReplay;

impl ReplayCase<RecordingKit> for DerivedSymbolReplay {
    const OPERATION: OperationId = OperationId::new("language.symbol_table.intern_derived");
    type Prepared = (
        Symbols,
        Vec<u8>,
        String,
        DerivedSymbolService<SymbolTableService, ComponentKit>,
    );
    type Expected = ([u8; 2], Vec<u8>, Vec<u8>);
    type Output<'a> = (Symbol, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let source = capture.file("source.txt.capture")?.to_vec();
        let seed = std::str::from_utf8(capture.file("seed.txt.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut symbols = Symbols::default();
        let _seed = SymbolTableService.intern_derived(
            &mut symbols,
            ByteSlice::from(source.as_slice()),
            NameText::from(seed),
        );
        let spelling = String::from_utf8(capture.file("word.txt.capture")?.to_vec())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let kit = kit.at_point("ryo_language::author::concepts::symbol_table::service::DerivedSymbolService.intern_derived");
        Ok(Preparation {
            prepared: (
                symbols,
                source,
                spelling,
                DerivedSymbolService::new(SymbolTableService, kit),
            ),
            expected: (
                capture
                    .file("result.bin")?
                    .try_into()
                    .map_err(|error| ReplayError::new(format!("symbol and count {error}")))?,
                capture.file("spelling.txt.capture")?.to_vec(),
                capture.file("arena.txt.capture")?.to_vec(),
            ),
        })
    }

    fn run((symbols, source, spelling, worker): &mut Self::Prepared) -> Self::Output<'_> {
        let symbol = worker.intern_derived(
            symbols,
            ByteSlice::from(source.as_slice()),
            NameText::from(spelling.as_str()),
        );
        (symbol, symbols, source.as_slice())
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_symbol(
            expected,
            actual,
            checks,
            "new spelling must occupy the second symbol",
            "wrong spelling after insertion",
            "insertion must append the new spelling after the seed",
        );
    }
}
