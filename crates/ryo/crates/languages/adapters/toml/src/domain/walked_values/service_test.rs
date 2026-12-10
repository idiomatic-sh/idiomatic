//! Unit cases for `WalkedValuesService`.

use super::interface::WalkedValues as _;
use super::service::WalkedValuesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{field_bits, kind_bits};
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::{ByteSlice, Count, FileId, FileTree, Flag, Offset, Position, TreeWrite as _};

/// Case input type.
type Input = &'static str;
/// Case value: `(integer_value, radix_value, boolean_flag)`.
type Value = (i64, i64, Flag);
/// Infallible unit test.
type Failure = ();

/// Table of `walked_values` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("hex_integer_reports_value_and_base_16"),
    word: Word::Succeeds,
    input: || "0xff",
    expect: Expect::Value((255_i64, 16_i64, Flag::Lowered)),
}];

/// Evaluates `integer`, `radix`, and `boolean` on a single integer token.
fn subject(raw: Input) -> Value {
    let mut file_tree = FileTree::default();
    let mut writer = ryo_language::writer(&mut file_tree, Count::from(32_usize));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    writer.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(Token::Integer)),
        field_bits(Field::Val),
        Offset::from(0_u32),
        end,
    );
    writer.leave_node(end);
    let table = ryo_language::finished(&mut writer);
    let mut decodings = Decodings::default();
    FileViewService.record(
        &mut decodings,
        Offset::from(0_u32),
        end,
        DecodedSlice("255"),
    );
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let pos = Some(Position::from(1_u32));
    (
        i64::from(WalkedValuesService.integer(&syntax, pos)),
        i64::from(WalkedValuesService.radix(&syntax, pos)),
        WalkedValuesService.boolean(&syntax, pos),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
