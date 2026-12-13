//! Replay and synthetic growth cases for table.

use super::row_lookup::{check_count, fixture};
use divan::Bencher;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_table::table::service as table;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Half, NameText, Shape, ShapeColumn, TableError, WordMap,
    WordRenumbering,
};
use std::hint::black_box;

/// Construct a schema with a distinct owned name for every column.
fn columns(count: u32) -> Vec<ShapeColumn> {
    (0..count)
        .map(|ordinal| ShapeColumn {
            name: ordinal.to_string().into(),
            kind: CellKind::Number,
        })
        .collect()
}

/// Logical cell containing one ordinal.
fn word(ordinal: u32) -> CellWord {
    u64::from(ordinal).into()
}

/// A fresh mapping for a file without reserved names.
fn empty_map() -> WordMap {
    table::word_map(WordRenumbering(&[]), table::reserved_words(word(u32::MAX)))
}

/// Transfer the prepared column list into the shared shape.
pub(crate) fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
    bencher
        .with_inputs(|| columns(count))
        .bench_local_values(Shape::from);
}

/// Read the columns and find the last name in a schema of this width.
pub(crate) fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(columns(count));
    let last = (count - 1).to_string();
    bencher.bench_local(|| {
        let _observed = black_box(table::columns(&shape));
        black_box(table::column_number(
            &shape,
            NameText::from(black_box(last.as_str())),
        ))
    });
}

/// Share a prepared schema once per consumer.
pub(crate) fn shape_clone(bencher: Bencher<'_, '_>, count: u32) {
    let shape = Shape::from(columns(count));
    bencher.bench_local(|| {
        for _ in 0..count {
            let _observed = black_box(shape.clone());
        }
    });
}

/// Reserve a mapping for each word and snapshot its prefix.
pub(crate) fn word_map_new(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).map(Half::from).collect();
    bencher.bench_local(|| {
        let mut reserved = table::reserved_words(word(u32::MAX));
        for ordinal in 0..count {
            table::reserve(&mut reserved, word(ordinal), word(ordinal + count));
        }
        table::word_map(WordRenumbering(&prefix), reserved)
    });
}

/// Add a contiguous file-owned suffix.
pub(crate) fn word_map_own(bencher: Bencher<'_, '_>, count: u32) {
    bencher.with_inputs(empty_map).bench_local_refs(|map| {
        for ordinal in 0..count {
            table::own(map, word(ordinal), word(ordinal + count));
        }
        let _observed = black_box(map);
    });
}

/// Translate each file id with its already prepared map.
pub(crate) fn word_map_run_word(bencher: Bencher<'_, '_>, count: u32) {
    let prefix: Vec<Half> = (0..count).rev().map(Half::from).collect();
    let map = table::word_map(
        WordRenumbering(&prefix),
        table::reserved_words(word(u32::MAX)),
    );
    bencher.bench_local(|| {
        for ordinal in 0..count {
            let _observed = black_box(table::run_word(&map, black_box(word(ordinal))));
        }
    });
}

/// Schema lookups recorded while processing Django.
#[derive(serde::Deserialize)]
struct Fixture {
    /// Column names and type tags, the queried name, and its returned ordinal.
    columns: Vec<(Vec<String>, Vec<usize>, String, u32)>,
}

/// Resolve the schema names observed by the reference engine.
pub(crate) struct ColumnNumberReplay;
impl<I: Instruments> ReplayCase<I> for ColumnNumberReplay {
    const OPERATION: OperationId = OperationId::new("table.schema.column_number");
    type Prepared = (Vec<(Shape, String)>, Vec<Result<ColumnNumber, TableError>>);
    type Expected = Vec<ColumnNumber>;
    type Output<'a> = &'a [Result<ColumnNumber, TableError>];
    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let kinds = [
            CellKind::Node,
            CellKind::Symbol,
            CellKind::File,
            CellKind::Span,
            CellKind::Number,
            CellKind::Flag,
        ];
        let mut inputs = Vec::new();
        let mut expected = Vec::new();
        let columns = fixture::<Fixture>(capture)?.columns;
        check_count(capture, <Self as ReplayCase<I>>::OPERATION, columns.len())?;
        for (names, types, asked, result) in columns {
            if names.len() != types.len() {
                return Err(ReplayError::new("reference schema length mismatch"));
            }
            let mut cols = Vec::with_capacity(names.len());
            for (name, kind) in names.into_iter().zip(types) {
                cols.push(ShapeColumn {
                    name: name.into(),
                    kind: *kinds
                        .get(kind)
                        .ok_or_else(|| ReplayError::new("invalid captured kind"))?,
                });
            }
            inputs.push((Shape::from(cols), asked));
            expected.push(result.into());
        }
        let result = Vec::with_capacity(inputs.len());
        Ok(Preparation {
            prepared: (inputs, result),
            expected,
        })
    }
    fn run((inputs, result): &mut Self::Prepared) -> Self::Output<'_> {
        result.extend(inputs.iter().map(|(shape, name)| {
            ryo_table::table::service::column_number(shape, name.as_str().into())
        }));
        result
    }
    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "resolved-columns",
            (actual.len() == expected.len() && actual.iter().all(Result::is_ok))
                .then_some(())
                .ok_or_else(|| ReplayError::new("a captured column name did not resolve")),
        );
        checks.check(
            "column-ordinals",
            (actual
                .iter()
                .map(|result| result.as_ref().ok())
                .eq(expected.iter().map(Some)))
            .then_some(())
            .ok_or_else(|| ReplayError::new("column ordinals differ from the engine results")),
        );
    }
}

/// Original file-to-run translation inputs.
#[derive(serde::Deserialize)]
struct WordInputs {
    /// ID for words that are absent.
    absent: u64,
    /// Common prefix.
    prefix: Vec<u32>,
    /// Reserved aliases.
    reserved: Vec<(u64, u64)>,
    /// Contiguous file-owned suffix.
    own: Vec<(u64, u64)>,
    /// The column to translate.
    words: Vec<u64>,
}

/// Translate an entire symbol column before it is packed.
pub(crate) struct TranslateReplay;
impl ReplayCase<ryo_replay::RecordingKit> for TranslateReplay {
    const OPERATION: OperationId = OperationId::new("table.word_map.translate");
    type Prepared = (
        table::WordTranslator<ryo_replay::ComponentKit>,
        WordMap,
        Vec<CellWord>,
    );
    type Expected = Vec<u64>;
    type Output<'a> = Vec<CellWord>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_count(capture, Self::OPERATION, 1)?;
        let input: WordInputs = serde_json::from_slice(capture.file("input.capture")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let expected = serde_json::from_slice(capture.file("expected.capture")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let mut reserved = table::reserved_words(input.absent.into());
        for (file, run) in input.reserved {
            table::reserve(&mut reserved, file.into(), run.into());
        }
        let prefix = input.prefix.into_iter().map(Half::from).collect::<Vec<_>>();
        let mut map = table::word_map(WordRenumbering(&prefix), reserved);
        for (file, run) in input.own {
            table::own(&mut map, file.into(), run.into());
        }
        Ok(Preparation {
            prepared: (
                table::WordTranslator::new(kit.at_point("table.word_map.translate")),
                map,
                input.words.into_iter().map(CellWord::from).collect(),
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.0.translate(&state.1, &state.2)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        actual: Self::Output<'a>,
        checks: &mut ryo_replay::OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "translated-width",
            (actual.len() == expected.len())
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong symbol column length")),
        );
        checks.check(
            "ordered-run-words",
            actual
                .into_iter()
                .map(u64::from)
                .eq(expected.iter().copied())
                .then_some(())
                .ok_or_else(|| ReplayError::new("wrong run IDs")),
        );
    }
}

impl ryo_replay::Counterexample<ColumnNumberReplay> for ColumnNumber {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = (u32::from(*self) ^ 1).into();
        Ok(())
    }
}
