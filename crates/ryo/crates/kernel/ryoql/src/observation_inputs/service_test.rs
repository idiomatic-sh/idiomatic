//! Bound input admission proved with typed declarations and real `CheckService`.

use super::errors::ObservationInputsError;
use super::service::validate_local_input;
use crate::cases::{catalog, checker, request};
use crate::{
    BoundObservationInput, Check as _, CheckError, ObservationBindingName, ObservationColumn,
};
use instrumentation::Off;
use ryo_operators::StepScope;
use ryo_relations::HostedRelation;
use ryo_table::CellKind;
use std::collections::BTreeSet;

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
                name: ryo_table::ColumnName::from(String::from(*column)),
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
                name: ryo_relations::HostRelationName::from(String::from("host.placed")),
                columns: Vec::new(),
            });
            vec![declaration("host.placed", &["id"])]
        }
        Input::BlankColumn => vec![declaration("observed", &[" "])],
        Input::DuplicateColumn => vec![declaration("observed", &["id", "id"])],
    };
    let mut seen = BTreeSet::new();
    for entry in &inputs {
        validate_local_input(&mut seen, &[], &hosted, entry)?;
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
        matches!(error, ObservationInputsError::SourceCollision { name } if <&str>::from(crate::check::service::observation_binding_name_text(name)) == "observed")
    );
}

#[test]
fn catalog_collision() {
    let mut req = request(crate::cases::ROOT, &catalog(&[]));
    req.observations = vec![declaration("function", &["id"])];
    let error = checker(Off)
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
        matches!(error, ObservationInputsError::SourceCollision { name } if <&str>::from(crate::check::service::observation_binding_name_text(name)) == "host.placed")
    );
}

#[test]
fn blank_column() {
    let error = &subject(Input::BlankColumn).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::Column { input, column } if <&str>::from(crate::check::service::observation_binding_name_text(input)) == "observed" && column.as_ref() == " ")
    );
}

#[test]
fn duplicate_column() {
    let error = &subject(Input::DuplicateColumn).expect_err("original case is refused");
    assert!(
        matches!(error, ObservationInputsError::Column { input, column } if <&str>::from(crate::check::service::observation_binding_name_text(input)) == "observed" && column.as_ref() == "id")
    );
}
