//! Unit tests for the `lexical_facts` service.

use super::interface::LexicalFactsServicePort as _;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::syntax::fixtures::model_view::{ModelFixture, viewed};
use ryo_language::{FileId, Missing, ReportText, Rows, ScopeRow};

/// Minimal row collector for `ScopeRow`.
#[derive(Default)]
struct ScopeSink(Vec<ScopeRow>);

impl Rows<ScopeRow> for ScopeSink {
    fn write(&mut self, row: ScopeRow) {
        self.0.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {}

    fn partial_at(&mut self, _file: FileId, _cause: ReportText<'_>, _missing: Missing) {}
}

type Input = &'static str;
type Value = usize;
type Failure = ();

/// Case rows checking lexical scope row emission.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_alone_has_one_scope"),
        word: Word::Succeeds,
        input: || "x = 1\n",
        expect: Expect::Value(1_usize),
    },
    Case {
        name: CaseName("module_and_function_have_two_scopes"),
        word: Word::Succeeds,
        input: || "def f():\n    return 1\n",
        expect: Expect::Value(2_usize),
    },
];

/// Emits scope rows via `LexicalFactsService::scope_rows` and returns their count.
fn subject(source: Input) -> usize {
    let mut fixture = ModelFixture::new(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut count = 0_usize;
    viewed(&mut fixture, source, FileId::from(0_u32), &mut |view| {
        let mut sink = ScopeSink::default();
        crate::factory::lexical_facts(
            crate::domain::node::service::NodeService,
            crate::fixtures::contract::QuietKit,
        )
        .scope_rows(view, &mut sink);
        count = sink.0.len();
    });
    count
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A builtin and an unresolved expression exercise both vocabulary projections.
#[test]
fn qualified_names_use_the_worker_recorder() {
    use crate::domain::relations::collections::relations::fixtures::contract::{self, Source};
    use crate::fixtures::contracts::probe;
    use crate::fixtures::relations;
    use ryo_language::QualifiedName;

    for name in [
        "ryo_python::domain::lexical_facts::service::LexicalWriter.qualified_name_rows",
        "ryo_python::domain::model_names::service::NameBatch.fixed_words",
        "ryo_python::domain::unresolved_names::service::OriginSymbols.unknown_path",
    ] {
        let point = ryo_replay::PointProbe::new(name);
        let reader = probe(point.worker(), point.storage());
        let source = Source::Fixture(
            &[(
                "input.py",
                include_str!("../../../tests/fixtures/relations/qualified_name/input.py"),
            )],
            relations::named("qualified_name"),
        );
        let count = contract::check(source, |path, text| {
            point
                .verify_once(|| reader.reading::<QualifiedName>(path, text))
                .expect("one worker call per qualified-name projection")
        });
        assert_eq!(count, 2);
    }
}
