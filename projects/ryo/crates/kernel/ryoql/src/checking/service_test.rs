//! Modules are checked for repeated step names and import aliases before any call is expanded.
use super::interface::CheckingServicePort as _;
use crate::cases_test as cases;
use crate::cases_test::IMPORT;
use crate::check::errors::CheckError;
use crate::check::interface::CheckServicePort as _;
use crate::checking::types::ImportGraph;
use crate::linking::errors::LinkingError;
use crate::linking::interface::LinkingServicePort as _;
use crate::program::types::FragmentPrograms;
use crate::program::types::ImportDeclaration;
use crate::program::types::LetStep;
use crate::query_syntax::types::Columns;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::Joining;
use crate::query_syntax::types::QuerySource;
use crate::query_syntax::types::Select;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepName;
use crate::query_tokens::types::StepSpelling;
use crate::query_tokens::types::WrittenLiteral;
use crate::query_tokens::types::WrittenName;
use crate::query_tokens::types::WrittenRelation;
use crate::query_tokens::types::{QuerySourceId, QuerySpan, QueryView};
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::compare::types::SourceAlias;
use std::collections::BTreeMap;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// Two steps with different names.
    DistinctSteps,
    /// Two steps with one name.
    RepeatedStep,
    /// Two imports under one alias.
    RepeatedAlias,
}

type Value = ();
type Failure = LinkingError;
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

fn import(module: &str) -> ImportDeclaration {
    ImportDeclaration {
        alias: WrittenName::from(String::from("same")),
        module: WrittenLiteral::from(String::from(module)),
        span: fixture_span(),
    }
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let req = cases::request(cases::ROOT, &cases::catalog(&[]));
    let mut root = cases::parser()
        .read(cases::ROOT.into())
        .expect("valid query");
    match scenario {
        Scenario::DistinctSteps => root.steps = vec![step("one"), step("two")],
        Scenario::RepeatedStep => root.steps = vec![step("one"), step("one")],
        Scenario::RepeatedAlias => root.imports = vec![import("one"), import("two")],
    }
    let linker = crate::linking::factory::new(Off);
    let graph = ImportGraph {
        root: root
            .imports
            .iter()
            .map(|import| linker.resolve_import(&req.text.root.id, import))
            .collect(),
        fragments: BTreeMap::default(),
    };
    super::factory::new(Off)
        .fragments_checked(&req.text, &root, &FragmentPrograms::default(), graph)
        .map(|_| ())
}

#[test]
fn steps_with_different_names_are_admitted() {
    assert_eq!(
        subject(Scenario::DistinctSteps).expect("original case succeeds"),
        ()
    );
}

#[test]
fn a_step_name_written_twice_is_refused_at_the_second_step() {
    let error = &subject(Scenario::RepeatedStep).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn an_alias_written_twice_is_refused_at_the_second_import() {
    let error = &subject(Scenario::RepeatedAlias).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn fragment_checks_skip_empty_catalogs_and_identify_the_duplicate_declaration() {
    let kit = Recorder::default();
    let check = cases::checker(kit.clone());
    let _plain = check
        .check(cases::request(cases::ROOT, &cases::catalog(&[])))
        .expect("empty catalog");
    let invalid = "output relation<file:file, file:file>; let hits=select file from \"function\"; return hits;";
    let result = check.check(cases::request(
        IMPORT,
        &cases::catalog(&[("fragment", invalid)]),
    ));
    let Err(CheckError::Located { origin, error }) = result else {
        panic!("expected duplicate column refusal")
    };
    assert_eq!(origin.source_id.to_string(), "fragment");
    assert!(matches!(*error, CheckError::Invalid { .. }));
    let snapshot = kit.snapshot().expect("balanced fragment rejection");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_ryoql::checking::service::fragments_checked"].calls,
        1
    );
}

#[test]
fn an_orphan_resolution_cannot_supply_a_diagnostic_location() {
    let bundle = cases::request(cases::ROOT, &cases::catalog(&[])).text;
    let program = cases::parser().read(cases::ROOT.into()).expect("root");
    let extra = crate::linking::factory::new(Off).resolve_import(&bundle.root.id, &import("ghost"));
    let unknown = QuerySourceId::from(QueryView::from("unknown"));
    let graph = ImportGraph {
        root: Vec::new(),
        fragments: BTreeMap::from([(unknown, vec![extra])]),
    };
    let error = crate::checking::factory::new(Off)
        .fragments_checked(&bundle, &program, &FragmentPrograms::default(), graph)
        .expect_err("no fragment declared this resolution");
    assert_eq!(error.to_string(), "unexpected import resolution");
    let LinkingError::Located { origin, .. } = error;
    assert_eq!(origin.source_id, bundle.root.id);
    assert_eq!(origin.span, crate::cases::span(0, 0));
}

#[test]
fn a_fragment_entry_without_a_declaration_or_target_is_refused() {
    let bundle = cases::request(cases::ROOT, &cases::catalog(&[])).text;
    let program = cases::parser().read(cases::ROOT.into()).expect("root");
    let graph = ImportGraph {
        root: Vec::new(),
        fragments: BTreeMap::from([(bundle.root.id.clone(), Vec::new())]),
    };
    let error = crate::checking::factory::new(Off)
        .fragments_checked(&bundle, &program, &FragmentPrograms::default(), graph)
        .expect_err("no fragment declared this entry");
    let LinkingError::Located { origin, .. } = error;
    assert_eq!(origin.span, crate::cases::span(0, 0));
}
