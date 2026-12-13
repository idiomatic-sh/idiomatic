//! Unit tests for `FileViewService`.

use super::interface::FileView as _;
use super::service::FileViewService;
use super::types::{Decodings, Syntax};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::relations::collections::relations::comment::item::CommentItem;
use crate::domain::relations::collections::relations::fixtures::contract::check;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::{
    interface::Declarations as _,
    types::{Field, Kind},
};
use crate::fixtures::reading::reading;
use ryo_language::{
    ByteSlice, Count, FileId, FrozenDictionary, Lookup as _, NameText, Offset, Position, TextId,
    TreeWrite as _, finished, writer,
};

/// Scenarios exercising `FileViewService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Records and reads back decoded token text, written slice, and node structure.
    ReadTreeAndDecodings,
    /// Interns a word into the per-file dictionary and verifies lookup matches.
    InternWord,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Infallible unit test.
type Failure = ();

/// Unit test cases for `file_view`.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reads_tree_and_recorded_decodings"),
        word: Word::Succeeds,
        input: || Scenario::ReadTreeAndDecodings,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("interns_word_into_file_dictionary"),
        word: Word::Succeeds,
        input: || Scenario::InternWord,
        expect: Expect::Value("hello"),
    },
];

/// Runs one `file_view` scenario.
fn subject(scenario: Input) -> Value {
    let view = FileViewService::new(
        ryo_language::CellsService,
        crate::fixtures::contract::QuietKit,
    );
    match scenario {
        Scenario::ReadTreeAndDecodings => {
            let text = b"/* hi */";
            let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
                crate::fixtures::contract::QuietKit,
            ));
            let mut decodings = Decodings::default();
            let mut sink = writer(&mut tree, Count::from(64_usize));
            let none = crate::SyntaxService::new(crate::fixtures::contract::QuietKit)
                .field_bits(Field::None);
            sink.enter_node(
                kind_bits(Kind::Node(Node::Stylesheet)),
                none,
                Offset::from(0_u32),
            );
            sink.token(
                kind_bits(Kind::Extra(Extra::Comment)),
                none,
                Offset::from(0_u32),
                Offset::from(8_u32),
            );
            sink.leave_node(Offset::from(8_u32));
            view.record(
                &mut decodings,
                Offset::from(0_u32),
                Offset::from(8_u32),
                NameText::from(" hi "),
            );
            let built = finished(&mut sink);
            let syntax = Syntax {
                table: built,
                text: ByteSlice::from(text.as_slice()),
                file: FileId::from(0_u32),
                decodings: &decodings,
            };
            let root = Position::from(0_u32);
            let child = Position::from(1_u32);
            let ok = view.kind(&syntax, root) == Kind::Node(Node::Stylesheet)
                && view.children(&syntax, root).collect::<Vec<_>>() == vec![child]
                && view.parent(&syntax, child) == root
                && view.written(&syntax, child) == NameText::from("/* hi */")
                && view.decoded(&syntax, child) == Some(NameText::from(" hi "))
                && view.span_at(&syntax, child).end == Offset::from(8_u32);
            let answer = reading::<CommentItem<crate::fixtures::contract::QuietKit>>("/* hi */");
            check::<CommentItem<crate::fixtures::contract::QuietKit>>(&answer);
            if ok { "ok" } else { "mismatch" }
        }
        Scenario::InternWord => {
            let mut words = ryo_language::Dictionaries::layer(
                &ryo_language::DictionaryFactory::new(crate::fixtures::contract::QuietKit),
                &FrozenDictionary::default(),
            );
            let sym = view.word(&mut words, NameText::from("hello"));
            let frozen = ryo_language::share(&words);
            let bytes: &[u8] = frozen.text(TextId::from(u32::from(sym))).into();
            if bytes == b"hello" {
                "hello"
            } else {
                "mismatch"
            }
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
