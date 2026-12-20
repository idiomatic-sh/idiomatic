//! Original binding phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::check::types::{CallBinding, ModuleChecks, QueryRequest};
use ryo_ryoql::checking::types::ImportGraph;
use ryo_ryoql::expanding::types::{PreparedRootLink, StepIdentityMap};
use ryo_ryoql::fragment_binding::types::CallSite;
use ryo_ryoql::linking::types::LinkedCall;
use ryo_ryoql::program::types::{FragmentProgram, FragmentPrograms, ParsedQueryBundle};
use ryo_ryoql::query_syntax::types::{
    ArgumentValue, Condition, Expression, SourceReference, WrittenOperand,
};
use ryo_ryoql::query_tokens::types::StepName;
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::{QueryBundle, QueryModuleCatalog, RyoQlQuery};
use ryo_ryoql::{
    checking::interface::CheckingServicePort,
    expanding::interface::ExpandingServicePort,
    fragment_binding::{interface::FragmentBindingServicePort, types::BoundArguments},
    linking::interface::LinkingServicePort,
    program::interface::ProgramServicePort,
    query_tokens::types::QueryTrace,
    remapping::{interface::RemappingServicePort, types::ParameterCheck},
    rooting::interface::RootingServicePort,
    ryo_ql_syntax::interface::RyoQlSyntaxServicePort,
};

/// Replay the authenticated bound fragment input spans expectation.
pub(crate) struct BindingReplay;
impl<K: Instruments, I: CheckServicePort + 'static> ReplayCase<K, I> for BindingReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.binding");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut data = check::restore(capture, kit, "binding")?;
        let mutations = crate::fixtures::mutations(capture)?;
        let mut request = data
            .prepared
            .requests
            .first()
            .ok_or_else(|| ReplayError::new("missing primary captured root"))?
            .clone();
        let id = <&QuerySourceId>::from(&request.text).to_string();
        let root = <&str>::from(QueryView::from(&request.text));
        let changed = root.replacen(&mutations.binding_needle, "", 1);
        if changed == root {
            return Err(ReplayError::new("captured scalar binding changed"));
        }
        request.text = RyoQlQuery::try_from(QueryBundle {
            id: id.as_str().into(),
            text: changed.as_str().into(),
            catalog: <&QueryModuleCatalog>::from(&request.text),
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        data.prepared.requests.push(request);
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut answers = actual;
        let last = answers
            .pop()
            .and_then(Result::err)
            .map(|error| format!("binding\trefusal\t{error}"))
            .into_iter()
            .collect::<Vec<_>>();
        let (refusal, positive): (Vec<_>, Vec<_>) = expected
            .iter()
            .cloned()
            .partition(|row| row.starts_with("binding\trefusal\t"));
        check::matches_rows(
            checks,
            "missing-required-scalar-and-call-origin",
            &refusal,
            &last,
        );
        check::compare(
            &positive,
            answers,
            checks,
            "bound-fragment-input-spans",
            |query, rows| {
                let id = &query.source;
                for contract in &query.linked.fragment_contracts {
                    for input in &contract.inputs {
                        rows.push(format!(
                            "binding\t{id}\t{}\t{}\t{}\t{}\t{}",
                            u64::from(contract.first),
                            u64::from(contract.result),
                            <&str>::from(QueryView::from(input.name.as_ref())),
                            usize::from(input.span.start),
                            usize::from(input.span.end)
                        ));
                    }
                }
            },
        );
    }
}

/// Verify the contract input, remapped source and substituted filter literal together.
pub(crate) struct ArgumentsReplay;
impl<
    K: Instruments,
    I: CheckServicePort + 'static,
    F: FnOnce(&Capture, &[String]) -> Result<(), ReplayError>,
> ReplayCase<K, (I, F)> for ArgumentsReplay
{
    const OPERATION: OperationId = OperationId::new("ryoql.arguments");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        (kit, verify): (I, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = check::invocation(capture, kit, "bound-call")?;
        verify(capture, &data.expected)?;
        Ok(data)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        check::checked(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_bound(expected, actual, checks);
    }
}
/// Match both binding and remapping against the original call observation.
pub(super) fn verify_bound(
    expected: &[String],
    actual: Vec<Result<CheckedQuery, CheckError>>,
    checks: &mut OracleChecks,
) {
    check::compare(
        expected,
        actual,
        checks,
        "bound-input-and-scalar",
        |query, rows| {
            if let [contract] = query.linked.fragment_contracts.as_slice()
                && let [input] = contract.inputs.as_slice()
                && let ArgumentValue::Text(value) = &input.value
                && let [step] = query.linked.steps.as_slice()
                && let Expression::Select(select) = &step.expression
                && let SourceReference::Relation(source) = &select.from.reference
                && let [Condition::Test(filter)] = select.filters.as_slice()
                && let WrittenOperand::Text(literal) = &filter.right
            {
                rows.push(format!(
                    "bound-call\t{}\t{}\t{}\t{}\t{}",
                    <&str>::from(QueryView::from(input.name.as_ref())),
                    <&str>::from(QueryView::from((value).as_ref())),
                    step.name.0,
                    <&str>::from(QueryView::from((source).as_ref())),
                    <&str>::from(QueryView::from((literal).as_ref()))
                ));
            }
        },
    );
}

/// Verify each phase independently on the same authenticated invocation used for the measured call.
pub(crate) fn verify_invocation(
    capture: &Capture,
    expected: &[String],
    syntax: &impl RyoQlSyntaxServicePort,
    program: &impl ProgramServicePort,
    modules: &ModuleChecks<
        impl CheckingServicePort,
        impl ExpandingServicePort,
        impl LinkingServicePort,
        impl RootingServicePort,
    >,
    calls: &CallBinding<impl FragmentBindingServicePort, impl RemappingServicePort>,
) -> Result<(), ReplayError> {
    let request = crate::fixtures::invocation(capture)?;
    let mut bundle = syntax
        .read_bundle(&request.text)
        .map_err(|error| ReplayError::new(format!("expected captured invocation: {error:?}")))?;
    let root_id = <&QuerySourceId>::from(&request.text);

    let mut prepared = prepare_root(&request, &mut bundle, program, modules)?;
    let root = &mut bundle.root;
    let step = root
        .steps
        .first_mut()
        .ok_or_else(|| ReplayError::new("missing invocation step"))?;
    let Expression::Call(call) = &mut step.expression else {
        return Err(ReplayError::new("expected captured call"));
    };
    let invocation = modules
        .linking
        .link_call(
            root_id,
            prepared
                .root_imports
                .0
                .get(call.name.as_ref())
                .ok_or_else(|| ReplayError::new("missing invocation import"))?,
            call.span,
            &[],
        )
        .map_err(|error| ReplayError::new(format!("expected invocation: {error:?}")))?;
    let fragment = bundle
        .fragments
        .get_mut(&invocation.target)
        .ok_or_else(|| ReplayError::new("missing captured module"))?;
    program.assign_fragment(&mut fragment.steps, &mut fragment.result.step);

    let inherited = BoundArguments::default();
    calls
        .binding
        .remap_call_with_inputs(
            &[],
            call,
            &inherited,
            &[],
            CallSite {
                source: root_id,
                trace: &[],
            },
            ParameterCheck::Strict,
        )
        .map_err(|error| ReplayError::new(format!("expected literal inputs: {error:?}")))?;
    let bound = calls
        .binding
        .bind_arguments(
            &[],
            CallSite {
                source: &invocation.target,
                trace: &invocation.trace,
            },
            fragment,
            call,
            &[],
            &inherited,
        )
        .map_err(|error| ReplayError::new(format!("expected both inputs: {error:?}")))?;
    if bound.parameters.0.len() != fragment.parameters.len() {
        return Err(ReplayError::new("unexpected bound"));
    }
    let identities = modules
        .expanding
        .identities(
            fragment,
            &invocation.target,
            &step.name,
            &invocation.trace,
            &mut prepared.next,
            call.span,
        )
        .map_err(|error| ReplayError::new(format!("expected hygienic identities: {error:?}")))?;
    if identities.0.len() != fragment.steps.len() {
        return Err(ReplayError::new("unexpected identities"));
    }
    verify_contract(
        expected,
        fragment,
        &bound,
        &identities,
        &invocation,
        &step.name,
        (&modules.expanding, &calls.remapping),
    )
}

/// Prepare the resolved aliases and confirm the caller's root attribution.
fn prepare_root(
    request: &QueryRequest,
    bundle: &mut ParsedQueryBundle,
    program: &impl ProgramServicePort,
    modules: &ModuleChecks<
        impl CheckingServicePort,
        impl ExpandingServicePort,
        impl LinkingServicePort,
        impl RootingServicePort,
    >,
) -> Result<PreparedRootLink, ReplayError> {
    let root_id = <&QuerySourceId>::from(&request.text);
    let root = &mut bundle.root;
    program.assign_root(&mut root.steps, &mut root.emit.step, &mut root.observations);

    modules.rooting.assign_root_identities(root);
    let graph = ImportGraph {
        root: root
            .imports
            .iter()
            .map(|import| modules.linking.resolve_import(root_id, import))
            .collect(),
        fragments: bundle
            .fragments
            .iter()
            .filter(|(_, fragment)| !fragment.imports.is_empty())
            .map(|(id, fragment)| {
                (
                    id.clone(),
                    fragment
                        .imports
                        .iter()
                        .map(|import| modules.linking.resolve_import(id, import))
                        .collect(),
                )
            })
            .collect(),
    };
    let fragments = FragmentPrograms(bundle.fragments.clone());
    let checks = modules
        .checking
        .fragments_checked(&request.text, root, &fragments, graph);
    let prepared = modules
        .expanding
        .prepare_root_link(&request.text, root, checks)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    if &prepared.root_id != root_id {
        return Err(ReplayError::new("changed invocation source id"));
    }
    modules
        .rooting
        .bind_declared_sources(
            root,
            &request.observations,
            &prepared.root_imports,
            &fragments,
            root_id,
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
    modules.rooting.attribute_root(root, root_id);
    if root.step_origins.len() != 1 {
        return Err(ReplayError::new("unexpected root"));
    }

    Ok(prepared)
}

/// Compare the remapped relation and scalar substitution with the recorded contract.
fn verify_contract(
    expected: &[String],
    fragment: &mut FragmentProgram,
    bound: &BoundArguments,
    identities: &StepIdentityMap,
    invocation: &LinkedCall,
    step: &StepName,
    (expansion, remapping): (&impl ExpandingServicePort, &impl RemappingServicePort),
) -> Result<(), ReplayError> {
    let Expression::Select(select) = &mut fragment
        .steps
        .first_mut()
        .ok_or_else(|| ReplayError::new("missing fragment step"))?
        .expression
    else {
        return Err(ReplayError::new("expected module select"));
    };
    remapping
        .remap_select(
            select,
            identities,
            &bound.inputs,
            &bound.parameters,
            &invocation.target,
            &invocation.trace,
        )
        .map_err(|error| ReplayError::new(format!("expected bound source: {error:?}")))?;
    let SourceReference::Relation(source) = &select.from.reference else {
        return Err(ReplayError::new("expected a bound relation"));
    };
    let [Condition::Test(filter)] = select.filters.as_slice() else {
        return Err(ReplayError::new("expected one comparison"));
    };
    let WrittenOperand::Text(literal) = &filter.right else {
        return Err(ReplayError::new("expected a bound scalar"));
    };
    let tail = format!("{}\t{}\t{}", step.0, source.as_ref(), literal.as_ref());
    let trace = QueryTrace::from(invocation.trace.to_vec());
    let contract = expansion
        .contract(
            fragment,
            &invocation.target,
            step,
            &trace,
            &fragment.steps,
            &bound.inputs,
        )
        .map_err(|error| ReplayError::new(format!("expected module contract: {error:?}")))?;

    let [input] = contract.inputs.as_slice() else {
        return Err(ReplayError::new("expected one bound input"));
    };
    let ArgumentValue::Text(value) = &input.value else {
        return Err(ReplayError::new("expected a literal source"));
    };
    let row = format!(
        "bound-call\t{}\t{}\t{tail}",
        input.name.as_ref(),
        value.as_ref()
    );
    if expected != [row] {
        return Err(ReplayError::new(
            "direct invocation differs from captured bound-call",
        ));
    }
    Ok(())
}
