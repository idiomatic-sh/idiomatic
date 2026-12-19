//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract::{self, Source};
use crate::fixtures::contract::QuietKit;
use crate::fixtures::{contracts, relations};
use crate::inbound::use_cases::walk::readers::fills::interface::ReaderVocabulary;
use ryo_language::AbsenceCause;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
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
        input: || Relation::ImplBlock,
        expect: Expect::Value(Coverage::Absent(AbsenceCause::NotYetRead)),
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
    let provider = contracts::linked().expect("link the production worker");
    provider.as_ref().walk.as_ref().coverage(input)
}

#[test]
fn succeeds() {
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    let (views, syntax) = contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let readers = crate::factory::build_readers(
        &QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        views,
        syntax,
        crate::domain::model::factory::new(QuietKit, keys.clone()),
        keys,
        ReaderVocabulary {
            flow_words: ryo_language::author::concepts::flow::factory::new(QuietKit),
            terms: ryo_provider_fixtures::terms(QuietKit),
        },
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
    let reader = contracts::probe(point.worker(), point.storage());
    let source = Source {
        answer: FactAnswer::Answered(FillExtent::Asked),
        files: &[
            (
                "input.js",
                include_str!("../../../../../../tests/fixtures/relations/comment/input.js"),
            ),
            (
                "input.mts",
                include_str!("../../../../../../tests/fixtures/relations/comment/input.mts"),
            ),
            (
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/comment/input.ts"),
            ),
        ],
        expected: relations::named("comment"),
    };
    let count = contract::check(&source, |path, text| {
        point
            .verify_once(|| reader.reading::<Comment>(path, text))
            .expect("one worker dispatch")
    });
    assert_eq!(count, 6);
}
