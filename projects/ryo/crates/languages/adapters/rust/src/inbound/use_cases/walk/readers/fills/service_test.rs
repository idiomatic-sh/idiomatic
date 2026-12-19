//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use crate::types::RustReaderInputs;
use ryo_language::AbsenceCause;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::Relation;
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
    provider.as_ref().walk.as_ref().coverage(input)
}

#[test]
fn succeeds() {
    let readers = crate::factory::build_readers(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_language::author::concepts::element_reads::factory::new(QuietKit),
        ),
        RustReaderInputs {
            elements: ryo_language::author::concepts::element_reads::factory::new(QuietKit),
            cells: ryo_provider_fixtures::cells(QuietKit),
            scopes: crate::fixtures::contracts::scopes(QuietKit),
            decoded: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .decoded,
            refinements: crate::domain::refinements::factory::new(QuietKit),
            names: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .names,
            shapes: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .shapes,
            navigation: crate::fixtures::contracts::navigation(QuietKit),
            keys: crate::lib_test::wiring::roles(
                QuietKit,
                ryo_language::author::concepts::keys::factory::new(QuietKit),
            )
            .index,
            model: crate::domain::model::factory::new(
                QuietKit,
                crate::lib_test::wiring::roles(
                    QuietKit,
                    ryo_language::author::concepts::keys::factory::new(QuietKit),
                )
                .shapes,
            ),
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
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = FillProbe::new(
        &worker,
        point.storage(),
        FileTrees::empty(&ryo_provider_fixtures::trees(point.storage())),
    );
    let source = Source::Fixture(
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
