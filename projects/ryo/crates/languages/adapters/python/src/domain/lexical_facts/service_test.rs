//! Unit tests for the `lexical_facts` service.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::walking::{whole_demand, with_parsed};
use ryo_language::{FactAnswer, FactSource as _, FileSources as _, Relation, WalkFiles};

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
    let walk = crate::fixtures::contracts::walk();
    let mut count = 0_usize;
    with_parsed(&walk, source, |file| {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut sink = ColumnSink::default();
        let relation = Relation::Scope;
        let answer = WalkFiles::new(&walk, &QuietKit).file_source(file).fill(
            relation,
            &whole_demand(relation),
            &mut words,
            &mut sink,
        );
        assert!(matches!(answer, FactAnswer::Answered(_)));
        count = sink.columns.first().map_or(0, Vec::len);
    });
    count
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
