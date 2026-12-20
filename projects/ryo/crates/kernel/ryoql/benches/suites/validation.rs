//! Original validation phase observations reached through the public checker.
use super::check::Input;
use super::{check, ryo_ql_syntax as syntax_suite};
use instrumentation::Instruments;
use instrumentation::Off;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest};
use ryo_ryoql::program::types::WrittenProgram;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::{QueryBundle, QueryModuleCatalog, RyoQlQuery};
use ryo_ryoql::validation::errors::ValidationError;
use ryo_ryoql::validation::interface::ValidationServicePort;
use ryo_ryoql::validation::types::PlanParameters;

/// Replay the authenticated reject unregistered source expectation.
pub(crate) struct ValidationReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for ValidationReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.validation");
    type Prepared = Input<I>;
    type Expected = (String, Vec<String>);
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = check::restore(capture, kit, "validation")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = <&QuerySourceId>::from(&request.text).to_string();
        let original = <&str>::from(QueryView::from(&request.text));
        let replaced = original.replace(
            &mutations.validation_relation,
            "unregistered-capture-source",
        );
        if replaced == original {
            return Err(ReplayError::new("original control source has changed"));
        }
        request.text = RyoQlQuery::try_from(QueryBundle {
            id: control_id.as_str().into(),
            text: replaced.as_str().into(),
            catalog: <&QueryModuleCatalog>::from(&request.text),
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        data.prepared.requests = vec![request];
        Ok(Preparation {
            prepared: data.prepared,
            expected: (control_id, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (control_id, expected_rows) = expected;
        let rows = actual
            .into_iter()
            .map(|result| match result {
                Err(error) => format!("validation\t{control_id}\t{error}"),
                Ok(_) => String::from("unexpectedly accepted"),
            })
            .collect::<Vec<_>>();
        check::matches_rows(checks, "reject-unregistered-source", expected_rows, &rows);
    }
}

/// Verify an unresolved emit using the independently recorded span of the original emit.
pub(crate) struct EmitReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for EmitReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.missing-emit");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = check::primary(capture, kit, "rooting")?;
        let request = data
            .prepared
            .requests
            .first_mut()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = <&QuerySourceId>::from(&request.text).to_string();
        let original = <&str>::from(QueryView::from(&request.text));
        // Both names occupy ten bytes, preserving the independently captured offsets.
        let changed = original.replacen("emit violations subject", "emit unresolved subject", 1);
        if changed == original {
            return Err(ReplayError::new("expected the captured violations emit"));
        }
        request.text = RyoQlQuery::try_from(QueryBundle {
            id: id.as_str().into(),
            text: changed.as_str().into(),
            catalog: <&QueryModuleCatalog>::from(&request.text),
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let rows = actual
            .into_iter()
            .map(|result| match result {
                Err(CheckError::Located { origin, error }) if matches!(
                    &*error,
                    CheckError::Invalid { span, message }
                        if *span == origin.span
                            && message.to_string() == "no step named `unresolved` above this line"
                ) => format!(
                    "rooting\t{0}\t{0}\t{1}\t{2}",
                    origin.source_id,
                    usize::from(origin.span.start),
                    usize::from(origin.span.end)
                ),
                Err(error) => format!("unexpected refusal: {error}"),
                Ok(_) => String::from("unexpected acceptance"),
            })
            .collect::<Vec<_>>();
        check::matches_rows(checks, "missing-emit-location", expected, &rows);
    }
}

/// Prepared linked program and the exact input declarations of its original request.
pub(crate) struct LinkedInput<I> {
    /// Production validator with the selected recorder.
    validator: I,
    /// Original root and its source namespace.
    request: QueryRequest,
    /// Linked once before the standalone component clock begins.
    linked: WrittenProgram,
}

/// Only admitted roots have linked input. `ValidationReplay` and `EmitReplay`
/// exercise refusals through the checker, including the diagnostic location.
fn linked_expected(capture: &Capture, id: &str) -> Result<usize, ReplayError> {
    let admissions = syntax_suite::expected(capture, &format!("FRONT\t{id}\t"))?;
    let roots = syntax_suite::expected(capture, &format!("ROOT\t{id}\t"))?;
    let ([front], [root]) = (admissions.as_slice(), roots.as_slice()) else {
        return Err(ReplayError::new(
            "expected one admission and one root per source",
        ));
    };
    let front = front.split('\t').collect::<Vec<_>>();
    let ["FRONT", _, "accepted"] = front.as_slice() else {
        return Err(ReplayError::new("linked validation needs an admitted root"));
    };
    let root = root.split('\t').collect::<Vec<_>>();
    let ["ROOT", _, steps, imports, parameters, observations, emit] = root.as_slice() else {
        return Err(ReplayError::new("invalid archived root layout"));
    };
    if emit.is_empty()
        || [steps, imports, observations]
            .iter()
            .any(|n| n.parse::<usize>().is_err())
    {
        return Err(ReplayError::new("invalid archived root metadata"));
    }
    let count = parameters
        .parse::<usize>()
        .map_err(|error| ReplayError::new(format!("invalid archived parameter count {error}")))?;
    // These archives store counts only. Zero specifies the entire parameter list.
    if count != 0 {
        return Err(ReplayError::new(
            "archive parameter names and types before replaying a parameterized root",
        ));
    }
    Ok(count)
}

/// Run the full validation operation independently of parsing and linking.
pub(crate) struct LinkedReplay;
impl<K: Instruments, I: ValidationServicePort + 'static> ReplayCase<K, I> for LinkedReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.validate-linked");
    type Prepared = LinkedInput<I>;
    type Expected = usize;
    type Output<'a> = Result<PlanParameters, ValidationError>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let request = crate::fixtures::documents(capture)?
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = <&QuerySourceId>::from(&request.text);
        let expected = linked_expected(capture, id.as_ref())?;
        let linked = check::checker(Off)
            .check(request.clone())
            .map_err(|error| ReplayError::new(error.to_string()))?
            .linked;
        let validator = kit;
        Ok(Preparation {
            prepared: LinkedInput {
                validator,
                request,
                linked,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.validator.validate(&state.linked, &state.request)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "linked-admission-and-parameters",
            match actual {
                Ok(parameters) if *expected == parameters.0.len() => Ok(()),
                result => Err(ReplayError::new(format!(
                    "expected admission with {expected} parameters, observed {result:?}"
                ))),
            },
        );
    }
}
