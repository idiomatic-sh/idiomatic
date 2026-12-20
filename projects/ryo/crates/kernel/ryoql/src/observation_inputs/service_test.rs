//! Bound input admission proved with typed declarations and real `CheckService`.
use super::errors::ObservationInputsError;
use crate::cases_test as cases;
use crate::check::errors::CheckError;
use crate::check::interface::CheckServicePort as _;
use crate::check::types::BoundObservationInput;
use crate::check::types::ObservationBindingName;
use crate::check::types::ObservationColumn;
use crate::observation_inputs::interface::ObservationInputsServicePort as _;
use crate::observation_inputs::types::SeenObservationBindings;
use crate::query_tokens::types::QueryView;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::prepare::types::StepScope;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedRelation;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::ColumnName;

#[derive(Clone, Copy)]
enum Scenario {
    Empty,
    Distinct,
    CatalogNameNotAdmitted,
    BlankName,
    DuplicateInput,
    HostedCollision,
    BlankColumn,
    DuplicateColumn,
}
type Input = Scenario;
type Value = ();
type Failure = ObservationInputsError;

fn declaration(name: &str, columns: &[&str]) -> BoundObservationInput {
    BoundObservationInput {
        name: ObservationBindingName::from(String::from(name)),
        columns: columns
            .iter()
            .map(|column| ObservationColumn {
                name: ColumnName::from(String::from(*column)),
                kind: CellKind::Node,
            })
            .collect(),
        scope: StepScope::PerFile,
    }
}

fn subject(input: Input) -> Result<Value, Failure> {
    let mut hosted = Vec::new();
    let inputs = match input {
        Input::Empty => Vec::new(),
        Input::Distinct => vec![
            declaration("first", &["id"]),
            declaration("second", &["id"]),
        ],
        Input::CatalogNameNotAdmitted => vec![declaration("indent-region", &["id"])],
        Input::BlankName => vec![declaration(" \t", &["id"])],
        Input::DuplicateInput => vec![
            declaration("observed", &["id"]),
            declaration("observed", &["other"]),
        ],
        Input::HostedCollision => {
            hosted.push(HostedRelation {
                name: HostRelationName::from(String::from("host.placed")),
                columns: Vec::new(),
            });
            vec![declaration("host.placed", &["id"])]
        }
        Input::BlankColumn => vec![declaration("observed", &[" "])],
        Input::DuplicateColumn => vec![declaration("observed", &["id", "id"])],
    };
    let mut seen = SeenObservationBindings::default();
    let owner = crate::observation_inputs::factory::new(Off);
    for entry in &inputs {
        owner.validate_local_input(&mut seen, &[], &hosted, entry)?;
    }
    Ok(())
}

#[test]
fn no_bound_inputs() {
    assert_eq!(subject(Input::Empty).expect("original case succeeds"), ());
}

#[test]
fn column_names_are_local_to_each_input() {
    assert_eq!(
        subject(Input::Distinct).expect("original case succeeds"),
        ()
    );
}

#[test]
fn catalog_names_only_collide_when_admitted() {
    assert_eq!(
        subject(Input::CatalogNameNotAdmitted).expect("original case succeeds"),
        ()
    );
}

#[test]
fn blank_input() {
    let error = &subject(Input::BlankName).expect_err("original case is refused");
    assert!(matches!(error, ObservationInputsError::BlankName));
}

#[test]
fn duplicate_input() {
    let error = &subject(Input::DuplicateInput).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::SourceCollision { name } if <&str>::from(QueryView::from((name).as_ref())) == "observed")
    );
}

#[test]
fn catalog_collision() {
    let mut req = cases::request(cases::ROOT, &cases::catalog(&[]));
    req.observations = vec![declaration("function", &["id"])];
    let error = cases::checker(Off)
        .check(req)
        .expect_err("catalog collision is refused through CheckService");
    assert!(
        matches!(error, CheckError::ObservationInputs { message } if message.to_string().contains("function"))
    );
}

#[test]
fn hosted_collision() {
    let error = &subject(Input::HostedCollision).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::SourceCollision { name } if <&str>::from(QueryView::from((name).as_ref())) == "host.placed")
    );
}

#[test]
fn blank_column() {
    let error = &subject(Input::BlankColumn).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::Column { input, column } if <&str>::from(QueryView::from((input).as_ref())) == "observed" && column.as_ref() == " ")
    );
}

#[test]
fn duplicate_column() {
    let error = &subject(Input::DuplicateColumn).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::Column { input, column } if <&str>::from(QueryView::from((input).as_ref())) == "observed" && column.as_ref() == "id")
    );
}

#[test]
fn checker_records_local_validation_and_preserves_catalog_precedence() {
    let kit = Recorder::default();
    let check = cases::checker(kit.clone());
    for (name, columns) in [("function", &["id", "id"]), ("observed", &["id", "id"])] {
        let mut raw = cases::request(cases::ROOT, &cases::catalog(&[]));
        raw.observations.push(declaration(name, columns));
        let CheckError::ObservationInputs { message } =
            check.check(raw).expect_err("invalid declaration")
        else {
            panic!("expected input validation error")
        };
        let expected = if name == "function" {
            "observation input `function` repeats or shadows an existing source"
        } else {
            "observation input `observed` has a blank or repeated column `id`"
        };
        assert_eq!(message.to_string(), expected);
    }
    let snapshot = kit.snapshot().expect("balanced refusals");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryoql.check.inputs"].calls, 2);
    assert_eq!(
        points["ryo_ryoql::observation_inputs::service::validate_local_input"].calls,
        1
    );
}
