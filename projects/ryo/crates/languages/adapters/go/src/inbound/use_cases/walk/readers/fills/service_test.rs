//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::Reader;
use crate::types::GoStringReaders;
use crate::types::ReaderKits;
use ryo_language::AbsenceCause;
use ryo_language::Assigns;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Comment;
use ryo_language::Directive;
use ryo_language::Function;
use ryo_language::Instruments;
use ryo_language::Parameter;
use ryo_language::Reference;
use ryo_language::Relation;
use ryo_language::Resolves;
use ryo_language::Scope;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_replay::PointProbe;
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
    I: Instruments,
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
    cases::run(CASES, Word::Succeeds, |input| Ok(service.coverage(input)));
    assert_eq!(service.coverage(Relation::FilePackage), Coverage::Elsewhere);
}

fn subject(input: Input) -> Value {
    let provider = crate::fixtures::contracts::linked().expect("link the production worker");
    provider.as_ref().walk.coverage(input)
}

#[test]
fn succeeds() {
    let traversal = DeclarationReaders {
        fields: crate::domain::fields::factory::new(QuietKit),
        scopes: crate::domain::scope_lookup::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
        ),
        signatures: crate::domain::signature_lookup::factory::new(QuietKit),
        specs: crate::domain::spec_lookup::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
        ),
    };
    let readers = crate::factory::build_readers(
        ReaderKits {
            worker: QuietKit,
            projection: QuietKit,
        },
        ryo_provider_fixtures::dictionaries(QuietKit),
        GoStringReaders {
            tokens: &crate::domain::string_token::factory::new(QuietKit),
            literals: crate::domain::literals::factory::new(QuietKit),
        },
        ryo_provider_fixtures::terms(QuietKit),
        crate::domain::file_view::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
            Cells::node_id,
        ),
        traversal,
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
    );
    check(&super::factory::new(QuietKit, readers));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn measured_dispatch() {
    let point = PointProbe::new(concat!(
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
    let scopes = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::scopes::service::ScopeWriter.scope_rows"
    ));
    let signatures = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::signatures::service::SignatureWriter.function_rows"
    ));
    let specs = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::specs::service::ResolutionWriter.resolves_rows"
    ));

    let reader = |kit| {
        Reader::new(
            ryo_provider_fixtures::dictionaries(QuietKit),
            crate::fixtures::contracts::selected(
                crate::domain::language::factory::new,
                crate::domain::string_token::factory::new,
                kit,
            ),
            ryo_provider_fixtures::trees(QuietKit),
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
    let parameters = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::signatures::service::SignatureWriter.parameter_rows"
    ));
    let production = crate::fixtures::reading::new(parameters.worker(), parameters.storage());
    let parameter = parameters
        .verify_once(|| production.reading::<Parameter>("input.go", input))
        .expect("production parameter writer");
    let assignments = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::assignments::service::StatementWriter.statement_rows"
    ));
    let assignment_reader = reader(assignments.worker());
    let assigns = assignments
        .verify_once(|| assignment_reader.reading::<Assigns>("input.go", input))
        .expect("selected assignment reader");
    let constraints = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::constraints::service::DirectiveWriter.directive_rows"
    ));
    let directive_reader = reader(constraints.worker());
    let directive = constraints
        .verify_once(|| directive_reader.reading::<Directive>("input.go", input))
        .expect("selected build constraint reader");
    let slots = PointProbe::new(concat!(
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
