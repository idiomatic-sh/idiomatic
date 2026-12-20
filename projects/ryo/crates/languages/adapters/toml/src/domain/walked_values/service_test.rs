//! Unit cases for `WalkedValuesService`.
use super::interface::WalkedValuesServicePort;
use super::types::{DecodedSymbol, DocumentEntry, StringLiteralCandidate, ValuePosition};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::file_view::interface::{FileViewReadServicePort as _, FileViewServicePort};
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlScratch, TomlSyntax};
use crate::domain::model::types::Readability;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Field, Kind};
use crate::domain::tokens::types::Token;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use crate::domain::{documents, file_view, key_slots, model, walked_documents};
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::contract;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::EntryRow;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::FrozenDictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::SequenceElementRow;
use ryo_language::StringLiteralRow;
use ryo_language::Symbol;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::ValueKind;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort as _;
use ryo_replay::PointProbe;

/// Case input type.
type Input = (Token, &'static str, &'static str);
/// Case value: `(integer_value, radix_value, boolean_flag)`.
type Value = (i64, i64, Flag);
/// Infallible unit test.
type Failure = ();

/// Table of `walked_values` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("hex_integer_reports_value_and_base_16"),
        word: Word::Succeeds,
        input: || (Token::Integer, "0xff", "255"),
        expect: Expect::Value((255_i64, 16_i64, Flag::Lowered)),
    },
    Case {
        name: CaseName("unrepresentable_integer_retains_its_radix_but_has_no_value"),
        word: Word::Succeeds,
        input: || (Token::Integer, "9223372036854775808", "9223372036854775808"),
        expect: Expect::Value((0, 10, Flag::Lowered)),
    },
    Case {
        name: CaseName("only_a_decoded_true_raises_the_boolean"),
        word: Word::Succeeds,
        input: || (Token::Boolean, "true", "true"),
        expect: Expect::Value((0, 0, Flag::Raised)),
    },
    Case {
        name: CaseName("unreadable_boolean_is_not_raised"),
        word: Word::Succeeds,
        input: || (Token::Boolean, "unknown", "unknown"),
        expect: Expect::Value((0, 0, Flag::Lowered)),
    },
];

/// Evaluates `integer`, `radix`, and `boolean` on one scalar token.
fn subject((token, raw, decoded): Input) -> Value {
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = TreeRead::writer(&mut file_tree, Count::from(32_usize));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    writer.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Toml)),
        FieldCode::from(Field::None),
        Offset::from(0_u32),
    );
    writer.token(
        syntax_types::kind_bits(Kind::Token(token)),
        FieldCode::from(Field::Val),
        Offset::from(0_u32),
        end,
    );
    writer.leave_node(end);
    let table = TreeRead::finished(writer).as_ref();
    let mut decodings = Decodings::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    view.record(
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
    let values = super::factory::new(QuietKit, view);
    let pos = ValuePosition::At(Position::from(1_u32));
    (
        i64::from(values.integer(&syntax, pos)),
        i64::from(values.radix(&syntax, pos)),
        values.boolean(&syntax, pos),
    )
}

/// Use the production traversal to obtain the same syntax and model for all row checks.
fn reader<I>(
    storage: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl WalkedDocumentsServicePort<I>
where
    I: Instruments,
{
    walked_documents::factory::new(
        storage.clone(),
        view.clone(),
        documents::factory::new(storage.clone(), view),
        key_slots::factory::new(storage.clone()),
        model::factory::new(storage.clone(), key_slots::factory::new(storage)),
    )
}

/// Exercise every conversion and all three nonempty row streams.
fn check<I>(service: &impl WalkedValuesServicePort<I>, storage: I)
where
    I: Instruments,
{
    let view = file_view::factory::new(
        storage.clone(),
        ryo_provider_fixtures::dictionaries(storage.clone()),
        ryo_provider_fixtures::cells(storage.clone()),
    );
    let parser = crate::fixtures::contracts::build_syntax(storage.clone(), view.clone());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone()));
    let writer = TreeRead::writer(&mut tree, Count::from(32_usize));
    let mut parser_scratch = parser.scratch();
    let mut scratch = TomlScratch::default();
    let source = br#"a=["x"]"#;
    let request = contract::request(source);
    contract::read(&parser, writer, &request, &mut parser_scratch);
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch).open(
        TreeRead::finished(writer).as_ref(),
        &parser_scratch.decodings,
        &request,
    );
    let mut words = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(storage.clone()),
        &FrozenDictionary::default(),
    );
    let document = reader(storage, view).modelled(&mut file);
    let syntax = &document.syntax;
    let key = Position::from(4_u32);
    let string = Position::from(7_u32);
    assert_eq!(
        service.key_name(syntax, &mut words, key),
        Symbol::from(0_u32)
    );
    assert_eq!(
        service.spanned(syntax, &mut words, string),
        Symbol::from(1_u32)
    );
    assert_eq!(
        service.decoded_name(syntax, &mut words, string),
        DecodedSymbol::Interned(Symbol::from(2_u32))
    );
    assert_eq!(
        service.said(syntax, &mut words, ValuePosition::At(string)),
        Symbol::from(2_u32)
    );
    assert_eq!(
        service.boolean(syntax, ValuePosition::At(string)),
        Flag::Lowered
    );
    assert_eq!(
        service.integer(syntax, ValuePosition::At(string)),
        Integer::from(0_i64)
    );
    assert_eq!(
        service.radix(syntax, ValuePosition::At(string)),
        Integer::from(0_i64)
    );
    assert_eq!(
        service.decoded_as(
            syntax,
            &mut words,
            ValuePosition::At(string),
            ValueKind::String
        ),
        Symbol::from(2_u32)
    );
    assert_eq!(
        service.stringness(syntax, string),
        model::types::Stringness::Value
    );
    let entry = expected_entry();
    let element = expected_element();
    let literal = expected_literal();
    assert_eq!(
        service.entry_rows(document, &mut words).collect::<Vec<_>>(),
        [entry]
    );
    assert_eq!(
        service
            .sequence_element_rows(document, &mut words)
            .collect::<Vec<_>>(),
        [element]
    );
    assert_eq!(
        service
            .string_literal_rows(*syntax, &mut words)
            .collect::<Vec<_>>(),
        [StringLiteralCandidate::Row(literal)]
    );
}

/// The bare key in `a=["x"]` is a readable sequence whose direct scalar cells are empty.
fn expected_entry() -> DocumentEntry {
    DocumentEntry {
        readability: Readability::Readable,
        row: EntryRow {
            occurrence: NodeId::from(4_u64),
            key: Symbol::from(0_u32),
            decoded: Symbol::NO_SYMBOL,
            kind: ValueKind::Sequence,
            owner: NodeId::from(0_u64),
            ordinal: Integer::from(0_i64),
            file: FileId::from(0_u32),
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(1_u32),
            },
            text: Symbol::from(3_u32),
            boolean: Flag::Lowered,
            integer: Integer::from(0_i64),
            float: Symbol::NO_SYMBOL,
            datetime: Symbol::NO_SYMBOL,
            radix: Integer::from(0_i64),
        },
    }
}

/// The single value belongs to the sequence named by its key.
fn expected_element() -> SequenceElementRow {
    SequenceElementRow {
        occurrence: NodeId::from(7_u64),
        owner: NodeId::from(4_u64),
        decoded: Symbol::from(2_u32),
        kind: ValueKind::String,
        file: FileId::from(0_u32),
        ordinal: Integer::from(0_i64),
        span: ByteSpan {
            start: Offset::from(3_u32),
            end: Offset::from(6_u32),
        },
        text: Symbol::from(1_u32),
        boolean: Flag::Lowered,
        integer: Integer::from(0_i64),
        float: Symbol::NO_SYMBOL,
        datetime: Symbol::NO_SYMBOL,
        radix: Integer::from(0_i64),
    }
}

/// The literal's syntax owner and decoded spelling are independent of the key.
fn expected_literal() -> StringLiteralRow {
    StringLiteralRow {
        occurrence: NodeId::from(7_u64),
        owner: NodeId::from(3_u64),
        value: Symbol::from(2_u32),
        file: FileId::from(0_u32),
        span: ByteSpan {
            start: Offset::from(3_u32),
            end: Offset::from(6_u32),
        },
        import: Flag::Lowered,
    }
}

#[test]
fn succeeds() {
    let view = file_view::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
    );
    check(&super::factory::new(QuietKit, view), QuietKit);
    let point =
        PointProbe::new("ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows");
    let measured_view = file_view::factory::new(
        point.worker(),
        ryo_provider_fixtures::dictionaries(point.worker()),
        ryo_provider_fixtures::cells(point.worker()),
    );
    point
        .verify_calls(2, || {
            check(
                &super::factory::new(point.worker(), measured_view),
                point.storage(),
            );
        })
        .expect("one entry and exhaustion");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
