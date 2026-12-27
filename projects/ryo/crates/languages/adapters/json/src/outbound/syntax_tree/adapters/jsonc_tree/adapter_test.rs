//! Contract and unit proofs for `SyntaxTreeJsoncTreeAdapter`.

use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::{ByteSpan, NameText, SyntaxAcceptance};

#[derive(Default)]
struct NoopConsumer {
    visited: usize,
}

struct NoopWalk<'a, T>(&'a mut NoopConsumer, &'a T);

impl<'a, T> From<(&'a mut NoopConsumer, &'a T)> for NoopWalk<'a, T> {
    fn from((consumer, tree): (&'a mut NoopConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for NoopConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = NoopWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for NoopWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        let root = self.1.root();
        let _facts = self.1.node(root);
        self.0.visited += 1_usize;
        Ok(())
    }
}

fn open_outbound<P>(
    adapter: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<SyntaxAcceptance, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut consumer = NoopConsumer::default();
    let status = {
        let mut session = P::Session::from((adapter, &mut consumer, &mut storage));
        session.open_tree(file, source)?
    };
    if status == SyntaxAcceptance::Accepted {
        assert_eq!(consumer.visited, 1_usize);
    }
    Ok(status)
}

type Input = (&'static str, &'static [u8]);
type Value = SyntaxAcceptance;
type Failure = WalkError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts_valid_json_document"),
        word: Word::Succeeds,
        input: || ("valid.json", br#"{"ok": true}"#),
        expect: Expect::Value(SyntaxAcceptance::Accepted),
    },
    Case {
        name: CaseName("refuses_unsupported_extension"),
        word: Word::Refuses,
        input: || ("notes.txt", b"hello"),
        expect: Expect::Error(WalkError::Unsupported),
    },
    Case {
        name: CaseName("refuses_malformed_json"),
        word: Word::Refuses,
        input: || ("broken.json", b"{bad"),
        expect: Expect::Error(WalkError::Rejected),
    },
];

fn subject((file, source): Input) -> Result<Value, Failure> {
    let adapter = super::factory::new(QuietKit);
    open_outbound(&adapter, NameText::from(file), ByteSlice::from(source))
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(QuietKit);
    crate::outbound::syntax_tree::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn capabilities_declare_verbatim_or_backslash_escaped_static_names() {
    use ryo_language::walk::concepts::syntax_tree_provider::interface::{
        RawNameNormalization, SyntaxTreeProviderServicePort as _,
    };

    let provider = crate::factory::new(QuietKit);
    assert_eq!(
        provider.capabilities().static_name_raw_bytes,
        RawNameNormalization::VerbatimOrBackslashEscaped
    );
}

#[derive(Default)]
struct InspectConsumer {
    decoded_strings: Vec<String>,
    pointers: Vec<String>,
}

struct InspectWalk<'a, T>(&'a mut InspectConsumer, &'a T);

impl<'a, T> From<(&'a mut InspectConsumer, &'a T)> for InspectWalk<'a, T> {
    fn from((consumer, tree): (&'a mut InspectConsumer, &'a T)) -> Self {
        Self(consumer, tree)
    }
}

impl TreeConsumerServicePort for InspectConsumer {
    fn finish_unreported(&mut self) {}

    fn syntax_diagnostic(&mut self, span: ByteSpan) {
        let ByteSpan { .. } = span;
    }

    type Walk<'a, T: SyntaxTreeServicePort + 'a>
        = InspectWalk<'a, T>
    where
        Self: 'a;
}

impl<T: SyntaxTreeServicePort> TreeWalkServicePort for InspectWalk<'_, T> {
    fn run(&mut self) -> Result<(), WalkError> {
        use ryo_language::SyntaxProperty;
        use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
        use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;

        let mut stack = vec![self.1.root()];
        let mut kids = Vec::new();
        while let Some(node) = stack.pop() {
            if let FactBytesMatch::Found(decoded) =
                self.1
                    .with_fact_bytes(node, SyntaxProperty::StringDecoded, |bytes| {
                        String::from_utf8_lossy(bytes).into_owned()
                    })?
            {
                self.0.decoded_strings.push(decoded);
            }
            if let FactBytesMatch::Found(ptr) =
                self.1
                    .with_fact_bytes(node, SyntaxProperty::QualifiedName, |bytes| {
                        String::from_utf8_lossy(bytes).into_owned()
                    })?
            {
                if let Ok(SyntaxValue::Text(fact_ptr)) =
                    self.1.fact(node, SyntaxProperty::QualifiedName)
                {
                    assert_eq!(ptr.as_str(), fact_ptr.as_str());
                }
                self.0.pointers.push(ptr);
            }
            kids.clear();
            self.1.children(node, &mut kids);
            stack.extend(kids.iter().rev().copied());
        }
        Ok(())
    }
}

fn run_inspect<P>(
    adapter: &P,
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<InspectConsumer, WalkError>
where
    P: SyntaxTreeOutboundPort,
{
    let mut storage = adapter.storage();
    let mut consumer = InspectConsumer::default();
    let status = {
        let mut session = P::Session::from((adapter, &mut consumer, &mut storage));
        session.open_tree(file, source)?
    };
    assert_eq!(status, SyntaxAcceptance::Accepted);
    Ok(consumer)
}

#[test]
fn flat_parser_decodes_escapes_surrogates_pointers_and_rejects_malformed() {
    assert_eq!(size_of::<super::types::FlatJsonNode>(), 16_usize);
    assert_eq!(size_of::<super::types::JsonNode>(), 4_usize);
    let adapter = super::factory::new(QuietKit);
    let sample = br#"{"a/b~c": ["hello\nworld", "\uD83D\uDE00", 42], "k\"2": true}"#;
    let consumer = run_inspect(
        &adapter,
        NameText::from("test.json"),
        ByteSlice::from(sample.as_slice()),
    )
    .expect("valid json must parse");
    assert!(consumer.decoded_strings.contains(&String::from("a/b~c")));
    assert!(
        consumer
            .decoded_strings
            .contains(&String::from("hello\nworld"))
    );
    assert!(consumer.decoded_strings.contains(&String::from("😀")));
    assert!(consumer.decoded_strings.contains(&String::from("k\"2")));
    assert!(consumer.pointers.contains(&String::from("/a~1b~0c/0")));
    assert!(consumer.pointers.contains(&String::from("/a~1b~0c/1")));
    assert!(consumer.pointers.contains(&String::from("/a~1b~0c/2")));
    assert!(consumer.pointers.contains(&String::from("/k\"2")));

    for bad in [
        b"// comment\n{}".as_slice(),
        b"{\"a\": 1,}".as_slice(),
        b"[1, 2,]".as_slice(),
        b"   ".as_slice(),
        b"{\"a\": \"line\nbreak\"}".as_slice(),
        b"{\"a\": \"\\uD800\"}".as_slice(),
        b"{\"a\": \"\\uDC00\"}".as_slice(),
        b"{\"a\": 01}".as_slice(),
        b"{\"a\": 1.}".as_slice(),
        b"{\"a\": 1e}".as_slice(),
    ] {
        assert_eq!(
            open_outbound(
                &adapter,
                NameText::from("strict.json"),
                ByteSlice::from(bad)
            ),
            Err(WalkError::Rejected),
            "strict JSON must reject {:?}",
            String::from_utf8_lossy(bad)
        );
    }

    for ok in [
        b"// comment\n{\"a\": 1, /* block */ }".as_slice(),
        b"[1, 2,]".as_slice(),
        b"  /* empty jsonc */  ".as_slice(),
    ] {
        assert_eq!(
            open_outbound(&adapter, NameText::from("ok.jsonc"), ByteSlice::from(ok)),
            Ok(SyntaxAcceptance::Accepted),
            "JSONC must accept {:?}",
            String::from_utf8_lossy(ok)
        );
    }
}
