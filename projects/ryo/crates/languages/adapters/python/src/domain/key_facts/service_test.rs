//! The `key_facts` service's cases: which expression statements of a source are constants of one value.

use super::interface::KeyFactsServicePort;
use super::types::KeyBuild;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::constant_numbers::interface::ConstantNumbersServicePort;
use crate::domain::constant_numbers::types::{
    Binary64, ExactInteger, NumberKey, NumericState, RealKey,
};
use crate::domain::model::types::{KeyTableState, TextBuffer};
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::fixtures::contract::QuietKit;

use crate::fixtures::syntax_files::with_file;
use ruff_python_ast::AnyNodeRef;

/// A source.
#[derive(Clone, Copy)]
enum Scenario {
    Source(&'static str),
    RefusedPending,
    RefusedClasses,
}
type Input = Scenario;
/// For each expression statement of the source, the text of the constant its class is named by, or `-` for one with no key;
/// joined by `|`.
type Value = &'static str;
type Failure = KeyTableState;

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("oversized_class_storage_stops_before_keyed_interning_and_closes_the_pass"),
        word: Word::Refuses,
        input: || Input::RefusedClasses,
        expect: Expect::Error(Failure::Partial),
    },
    Case {
        name: CaseName("staging_refusal_invalidates_earlier_constant_classes"),
        word: Word::Refuses,
        input: || Input::RefusedPending,
        expect: Expect::Error(Failure::Partial),
    },
    Case {
        name: CaseName("numbers_of_one_value_have_one_key_across_their_types"),
        word: Word::Succeeds,
        input: || Input::Source("1\n1.0\nTrue\n2\n1 + 0j\n"),
        expect: Expect::Value("1|1|1|2|1"),
    },
    Case {
        name: CaseName("a_sign_is_folded_and_a_string_is_keyed_by_its_decoded_value"),
        word: Word::Succeeds,
        input: || Input::Source("-1\n- 1\n'a'\n\"a\"\n'\\x61'\nb'a'\n"),
        expect: Expect::Value("- 1|- 1|'\\x61'|'\\x61'|'\\x61'|b'a'"),
    },
    Case {
        name: CaseName("a_tuple_is_keyed_by_its_elements_and_a_name_has_no_key"),
        word: Word::Succeeds,
        input: || Input::Source("(1, 'a')\n(1.0, 'a')\n(1, a)\na\nNone\n...\n"),
        expect: Expect::Value("(1.0, 'a')|(1.0, 'a')|-|-|None|..."),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    if matches!(input, Input::RefusedClasses) {
        return Err(preflight());
    }
    let Input::Source(source) = input else {
        return Err(refused_pending());
    };
    let mut shown: Vec<String> = Vec::new();
    with_file(source, &mut |file| {
        let mut index = crate::domain::model::types::KeyTable::default();
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        let state = super::factory::new(
            crate::fixtures::contracts::spelling(),
            NodeService,
            crate::domain::constant_numbers::factory::new(QuietKit),
            QuietKit,
        )
        .keyed(
            file,
            &mut KeyBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
        assert_eq!(state, KeyTableState::Whole);
        for numbered in NodeService.typed_nodes(file) {
            if let AnyNodeRef::StmtExpr(statement) = numbered.node {
                let class = NodeService.id_of(&*statement.value).and_then(|id| {
                    index
                        .classes
                        .get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX))
                        .copied()
                        .flatten()
                });
                shown.push(class.map_or_else(
                    || "-".to_owned(),
                    |found| {
                        <&str>::from(NodeService.written(file, found.representative)).to_owned()
                    },
                ));
            }
        }
    });
    Ok(Box::leak(shown.join("|").into_boxed_str()))
}

/// A refused pending word must invalidate the entire class table.
fn refused_pending() -> Failure {
    let mut index = crate::domain::model::types::KeyTable::default();
    index.reservations.refuse_after = Some(1);
    let probe = crate::fixtures::key_storage::KeyObservation::new(ryo_language::PointName::from(
        "ryo_python::domain::key_facts::service::KeyFactsService.keyed",
    ));
    with_file("1\n2\n3\n", &mut |file| {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        let state = super::factory::new(
            crate::domain::model_names::factory::new(
                crate::domain::model_names::service::ModelNamesService,
                ryo_language::testing::dictionaries::factory::new(probe.clone()),
                probe.clone(),
            ),
            NodeService,
            crate::domain::constant_numbers::factory::new(probe.clone()),
            probe.clone(),
        )
        .keyed(
            file,
            &mut KeyBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
        assert_eq!(state, KeyTableState::Partial);
    });
    probe.check();
    // Only the last literal may reach interning. Two names keep all node positions unchanged.
    let mut one = crate::domain::model::types::KeyTable::default();
    with_file("x\ny\n3\n", &mut |file| {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        let state = super::factory::new(
            crate::fixtures::contracts::spelling(),
            NodeService,
            crate::domain::constant_numbers::factory::new(QuietKit),
            QuietKit,
        )
        .keyed(
            file,
            &mut KeyBuild {
                index: &mut one,
                words: &mut words,
                text: &mut text,
            },
        );
        assert_eq!(state, KeyTableState::Whole);
    });
    assert_eq!(one.classes.iter().flatten().count(), 1);
    assert_eq!(index.index, one.index);

    assert_eq!(index.reservations.committed, [0, 1]);
    assert_eq!(index.pending.len(), 0);
    assert_eq!(index.classes.len(), 0);
    index.state
}

/// Count the literal normalizations requested by the selected key pass.
struct ObservedNumbers<'a, N> {
    inner: N,
    calls: &'a std::cell::Cell<usize>,
}

impl<N: ConstantNumbersServicePort> ConstantNumbersServicePort for ObservedNumbers<'_, N> {
    fn float_key(&self, value: Binary64) -> RealKey {
        self.calls.set(self.calls.get() + 1);
        self.inner.float_key(value)
    }

    fn negate(&self, value: RealKey) -> Option<RealKey> {
        self.inner.negate(value)
    }

    fn to_float(&self, value: RealKey) -> Binary64 {
        self.inner.to_float(value)
    }
}

/// The integer and float have one class represented by the last expression.
fn check(service: &impl KeyFactsServicePort) {
    use crate::domain::model::types::{KeyClass, KeyTable};
    let source = "1\n1.0\n";
    let parsed = ruff_python_parser::parse_unchecked(
        source,
        ruff_python_parser::ParseOptions::from(ruff_python_ast::PySourceType::Python),
    );
    let fixture = crate::fixtures::syntax_files::SyntaxFixture::new(
        source,
        parsed.syntax(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    );
    let file = fixture.file();
    let mut index = KeyTable::default();
    let mut words = crate::fixtures::contracts::projection_words();
    let mut text = TextBuffer::default();
    let mut build = KeyBuild {
        index: &mut index,
        words: &mut words,
        text: &mut text,
    };
    assert_eq!(service.keyed(&file, &mut build), KeyTableState::Whole);
    let expected = KeyClass {
        representative: ryo_language::Position::from(4),
        number: Some(NumericState::Number(NumberKey {
            real: RealKey::Integer(ExactInteger(1)),
            imaginary: RealKey::Integer(ExactInteger(0)),
        })),
    };
    assert_eq!(
        build.index.classes,
        [None, None, Some(expected), None, Some(expected)]
    );
    build.index.reservations.class_count = Some(ryo_language::Count::from(usize::MAX));
    assert_eq!(service.keyed(&file, &mut build), KeyTableState::Partial);
    assert_eq!(build.index.classes, Vec::<Option<KeyClass>>::new());
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        crate::domain::constant_numbers::factory::new(QuietKit),
        QuietKit,
    ));
    let calls = std::cell::Cell::new(0);
    check(&super::factory::new(
        crate::fixtures::contracts::spelling(),
        crate::domain::node::factory::new(),
        ObservedNumbers {
            inner: crate::domain::constant_numbers::factory::new(QuietKit),
            calls: &calls,
        },
        QuietKit,
    ));
    assert_eq!(calls.get(), 1);
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

/// A complete parse with a refused class vector must exit before any structural key is interned.
fn preflight() -> Failure {
    let mut index = crate::domain::model::types::KeyTable::default();
    index.reservations.class_count = Some(ryo_language::Count::from(usize::MAX));
    let probe = crate::fixtures::key_storage::KeyObservation::new(ryo_language::PointName::from(
        "ryo_python::domain::key_facts::service::KeyFactsService.keyed",
    ));
    with_file("1\n2\n", &mut |file| {
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::testing::dictionaries::factory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        let state = super::factory::new(
            crate::domain::model_names::factory::new(
                crate::domain::model_names::service::ModelNamesService,
                ryo_language::testing::dictionaries::factory::new(probe.clone()),
                probe.clone(),
            ),
            NodeService,
            crate::domain::constant_numbers::factory::new(probe.clone()),
            probe.clone(),
        )
        .keyed(
            file,
            &mut KeyBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
        assert_eq!(state, KeyTableState::Partial);
    });
    probe.check();
    assert_eq!(index.classes.len(), 0);
    assert_eq!(index.pending.len(), 0);
    assert_eq!(index.index, ryo_language::RetainedKeyIndex::default());
    index.state
}
