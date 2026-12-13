//! Unit cases for `DocumentsService`.

use super::interface::Documents as _;
use super::service::DocumentsService;
use super::types::Keyness;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Exercise an individual key or a complete document.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Whether a token belongs to the key.
    Key(Kind),
    /// A refused table followed by an accepted array member.
    Blocks,
}
/// Independently expected classification or resolved owner/entry pairs.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// Classification of the given syntax kind.
    Key(Keyness),
    /// Table and pair positions.
    Pairs(std::borrow::Cow<'static, [(u32, u32)]>),
}
/// The document scenario under test.
type Input = Scenario;
/// The expected classification or resolved owner list.
type Value = Answer;
/// Infallible unit test.
type Failure = ();

/// Table of `documents` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("unquoted_key_is_a_key_part"),
        word: Word::Succeeds,
        input: || Input::Key(Kind::Token(Token::UnquotedKey)),
        expect: Expect::Value(Value::Key(Keyness::Part)),
    },
    Case {
        name: CaseName("basic_string_is_a_key_part"),
        word: Word::Succeeds,
        input: || Input::Key(Kind::Token(Token::BasicString)),
        expect: Expect::Value(Value::Key(Keyness::Part)),
    },
    Case {
        name: CaseName("multiline_string_is_not_a_key_part"),
        word: Word::Succeeds,
        input: || Input::Key(Kind::Token(Token::MlBasicString)),
        expect: Expect::Value(Value::Key(Keyness::Other)),
    },
    Case {
        name: CaseName("refused_header_hides_its_entries_until_an_accepted_header"),
        word: Word::Succeeds,
        input: || Input::Blocks,
        expect: Expect::Value(Value::Pairs(std::borrow::Cow::Borrowed(&[(0, 1), (4, 5)]))),
    },
];

/// Classify one key or collect a document's resolved entries.
fn subject(kind: Input) -> Value {
    match kind {
        Input::Key(of) => Value::Key(
            DocumentsService::new(
                crate::fixtures::contract::QuietKit,
                crate::fixtures::contracts::view(),
            )
            .keyness(of),
        ),
        Input::Blocks => document_blocks(),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Header refusal suppresses its own entries until the next accepted header.
fn document_blocks() -> Value {
    use super::types::Header;
    use crate::domain::file_view::types::{Decodings, TomlSyntax};
    use crate::domain::nodes::types::Node;
    use crate::domain::syntax::{service::kind_bits, types::Field};
    use ryo_language::{ByteSlice, Count, FileId, Offset, Position, TreeWrite as _};
    let mut file = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut writer = ryo_language::writer(&mut file, Count::from(32_usize));
    let zero = Offset::from(0_u32);
    let empty = crate::fixtures::contracts::grammar().field_bits(Field::None);
    writer.enter_node(kind_bits(Kind::Node(Node::Toml)), empty, zero);
    writer.enter_node(kind_bits(Kind::Node(Node::Keyval)), empty, zero);
    writer.leave_node(zero);
    for header in [Node::StdTable, Node::ArrayTable] {
        writer.enter_node(kind_bits(Kind::Node(header)), empty, zero);
        writer.enter_node(kind_bits(Kind::Node(Node::Keyval)), empty, zero);
        writer.leave_node(zero);
        writer.leave_node(zero);
    }
    writer.leave_node(zero);
    let syntax = TomlSyntax {
        table: ryo_language::finished(&mut writer),
        decodings: &Decodings::default(),
        file: FileId::from(0_u32),
        text: ByteSlice::from(&b""[..]),
    };
    let mut pairs = Vec::new();
    DocumentsService::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::view(),
    )
    .visit_document(
        &syntax,
        Position::from(0_u32),
        &mut pairs,
        |_, header| match header {
            Header::Table(_) => None,
            Header::Member(at) => Some(at),
        },
        |seen, owner, at| seen.push((u32::from(owner), u32::from(at))),
    );
    Value::Pairs(std::borrow::Cow::Owned(pairs))
}
