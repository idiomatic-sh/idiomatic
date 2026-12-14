//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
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
    let readers = crate::factory::relation_readers(
        &QuietKit,
        &|| crate::domain::go_names::service::GoNamesService,
        || crate::domain::go_names::service::GoNamesService,
        crate::domain::file_view::factory::new(QuietKit, |file, at| {
            ryo_language::CellsService.node_id(file, at)
        }),
        crate::domain::roles::factory::new(
            QuietKit,
            crate::domain::siblings::factory::new(QuietKit),
        ),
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
