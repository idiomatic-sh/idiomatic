//! Prepare independent author requests, invoke the public author services and check their answers.
use crate::language_capture::check_operation_count;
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
            prepared: (text("source.txt")?, text("target.txt")?, kit),
            expected: capture.file("resolved.txt")?.to_vec(),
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
    type Prepared = (Symbols, Symbol, NameNote, ComponentKit);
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
        Ok(Preparation {
            prepared: (
                symbols,
                Symbol::from(u32::from(index)),
                NameNote::from(u32::from(value)),
                kit,
            ),
            expected,
        })
    }

    fn run((symbols, name, value, kit): &mut Self::Prepared) -> Self::Output<'_> {
        NoteAssignmentService::new(kit).set_note(symbols, *name, *value);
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
            .file("source.txt")?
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
    type Prepared = (Elements, Symbols, [u8; 3], ComponentKit);
    type Expected = Vec<u8>;
    type Output<'a> = (FirstToken, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let source = capture
            .file("source.txt")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected three tokens {error}")))?;
        let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
        let _builder = authored_host(&mut elements, &mut symbols, &source);
        let kit = kit.at_point("ryo_language::author::concepts::element_reads::service::FirstTokenService.first_token_text");
        Ok(Preparation {
            prepared: (elements, symbols, source, kit),
            expected: capture.file("token.txt")?.to_vec(),
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let token = FirstTokenService::new(kit).first_token_text(elements, Position::from(1_u32));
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
            type Prepared = ($kind, ComponentKit);
            type Expected = Vec<u8>;
            type Output<'a> = NameText<'static>;

            fn prepare(
                capture: &Capture,
                kit: RecordingKit,
            ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
                check_operation_count(capture, Self::OPERATION, 1)?;
                if capture.file("kind.txt")? != stringify!($variant).as_bytes() {
                    return Err(ReplayError::new(concat!(
                        "expected a ",
                        stringify!($variant),
                        " graph cell"
                    )));
                }
                Ok(Preparation {
                    prepared: ($kind::$variant, kit.at_point($point)),
                    expected: capture.file("word.txt")?.to_vec(),
                })
            }
            fn run((kind, kit): &mut Self::Prepared) -> Self::Output<'_> {
                FlowWordsService::new(kit).$method(*kind)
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
