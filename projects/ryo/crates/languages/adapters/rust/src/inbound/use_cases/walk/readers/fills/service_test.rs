//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::fixtures::contract::QuietKit;
use ryo_language::{AbsenceCause, Comment, Coverage, Relation};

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
    let readers = crate::factory::relation_readers(
        QuietKit,
        crate::factory::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
        ryo_language::DecodedService,
        crate::domain::refinements::factory::new(QuietKit),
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
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = crate::inbound::use_cases::walk::fixtures::FillProbe::new(
        &worker,
        point.storage(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            point.storage(),
        )),
    );
    let source = contract::Source::Fixture(
        "comment",
        include_str!("../../../../../../tests/fixtures/relations/comment/input.rs"),
    );
    let count = contract::check(source, |path, text| {
        point
            .verify_once(|| reader.read::<Comment>(path, text))
            .expect("one worker dispatch")
    });
    assert_eq!(count, 7);
}
