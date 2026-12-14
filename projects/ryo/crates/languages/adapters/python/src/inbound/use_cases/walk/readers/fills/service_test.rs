//! Check the fills contract and its dispatch through the linked worker.

use super::interface::FillsServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::relations::collections::relations::fixtures::contract::{self, Source};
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
        input: || Relation::Visibility,
        expect: Expect::Value(Coverage::Absent(AbsenceCause::NoSuchConstruct)),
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
    let provider =
        crate::fixtures::contracts::linked(QuietKit, QuietKit).expect("link the production worker");
    provider.walk().coverage(input)
}

#[test]
fn succeeds() {
    let nodes = crate::domain::node::service::NodeService;
    let literals = crate::domain::literal_facts::service::LiteralWriter::new(nodes, QuietKit);
    let readers = crate::factory::relation_readers(
        QuietKit,
        nodes,
        literals,
        crate::factory::lexical_facts(nodes, QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        readers,
        crate::domain::format_syntax::factory::new(nodes, QuietKit),
        crate::domain::raw_format::factory::new(nodes, QuietKit),
        crate::domain::literal_expression_parsing::factory::new(nodes, QuietKit),
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

#[test]
fn measured_dispatch() {
    let point = ryo_replay::PointProbe::new(concat!(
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
