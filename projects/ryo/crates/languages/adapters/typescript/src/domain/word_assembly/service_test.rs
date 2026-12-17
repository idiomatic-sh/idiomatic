//! Check text, source spans and dictionary words as distinct mutations.
use super::interface::WordAssemblyServicePort;
use super::types::NameMark;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::WordBuffer;
use crate::domain::syntax_reading::types::WordSink;
use crate::fixtures::contract::QuietKit;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextId;
use ryo_language::author::types::ByteSlice;
use ryo_replay::PointProbe;
use std::fmt::Debug;

/// A name prefix or a special input to the word buffer.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Assemble a name from all three kinds of fragments.
    Joined(&'static str),
    /// Combine a literal prefix with a source fragment.
    CompositeName,
    /// Join a pair already present in the dictionary.
    ExistingSelection,
    /// Invalid UTF-8 is not appended.
    InvalidName,
    /// A fixture inserts one key with its selected recorder.
    RecordedFixture,
    /// The selected dictionary records the completed name once.
    RecordedSelection,
}

type Input = Scenario;
type Value = u32;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("joined_name_matches_interned_text"),
        word: Word::Succeeds,
        input: || Scenario::Joined("n="),
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("different_prefix_creates_a_distinct_name"),
        word: Word::Succeeds,
        input: || Scenario::Joined("x="),
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("composite_name_assembles_and_truncates_buffer"),
        word: Word::Succeeds,
        input: || Scenario::CompositeName,
        expect: Expect::Value(0),
    },
    Case {
        name: CaseName("reuses_a_dotted_target_without_consuming_an_id"),
        word: Word::Succeeds,
        input: || Scenario::ExistingSelection,
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("invalid_utf8_does_not_replace_the_prefix"),
        word: Word::Succeeds,
        input: || Scenario::InvalidName,
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("fixture_inserts_key_once_on_the_selected_recorder"),
        word: Word::Succeeds,
        input: || Scenario::RecordedFixture,
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("completed_name_is_interned_by_the_configured_dictionary"),
        word: Word::Succeeds,
        input: || Scenario::RecordedSelection,
        expect: Expect::Value(2),
    },
];

#[test]
fn succeeds() {
    check(
        &super::factory::new(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit)),
        QuietKit,
    );
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::word_assembly::service::WordAssemblyService.selection"
    ));
    point
        .verify_once(|| {
            check(
                &super::factory::new(
                    point.worker(),
                    ryo_provider_fixtures::dictionaries(point.worker()),
                ),
                point.storage(),
            );
        })
        .expect("one dotted target recorded by the selected worker");
    let service = super::factory::new(QuietKit, ryo_provider_fixtures::dictionaries(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Intern a composite name against a dictionary with a known complete entry.
fn subject(service: &impl WordAssemblyServicePort, input: Input) -> Value {
    let prefix = match input {
        Scenario::RecordedFixture => return recorded_fixture_key_length(),
        Scenario::RecordedSelection => return recorded_selection_id(),
        Scenario::Joined(prefix) => prefix,
        Scenario::CompositeName => {
            let mut words = crate::fixtures::contracts::dictionary(QuietKit, &[]);
            let mut buf = WordBuffer::default();
            let mut sink = crate::fixtures::contracts::sink(&mut words, &mut buf);
            let mark = service.begin_name(&mut sink);
            service.push_text(&mut sink, NameText::from("pre:"));
            service.push_span(
                &mut sink,
                ByteSlice::from(b"alpha.beta".as_slice()),
                0_u32.into(),
                5_u32.into(),
            );
            let symbol = service.end_name(&mut sink, mark);
            let got = TextBytes::from(&sink.words[TextId::from(u32::from(symbol))]);
            assert_eq!(
                <&[u8]>::from(got),
                b"pre:alpha",
                "composite name must match"
            );
            assert!(sink.built.0.is_empty(), "end_name must truncate buffer");
            return u32::from(symbol);
        }
        Scenario::ExistingSelection => {
            let mut words =
                crate::fixtures::contracts::dictionary(QuietKit, &["a", "b", "a.b", "other"]);
            let mut buffer = WordBuffer(String::from("keep:"));
            let mut sink = crate::fixtures::contracts::sink(&mut words, &mut buffer);
            let selected = service.selection(&mut sink, Symbol::from(0_u32), Symbol::from(1_u32));
            assert_eq!(sink.built.0, "keep:");
            let next = Dictionaries::intern(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                sink.words,
                TextBytes::from(b"next".as_slice()),
            );
            assert_eq!(u32::from(next), 4);
            return u32::from(selected);
        }
        Scenario::InvalidName => {
            let mut words = crate::fixtures::contracts::dictionary(QuietKit, &[]);
            let bad = Symbol::from(u32::from(Dictionaries::intern(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &mut words,
                TextBytes::from(b"part\xff".as_slice()),
            )));
            let mut buf = WordBuffer::default();
            let mut sink = crate::fixtures::contracts::sink(&mut words, &mut buf);
            service.push_text(&mut sink, NameText::from("known"));
            service.push_name(&mut sink, bad);
            assert_eq!(sink.built.0, "known");
            return u32::from(service.end_name(&mut sink, NameMark(0)));
        }
    };

    let mut parts = crate::fixtures::contracts::dictionary(QuietKit, &["10", "n=1_010"]);
    let mut buffer = WordBuffer::default();
    let mut sink = WordSink {
        words: &mut parts,
        built: &mut buffer,
    };
    let mark = service.begin_name(&mut sink);
    service.push_text(&mut sink, NameText::from(prefix));
    service.push_span(
        &mut sink,
        ByteSlice::from(b"x1_0y".as_slice()),
        1_u32.into(),
        4_u32.into(),
    );
    service.push_name(&mut sink, Symbol::from(0_u32));
    u32::from(service.end_name(&mut sink, mark))
}

/// Independently observe the pending text around each mutation.
fn check<I>(service: &impl WordAssemblyServicePort, storage: I)
where
    I: Instruments + Debug,
{
    let mut parts = crate::fixtures::contracts::dictionary(storage.clone(), &["10", "n=1_010"]);
    let mut buffer = WordBuffer::default();
    let mut assembly = WordSink {
        words: &mut parts,
        built: &mut buffer,
    };
    let source = ByteSlice::from(b"1_0".as_slice());
    let start = 0_u32.into();
    let end = 3_u32.into();
    assert_eq!(service.begin_name(&mut assembly), NameMark(0));
    let prefix = Assembled("n=");
    let digits = Assembled("n=1_0");
    let complete = Assembled("n=1_010");
    assert_ne!(assembly, prefix);
    service.push_text(&mut assembly, NameText::from("n="));
    assert_eq!(assembly, prefix);
    assert_ne!(assembly, digits);
    service.push_span(&mut assembly, source, start, end);
    assert_eq!(assembly, digits);
    assert_ne!(assembly, complete);
    service.push_name(&mut assembly, Symbol::from(0_u32));
    assert_eq!(assembly, complete);
    assert_eq!(
        service.end_name(&mut assembly, NameMark(0)),
        Symbol::from(1_u32)
    );
    assert_eq!(assembly.built.0, "");
    assert_eq!(service.begin_name(&mut assembly), NameMark(0));
    service.push_text(&mut assembly, NameText::from("10"));
    assert_eq!(
        service.end_name(&mut assembly, NameMark(0)),
        Symbol::from(0_u32)
    );
    let mut names = crate::fixtures::contracts::dictionary(storage, &["a", "b"]);
    let mut outer = WordBuffer(String::from("keep:"));
    let mut joined = WordSink {
        words: &mut names,
        built: &mut outer,
    };
    assert_eq!(
        service.selection(&mut joined, Symbol::from(0_u32), Symbol::from(1_u32)),
        Symbol::from(2_u32)
    );
    let selected = TextBytes::from(&joined.words[TextId::from(2_u32)]);
    assert_eq!(<&[u8]>::from(selected), b"a.b");
    assert_eq!(joined.built.0, "keep:");
}

/// Expected pending text before the name is interned.
#[derive(Debug)]
struct Assembled(&'static str);

impl PartialEq<Assembled> for WordSink<'_> {
    fn eq(&self, other: &Assembled) -> bool {
        self.built.0 == other.0
    }
}

/// Verify the measured insertion and return the stored key length.
fn recorded_fixture_key_length() -> Value {
    let probe = PointProbe::new("symbols.intern");
    let words = probe
        .verify_once(|| crate::fixtures::contracts::dictionary(probe.worker(), &["key"]))
        .expect("one recorded fixture insertion");
    let key = &words[TextId::from(0)];
    assert_eq!(key, b"key");
    u32::try_from(key.len()).expect("fixture length fits in u32")
}

/// Verify the recorded spelling and return the ID assigned to the new selection.
fn recorded_selection_id() -> Value {
    let probe = PointProbe::new("symbols.intern");
    let service = super::factory::new(
        probe.storage(),
        ryo_provider_fixtures::dictionaries(probe.worker()),
    );
    let mut names = crate::fixtures::contracts::dictionary(probe.storage(), &["x", "y"]);
    let mut buffer = WordBuffer::default();
    let mut sink = WordSink {
        words: &mut names,
        built: &mut buffer,
    };
    let id = probe
        .verify_once(|| service.selection(&mut sink, Symbol::from(0), Symbol::from(1)))
        .expect("one intern on the configured dictionary");
    assert_eq!(&sink.words[TextId::from(u32::from(id))], b"x.y");
    u32::from(id)
}
