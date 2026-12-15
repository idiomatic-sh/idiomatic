//! Original validation phase observations reached through the public checker.
use super::check::{Input, restore};
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::marker::PhantomData;
/// Replay the authenticated reject unregistered source expectation.
pub(crate) struct ValidationReplay<I>(PhantomData<I>);
impl<I: Instruments> ReplayCase<I> for ValidationReplay<I> {
    const OPERATION: OperationId = OperationId::new("ryoql.validation");
    type Prepared = Input<I>;
    type Expected = (String, Vec<String>);
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = restore(capture, kit, "validation")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .pop()
            .ok_or_else(|| ReplayError::new("missing control captured root"))?;
        let control_id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text).to_string();
        let original = <&str>::from(ryo_ryoql::ryo_ql_syntax::service::root(&request.text));
        let replaced = original.replace(
            &mutations.validation_relation,
            "unregistered-capture-source",
        );
        if replaced == original {
            return Err(ReplayError::new("original control source has changed"));
        }
        request.text = ryo_ryoql::ryo_ql_syntax::service::with_modules(
            control_id.as_str().into(),
            replaced.as_str().into(),
            ryo_ryoql::ryo_ql_syntax::service::modules(&request.text),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        data.prepared.requests = vec![request];
        Ok(Preparation {
            prepared: data.prepared,
            expected: (control_id, data.expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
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
        super::check::matches_rows(checks, "reject-unregistered-source", expected_rows, &rows);
    }
}

/// Verify an unresolved emit using the independently recorded span of the original emit.
pub(crate) struct EmitReplay;
impl ReplayCase<ryo_replay::RecordingKit> for EmitReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.missing-emit");
    type Prepared = Input<ryo_replay::ComponentKit>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_ryoql::ryo_ql_syntax::service::{modules, root, root_id, with_modules};
        let mut data = super::check::primary(
            capture,
            kit.at_point("ryo_ryoql::validation::service::check_program_outputs"),
            "rooting",
        )?;
        let request = data
            .prepared
            .requests
            .first_mut()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = root_id(&request.text).to_string();
        let original = <&str>::from(root(&request.text));
        // Both names occupy ten bytes, preserving the independently captured offsets.
        let changed = original.replacen("emit violations subject", "emit unresolved subject", 1);
        if changed == original {
            return Err(ReplayError::new("expected the captured violations emit"));
        }
        request.text = with_modules(
            id.as_str().into(),
            changed.as_str().into(),
            modules(&request.text),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        super::check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_ryoql::CheckError;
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
        super::check::matches_rows(checks, "missing-emit-location", expected, &rows);
    }
}

/// Prepared linked program and the exact input declarations of its original request.
pub(crate) struct LinkedInput {
    /// Production validator with the selected recorder.
    validator: ryo_ryoql::ValidationService<
        ryo_relations::CatalogService,
        ryo_operators::operator_catalog::service::OperatorCatalogService<ryo_replay::RecordingKit>,
        ryo_replay::RecordingKit,
    >,
    /// Original root and its source namespace.
    request: ryo_ryoql::QueryRequest,
    /// Linked once before the standalone component clock begins.
    linked: ryo_ryoql::WrittenProgram,
}

/// Only admitted roots have linked input. `ValidationReplay` and `EmitReplay`
/// exercise refusals through the checker, including the diagnostic location.
fn linked_expected(capture: &Capture, id: &str) -> Result<usize, ReplayError> {
    use super::ryo_ql_syntax::expected;
    let admissions = expected(capture, &format!("FRONT\t{id}\t"))?;
    let roots = expected(capture, &format!("ROOT\t{id}\t"))?;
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
impl ReplayCase<ryo_replay::RecordingKit> for LinkedReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.validate-linked");
    type Prepared = LinkedInput;
    type Expected = usize;
    type Output<'a> = Result<Vec<ryo_ryoql::PlanParameter>, ryo_ryoql::ValidationError>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_ryoql::Check as _;
        let request = crate::fixtures::documents(capture)?
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing primary query"))?;
        let id = ryo_ryoql::ryo_ql_syntax::service::root_id(&request.text);
        let expected = linked_expected(capture, &id.to_string())?;
        let linked = super::check::checker(instrumentation::Off)
            .check(request.clone())
            .map_err(|error| ReplayError::new(error.to_string()))?
            .linked;
        let validator = ryo_ryoql::ValidationService::new(
            ryo_relations::CatalogService,
            ryo_operators::operator_catalog::service::OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                kit.clone(),
            ),
            kit,
        );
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
        use ryo_ryoql::Validation as _;
        state.validator.validate(&state.linked, &state.request)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "linked-admission-and-parameters",
            match actual {
                Ok(parameters) if *expected == parameters.len() => Ok(()),
                result => Err(ReplayError::new(format!(
                    "expected admission with {expected} parameters, observed {result:?}"
                ))),
            },
        );
    }
}
