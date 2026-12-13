//! Cases for `FileViewService`: decoded token recording/lookup and source span slicing.

use super::interface::FileView as _;
use super::service::FileViewService;
use super::types::{DecodedString, Decodings, JsonSyntax};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, Offset, Position, TreeWrite as _, finished, writer};

/// Input token source and decoded text pair.
type Input = (&'static str, &'static str);
/// Decoded text retrieved back from `FileViewService`.
type Value = &'static str;
/// File view lookups never fail.
type Failure = ();

/// Test cases for `FileViewService`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("records_and_reads_back_decoded_string_token"),
    word: Word::Succeeds,
    input: || ("\"a\\nb\"", "a\nb"),
    expect: Expect::Value("a\nb"),
}];

/// Writes a single string token into a `FileTree`, records its decoded text, and reads it back.
fn subject((raw, decoded_text): Input) -> Value {
    let grammar = crate::SyntaxService::new(crate::fixtures::contract::QuietKit);
    let view = FileViewService::new(
        ryo_language::CellsService,
        crate::fixtures::contract::QuietKit,
    );
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    let mut sink = writer(&mut tree, Count::from(19_usize));
    sink.enter_node(
        kind_bits(Kind::Node(Node::JsonText)),
        grammar.field_bits(Field::None),
        Offset::from(0_u32),
    );
    sink.token(
        kind_bits(Kind::Token(Token::String)),
        grammar.field_bits(Field::Value),
        Offset::from(0_u32),
        end,
    );
    sink.leave_node(end);
    let built = finished(&mut sink);

    let mut decodings = Decodings::default();
    view.record(
        &mut decodings,
        Offset::from(0_u32),
        end,
        DecodedString(decoded_text),
    );
    let syntax = JsonSyntax {
        table: built,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let got = view.decoded(&syntax, Position::from(1_u32));
    if got == Some(DecodedString(decoded_text)) {
        decoded_text
    } else {
        "mismatch"
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
