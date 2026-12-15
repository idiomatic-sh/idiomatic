//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::relations::collections::relations::fixtures::contract::{Source, check_with};
use crate::fixtures::contract::QuietKit;
use ryo_language::{Comment, Coverage, Relation, RelationsItem as _};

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
        expect: Expect::Value(Coverage::Absent(ryo_language::AbsenceCause::NotCode)),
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
    let view = crate::domain::file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_language::CellsService,
            ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                .clone(),
        ),
    );
    let values = crate::domain::walked_values::factory::new(
        QuietKit,
        view.clone(),
        ryo_language::DecodedService,
    );
    let readers = crate::factory::build_readers(
        QuietKit,
        ryo_language::DiagnosticRowsService::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
        ),
        view,
        values,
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
    let source = Source::fixture(
        "comment/input.jsonc",
        include_bytes!("../../../../../../tests/fixtures/relations/comment/input.jsonc"),
    );
    let count = check_with(source, Comment::kinds(), |path, bytes| {
        point
            .verify_once(|| reader.read_at::<Comment>(path, bytes))
            .expect("one comment dispatch on the selected worker")
    });
    assert_eq!(count, 3);
}
