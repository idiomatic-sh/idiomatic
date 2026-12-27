//! Prepare independent author requests, invoke the public author services and check their answers.
use crate::author_fixture;
use crate::language_capture;
use instrumentation::Off;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::walk::concepts::syntax_stream::schema::FlowEdge;

use ryo_language::author::concepts::builders::interface::BuildersServicePort as _;
use ryo_language::author::concepts::decoded::types::{FloatBits, FloatBuffer};
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use ryo_language::author::concepts::element_reads::types::{Elements, FirstToken, TableBuilder};
use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort as _;
use ryo_language::author::concepts::flow::interface::FlowServicePort as _;
use ryo_language::author::concepts::flow::types::FlowStepKind;
use ryo_language::author::concepts::names::interface::NamesServicePort as _;
use ryo_language::author::concepts::names::types::NameStart;
use ryo_language::author::concepts::notes::interface::NotesServicePort as _;
use ryo_language::author::concepts::notes::types::Noted;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::concepts::targets::interface::TargetsServicePort as _;
use ryo_language::author::concepts::targets::types::{ResolvedTarget, WrittenTarget};
use ryo_language::author::types::{ByteSlice, NameNote, SourcePath};
use ryo_relations::row_writer::types::ReportText;
use ryo_relations::terms::types::Symbol;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_table::table::types::{NameText, Offset, Position};
use ryo_tree::tree_read::types::KindBits;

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
        let mut symbols = Symbols::empty();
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
    let mut builder = author_fixture::writer(Off).table_builder(
        ryo_language::author::concepts::element_reads::types::TableStorage { elements, symbols },
        ByteSlice::from(source.as_slice()),
    );
    for kind in [1_u16, 2, 3] {
        author_fixture::writer(Off).enter_node(
            &mut builder,
            KindBits::from(kind),
            Offset::from(0_u32),
        );
    }
    let token = KindBits::from(4_u16);
    author_fixture::writer(Off).token(
        &mut builder,
        token,
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(1_u32));
    author_fixture::writer(Off).token(
        &mut builder,
        token,
        Offset::from(1_u32),
        Offset::from(2_u32),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        token,
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(3_u32));
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(3_u32));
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
        let mut elements = Elements::empty();
        let mut symbols = Symbols::empty();
        let old = capture
            .file("old.txt.capture")?
            .try_into()
            .map_err(|error| ReplayError::new(format!("old token request {error}")))?;
        let mut previous = authored_host(&mut elements, &mut symbols, old);
        author_fixture::writer(Off).diagnose(
            &mut previous,
            ReportText::from("old error"),
            Offset::from(0_u32),
            Offset::from(3_u32),
        );
        if usize::from(author_fixture::reads().diagnostic_count(&elements)) != 1
            || usize::from(author_fixture::names().name_count(&symbols)) != 3
            || author_fixture::reads().positions(&elements).count() != 6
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
            "ryo_language::author::concepts::builders::service::BuildersService.table_builder",
        );
        Ok(Preparation {
            prepared: (elements, symbols, source, kit),
            expected: (expected, capture.file("token.txt.capture")?.to_vec()),
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut writer = author_fixture::writer(kit.clone()).table_builder(
            ryo_language::author::concepts::element_reads::types::TableStorage {
                elements,
                symbols,
            },
            ByteSlice::from(source.as_slice()),
        );
        author_fixture::writer(Off).token(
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
            (author_fixture::reads().positions(elements).count() == usize::from(rows)
                && usize::from(author_fixture::reads().diagnostic_count(elements))
                    == usize::from(diagnostics)
                && usize::from(author_fixture::names().name_count(symbols)) == usize::from(names)
                && author_fixture::reads().kind_at(elements, at)
                    == KindBits::from(u16::from(kind))
                && author_fixture::reads().start_at(elements, at)
                    == Offset::from(u32::from(start))
                && author_fixture::reads().end_at(elements, at) == Offset::from(u32::from(end)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("unexpected retained state or token columns")),
        );
        let text = author_fixture::table().text_of(
            symbols,
            ByteSlice::from(source),
            author_fixture::reads().text_at(elements, at),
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
        let mut symbols = Symbols::empty();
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
                author_fixture::table().intern_derived(&mut symbols, bytes, NameText::from(word));
        }
        let from = author_fixture::names().begin_name(&symbols);
        author_fixture::names().push_span(
            &mut symbols,
            bytes,
            Offset::from(0_u32),
            Offset::from(2_u32),
        );
        author_fixture::names().push_text(&mut symbols, NameText::from("."));
        author_fixture::names().push_span(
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
                && usize::from(author_fixture::names().name_count(symbols)) == usize::from(count))
            .then_some(())
            .ok_or_else(|| ReplayError::new("duplicate spelling must reuse the second symbol")),
        );
        let spelling = author_fixture::table().text_of(symbols, ByteSlice::from(source), symbol);
        checks.check(
            "spelling",
            matches!(spelling,SymbolText::Text(text) if <&str>::from(text).as_bytes()==expected)
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong spelling after completion")),
        );
        checks.check(
            "retained-bytes",
            (author_fixture::names().derived_of(symbols).as_ref() == retained)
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
        let kit = kit.at_point(
            "ryo_language::author::concepts::expansion_marks::service::ExpansionMarksService.adopt",
        );
        Ok(Preparation {
            prepared: (Elements::empty(), Symbols::empty(), source, kit),
            expected,
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut builder = authored_host(elements, symbols, source);
        let marks = author_fixture::marks(kit.clone());
        marks.adopt(&mut builder, Position::from(1_u32));
        author_fixture::writer(Off).token(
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
            u32::from(author_fixture::reads().parent_at(actual, child)),
            u32::from(author_fixture::reads().ordinal_at(actual, child)),
            u32::try_from(author_fixture::reads().positions(actual).count()).unwrap_or(u32::MAX),
            u32::from(author_fixture::reads().end_of(actual)),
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
        let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
        let _builder = authored_host(&mut elements, &mut symbols, &source);
        let kit = kit.at_point("ryo_language::author::concepts::element_reads::service::ElementReadsService.first_token_text");
        Ok(Preparation {
            prepared: (elements, symbols, source, kit),
            expected: capture.file("token.txt.capture")?.to_vec(),
        })
    }

    fn run((elements, symbols, source, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let token = ryo_language::author::concepts::element_reads::factory::new(kit.clone())
            .first_token_text(elements, Position::from(1_u32));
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
                Some(author_fixture::table().text_of(symbols, ByteSlice::from(source), symbol))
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
    FlowEdge,
    Exception,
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
            prepared: (FloatBits::from_le_bytes(bits), FloatBuffer::empty(), kit),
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
