//! The `key_facts` service's cases: which expression statements of a source are constants of one value.

use super::interface::KeyFacts as _;
use super::types::KeyBuild;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::model::types::TextBuffer;
use crate::domain::model_view::types::PartState;
use crate::domain::node_projection::interface::NodeProjection as _;
use crate::domain::node_projection::interface::{IndexNodes as _, NodeWords as _};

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
type Failure = crate::domain::model::types::KeyTableState;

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
        let mut index = crate::domain::model::types::KeyTable::default();
        index.reservations.refuse_after = Some(1);
        let probe =
            crate::fixtures::key_storage::KeyObservation::new(ryo_language::PointName::from(
                "ryo_python::domain::key_facts::service::KeyFactsService.keyed",
            ));
        with_file("1\n2\n3\n", &mut |file| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &ryo_language::FrozenDictionary::default(),
            );
            let mut text = TextBuffer::default();
            crate::keys_pass(probe.clone()).keyed(
                file,
                &mut PartState::Pending,
                &mut KeyBuild {
                    index: &mut index,
                    words: &mut words,
                    text: &mut text,
                },
            );
        });
        probe.check();
        // Only the last literal may reach interning. Two names keep all node positions unchanged.
        let mut one = crate::domain::model::types::KeyTable::default();
        with_file("x\ny\n3\n", &mut |file| {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &ryo_language::FrozenDictionary::default(),
            );
            let mut text = TextBuffer::default();
            crate::keys_pass(crate::fixtures::contract::QuietKit).keyed(
                file,
                &mut PartState::Pending,
                &mut KeyBuild {
                    index: &mut one,
                    words: &mut words,
                    text: &mut text,
                },
            );
        });
        assert_eq!(one.classes.iter().flatten().count(), 1);
        assert_eq!(index.index, one.index);

        assert_eq!(index.reservations.committed, [0, 1]);
        assert_eq!(index.pending.len(), 0);
        assert_eq!(index.classes.len(), 0);
        return Err(index.state);
    };
    let mut shown: Vec<String> = Vec::new();
    with_file(source, &mut |file| {
        let mut index = crate::domain::model::types::KeyTable::default();
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        crate::keys_pass(crate::fixtures::contract::QuietKit).keyed(
            file,
            &mut PartState::Pending,
            &mut KeyBuild {
                index: &mut index,
                words: &mut words,
                text: &mut text,
            },
        );
        for numbered in crate::python_nodes(&crate::fixtures::contract::QuietKit).typed_nodes(file)
        {
            if let AnyNodeRef::StmtExpr(statement) = numbered.node {
                let class = crate::python_nodes(&crate::fixtures::contract::QuietKit)
                    .id_of(&*statement.value)
                    .and_then(|id| {
                        index
                            .classes
                            .get(usize::try_from(u32::from(id)).unwrap_or(usize::MAX))
                            .copied()
                            .flatten()
                    });
                shown.push(class.map_or_else(
                    || "-".to_owned(),
                    |found| {
                        <&str>::from(
                            crate::python_nodes(&crate::fixtures::contract::QuietKit)
                                .written(file, found.representative),
                        )
                        .to_owned()
                    },
                ));
            }
        }
    });
    Ok(Box::leak(shown.join("|").into_boxed_str()))
}

#[test]
fn succeeds() {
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
            &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut text = TextBuffer::default();
        let service = crate::keys_pass(probe.clone());
        let mut state = PartState::Pending;
        let mut build = KeyBuild {
            index: &mut index,
            words: &mut words,
            text: &mut text,
        };
        service.keyed(file, &mut state, &mut build);
        assert_eq!(state, PartState::Ready);
        // A later fill of the same file must preserve the refusal even if storage is available.
        build.index.reservations.class_count = None;
        service.keyed(file, &mut state, &mut build);
    });
    probe.check();
    assert_eq!(index.classes.len(), 0);
    assert_eq!(index.pending.len(), 0);
    assert_eq!(index.index, ryo_language::RetainedKeyIndex::default());
    index.state
}
