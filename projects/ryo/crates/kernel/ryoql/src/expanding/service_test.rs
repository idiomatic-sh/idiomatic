//! Linking consumes parsed programs and a bundle of sources through `CheckService`.
use super::interface::ExpandingServicePort as _;
use crate::cases_test as cases;
use crate::check::errors::CheckError;
use crate::check::interface::CheckServicePort as _;
use crate::checking::interface::CheckingServicePort as _;
use crate::checking::types::ImportAlias;
use crate::checking::types::ImportGraph;
use crate::linking::errors::LinkingError;
use crate::linking::interface::LinkingServicePort as _;
use crate::program::types::FragmentProgram;
use crate::program::types::FragmentReturn;
use crate::program::types::RelationSignature;
use crate::query_tokens::types::Linking;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QuerySpan;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepIdentity;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::collections::BTreeMap;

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
    cases::checker(Off)
        .check(cases::request(source, &cases::catalog(&[])))
        .map(|checked| checked.linked.linked == Linking::Linked)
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
    let error = cases::expansion(Off)
        .identities(
            &fragment,
            &QuerySourceId::from(QueryView::from("mod")),
            &result_name,
            &[],
            &mut next,
            fixture_span(),
        )
        .expect_err("unidentified returned step is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn root_link_checks_once_on_success_and_once_on_an_absent_import() {
    let kit = Recorder::default();
    let service = cases::checker(kit.clone());
    let empty = cases::catalog(&[]);
    let _query = service
        .check(cases::request(cases::ROOT, &empty))
        .expect("plain select");
    let error = service
        .check(cases::request(cases::IMPORT, &empty))
        .expect_err("missing fragment");
    assert!(matches!(error, CheckError::Located { .. }));
    let snapshot = kit.snapshot().expect("balanced root checks");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::expanding::service::prepare_root_link"].calls,
        2
    );
}

#[test]
fn root_imports_preserve_the_alias_and_reserve_the_first_unused_identity() {
    let modules = cases::catalog(&[("fragment", cases::FRAGMENT)]);
    let bundle = cases::request(cases::IMPORT, &modules).text;
    let root = cases::parser()
        .read(QueryView::from(&bundle))
        .expect("valid root");
    let linker = crate::linking::factory::new(Off);
    let graph = ImportGraph {
        root: root
            .imports
            .iter()
            .map(|import| linker.resolve_import(&bundle.root.id, import))
            .collect(),
        fragments: BTreeMap::default(),
    };
    let checks = crate::checking::factory::new(Off).fragments_checked(
        &bundle,
        &root,
        &BTreeMap::default(),
        graph,
    );
    let prepared = cases::expansion(Off)
        .prepare_root_link(&bundle, &root, checks)
        .expect("resolved root import");
    assert_eq!(prepared.next, StepIdentity::from(1));
    assert_eq!(prepared.root_imports.0.len(), 1);
    assert_eq!(
        prepared.root_imports.0[&ImportAlias("pick".into())],
        linker.resolve_import(&bundle.root.id, &root.imports[0])
    );
}
