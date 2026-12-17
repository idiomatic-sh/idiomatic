//! Original binding phase observations reached through the public checker.
use super::check;
use super::check::Input;
use instrumentation::Off;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::query_syntax::types::{
    ArgumentValue, Condition, Expression, SourceReference, WrittenOperand,
};
use ryo_ryoql::query_tokens::types::{QuerySourceId, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::{QueryBundle, QueryModuleCatalog, RyoQlQuery};
use ryo_ryoql::{
    binding::{interface::BindingServicePort as _, types::BoundArguments},
    checking::interface::CheckingServicePort as _,
    expanding::interface::ExpandingServicePort as _,
    linking::interface::LinkingServicePort as _,
    program::interface::ProgramServicePort as _,
    query_tokens::types::QueryTrace,
    remapping::{interface::RemappingServicePort as _, types::ParameterCheck},
    rooting::interface::RootingServicePort as _,
    ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _,
};

/// Replay the authenticated bound fragment input spans expectation.
pub(crate) struct BindingReplay;
impl<I: CheckServicePort + 'static> ReplayCase<RecordingKit, I> for BindingReplay {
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
impl<I: CheckServicePort + 'static> ReplayCase<RecordingKit, I> for ArgumentsReplay {
    const OPERATION: OperationId = OperationId::new("ryoql.arguments");
    type Prepared = Input<I>;
    type Expected = Vec<String>;
    type Output<'a> = Vec<Result<CheckedQuery, CheckError>>;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        super::query_tokens::verify_grammar()?;
        verify_invocation(capture)?;
        check::invocation(capture, kit, "bound-call")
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
}

/// Verify each phase independently on the same authenticated invocation used for the measured call.
fn verify_invocation(capture: &Capture) -> Result<(), ReplayError> {
    let request = crate::fixtures::invocation(capture)?;
    let mut bundle = check::syntax()
        .read_bundle(&request.text)
        .map_err(|error| ReplayError::new(format!("expected captured invocation: {error:?}")))?;
    let root = &mut bundle.root;
    let root_id = <&QuerySourceId>::from(&request.text);
    let program = ryo_ryoql::program::factory::new(Off);
    program.assign_root(&mut root.steps, &mut root.emit.step, &mut root.observations);
    let checking = ryo_ryoql::checking::factory::new(Off);
    let checks = checking.fragments_checked(&request.text, &bundle.fragments);
    if checks.imports.len() != 1 {
        return Err(ReplayError::new("unexpected checks"));
    }
    let imports = checking
        .validate_root(&request.text, root, &checks)
        .map_err(|error| ReplayError::new(format!("expected valid imports: {error:?}")))?;
    if !(imports.0.contains_key("keep")) {
        return Err(ReplayError::new("missing keep import"));
    }
    let rooting = ryo_ryoql::rooting::factory::new(check::operators(Off), Off);
    rooting.assign_root_identities(root);
    rooting
        .bind_declared_sources(
            root,
            &request.observations,
            &imports,
            &bundle.fragments,
            root_id,
        )
        .map_err(|error| ReplayError::new(format!("expected unshadowed sources: {error:?}")))?;
    let expand = check::expansion(Off);
    let mut prepared = expand
        .prepare_root_link(&request.text, root, &checks)
        .map_err(|error| ReplayError::new(format!("expected valid module: {error:?}")))?;
    if prepared.root_id.as_ref() != "invoke" {
        return Err(ReplayError::new("unexpected prepared"));
    }
    rooting.attribute_root(root, root_id);
    if root.step_origins.len() != 1 {
        return Err(ReplayError::new("unexpected root"));
    }
    let step = root
        .steps
        .first_mut()
        .ok_or_else(|| ReplayError::new("missing invocation step"))?;
    let Expression::Call(call) = &mut step.expression else {
        return Err(ReplayError::new("expected captured call"));
    };
    let linked = ryo_ryoql::linking::factory::new(Off)
        .link_call(
            root_id,
            root.imports
                .first()
                .ok_or_else(|| ReplayError::new("missing invocation import"))?,
            call.span,
            &[],
        )
        .map_err(|error| ReplayError::new(format!("expected linked invocation: {error:?}")))?;
    if linked.target.as_ref() != "shared/filter" {
        return Err(ReplayError::new("unexpected linked"));
    }
    let fragment = bundle
        .fragments
        .get_mut(&linked.target)
        .ok_or_else(|| ReplayError::new("missing captured module"))?;
    program.assign_fragment(&mut fragment.steps, &mut fragment.result.step);
    let binder = ryo_ryoql::binding::factory::new(Off);
    let inherited = BoundArguments::default();
    binder
        .remap_call_with_inputs(
            &[],
            call,
            &inherited,
            &[],
            root_id,
            &[],
            ParameterCheck::Strict,
        )
        .map_err(|error| ReplayError::new(format!("expected literal inputs: {error:?}")))?;
    let bound = binder
        .bind_arguments(
            &[],
            &linked.target,
            fragment,
            call,
            &[],
            &inherited,
            &linked.trace,
        )
        .map_err(|error| ReplayError::new(format!("expected both inputs: {error:?}")))?;
    if bound.parameters.0.len() != 1 {
        return Err(ReplayError::new("unexpected bound"));
    }
    let identities = expand
        .identities(
            fragment,
            &linked.target,
            &step.name,
            &linked.trace,
            &mut prepared.next,
            call.span,
        )
        .map_err(|error| ReplayError::new(format!("expected hygienic identities: {error:?}")))?;
    if identities.len() != 1 {
        return Err(ReplayError::new("unexpected identities"));
    }
    let Expression::Select(select) = &mut fragment
        .steps
        .first_mut()
        .ok_or_else(|| ReplayError::new("missing fragment step"))?
        .expression
    else {
        return Err(ReplayError::new("expected module select"));
    };
    ryo_ryoql::remapping::factory::new(Off)
        .remap_select(
            select,
            &identities,
            &bound.inputs,
            &bound.parameters,
            &linked.target,
            &linked.trace,
        )
        .map_err(|error| ReplayError::new(format!("expected bound source: {error:?}")))?;
    if !(matches!(&select.from.reference,SourceReference::Relation(name) if name.as_ref()=="syntax-tree"))
    {
        return Err(ReplayError::new("unexpected select.from.reference"));
    }
    let trace = QueryTrace::from(linked.trace.to_vec());
    let contract = expand
        .contract(
            fragment,
            &linked.target,
            &step.name,
            &trace,
            &fragment.steps,
            &bound.inputs,
        )
        .map_err(|error| ReplayError::new(format!("expected module contract: {error:?}")))?;
    if contract
        .inputs
        .first()
        .ok_or_else(|| ReplayError::new("empty contract"))?
        .name
        .as_ref()
        != "nodes"
    {
        return Err(ReplayError::new("unexpected contract"));
    }
    Ok(())
}
