//! Prepare independent author requests, invoke the public author services and check their answers.
use crate::language_capture;
use instrumentation::Off;
use ryo_language::Decoded;
use ryo_language::author::concepts::builders::service::TableBuilderService;
use ryo_language::author::concepts::element_reads::service::FirstTokenService;
use ryo_language::author::concepts::expansion_marks::service::ExpansionAdoptionService;
use ryo_language::{
    Builders as _, BuildersService, ByteSlice, ElementReads as _, ElementReadsService, Elements,
    ExpansionMarks as _, FirstToken, FloatBits, FloatBuffer, Flow as _, FlowEdgeKind, FlowStepKind,
    KindBits, NameNote, NameStart, NameText, Names as _, Noted, Notes as _, Offset, Position,
    ReportText, ResolvedTarget, SourcePath, Symbol, SymbolTable as _, SymbolText, Symbols,
    TableBuilder, Targets as _, WrittenTarget,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let text = |path: &str| -> Result<String, ReplayError> {
            String::from_utf8(capture.file(path)?.to_vec())
                .map_err(|error| ReplayError::new(error.to_string()))
        };
        let kit = kit.at_point(
            "ryo_language::author::concepts::targets::service::TargetsService.resolve_target",
        );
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
        ryo_language::author::concepts::targets::factory::new(kit.clone()).resolve_target(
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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let &[seed, initial, index, value] = capture.file("writes.bin")? else {
            return Err(ReplayError::new(
                "expected two byte-sized symbol and note pairs",
            ));
        };
        let mut symbols = Symbols::default();
        ryo_language::author::concepts::notes::factory::new(Off).set_note(
            &mut symbols,
            Symbol::from(u32::from(seed)),
            NameNote::from(u32::from(initial)),
        );
        let expected = capture
            .file("notes.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected six indexed notes {error}")))?;
        let kit =
            kit.at_point("ryo_language::author::concepts::notes::service::NotesService.set_note");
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
        ryo_language::author::concepts::notes::factory::new(kit.clone())
            .set_note(symbols, *name, *value);
        symbols
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let observed = [0_u32, 1, 2, 3, 4, 5].map(|at| {
            u32::from(
                ryo_language::author::concepts::notes::factory::new(Off)
                    .note_of(actual, Symbol::from(at)),
            )
        });
        checks.check(
            "indexed-notes",
            (observed == expected.map(u32::from))
                .then_some(())
                .ok_or_else(|| ReplayError::new(format!("observed indexed notes {observed:?}"))),
        );
        checks.check(
            "listed-words",
            (ryo_language::author::concepts::notes::factory::new(Off).has_noted_words(actual)
                == Noted::Nothing)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new("indexed note unexpectedly appended a listed word")
                }),
        );
    }
}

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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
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
            || usize::from(
                ryo_language::author::concepts::names::factory::new(
                    ryo_language::author::concepts::symbol_table::factory::new(
                        crate::fixture_terms::new(Off),
                        Off,
                    ),
                    Off,
                )
                .name_count(&symbols),
            ) != 3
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
                && usize::from(
                    ryo_language::author::concepts::names::factory::new(
                        ryo_language::author::concepts::symbol_table::factory::new(
                            crate::fixture_terms::new(Off),
                            Off,
                        ),
                        Off,
                    )
                    .name_count(symbols),
                ) == usize::from(names)
                && ElementReadsService.kind_at(elements, at) == KindBits::from(u16::from(kind))
                && ElementReadsService.start_at(elements, at) == Offset::from(u32::from(start))
                && ElementReadsService.end_at(elements, at) == Offset::from(u32::from(end)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("unexpected retained state or token columns")),
        );
        let text = ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .text_of(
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

/// Complete a staged composite name after two prior internings.
pub(crate) struct CompleteNameReplay<const COMMIT: bool = false>;

impl<const COMMIT: bool> ReplayCase<RecordingKit> for CompleteNameReplay<COMMIT> {
    const OPERATION: OperationId = OperationId::new(if COMMIT {
        "language.symbol_table.commit"
    } else {
        "language.names.complete"
    });
    type Prepared = (Symbols, [u8; 5], NameStart, ComponentKit);
    type Expected = ([u8; 2], Vec<u8>, Vec<u8>);
    type Output<'a> = (Symbol, &'a Symbols, &'a [u8]);

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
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
            let _prior = ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                Off,
            )
            .intern_derived(&mut symbols, bytes, NameText::from(word));
        }
        let from = ryo_language::author::concepts::names::factory::new(
            ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                Off,
            ),
            Off,
        )
        .begin_name(&symbols);
        ryo_language::author::concepts::names::factory::new(
            ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                Off,
            ),
            Off,
        )
        .push_span(
            &mut symbols,
            bytes,
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        ryo_language::author::concepts::names::factory::new(
            ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                Off,
            ),
            Off,
        )
        .push_text(&mut symbols, NameText::from("."));
        ryo_language::author::concepts::names::factory::new(
            ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                Off,
            ),
            Off,
        )
        .push_span(
            &mut symbols,
            bytes,
            Offset::from(3_u32),
            Offset::from(5_u32),
        );
        let state = capture
            .file("result.bin")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("symbol and count {error}")))?;
        let kit = kit.at_point(if COMMIT {
            "ryo_language::author::concepts::symbol_table::service::SymbolTableService.commit_name"
        } else {
            "ryo_language::author::concepts::names::service::NamesService.end_name"
        });
        Ok(Preparation {
            prepared: (symbols, source, from, kit),
            expected: (
                state,
                capture.file("spelling.txt.capture")?.to_vec(),
                capture.file("retained.txt.capture")?.to_vec(),
            ),
        })
    }

    fn run((symbols, source, from, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let symbol = ryo_language::author::concepts::names::factory::new(
            ryo_language::author::concepts::symbol_table::factory::new(
                crate::fixture_terms::new(Off),
                kit.clone(),
            ),
            kit.clone(),
        )
        .end_name(symbols, ByteSlice::from(source.as_slice()), *from);
        (symbol, symbols, source.as_slice())
    }
    fn verify<'a>(
        (state, expected, retained): &Self::Expected,
        (symbol, symbols, source): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let [slot, count] = *state;
        checks.check(
            "symbol-and-count",
            (symbol == Symbol::from(u32::from(slot))
                && usize::from(
                    ryo_language::author::concepts::names::factory::new(
                        ryo_language::author::concepts::symbol_table::factory::new(
                            crate::fixture_terms::new(Off),
                            Off,
                        ),
                        Off,
                    )
                    .name_count(symbols),
                ) == usize::from(count))
            .then_some(())
            .ok_or_else(|| ReplayError::new("duplicate spelling must reuse the second symbol")),
        );
        let spelling = ryo_language::author::concepts::symbol_table::factory::new(
            crate::fixture_terms::new(Off),
            Off,
        )
        .text_of(symbols, ByteSlice::from(source), symbol);
        checks.check(
            "spelling",
            matches!(spelling,SymbolText::Text(text) if <&str>::from(text).as_bytes()==expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong spelling after completion")),
        );
        checks.check(
            "retained-bytes",
            (<&[u8]>::from(
                ryo_language::author::concepts::names::factory::new(
                    ryo_language::author::concepts::symbol_table::factory::new(
                        crate::fixture_terms::new(Off),
                        Off,
                    ),
                    Off,
                )
                .derived_of(symbols)
                .as_slice(),
            ) == retained)
                .then_some(())
                .ok_or_else(|| ReplayError::new("staging bytes not restored")),
        );
    }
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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let source = capture
            .file("source.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("expected three tokens {error}")))?;
        let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
        let _builder = authored_host(&mut elements, &mut symbols, &source);
        let kit = kit.at_point("ryo_language::author::concepts::element_reads::service::FirstTokenService.first_token_text");
        Ok(Preparation {
            prepared: (elements, symbols, source, kit),
            expected: capture.file("token.txt.capture")?.to_vec(),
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
            FirstToken::Text(symbol) => Some(
                ryo_language::author::concepts::symbol_table::factory::new(
                    crate::fixture_terms::new(Off),
                    Off,
                )
                .text_of(symbols, ByteSlice::from(source), symbol),
            ),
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
                language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
                if capture.file("kind.txt.capture")? != stringify!($variant).as_bytes() {
                    return Err(ReplayError::new(concat!(
                        "expected a ",
                        stringify!($variant),
                        " graph cell"
                    )));
                }
                Ok(Preparation {
                    prepared: ($kind::$variant, kit.at_point($point)),
                    expected: capture.file("word.txt.capture")?.to_vec(),
                })
            }
            fn run((kind, kit): &mut Self::Prepared) -> Self::Output<'_> {
                ryo_language::author::concepts::flow::factory::new(kit.clone()).$method(*kind)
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
    "ryo_language::author::concepts::flow::service::FlowService.flow_step_word",
    FlowStepKind,
    Statement,
    flow_step_word
);

flow_case!(
    FlowEdgeReplay,
    "language.flow.edge_word",
    "ryo_language::author::concepts::flow::service::FlowService.flow_edge_word",
    FlowEdgeKind,
    ErrorImplicit,
    flow_edge_word
);

/// Format one raw IEEE 754 value, including its sign and the mandatory fractional suffix.
pub(crate) struct Binary64Replay;

impl<D: Decoded + 'static> ReplayCase<RecordingKit, D> for Binary64Replay {
    const OPERATION: OperationId = OperationId::new("language.decoded.binary64_text");
    type Prepared = (FloatBits, FloatBuffer, D);
    type Expected = Vec<u8>;
    type Output<'a> = NameText<'a>;

    fn prepare(
        capture: &Capture,
        kit: D,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, D>>::OPERATION,
            1,
        )?;
        let bits = capture.file("bits.bin")?.try_into().map_err(|error| {
            ReplayError::new(format!("expected eight little-endian bytes: {error}"))
        })?;
        Ok(Preparation {
            prepared: (FloatBits::from_le_bytes(bits), FloatBuffer::default(), kit),
            expected: capture.file("spelling.txt.capture")?.to_vec(),
        })
    }
    fn run((bits, buffer, decoder): &mut Self::Prepared) -> Self::Output<'_> {
        decoder.binary64_text(*bits, buffer)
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
