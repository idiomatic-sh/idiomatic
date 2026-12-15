//! Restore and replay the original four function facts and distinct file projection.
use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators as ops;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError, Suite};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::{CellKind, Shape, ShapeColumn};

/// Register the historical profile under its original operation name.
pub(crate) fn register<W>(suite: &mut Suite<W>) -> Result<(), ReplayError>
where
    W: std::io::Write,
{
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/profile/function-file");
    suite.run::<FunctionFile>(Capture::manifest(&directory))
}

/// One preparation and execution of the captured file projection.
struct FunctionFile;
impl<I: Instruments> ReplayCase<I> for FunctionFile {
    const OPERATION: OperationId = OperationId::new("function-file");
    type Prepared = (Option<FunctionFacts>, I);
    type Expected = u64;
    type Output<'a>
        = Result<ops::NodeTable<TestTable>, ops::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1
            || capture.file("query.ryoql")?
                != include_bytes!("../../fixtures/profile/function-file/query.ryoql")
            || capture.file("points")?
                != include_bytes!("../../fixtures/profile/function-file/points")
            || capture.file("stops.capture")?
                != include_bytes!("../../fixtures/profile/function-file/stops.capture")
        {
            return Err(ReplayError::new(
                "original profile query or expectations differ",
            ));
        }
        Ok(Preparation {
            prepared: (
                Some(
                    decode(capture.file("files/function/input.rs")?)
                        .map_err(|fault| ReplayError::new(fault.to_string()))?,
                ),
                kit,
            ),
            expected: 0,
        })
    }
    fn run((facts, kit): &mut Self::Prepared) -> Self::Output<'_> {
        execute(facts.take().ok_or(ops::OperatorFault::NotRun)?, kit.clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "distinct-file",
            match actual {
                Ok(ops::NodeTable::Materialized(table))
                    if table.names().eq(["f"]) && table.rows_as_words() == [vec![*expected]] =>
                {
                    Ok(())
                }
                _ => Err(ReplayError::new("expected one projected file in column f")),
            },
        );
    }
}

/// Boundaries and symbols of the four functions, restored before measurement.
pub(crate) struct FunctionFacts {
    /// Typed projection of the file column.
    call: ops::OperatorCall,
    /// Four input columns in their historical order.
    shape: Shape,
    /// One row for each source function.
    source: TestTable,
    /// Function spellings in encounter order.
    symbols: ryo_symbols::intern::types::Dictionary,
}

/// Reconstruct the historical facts from the authenticated file.
pub(crate) fn decode(text: &[u8]) -> Result<FunctionFacts, ops::OperatorFault> {
    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    // build 139's Function fixture records node, name, file and span for all four rows.
    let shape = Shape::from(
        [
            ("id", CellKind::Node),
            ("name", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let lines = text
        .split_inclusive(|byte| *byte == b'\n')
        .collect::<Vec<_>>();
    let absolute = |line: usize, column: usize| -> Result<u64, ops::OperatorFault> {
        let prefix = lines
            .get(..line - 1)
            .ok_or(ops::OperatorFault::InvalidSpan)?;
        let current = lines.get(line - 1).ok_or(ops::OperatorFault::InvalidSpan)?;
        if current.len() < column - 1 {
            return Err(ops::OperatorFault::InvalidSpan);
        }
        u64::try_from(prefix.iter().map(|prior| prior.len()).sum::<usize>() + column - 1)
            .map_err(|_overflow| ops::OperatorFault::InvalidSpan)
    };
    let mut symbols = ryo_symbols::factory::new(instrumentation::Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let rows = [
        (1, "outer", 1, 1, 29),
        (14, "inner", 1, 14, 27),
        (30, "run", 3, 1, 12),
        (44, "run", 5, 1, 12),
    ]
    .into_iter()
    .map(|(node, name, line, start, end)| {
        Ok([
            node,
            u64::from(u32::from(
                fixture_words.intern(&mut symbols, name.as_bytes().into()),
            )),
            0,
            (absolute(line, start)? << u32::BITS) | absolute(line, end)?,
        ])
    })
    .collect::<Result<Vec<_>, ops::OperatorFault>>()?;
    let source = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 4]>::as_slice).collect::<Vec<_>>(),
    );
    let call = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            step: 0.into(),
            alias: ops::SourceAlias::Unwritten,
        }],
        columns: ops::SelectedColumns::Items(
            vec![ops::SelectItem {
                name: "f".to_owned().into(),
                value: ops::PlanExpression::Column(ops::ExpressionColumn {
                    column: "file".to_owned().into(),
                    alias: ops::SourceAlias::Unwritten,
                }),
            }]
            .into(),
        ),
        condition: ops::RowCondition::Every,
        count: ops::CountMark::Unmarked,
        probe: ops::ProbeMark::Unmarked,
    });
    Ok(FunctionFacts {
        call,
        shape,
        source,
        symbols,
    })
}

/// Bind and execute the captured projection once.
pub(crate) fn execute<I>(
    facts: FunctionFacts,
    kit: I,
) -> Result<ops::NodeTable<TestTable>, ops::OperatorFault>
where
    I: Instruments,
{
    let FunctionFacts {
        call,
        shape,
        source,
        symbols,
    } = facts;
    let mut worker = builder::using_dictionary(
        ryo_symbols::factory::new(instrumentation::Off),
        &[(&call, &[ops::PlanInput::Relation(0.into())])],
        &[shape],
        vec![source],
        kit,
        symbols,
    )?;
    builder::execute(&mut worker)
}
