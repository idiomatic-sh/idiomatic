//! The root of a bundle is given identities for its steps and an origin for its emit.
use super::interface::RootingServicePort as _;
use crate::cases_test as cases;
use crate::cases_test::FRAGMENT;
use crate::cases_test::IMPORT;
use crate::check::interface::CheckServicePort as _;
use crate::program::types::LetStep;
use crate::program::types::WrittenEmit;
use crate::program::types::WrittenProgram;
use crate::query_syntax::types::Columns;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::QuerySource;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::Attribution;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::WrittenRelation;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::compare::types::SourceAlias;
use ryo_table::table::types::ColumnName;
use std::collections::BTreeMap;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// A root whose steps carry no identity.
    UnidentifiedSteps,
}

/// Whether every step of the root has an identity.
type Value = bool;

/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn step(name: &str) -> LetStep {
    LetStep {
        name: StepName(
            StepSpelling::from(String::from(name)),
            StepIdentified::Unassigned,
        ),
        expression: Expression::Select(Select {
            columns: Columns::Every,
            from: QuerySource {
                reference: SourceReference::Relation(WrittenRelation::from(String::from(
                    "function",
                ))),
                alias: SourceAlias::Unwritten,
                span: fixture_span(),
            },
            join: Joining::Alone,
            filters: Vec::new(),
        }),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Value {
    let Scenario::UnidentifiedSteps = scenario;
    let mut program = WrittenProgram {
        linked: Linking::Unlinked,
        imports: Vec::new(),
        origins: Vec::new(),
        fragment_contracts: Vec::new(),
        step_origins: BTreeMap::new(),
        observations: Vec::new(),
        emit_origin: Attribution::Unlocated,
        parameters: Vec::new(),
        steps: vec![step("one"), step("two")],
        emit: WrittenEmit {
            step: StepName(
                StepSpelling::from(String::from("two")),
                StepIdentified::Unassigned,
            ),
            subject: ColumnName::from(String::from("file")),
            key: vec![ColumnName::from(String::from("span"))],
            span: fixture_span(),
        },
    };
    super::factory::new(cases::operators(Off), Off).assign_root_identities(&mut program);
    program
        .steps
        .iter()
        .all(|step| matches!(step.name.1, StepIdentified::Assigned(_)))
}

#[test]
fn every_step_of_the_root_is_given_an_identity() {
    assert!(subject(Scenario::UnidentifiedSteps));
}

#[test]
fn root_attribution_keeps_a_fragment_step_and_labels_the_emit() {
    let kit = Recorder::default();
    let checked = cases::checker(kit.clone())
        .check(cases::request(
            IMPORT,
            &cases::catalog(&[("fragment", FRAGMENT)]),
        ))
        .expect("linked fragment");
    let Attribution::Located(emit) = checked.linked.emit_origin else {
        panic!("missing emit origin")
    };
    assert_eq!(emit.source_id, checked.source);
    assert_eq!(emit.span, checked.root.emit.span);
    let sites = checked
        .linked
        .step_origins
        .values()
        .map(|origin| origin.source_id.to_string())
        .collect::<Vec<_>>();
    assert_eq!(sites, ["fragment"]);
    let snapshot = kit.snapshot().expect("balanced root attribution");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::rooting::service::attribute_root"].calls,
        1
    );
}
