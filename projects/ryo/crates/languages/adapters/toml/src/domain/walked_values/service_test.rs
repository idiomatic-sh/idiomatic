//! Unit cases for `WalkedValuesService`.

use super::interface::WalkedValuesServicePort;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::interface::FileViewReadServicePort as _;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{DecodedSlice, Decodings, TomlSyntax};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::field_bits;
use crate::domain::syntax::types::{Field, Kind, kind_bits};
use crate::domain::tokens::types::Token;
use crate::domain::walked_documents::interface::WalkedDocumentsServicePort;
use crate::domain::{documents, file_view, key_slots, model, walked_documents};
use crate::fixtures::contract::QuietKit;
use ryo_language::{ByteSlice, Count, FileId, Flag, Offset, Position, TreeWrite as _};
use ryo_language::{Instruments, Integer, Symbol, ValueKind};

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
    let mut file_tree =
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let writer = ryo_language::TreeRead::writer(&mut file_tree, Count::from(32_usize));
    let end = Offset::from(u32::try_from(raw.len()).unwrap_or(u32::MAX));
    writer.enter_node(
        kind_bits(Kind::Node(Node::Toml)),
        field_bits(Field::None),
        Offset::from(0_u32),
    );
    writer.token(
        kind_bits(Kind::Token(token)),
        field_bits(Field::Val),
        Offset::from(0_u32),
        end,
    );
    writer.leave_node(end);
    let table = ryo_language::TreeRead::finished(writer).as_ref();
    let mut decodings = Decodings::default();
    let view = file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::CellsService,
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
    let pos = Some(Position::from(1_u32));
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

/// Selected cells in emission order.
#[derive(Default, Debug, PartialEq, Eq)]
struct Captured(Vec<(u64, Symbol)>);

/// Observe the node identity and text cell of each relation.
macro_rules! capture {
    ($row:ident,$field:ident) => {
        impl ryo_language::Rows<ryo_language::$row> for Captured {
            fn write(&mut self, row: ryo_language::$row) {
                self.0.push((u64::from(row.occurrence), row.$field));
            }
            fn partial(
                &mut self,
                report: ryo_language::ReportText<'_>,
                missing: ryo_language::Missing,
            ) {
                panic!("unexpected partial output {report:?}: {missing:?}");
            }
            fn partial_at(
                &mut self,
                file: FileId,
                report: ryo_language::ReportText<'_>,
                missing: ryo_language::Missing,
            ) {
                panic!("unexpected partial output for {file:?} {report:?}: {missing:?}");
            }
        }
    };
}
capture!(EntryRow, key);
capture!(SequenceElementRow, decoded);
capture!(StringLiteralRow, value);

/// Exercise every conversion and all three nonempty row streams.
fn check<I>(service: &impl WalkedValuesServicePort<I>, storage: I)
where
    I: Instruments,
{
    use crate::outbound::syntax::fixtures::contract::{read, request};
    let view = file_view::factory::new(
        storage.clone(),
        ryo_language::testing::dictionaries::factory::new(storage.clone()),
        ryo_language::CellsService,
    );
    let parser = crate::fixtures::contracts::build_syntax(storage.clone(), view.clone());
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
        storage.clone(),
    ));
    let writer = ryo_language::TreeRead::writer(&mut tree, Count::from(32_usize));
    let mut scratch = file_view::types::TomlScratch::default();
    let source = br#"a=["x"]"#;
    let request = request(source);
    read(&parser, writer, &request, &mut scratch.parser);
    let mut file = crate::fixtures::reading::file_reader(&view, &mut scratch)
        .open(ryo_language::TreeRead::finished(writer).as_ref(), &request);
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(storage.clone()),
        &ryo_language::FrozenDictionary::default(),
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
        Some(Symbol::from(2_u32))
    );
    assert_eq!(
        service.said(syntax, &mut words, Some(string)),
        Symbol::from(2_u32)
    );
    assert_eq!(service.boolean(syntax, Some(string)), Flag::Lowered);
    assert_eq!(service.integer(syntax, Some(string)), Integer::from(0_i64));
    assert_eq!(service.radix(syntax, Some(string)), Integer::from(0_i64));
    assert_eq!(
        service.decoded_as(syntax, &mut words, Some(string), ValueKind::String),
        Symbol::from(2_u32)
    );
    assert_eq!(
        service.stringness(syntax, string),
        model::types::Stringness::Value
    );
    let expected_entries = Captured(vec![(4, Symbol::from(0_u32))]);
    let mut entries = Captured::default();
    assert_ne!(entries, expected_entries);
    service.entry_rows(document, &mut words, &mut entries);
    assert_eq!(entries, expected_entries);
    let expected_values = Captured(vec![(7, Symbol::from(2_u32))]);
    let mut elements = Captured::default();
    assert_ne!(elements, expected_values);
    service.sequence_element_rows(document, &mut words, &mut elements);
    assert_eq!(elements, expected_values);
    let mut literals = Captured::default();
    assert_ne!(literals, expected_values);
    service.string_literal_rows(*syntax, &mut words, &mut literals);
    assert_eq!(literals, expected_values);
}

#[test]
fn succeeds() {
    let view = file_view::factory::new(
        QuietKit,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        ryo_language::CellsService,
    );
    check(&super::factory::new(QuietKit, view), QuietKit);
    let point = ryo_replay::PointProbe::new(
        "ryo_toml::domain::walked_values::service::WalkedValuesService.entry_rows",
    );
    let measured_view = file_view::factory::new(
        point.worker(),
        ryo_language::testing::dictionaries::factory::new(point.worker()),
        ryo_language::CellsService,
    );
    point
        .verify_once(|| {
            check(
                &super::factory::new(point.worker(), measured_view),
                point.storage(),
            );
        })
        .expect("one entry stream");
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
