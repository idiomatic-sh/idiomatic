//! A fragment's parameters are replaced by what its call binds them to, and a parameter nothing binds is refused.
use super::interface::RemappingServicePort as _;
use crate::cases_test as cases;
use crate::check::interface::CheckServicePort as _;
use crate::expanding::types::StepIdentityMap;
use crate::fragment_binding::types::Bindings;
use crate::fragment_binding::types::FragmentBindingKey;
use crate::linking::errors::LinkingError;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryView;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::cells::types::Integer;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// An operand reads a parameter the call binds.
    Bound,
    /// An operand reads a parameter the call does not bind.
    Unbound,
}

type Value = ();
type Failure = LinkingError;
/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let mut bindings = Bindings::default();
    if matches!(scenario, Scenario::Bound) {
        let _previous = bindings.0.insert(
            FragmentBindingKey("limit".into()),
            ArgumentValue::Number(Integer::from(3)),
        );
    }
    let mut parsed = cases::parser()
        .read(
            r#"let a=select * from "function" where id=$limit; emit a subject file key(file);"#
                .into(),
        )
        .expect("valid filter");
    let Expression::Select(select) = &mut parsed.steps[0].expression else {
        panic!("select")
    };
    let Condition::Test(filter) = &mut select.filters[0] else {
        panic!("filter")
    };
    filter.span = fixture_span();
    super::factory::new(Off).remap_select(
        select,
        &StepIdentityMap::default(),
        &Bindings::default(),
        &bindings,
        &QuerySourceId::from(QueryView::from("module")),
        &[],
    )
}

#[test]
fn a_bound_parameter_operand_is_remapped() {
    assert_eq!(
        subject(Scenario::Bound).expect("original case succeeds"),
        ()
    );
}

#[test]
fn an_unbound_parameter_operand_is_refused_at_its_filter() {
    let error = &subject(Scenario::Unbound).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn one_fragment_select_records_one_remap_with_the_bound_literal() {
    let kit = Recorder::default();
    let modules = cases::catalog(&[("filter", cases::PARAMETERIZED_FILTER)]);
    let root = "import keep from \"filter\"; let result=keep(wanted=\"node\"); emit result subject file key(file);";
    let query = cases::checker(kit.clone())
        .check(cases::request(root, &modules))
        .expect("bound fragment");
    let Expression::Select(select) = &query.linked.steps[0].expression else {
        panic!("expected expanded select")
    };
    let [Condition::Test(filter)] = select.filters.as_slice() else {
        panic!("one condition")
    };
    let WrittenOperand::Text(literal) = &filter.right else {
        panic!("substitution must resolve the parameter")
    };
    assert_eq!(literal.as_ref(), "node");
    let snapshot = kit.snapshot().expect("balanced remap");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::remapping::service::remap_select"];
    assert_eq!(point.calls, 1);
}
