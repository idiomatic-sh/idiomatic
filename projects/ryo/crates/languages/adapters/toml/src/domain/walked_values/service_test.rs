//! Unit cases for `WalkedValuesService`.

use super::interface::WalkedValues as _;
use super::service::WalkedValuesService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Syntax as _;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::view;
use ryo_language::{ByteSlice, Count, FileId, Flag, Offset, Position, TreeWrite as _};

/// A scalar token or a parsed key-value with a substituted classifier.
#[derive(Clone, Copy)]
enum ValueSource {
    /// Token kind, source and corresponding decoded text.
    Scalar(Token, &'static str, &'static str),
    /// A valid, decoded integer excluded by the selected grammar.
    ExcludedInteger,
}
/// Source supplied to the value reader.
type Input = ValueSource;
/// Case value: `(integer_value, radix_value, boolean_flag)`.
type Value = (i64, i64, Flag);
/// Infallible unit test.
type Failure = ();

/// Table of `walked_values` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("hex_integer_reports_value_and_base_16"),
        word: Word::Succeeds,
        input: || Input::Scalar(Token::Integer, "0xff", "255"),
        expect: Expect::Value((255_i64, 16_i64, Flag::Lowered)),
    },
    Case {
        name: CaseName("excluded_hex_integer_has_neither_value_nor_radix"),
        word: Word::Succeeds,
        input: || Input::ExcludedInteger,
        expect: Expect::Value((0, 0, Flag::Lowered)),
    },
    Case {
        name: CaseName("unrepresentable_integer_retains_its_radix_but_has_no_value"),
        word: Word::Succeeds,
        input: || Input::Scalar(Token::Integer, "9223372036854775808", "9223372036854775808"),
        expect: Expect::Value((0, 10, Flag::Lowered)),
    },
    Case {
        name: CaseName("only_a_decoded_true_raises_the_boolean"),
        word: Word::Succeeds,
        input: || Input::Scalar(Token::Boolean, "true", "true"),
        expect: Expect::Value((0, 0, Flag::Raised)),
    },
    Case {
        name: CaseName("unreadable_boolean_is_not_raised"),
        word: Word::Succeeds,
        input: || Input::Scalar(Token::Boolean, "unknown", "unknown"),
        expect: Expect::Value((0, 0, Flag::Lowered)),
    },
];

/// Evaluates `integer`, `radix`, and `boolean` on one scalar token.
fn subject(input: Input) -> Value {
    let Input::Scalar(token, raw, decoded) = input else {
        return excluded_integer();
    };
    let mut file_tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(
        crate::fixtures::contract::QuietKit,
    ));
    let mut writer = ryo_language::writer(&mut file_tree, Count::from(32_usize));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    writer.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        crate::fixtures::contracts::grammar().field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(token)),
        crate::fixtures::contracts::grammar().field_bits(Field::Val),
        Offset::from(0_u32),
        end,
    );
    writer.leave_node(end);
    let table = ryo_language::finished(&mut writer);
    let mut decodings = Decodings::default();
    view().record(
        &mut decodings,
        Offset::from(0_u32),
        end,
        DecodedSlice(decoded),
    );
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(raw.as_bytes()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let values = WalkedValuesService::new(
        crate::fixtures::contract::QuietKit,
        crate::fixtures::contracts::grammar(),
        view(),
    );
    let pos = Some(Position::from(1_u32));
    (
        i64::from(values.integer(&syntax, pos)),
        i64::from(values.radix(&syntax, pos)),
        values.boolean(&syntax, pos),
    )
}

/// The same decoded token should yield its numeric value only when the classifier admits it.
fn excluded_integer() -> Value {
    use crate::domain::file_view::types::ParserScratch;
    use crate::fixtures::contract::QuietKit;
    use crate::fixtures::contracts::{ObservedGrammar, grammar, parser};
    use crate::outbound::syntax::interface::SyntaxOutboundPort as _;
    use crate::outbound::syntax::types::SyntaxSource;
    use ryo_language::TreeRead as _;
    let raw = b"limit=0xff";
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut writer = ryo_language::writer(&mut tree, Count::from(32_usize));
    let mut decodings = Decodings::default();
    assert_eq!(
        parser().read(
            SyntaxSource(raw),
            &mut decodings,
            &mut ParserScratch::default(),
            &mut writer
        ),
        Ok(())
    );
    let table = ryo_language::finished(&mut writer);
    let syntax = TomlSyntax {
        table,
        text: ByteSlice::from(raw.as_slice()),
        file: FileId::from(0_u32),
        decodings: &decodings,
    };
    let pos = table
        .ids_of_kind(kind_bits(Kind::Token(Token::Integer)))
        .first()
        .copied();
    let normal = WalkedValuesService::new(QuietKit, grammar(), view());
    assert_eq!(i64::from(normal.integer(&syntax, pos)), 255);
    assert_eq!(i64::from(normal.radix(&syntax, pos)), 16);
    let selected =
        WalkedValuesService::new(QuietKit, ObservedGrammar { reader: grammar() }, view());
    (
        i64::from(selected.integer(&syntax, pos)),
        i64::from(selected.radix(&syntax, pos)),
        selected.boolean(&syntax, pos),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
