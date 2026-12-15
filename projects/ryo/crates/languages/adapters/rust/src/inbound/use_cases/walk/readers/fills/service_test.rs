//! Check the fills contract and its dispatch through the linked worker.
use super::interface::FillsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use crate::types::RustReaderInputs;
use ryo_language::{
    AbsenceCause, CellsService, Comment, Coverage, ElementReadsService, FileTrees, Instruments,
    NamesService, ProjectInputsServicePort as _, Relation, ShapesService,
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
    provider.walk().coverage(input)
}

#[test]
fn succeeds() {
    let readers = crate::factory::build_readers(
        QuietKit,
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ElementReadsService,
        ),
        RustReaderInputs {
            elements: ElementReadsService,
            cells: CellsService,
            scopes: crate::domain::scopes::factory::new(QuietKit, CellsService),
            decoded: ryo_language::factory::new(QuietKit).decoded(),
            refinements: crate::domain::refinements::factory::new(QuietKit),
            names: NamesService,
            index: ryo_language::factory::new(QuietKit).shapes(),
            model: crate::domain::model::factory::new(QuietKit, ShapesService),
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
        FileTrees::empty(&ryo_language::testing::trees::factory::new(point.storage())),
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
