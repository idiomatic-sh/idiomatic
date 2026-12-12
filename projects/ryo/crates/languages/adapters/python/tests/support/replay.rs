//! Ordinary and keyed captures for the same private Python reference item.
use super::{
    contract::{Cell, decode_columns, dfs_order_map, remap_nodes},
    relations::catalog_fixtures,
    table_fill::ColumnSink,
};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, Cells as _, CellsService, ColumnNumber,
    Demand, FactAnswer, FieldRequest, FileId, FileTree, FillExtent, LanguageConnection,
    LanguageNaming, NoteRequest, Position, Relation, SourcePath, Symbols, VisitRequest,
    WalkRequest, WordRequest,
};
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use std::path::Path;

/// Restored source and optional DFS occurrence requested by the keyed fixture.
struct Input {
    /// Production provider composed with the scoped recorder.
    linked: LanguageConnection,
    /// Digest-checked provider source.
    bytes: Vec<u8>,
    /// Recorded DFS occurrence supplied to a keyed demand.
    occurrence: Option<u32>,
}

/// The regular and keyed demands enter distinct production functions.
struct Reference<const KEYED: bool>;

impl<const KEYED: bool> ReplayCase<RecordingKit> for Reference<KEYED> {
    const OPERATION: OperationId = if KEYED {
        OperationId::new("fill.reference.key")
    } else {
        OperationId::new("fill.reference")
    };
    type Prepared = Input;
    type Expected = Vec<Vec<Cell>>;
    type Output<'a> = Result<Vec<Vec<Cell>>, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Input, Self::Expected>, ReplayError> {
        if capture.file("expected.rs")?
            != include_bytes!("../fixtures/relations/reference/expected.rs")
        {
            return Err(ReplayError::new(
                "compiled Python row oracle differs from the captured expected.rs",
            ));
        }
        let occurrence = if KEYED {
            let text = std::str::from_utf8(capture.file("occurrence.txt")?)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            Some(
                text.trim()
                    .parse::<u32>()
                    .map_err(|err| ReplayError::new(err.to_string()))?,
            )
        } else {
            None
        };
        let mut expected = catalog_fixtures()
            .into_iter()
            .find(|fixture| fixture.relation == Relation::Reference)
            .ok_or_else(|| ReplayError::new("missing reference fixture"))?
            .expected
            .rows;
        if let Some(occurrence) = occurrence {
            expected.retain(|row| row.first() == Some(&Cell::Node(occurrence)));
            if expected.is_empty() {
                return Err(ReplayError::new(
                    "the recorded key must select a known occurrence",
                ));
            }
        }
        let linked =
            ryo_python::linked(kit.component()).map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: Input {
                linked,
                bytes: capture.file("input.py")?.to_vec(),
                occurrence,
            },
            expected,
        })
    }

    fn run(state: &mut Input) -> Self::Output<'_> {
        let walk = state.linked.walk();
        let mut reader = walk.open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let shown = "reference/input.py";
        let file_id = FileId::from(0_u32);
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown),
                file: file_id,
                source: ByteSlice::from(state.bytes.as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut output = Err(ReplayError::new(
            "provider did not lend the reference fixture",
        ));
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |file, _| {
                let dfs = dfs_order_map(file.tree);
                let demand = if let Some(key) = state.occurrence {
                    let Some(position) = dfs
                        .iter()
                        .position(|&node| node == key)
                        .and_then(|position| u32::try_from(position).ok())
                    else {
                        return;
                    };
                    Demand::Key {
                        column: ColumnNumber::from(0_u32),
                        key: CellWord::from(u64::from(
                            CellsService.node_id(file_id, Position::from(position)),
                        )),
                    }
                } else {
                    super::conformance::all_columns_demand(Relation::Reference)
                };
                let mut sink = ColumnSink::default();
                let answer =
                    file.facts
                        .fill(Relation::Reference, &demand, file.fact_words, &mut sink);
                if !matches!(answer, FactAnswer::Answered(FillExtent::Asked)) {
                    output = Err(ReplayError::new(format!(
                        "unexpected reference answer: {answer:?}"
                    )));
                    return;
                }
                let kinds = CatalogService.kinds(Relation::Reference);
                let words = ryo_language::share(file.fact_words);
                let decoded = decode_columns(
                    &sink,
                    kinds,
                    &words,
                    &state.bytes,
                    shown,
                    walk.unknown_reasons(),
                );
                let mut rows = remap_nodes(decoded, &dfs);
                rows.sort();
                output = Ok(rows);
            })
            .map_err(|err| ReplayError::new(format!("reference walk failed: {err:?}")))?;
        output
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "decoded-rows",
            actual.and_then(|rows| {
                if rows == *expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "expected {expected:?}, got {rows:?}"
                    )))
                }
            }),
        );
    }
}

/// Run one selected demand at the actual Python production entry.
pub(super) fn run(root: &str) -> Result<(), ReplayError> {
    let manifest = Path::new(root).join("tests/fixtures/relations/reference/case.toml");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<Reference<false>>(&manifest)?;
    suite.run::<Reference<true>>(&manifest)?;
    suite.finish()
}
