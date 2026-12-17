//! Original program phase observations reached through the public checker.
use super::check;
use super::check::Input;
use super::ryo_ql_syntax::{ReadInput, ReadReplay};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_syntax::types::{Expression, Joining, SourceReference};
use ryo_ryoql::query_tokens::types::{QuerySourceId, StepIdentified, StepName};
use ryo_ryoql::ryo_ql_syntax::errors::SyntaxError;
use ryo_ryoql::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;

/// Replay the authenticated fragment identity boundaries expectation.
pub(crate) struct ProgramReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for ProgramReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.program");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check::restore(capture, kit, "program")
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        check::compare(
            expected,
            actual,
            checks,
            "fragment-identity-boundaries",
            |query, rows| {
                let id = &query.source;
                for contract in &query.linked.fragment_contracts {
                    rows.push(format!(
                        "program\t{id}\t{}\t{}\t{}",
                        u64::from(contract.first),
                        u64::from(contract.result),
                        contract.output.columns.len()
                    ));
                }
            },
        );
    }
}

/// Check declaration order and every identity bound to a source, emit or observation.
pub(crate) struct IdentityReplay;
impl<K: Instruments, I: RyoQlSyntaxServicePort + 'static> ReplayCase<K, I> for IdentityReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.identities");
    type Prepared = ReadInput<I>;
    type Expected = Vec<String>;
    type Output<'a> = (&'a QuerySourceId, Result<WrittenProgram, SyntaxError>);
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = <ReadReplay as ReplayCase<K, _>>::prepare(capture, kit)?;
        let root = data
            .expected
            .0
            .first()
            .and_then(|row| row.split('\t').nth(1))
            .ok_or_else(|| ReplayError::new("missing root id"))?;
        let emit = data
            .expected
            .0
            .first()
            .and_then(|row| row.split('\t').nth(6))
            .ok_or_else(|| ReplayError::new("missing emitted step"))?;
        let mut expected = Vec::new();
        let mut result = None;
        for (index, row) in data.expected.1.iter().enumerate() {
            let name = row
                .split('\t')
                .nth(2)
                .ok_or_else(|| ReplayError::new("missing step name"))?;
            expected.push(format!("{index}\t{name}"));
            if name == emit {
                result = Some(index);
            }
        }
        let index = result.ok_or_else(|| ReplayError::new("unknown emitted step"))?;
        expected.push(format!("emit\t{index}"));
        let bindings = crate::fixtures::text(capture, "bindings.capture")?;
        if bindings.is_empty()
            || bindings
                .lines()
                .any(|row| row.split('\t').next() != Some(root))
        {
            return Err(ReplayError::new("missing or mismatched root bindings"));
        }
        expected.extend(bindings.lines().map(str::to_owned));
        Ok(Preparation {
            prepared: data.prepared,
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ReadReplay as ReplayCase<K, I>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut rows = Vec::new();
        if let Ok(program) = actual.1 {
            for step in &program.steps {
                match step.name.1 {
                    StepIdentified::Assigned(id) => {
                        rows.push(format!("{}\t{}", u64::from(id), step.name.0));
                    }
                    StepIdentified::Unassigned => {
                        rows.push(String::from("missing identity"));
                    }
                }
            }
            if let StepIdentified::Assigned(id) = program.emit.step.1 {
                rows.push(format!("emit\t{}", u64::from(id)));
            }
            let root = actual.0;
            for step in &program.steps {
                if let Expression::Select(select) = &step.expression {
                    let name = &step.name.0;
                    if let SourceReference::Step(source) = &select.from.reference {
                        rows.push(format!("{root}\t{name}\tfrom\t{}", binding(source)));
                    }
                    if let Joining::Joined(join) = &select.join
                        && let SourceReference::Step(source) = &join.source.reference
                    {
                        rows.push(format!("{root}\t{name}\tjoin\t{}", binding(source)));
                    }
                }
            }
            for (index, observation) in program.observations.iter().enumerate() {
                rows.push(format!(
                    "{root}\t{index}\tobserve\t{}",
                    binding(&observation.step)
                ));
            }
        }
        check::matches_rows(checks, "step-identities", expected, &rows);
    }
}

/// Preserve an unresolved reference as a mismatching row instead of dropping it.
fn binding(step: &StepName) -> String {
    match step.1 {
        StepIdentified::Assigned(id) => format!("{}\t{}", step.0, u64::from(id)),
        StepIdentified::Unassigned => format!("{}\tunassigned", step.0),
    }
}
