//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::definitions::types::{DeclarationReaders, TraversalRows};
use crate::domain::go_names::service::GoNamesService;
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
    supplied_readers_own_their_clocks();
    measured_dispatch();

    let traversal = DeclarationReaders {
        fields: crate::domain::fields::factory::new(QuietKit),
        scopes: crate::domain::scope_lookup::factory::new(QuietKit),
        signatures: crate::domain::signature_lookup::factory::new(QuietKit),
        specs: crate::domain::spec_lookup::factory::new(QuietKit),
    };
    let rows = TraversalRows {
        scopes: crate::domain::scopes::factory::new(QuietKit, traversal.scopes.clone()),
        signatures: crate::domain::signatures::factory::new(
            QuietKit,
            traversal.signatures.clone(),
            GoNamesService,
        ),
        resolutions: crate::domain::specs::factory::new(
            QuietKit,
            traversal.specs.clone(),
            GoNamesService,
        ),
    };
    let readers = crate::factory::relation_readers(
        &QuietKit,
        &crate::domain::string_token::factory::new(QuietKit),
        || GoNamesService,
        crate::domain::file_view::factory::new(QuietKit, |file, at| {
            ryo_language::CellsService.node_id(file, at)
        }),
        traversal,
        rows,
    );
    check(&super::factory::new(QuietKit, readers));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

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

fn supplied_readers_own_their_clocks() {
    use crate::inbound::use_cases::walk::fixtures::Reader;
    use ryo_language::{Function, Parameter, Resolves, Scope};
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
    let rows = TraversalRows {
        scopes: crate::domain::scopes::factory::new(scopes.worker(), traversal.scopes.clone()),
        signatures: crate::domain::signatures::factory::new(
            signatures.worker(),
            traversal.signatures.clone(),
            GoNamesService,
        ),
        resolutions: crate::domain::specs::factory::new(
            specs.worker(),
            traversal.specs.clone(),
            GoNamesService,
        ),
    };
    let worker = crate::factory::build_worker(
        QuietKit,
        crate::domain::language::factory::new(QuietKit),
        crate::domain::string_token::factory::new(QuietKit),
        || GoNamesService,
        traversal,
        rows,
        crate::domain::roles::factory::new(
            QuietKit,
            crate::domain::siblings::factory::new(QuietKit),
        ),
    );
    let reader = Reader::new(worker, QuietKit);
    let input = "package p\ntype T int\nvar x T\nfunc f(a int) {}\n";
    let scope = scopes
        .verify_once(|| reader.reading::<Scope>("input.go", input))
        .expect("selected scope writer");
    let function = signatures
        .verify_once(|| reader.reading::<Function>("input.go", input))
        .expect("selected function writer");
    let resolves = specs
        .verify_once(|| reader.reading::<Resolves>("input.go", input))
        .expect("selected resolution writer");
    assert_eq!(usize::from(scope.rows), 2);
    assert_eq!(usize::from(function.rows), 1);
    assert_eq!(usize::from(resolves.rows), 1);
    let parameters = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::signatures::service::SignatureWriter.parameter_rows"
    ));
    let production = crate::fixtures::reading::new(parameters.worker(), parameters.storage());
    let parameter = parameters
        .verify_once(|| production.reading::<Parameter>("input.go", input))
        .expect("production parameter writer");
    assert_eq!(usize::from(parameter.rows), 1);
}
