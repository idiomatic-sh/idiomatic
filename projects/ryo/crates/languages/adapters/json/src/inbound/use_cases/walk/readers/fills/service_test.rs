//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    AbsenceCause, CellsService, Comment, Coverage, DiagnosticRowsService, FileTrees, Instruments,
    ProjectInputsServicePort as _, Relation, RelationsItem as _,
};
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
    provider.walk().coverage(input)
}

#[test]
fn succeeds() {
    let view = crate::domain::file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        crate::domain::syntax::factory::new(
            QuietKit,
            CellsService,
            FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit)).clone(),
        ),
    );
    let values = crate::domain::walked_values::factory::new(
        QuietKit,
        view.clone(),
        ryo_language::factory::new(QuietKit).decoded(),
    );
    let readers = crate::factory::build_readers(
        QuietKit,
        DiagnosticRowsService::new(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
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
    let count = contract::check_with(source, Comment::kinds(), |path, bytes| {
        point
            .verify_once(|| reader.read_at::<Comment>(path, bytes))
            .expect("one comment dispatch on the selected worker")
    });
    assert_eq!(count, 3);
}
