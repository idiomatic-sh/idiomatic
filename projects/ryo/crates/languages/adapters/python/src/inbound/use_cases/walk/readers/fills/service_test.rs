//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use crate::settings::Settings;
use crate::types::ReaderViews;
use ryo_language::AbsenceCause;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_replay::PointProbe;
use std::sync::Arc;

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
        input: || Relation::Visibility,
        expect: Expect::Value(Coverage::Absent(AbsenceCause::NoSuchConstruct)),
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
    let provider = crate::fixtures::contracts::linked(
        QuietKit,
        QuietKit,
        Settings::default(),
        &crate::fixtures::contracts::ordinary(QuietKit),
    )
    .expect("link the production worker");
    provider.as_ref().walk.coverage(input)
}

#[test]
fn succeeds() {
    let nodes = crate::fixtures::contracts::nodes();
    let lookups =
        crate::fixtures::contracts::model_lookups(crate::fixtures::contracts::scopes(), QuietKit);
    let literals =
        crate::domain::literal_facts::factory::new(lookups.names.clone(), nodes.clone(), QuietKit);
    let readers = crate::factory::build_readers(
        ReaderViews {
            view: Arc::new(lookups.builder()),
            nodes: nodes.clone(),
            lexical: crate::fixtures::contracts::lexical_facts(
                crate::fixtures::contracts::spelling(),
                nodes.clone(),
                &lookups,
            ),
        },
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        lookups.names.clone(),
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        &lookups,
        literals,
        ryo_language::walk::factory::new(QuietKit),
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
    let reader = crate::fixtures::contracts::probe(point.worker(), point.storage());
    let source = Source::Fixture(
        &[(
            "input.py",
            include_str!("../../../../../../tests/fixtures/relations/comment/input.py"),
        )],
        crate::fixtures::relations::named("comment"),
    );
    let count = contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Comment>(path, text))
            .expect("one comment dispatch on the selected worker")
    });
    assert_eq!(count, 4);
}
