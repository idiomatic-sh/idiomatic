//! Replay and synthetic growth cases for table.
use super::row_lookup::capture;
mod workload {
    //! Schema and file dictionary inputs.

    use ryo_table::table::service as table;
    use ryo_table::{CellKind, CellWord, ShapeColumn, WordMap, WordRenumbering};

    /// Construct a schema with a distinct owned name for every column.
    pub(super) fn columns(count: u32) -> Vec<ShapeColumn> {
        (0..count)
            .map(|ordinal| ShapeColumn {
                name: ordinal.to_string().into(),
                kind: CellKind::Number,
            })
            .collect()
    }

    /// Logical cell containing one ordinal.
    pub(super) fn word(ordinal: u32) -> CellWord {
        u64::from(ordinal).into()
    }

    /// A fresh mapping for a file without reserved names.
    pub(super) fn empty_map() -> WordMap {
        table::word_map(WordRenumbering(&[]), table::reserved_words(word(u32::MAX)))
    }
}
pub(crate) mod elapsed {
    //! Time schema sharing and word translation with Divan.

    use super::workload::{self, word};
    use divan::Bencher;
    use ryo_table::table::service as table;
    use ryo_table::{Half, NameText, Shape, WordRenumbering};
    use std::hint::black_box;

    /// Transfer the prepared column list into the shared shape.
    pub(crate) fn shape_from(bencher: Bencher<'_, '_>, count: u32) {
        bencher
            .with_inputs(|| workload::columns(count))
            .bench_local_values(Shape::from);
    }

    /// Read the columns and find the last name in a schema of this width.
    pub(crate) fn shape_columns(bencher: Bencher<'_, '_>, count: u32) {
        let shape = Shape::from(workload::columns(count));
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
        let shape = Shape::from(workload::columns(count));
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
        bencher
            .with_inputs(workload::empty_map)
            .bench_local_refs(|map| {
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
}
use ryo_measure::Instruments;
use ryo_replay::{Capture, OperationId, Preparation, ReplayCase, ReplayError};
use ryo_table::{CellKind, ColumnNumber, Shape, ShapeColumn, TableError};

#[derive(serde::Deserialize)]
struct Fixture {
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
        let columns = capture::fixture::<Fixture>(capture)?.columns;
        capture::check_count(capture, <Self as ReplayCase<I>>::OPERATION, columns.len())?;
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
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a,
    {
        if actual
            .iter()
            .map(|r| r.as_ref().ok())
            .eq(expected.iter().map(Some))
        {
            Ok(())
        } else {
            Err(ReplayError::new(
                "column ordinal differs from the engine result",
            ))
        }
    }
}
