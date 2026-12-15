//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{AbsenceCause, Comment, Coverage, FactAnswer, FillExtent, Relation};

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
    let keys = ryo_language::KeysService;
    let readers = crate::factory::build_readers(
        &QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::fixtures::contracts::tree_readers(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                .clone(),
        ),
        crate::domain::model::factory::new(QuietKit, keys),
        keys,
    );
    check(&super::factory::new(QuietKit, readers));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn measured_dispatch() {
    use crate::domain::relations::collections::relations::fixtures::contract::check;

    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::inbound::use_cases::walk::readers::fills::service::comment"
    ));
    let reader = probe(point.worker(), point.storage());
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
    let count = check(&source, |path, text| {
        point
            .verify_once(|| reader.reading::<Comment>(path, text))
            .expect("one worker dispatch")
    });
    assert_eq!(count, 6);
}
