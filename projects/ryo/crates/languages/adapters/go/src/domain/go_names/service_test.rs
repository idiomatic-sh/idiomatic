//! Decoding and unknown-name cases for `GoNamesService`.

use super::interface::GoNames as _;
use super::types::Unresolved;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::Output as _;
use crate::domain::file_view::types::{GoTreeWriter, WalkedTree};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::kinds;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, finished, writer};

type Input = (Token, Unresolved);
type Value = (Option<String>, bool);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("quoted_text_in_an_identifier_is_not_decoded"),
        word: Word::Succeeds,
        input: || (Token::Ident, Unresolved::DynamicCallee),
        expect: Expect::Value((None, true)),
    },
    Case {
        name: CaseName("import_literal_is_decoded"),
        word: Word::Succeeds,
        input: || (Token::String, Unresolved::AmbiguousKey),
        expect: Expect::Value((Some(String::new()), true)),
    },
];

fn subject((token, reason): Input) -> Value {
    let mut table = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut builder = writer(&mut table, Count::from(kinds().count()));
    let mut out = GoTreeWriter {
        builder: &mut builder,
    };
    let start = Offset::from(0_u32);
    let end = Offset::from(2_u32);
    out.enter(Kind::Node(Node::BasicLit), start);
    out.token(Kind::Token(token), start, end, None);
    out.leave(end);
    let tree = WalkedTree {
        table: finished(&mut builder),
        source: ByteSlice::from(b"\"\"".as_slice()),
        file: FileId::from(0_u32),
    };
    let names = crate::fixtures::contracts::readers().names;
    let decoded = names
        .decoded_at(&tree, Position::from(1_u32))
        .map(|text| text.0.into_owned());
    (
        decoded,
        names.unknown(reason) != names.unknown(Unresolved::Unnamed),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
