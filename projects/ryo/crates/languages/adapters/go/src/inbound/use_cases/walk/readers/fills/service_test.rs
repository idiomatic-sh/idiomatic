//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::fixtures::contract::QuietKit;
use ryo_language::{AbsenceCause, Cells as _, Comment, Coverage, Relation};

type Input = Relation;
type Value = Coverage;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_worker_reads_comments"),
        word: Word::Succeeds,
        input: || Relation::Comment,
        expect: Expect::Value(Coverage::Answers),
    },
    Case {
        name: CaseName("project_analysis_owns_analyzed_source"),
        word: Word::Succeeds,
        input: || Relation::AnalyzedSource,
        expect: Expect::Value(Coverage::Elsewhere),
    },
    Case {
        name: CaseName("an_absent_relation_reports_its_cause"),
        word: Word::Succeeds,
        input: || Relation::Prose,
        expect: Expect::Value(Coverage::Absent(AbsenceCause::NotADocument)),
    },
];

fn check<I>(service: &impl FillsServicePort<I>)
where
    I: ryo_language::Instruments,
{
    /// Check the entire provider catalog against the dispatch implementation.
    macro_rules! supported {
        ($( $method:ident: $relation:ident $(=> $view:path)?; )*) => {
            for relation in [$(Relation::$relation),*] {
                assert_eq!(service.coverage(relation), Coverage::Answers, "{relation:?}");
            }
        };
    }
    each_reader!(supported);
    run(CASES, Word::Succeeds, |input| Ok(service.coverage(input)));
    assert_eq!(service.coverage(Relation::FilePackage), Coverage::Elsewhere);
}

fn subject(input: Input) -> Value {
    let provider = crate::fixtures::contracts::linked().expect("link the production worker");
    provider.walk().coverage(input)
}

#[test]
fn succeeds() {
    let traversal = DeclarationReaders {
        fields: crate::domain::fields::factory::new(QuietKit),
        scopes: crate::domain::scope_lookup::factory::new(QuietKit),
        signatures: crate::domain::signature_lookup::factory::new(QuietKit),
        specs: crate::domain::spec_lookup::factory::new(QuietKit),
    };
    let readers = crate::factory::relation_readers(
        &QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        &crate::domain::string_token::factory::new(QuietKit),
        ryo_language::TermsService,
        crate::domain::file_view::factory::new(QuietKit, |file, at| {
            ryo_language::CellsService.node_id(file, at)
        }),
        traversal,
        QuietKit,
    );
    check(&super::factory::new(QuietKit, readers));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn measured_dispatch() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::inbound::use_cases::walk::readers::fills::service::comment"
    ));
    let reader = crate::fixtures::reading::new(point.worker(), point.storage());
    let path = "comment/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/comment/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Comment>(path, input))
        .expect("one worker dispatch");
    contract::check(
        &crate::fixtures::reading::reading::<Comment>(&sample, path, input),
        "comment",
    );
    assert_eq!(usize::from(sample.rows), 3);
}

#[test]
fn supplied_readers_own_their_clocks() {
    assert_eq!(
        measured_rows(
            "//go:build linux\n\npackage p\ntype T int\nvar x T\nfunc f(a int) { y := \"a\"; y = a }\n"
        ),
        [2, 1, 1, 1, 1, 1, 5]
    );
    assert_eq!(measured_rows("package p\n"), [1, 0, 0, 0, 0, 0, 0]);
}

fn measured_rows(input: &str) -> [usize; 7] {
    use crate::inbound::use_cases::walk::fixtures::Reader;
    use ryo_language::{Assigns, Directive, Function, Parameter, Reference, Resolves, Scope};
    let scopes = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::scopes::service::ScopeWriter.scope_rows"
    ));
    let signatures = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::signatures::service::SignatureWriter.function_rows"
    ));
    let specs = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::specs::service::ResolutionWriter.resolves_rows"
    ));

    let traversal = DeclarationReaders {
        fields: crate::domain::fields::factory::new(QuietKit),
        scopes: crate::domain::scope_lookup::factory::new(QuietKit),
        signatures: crate::domain::signature_lookup::factory::new(QuietKit),
        specs: crate::domain::spec_lookup::factory::new(QuietKit),
    };
    let reader = |kit| {
        Reader::new(
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            crate::factory::build_worker(
                (
                    QuietKit,
                    ryo_language::testing::dictionaries::factory::new(QuietKit),
                ),
                crate::domain::language::factory::new(QuietKit),
                crate::domain::string_token::factory::new(QuietKit),
                ryo_language::TermsService,
                traversal.clone(),
                kit,
                crate::domain::roles::factory::new(
                    QuietKit,
                    crate::domain::siblings::factory::new(QuietKit),
                ),
            ),
            ryo_language::testing::trees::factory::new(QuietKit),
        )
    };
    let scope_reader = reader(scopes.worker());
    let scope = scopes
        .verify_once(|| scope_reader.reading::<Scope>("input.go", input))
        .expect("selected scope writer");
    let function_reader = reader(signatures.worker());
    let function = signatures
        .verify_once(|| function_reader.reading::<Function>("input.go", input))
        .expect("selected function writer");
    let resolution_reader = reader(specs.worker());
    let resolves = specs
        .verify_once(|| resolution_reader.reading::<Resolves>("input.go", input))
        .expect("selected resolution writer");
    let parameters = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::signatures::service::SignatureWriter.parameter_rows"
    ));
    let production = crate::fixtures::reading::new(parameters.worker(), parameters.storage());
    let parameter = parameters
        .verify_once(|| production.reading::<Parameter>("input.go", input))
        .expect("production parameter writer");
    let assignments = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::assignments::service::StatementWriter.statement_rows"
    ));
    let assignment_reader = reader(assignments.worker());
    let assigns = assignments
        .verify_once(|| assignment_reader.reading::<Assigns>("input.go", input))
        .expect("selected assignment reader");
    let constraints = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::constraints::service::DirectiveWriter.directive_rows"
    ));
    let directive_reader = reader(constraints.worker());
    let directive = constraints
        .verify_once(|| directive_reader.reading::<Directive>("input.go", input))
        .expect("selected build constraint reader");
    let slots = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::slots::service::SlotsService.reference_rows"
    ));
    let reference_reader = reader(slots.worker());
    let reference = slots
        .verify_once(|| reference_reader.reading::<Reference>("input.go", input))
        .expect("selected reference reader");
    [
        scope.rows,
        function.rows,
        resolves.rows,
        parameter.rows,
        assigns.rows,
        directive.rows,
        reference.rows,
    ]
    .map(usize::from)
}
