//! Write real tree edges through a typed caller and report a token-kind partial.
use super::catalog;
use instrumentation::Instruments;
use ryo_relations::catalog::schema::{SyntaxChild, SyntaxChildRow};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Stable row kind used for the independent partial-row check.
const TOKEN: &str = "token";
/// A consumer that retains only the emitted records, outside the production crate.
pub(crate) struct Sink<C> {
    /// Encodes each emitted row with the replay recorder.
    cells: C,
    /// Encoded row words in column order.
    words: Vec<[u64; 5]>,
    /// Partial row kinds reported during the operation.
    reports: Vec<Missing>,
}
impl<C: CellsServicePort> RowsServicePort<SyntaxChildRow> for Sink<C> {
    fn write(&mut self, row: SyntaxChildRow) {
        self.words
            .push(self.cells.encode_row::<SyntaxChild>(row).map(u64::from));
    }
    fn partial(&mut self, _report: ReportText<'_>, missing: Missing) {
        self.reports.push(missing);
    }
    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partial(report, missing);
    }
}

/// Replay workload for row writer.
pub(crate) struct RowWriterReplay;
/// Prepared workload and output storage for one measured sample.
pub(crate) struct Input<C> {
    /// The typed rows reconstructed from the reference edges.
    rows: Vec<SyntaxChildRow>,
    /// The caller that receives emitted rows and partials.
    sink: Sink<C>,
}
impl<I: Instruments, C: CellsServicePort + 'static> ReplayCase<I, C> for RowWriterReplay {
    const OPERATION: OperationId = OperationId::new("relations.row_writer");
    type Prepared = Input<C>;
    type Expected = Vec<[u64; 5]>;
    type Output<'a> = &'a Sink<C>;
    fn prepare(
        capture: &Capture,
        kit: C,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let cells = kit;
        let edges = catalog::edges(capture)?;
        catalog::check_length(capture, <Self as ReplayCase<I, C>>::OPERATION, edges.len())?;
        let file = FileId::from(13);
        let rows = edges
            .iter()
            .map(|row| SyntaxChildRow {
                parent: cells.node_id(file, row[0].into()),
                child: cells.node_id(file, row[1].into()),
                ordinal: i64::from(row[2]).into(),
                field: row[3].into(),
                file,
            })
            .collect();
        let expected = catalog::lines(capture, "row-words.capture")?
            .map(|line| {
                let words = line
                    .split('\t')
                    .map(str::parse::<u64>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| ReplayError::new(error.to_string()))?;
                words.try_into().map_err(|captured: Vec<u64>| {
                    ReplayError::new(format!(
                        "reference syntax-child row has {} cells; expected five",
                        captured.len()
                    ))
                })
            })
            .collect::<Result<Vec<[u64; 5]>, _>>()?;
        catalog::check_length(
            capture,
            <Self as ReplayCase<I, C>>::OPERATION,
            expected.len(),
        )?;
        let sink = Sink {
            cells,
            words: Vec::with_capacity(edges.len()),
            reports: Vec::with_capacity(1),
        };
        Ok(Preparation {
            prepared: Input { rows, sink },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        for &row in &state.rows {
            state.sink.write(row);
        }
        state
            .sink
            .partial("missing token".into(), Missing::Kind(TOKEN.into()));
        &state.sink
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        catalog::verdict(checks, "ordered-tree-edges", &actual.words == expected);
        catalog::verdict(
            checks,
            "typed-partial-kind",
            actual.reports == [Missing::Kind("token".into())],
        );
    }
}
