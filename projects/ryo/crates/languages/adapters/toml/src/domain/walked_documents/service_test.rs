//! Unit cases for `WalkedDocumentsService`.

use super::interface::WalkedDocuments as _;
use super::service::WalkedDocumentsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlSyntax};
use crate::domain::file_view::{
    interface::FileView as _,
    types::{Modelled, TomlFile},
};
use crate::domain::model::types::{Readability, TomlModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::view;
use ryo_language::{ByteSlice, Count, FileId, Offset, TreeWrite as _, ValueKind};

/// A one-key source, its value token, end offset and parser-provided decodings.
type Input = (&'static [u8], Token, u32, Decodings);
/// Mapping, entry and element counts, plus the value classification.
type Value = (usize, usize, usize, Option<(ValueKind, Readability)>);
/// Infallible unit test.
type Failure = ();

/// Strings keep their token and spelling even when decoding failed.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("single_keyval_builds_root_mapping_and_one_entry"),
        word: Word::Succeeds,
        input: || (b"a = 1", Token::Integer, 5, Decodings::default()),
        expect: Expect::Value((1, 1, 0, Some((ValueKind::Integer, Readability::Readable)))),
    },
    Case {
        name: CaseName("undecoded_string_retains_the_entry_and_reports_it_as_unreadable"),
        word: Word::Succeeds,
        input: || (br#"a = "\q""#, Token::BasicString, 8, Decodings::default()),
        expect: Expect::Value((1, 1, 0, Some((ValueKind::String, Readability::Unreadable)))),
    },
    Case {
        name: CaseName("decoded_empty_string_is_readable"),
        word: Word::Succeeds,
        input: || {
            let mut decodings = Decodings::default();
            view().record(
                &mut decodings,
                Offset::from(4_u32),
                Offset::from(6_u32),
                DecodedSlice(""),
            );
            (br#"a = """#, Token::BasicString, 6, decodings)
        },
        expect: Expect::Value((1, 1, 0, Some((ValueKind::String, Readability::Readable)))),
    },
];

/// Build one key-value tree with the same token and decoding contract as the parser.
fn subject((text, token, end, decodings): Input) -> Value {
    let mut file_tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut writer = ryo_language::writer(&mut file_tree, Count::from(32_usize));
    writer.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        crate::fixtures::contracts::grammar().field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Keyval)),
        crate::fixtures::contracts::grammar().field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Key)),
        crate::fixtures::contracts::grammar().field_bits(Field::Key),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(Token::UnquotedKey)),
        crate::fixtures::contracts::grammar().field_bits(Field::SimpleKey),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    writer.leave_node(Offset::from(1_u32));
    writer.token(
        kind_bits(Kind::Token(Token::KeyvalSep)),
        crate::fixtures::contracts::grammar().field_bits(Field::None),
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    writer.token(
        kind_bits(Kind::Token(token)),
        crate::fixtures::contracts::grammar().field_bits(Field::Val),
        Offset::from(4_u32),
        Offset::from(end),
    );
    writer.leave_node(Offset::from(end));
    writer.leave_node(Offset::from(end));
    let table = ryo_language::finished(&mut writer);
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(text),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let mut model = TomlModel::default();
    // The previous document already wrote entries under this root.
    let previous = model.counts.insert(
        ryo_language::Position::from(0_u32),
        ryo_language::Integer::from(7_i64),
    );
    assert!(previous.is_none());
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let kit = crate::fixtures::contract::QuietKit;
    let documents = crate::fixtures::contracts::CountedReader {
        reader: crate::domain::documents::service::DocumentsService::new(kit, view()),
        calls: std::sync::Arc::clone(&calls),
    };
    let slots = crate::domain::key_slots::service::KeySlotsService::new(kit);
    let reader = WalkedDocumentsService::new(
        kit,
        crate::fixtures::contracts::grammar(),
        view(),
        documents,
        slots.clone(),
        crate::domain::model::service::ModelService::new(kit, slots),
    );
    let mut file = TomlFile {
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        model: &mut model,
    };
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
    let _first = reader.modelled(&mut file);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    let _again = reader.modelled(&mut file);
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    (
        model.mappings.len(),
        model.entries.len(),
        model.elements.len(),
        model.entries.first().map(|entry| {
            assert_eq!(i64::from(entry.ordinal), 0);
            assert_eq!(view().written(&syntax, entry.occurrence).0, "a");
            assert_eq!(
                entry
                    .value
                    .map(|at| view().written(&syntax, at).0.as_bytes()),
                text.get(4..)
            );
            (entry.kind, entry.readability)
        }),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
