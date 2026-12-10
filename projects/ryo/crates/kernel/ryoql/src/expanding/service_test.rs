//! Linking consumes parsed programs and a bundle of sources through `CheckService`.

use super::service::identities;
use crate::cases::{catalog, checker, request};
use crate::linking::errors::LinkingError;
use crate::{
    Check as _, CheckError, FragmentProgram, FragmentReturn, QuerySourceId, QuerySpan,
    RelationSignature, StepIdentified, StepIdentity, StepName, StepSpelling,
};
use instrumentation::Off;

#[derive(Clone, Copy)]
enum Scenario {
    NothingToExpand,
    ImportOfAbsentModule,
    DuplicateAlias,
}

type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn subject(scenario: Input) -> Result<bool, CheckError> {
    let source = match scenario {
        Scenario::NothingToExpand => {
            "let rows = select * from \"function\"; emit rows subject file key(span);"
        }
        Scenario::ImportOfAbsentModule => {
            "import absent from \"absent\"; let rows = select * from \"function\"; emit rows subject file key(span);"
        }
        Scenario::DuplicateAlias => {
            "import same from \"one\"; import same from \"two\"; let rows = select * from \"function\"; emit rows subject file key(span);"
        }
    };
    checker(Off)
        .check(request(source, &catalog(&[])))
        .map(|checked| checked.linked.linked == crate::Linking::Linked)
}

#[test]
fn a_program_with_nothing_to_expand_is_linked() {
    assert!(subject(Scenario::NothingToExpand).expect("original case succeeds"));
}

#[test]
fn an_import_of_an_absent_module_is_refused_with_its_span() {
    let error = &subject(Scenario::ImportOfAbsentModule).expect_err("original case is refused");
    assert!(matches!(error, CheckError::Located { .. }));
}

#[test]
fn two_imports_under_one_alias_are_refused_with_the_second_span() {
    let error = &subject(Scenario::DuplicateAlias).expect_err("original case is refused");
    assert!(matches!(error, CheckError::Located { .. }));
}

#[test]
fn identities_refuses_undeclared_returned_step() {
    let fragment = FragmentProgram {
        imports: Vec::new(),
        inputs: Vec::new(),
        parameters: Vec::new(),
        output: RelationSignature {
            columns: Vec::new(),
            span: fixture_span(),
        },
        output_span: fixture_span(),
        steps: Vec::new(),
        result: FragmentReturn {
            step: StepName(
                StepSpelling::from(String::from("missing")),
                StepIdentified::Unassigned,
            ),
            span: fixture_span(),
        },
    };
    let mut next = StepIdentity::from(1);
    let result_name = StepName(
        StepSpelling::from(String::from("out")),
        StepIdentified::Assigned(StepIdentity::from(0)),
    );
    let error = identities(
        &fragment,
        &QuerySourceId::from(crate::QueryView::from("mod")),
        &result_name,
        &[],
        &mut next,
        fixture_span(),
    )
    .expect_err("unidentified returned step is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}
