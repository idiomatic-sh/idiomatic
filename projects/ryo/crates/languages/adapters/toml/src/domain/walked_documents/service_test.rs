//! Unit cases for `WalkedDocumentsService`.

use super::interface::WalkedDocuments as _;
use super::service::WalkedDocumentsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlSyntax};
use crate::domain::file_view::{
    interface::FileView as _,
    service::FileViewService,
    types::{Modelled, TomlFile},
};
use crate::domain::model::types::{Readability, TomlModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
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
            FileViewService.record(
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
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Keyval)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.enter_node(
        kind_bits(Kind::Node(Node::Key)),
        field_bits(Field::Key),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(Token::UnquotedKey)),
        field_bits(Field::SimpleKey),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    writer.leave_node(Offset::from(1_u32));
    writer.token(
        kind_bits(Kind::Token(Token::KeyvalSep)),
        field_bits(Field::None),
        Offset::from(2_u32),
        Offset::from(3_u32),
    );
    writer.token(
        kind_bits(Kind::Token(token)),
        field_bits(Field::Val),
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
    let views = CountedReader {
        reader: FileViewService.opener(crate::fixtures::contract::QuietKit),
        calls: std::cell::Cell::new(0),
    };
    let mut file = TomlFile {
        views: &views,
        syntax,
        modelled: Modelled::Waiting,
        line_starts: &mut Vec::new(),
        model: &mut model,
    };
    assert_eq!(views.calls.get(), 0);
    let _first = WalkedDocumentsService.modelled(&mut file);
    assert_eq!(views.calls.get(), 1);
    let _again = WalkedDocumentsService.modelled(&mut file);
    assert_eq!(views.calls.get(), 1);
    (
        model.mappings.len(),
        model.entries.len(),
        model.elements.len(),
        model.entries.first().map(|entry| {
            assert_eq!(FileViewService.written(&syntax, entry.occurrence).0, "a");
            assert_eq!(
                entry
                    .value
                    .map(|at| FileViewService.written(&syntax, at).0.as_bytes()),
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

/// Delegates to the production reader and observes whether repeat fills use the cache.
struct CountedReader<R> {
    reader: R,
    calls: std::cell::Cell<usize>,
}

impl<R: crate::domain::walked_documents::interface::BuildDocument>
    crate::domain::walked_documents::interface::BuildDocument for CountedReader<R>
{
    fn build(&self, tree: &TomlSyntax<'_, impl ryo_language::Instruments>, model: &mut TomlModel) {
        self.calls.set(self.calls.get() + 1);
        self.reader.build(tree, model);
    }
}
