//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use ryo_language::AbsenceCause;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::Relation;
use ryo_language::RelationsItem as _;
use ryo_language::TreesServicePort as FileTrees;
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
        input: || Relation::Visibility,
        expect: Expect::Value(Coverage::Absent(AbsenceCause::NotCode)),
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
    provider.as_ref().walk.as_ref().coverage(input)
}

#[test]
fn succeeds() {
    let view = crate::domain::file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            ryo_provider_fixtures::cells(QuietKit),
            FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        ),
    );
    let values = crate::domain::walked_values::factory::new(
        QuietKit,
        view.clone(),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
    );
    let readers = crate::factory::build_readers(
        QuietKit,
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        view,
        values,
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
    let source = Source::fixture(
        "comment/input.jsonc",
        include_bytes!("../../../../../../tests/fixtures/relations/comment/input.jsonc"),
    );
    let count = contract::check_with(source, Comment::KINDS, |path, bytes| {
        point
            .verify_once(|| reader.read_at::<Comment>(path, bytes))
            .expect("one comment dispatch on the selected worker")
    });
    assert_eq!(count, 3);
}
