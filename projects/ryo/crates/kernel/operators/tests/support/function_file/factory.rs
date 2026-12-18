//! Restore and replay the original four function facts and distinct file projection.
use crate::run_factory;
use crate::tables::TestTable;
use instrumentation::{Instruments, Off};
use ryo_operators as ops;
use ryo_operators::{
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectedColumns, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::SelectArguments,
    prepare::types::PlanInput, run::types::NodeTable,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError, Suite};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::io::Write;
use std::path::Path;

/// Register the historical profile under its original operation name.
pub(crate) fn register<W>(suite: &mut Suite<W>) -> Result<(), ReplayError>
where
    W: Write,
{
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/function-file");
    suite.run::<FunctionFile>(Capture::manifest(&directory))
}

/// One preparation and execution of the captured file projection.
struct FunctionFile;
impl<I: Instruments> ReplayCase<I> for FunctionFile {
    const OPERATION: OperationId = OperationId::new("function-file");
    type Prepared = (Option<FunctionFacts>, I);
    type Expected = u64;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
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
        execute(facts.take().ok_or(OperatorFault::NotRun)?, kit.clone())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "distinct-file",
            match actual {
                Ok(NodeTable::Materialized(table))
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
    call: OperatorCall,
    /// Four input columns in their historical order.
    shape: Shape,
    /// One row for each source function.
    source: TestTable,
    /// Function spellings in encounter order.
    symbols: Dictionary,
}

/// Reconstruct the historical facts from the authenticated file.
pub(crate) fn decode(text: &[u8]) -> Result<FunctionFacts, OperatorFault> {
    // build 139's Function fixture records node, name, file and span for all four rows.
    let fixture_words = crate::kernel_fixture::symbols(Off);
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
    let absolute = |line: usize, column: usize| -> Result<u64, OperatorFault> {
        let prefix = lines.get(..line - 1).ok_or(OperatorFault::InvalidSpan)?;
        let current = lines.get(line - 1).ok_or(OperatorFault::InvalidSpan)?;
        if current.len() < column - 1 {
            return Err(OperatorFault::InvalidSpan);
        }
        u64::try_from(prefix.iter().map(|prior| prior.len()).sum::<usize>() + column - 1)
            .map_err(|_overflow| OperatorFault::InvalidSpan)
    };
    let mut symbols = fixture_words.layer(&FrozenDictionary::default());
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
    .collect::<Result<Vec<_>, OperatorFault>>()?;
    let source = TestTable::from_rows(
        &shape,
        &rows.iter().map(<[_; 4]>::as_slice).collect::<Vec<_>>(),
    );
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![ops::operands::types::SelectSource {
            step: 0.into(),
            alias: ops::compare::types::SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![ops::operands::types::SelectItem {
                name: "f".to_owned().into(),
                value: ops::compare::types::PlanExpression::Column(
                    ops::compare::types::ExpressionColumn {
                        column: "file".to_owned().into(),
                        alias: ops::compare::types::SourceAlias::Unwritten,
                    },
                ),
            }]
            .into(),
        ),
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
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
) -> Result<NodeTable<TestTable>, OperatorFault>
where
    I: Instruments,
{
    let FunctionFacts {
        call,
        shape,
        source,
        symbols,
    } = facts;
    let mut worker = run_factory::using_dictionary(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![source],
        kit,
        symbols,
    )?;
    run_factory::execute(&mut worker)
}
