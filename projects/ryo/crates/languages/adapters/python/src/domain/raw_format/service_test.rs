//! The `raw_format` service's cases: the body of a raw token.

use super::interface::RawFormat as _;
use super::types::RawFormatToken;
use crate::cases::{Case, CaseName, Expect, Word, run};

use ryo_language::SyntaxCompleteness;
use std::borrow::Cow;

/// Outcome of decoding the second segment of the middle literal.
#[derive(Clone, Copy)]
enum Segment {
    /// A fully decoded segment.
    Parsed,
    /// Parser explicitly reports the segment unavailable.
    Unavailable,
    /// No parser result was available.
    Missing,
}

/// Literal index followed by segment, field, and per-segment field ordinals.
type Field = (usize, i64, i64, i64);

/// Token extraction and partial field projection cases.
#[derive(Clone, Copy)]
enum Scenario {
    /// A raw string token.
    Token(&'static str),
    /// The five combinations of missing segments and incomplete input.
    PartialFields(SyntaxCompleteness, Segment),
}
/// Observations from raw-format projection.
#[derive(Debug, PartialEq, Eq)]
enum Projection {
    /// Whether the raw token has a string body and its exact contents.
    Body(Option<&'static str>),
    /// Relation-wide partial reports and all visible field identities in order.
    Fields(usize, Cow<'static, [Field]>),
}
/// The raw-format scenario under test.
type Input = Scenario;
/// The token or rows expected from the projection.
type Value = Projection;
/// Nothing is refused.
type Failure = ();

/// The incomplete middle literal contributes no rows. The last literal restarts at zero.
const OUTER: &[Field] = &[(0, 0, 0, 0), (0, 1, 1, 0), (2, 0, 0, 0)];

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_bytes_token_has_no_format_body"),
        word: Word::Succeeds,
        input: || Input::Token("rb'%d'"),
        expect: Expect::Value(Value::Body(None)),
    },
    Case {
        name: CaseName("a_triple_quoted_token_has_its_inner_body"),
        word: Word::Succeeds,
        input: || Input::Token("'''%s'''"),
        expect: Expect::Value(Value::Body(Some("%s"))),
    },
    Case {
        name: CaseName("unavailable_segment_skips_literal_and_resets_ordinals"),
        word: Word::Succeeds,
        input: || Input::PartialFields(SyntaxCompleteness::Complete, Segment::Unavailable),
        expect: Expect::Value(Value::Fields(1, Cow::Borrowed(OUTER))),
    },
    Case {
        name: CaseName("missing_segment_skips_literal_and_resets_ordinals"),
        word: Word::Succeeds,
        input: || Input::PartialFields(SyntaxCompleteness::Complete, Segment::Missing),
        expect: Expect::Value(Value::Fields(1, Cow::Borrowed(OUTER))),
    },
    Case {
        name: CaseName("incomplete_source_suppresses_parsed_fields"),
        word: Word::Succeeds,
        input: || Input::PartialFields(SyntaxCompleteness::Incomplete, Segment::Parsed),
        expect: Expect::Value(Value::Fields(1, Cow::Borrowed(&[]))),
    },
    Case {
        name: CaseName("incomplete_source_with_unavailable_segment_reports_once"),
        word: Word::Succeeds,
        input: || Input::PartialFields(SyntaxCompleteness::Incomplete, Segment::Unavailable),
        expect: Expect::Value(Value::Fields(1, Cow::Borrowed(&[]))),
    },
    Case {
        name: CaseName("incomplete_source_with_missing_segment_reports_once"),
        word: Word::Succeeds,
        input: || Input::PartialFields(SyntaxCompleteness::Incomplete, Segment::Missing),
        expect: Expect::Value(Value::Fields(1, Cow::Borrowed(&[]))),
    },
];

fn subject(input: Input) -> Value {
    match input {
        Input::Token(token) => Value::Body(
            super::service::RawFormatService::new(
                crate::domain::node::service::NodeService,
                crate::domain::model_names::service::ModelNamesService,
                crate::composition::format_syntax(
                    crate::domain::model_names::service::ModelNamesService,
                    crate::fixtures::contract::QuietKit,
                ),
                crate::fixtures::contract::QuietKit,
            )
            .body(RawFormatToken(token))
            .map(|each| each.0),
        ),
        Input::PartialFields(source, segment) => partial_fields(source, segment),
    }
}

#[test]
fn succeeds() {
    shared_format();
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A raw-format reader lends one vocabulary to successive segment and field projections.
fn shared_format() {
    use crate::domain::format_syntax::interface::FormatSyntax as _;
    use crate::domain::format_syntax::types::{FormatFlags, FormatProperty};
    use crate::domain::model_names::service::ModelNamesService;
    use crate::fixtures::contract::QuietKit;
    let grammar = super::service::RawFormatService::new(
        crate::domain::node::service::NodeService,
        ModelNamesService,
        crate::composition::format_syntax(ModelNamesService, QuietKit),
        QuietKit,
    );
    let format = grammar.format();
    assert!(core::ptr::eq(format, grammar.format()));
    assert_eq!(
        format
            .flag_text(FormatFlags {
                alternate_form: FormatProperty::Present,
                sign: FormatProperty::Present,
                ..FormatFlags::default()
            })
            .0,
        "#+"
    );
}

/// Borrow one literal at a time from the test's token answers.
struct Literals<'a>(std::array::IntoIter<super::types::RawSegments<'a>, 3>);

impl super::interface::SegmentStream for Literals<'_> {
    fn next_segments(&mut self) -> Option<super::types::RawSegments<'_>> {
        self.0.next()
    }
}

/// Rows and partial reports received by one file request.
#[derive(Default)]
struct Output {
    /// Fields in emission order.
    rows: Vec<ryo_language::RawFormatFieldRow>,
    /// Reports affecting the whole relation.
    partials: usize,
}

impl ryo_language::Rows<ryo_language::RawFormatFieldRow> for Output {
    fn write(&mut self, row: ryo_language::RawFormatFieldRow) {
        self.rows.push(row);
    }
    fn partial(&mut self, _cause: ryo_language::ReportText<'_>, missing: ryo_language::Missing) {
        assert!(matches!(missing, ryo_language::Missing::Any));
        self.partials += 1;
    }
    fn partial_at(
        &mut self,
        _file: ryo_language::FileId,
        _cause: ryo_language::ReportText<'_>,
        _missing: ryo_language::Missing,
    ) {
        panic!("expected a relation-wide partial report")
    }
}

/// An unavailable segment drops its entire literal. An incomplete file drops all literals.
fn partial_fields(source: SyntaxCompleteness, segment: Segment) -> Value {
    use super::interface::WriteRawFields as _;
    use super::types::{RawFieldWriter, RawSegments};
    use crate::domain::format_syntax::types::{FormatDialect, FormatInput, FormatParseResult};
    use crate::domain::model_names::service::ModelNamesService;
    use crate::domain::{nodes::types::Node, syntax::types::Kind, tokens::types::Token};
    use crate::fixtures::contract::QuietKit;
    use crate::outbound::format_syntax::interface::FormatSyntaxPort as _;
    use ryo_language::{Position, TreeRead as _};
    let grammar = super::service::RawFormatService::new(
        crate::domain::node::service::NodeService,
        ModelNamesService,
        crate::composition::format_syntax(ModelNamesService, QuietKit),
        QuietKit,
    );
    let parser = crate::outbound::format_syntax::factory::ruff_literal_cformat(
        crate::composition::format_syntax(ModelNamesService, QuietKit),
        QuietKit,
    );
    let parse = |text| Some(parser.parse(FormatInput(text), FormatDialect::PercentString));
    let mut observed = None;
    crate::fixtures::syntax_files::with_file("'%d' '%s'\n'%i' '%f'\n'%x'\n", &mut |file| {
        let count = u32::try_from(usize::from(file.table.element_count())).expect("small fixture");
        let of_kind = |kind| {
            (0..count)
                .map(Position::from)
                .filter(|&id| {
                    crate::domain::syntax::service::kind_of(file.table.kind_of(id)) == kind
                })
                .collect::<Vec<_>>()
        };
        let hosts = of_kind(Kind::Node(Node::Constant));
        let [first, middle, last] = hosts.as_slice() else {
            panic!("expected three literals")
        };
        let tokens = of_kind(Kind::Token(Token::String));
        let [decimal, string, integer, float, hex] = tokens.as_slice() else {
            panic!("expected five tokens")
        };
        let answer = match segment {
            Segment::Parsed => parse("%f"),
            Segment::Unavailable => Some(FormatParseResult::Unavailable),
            Segment::Missing => None,
        };
        let mut syntax = *file;
        syntax.completeness.syntax = source;
        let literals = [
            RawSegments {
                id: *first,
                tokens: &[*decimal, *string],
                parses: &[parse("%d"), parse("%s")],
            },
            RawSegments {
                id: *middle,
                tokens: &[*integer, *float],
                parses: &[parse("%i"), answer],
            },
            RawSegments {
                id: *last,
                tokens: &[*hex],
                parses: &[parse("%x")],
            },
        ];
        let mut words = ryo_language::Dictionaries::layer(
            &ryo_language::DictionaryFactory::new(QuietKit),
            &ryo_language::FrozenDictionary::default(),
        );
        let mut out = Output::default();
        RawFieldWriter::new(&grammar, Literals(literals.into_iter())).field_rows(
            &syntax,
            &mut words,
            &mut crate::domain::model_names::types::FixedWords::default(),
            &mut out,
        );
        let rows = out
            .rows
            .iter()
            .map(|row| {
                let literal = hosts
                    .iter()
                    .position(|&id| {
                        ryo_language::Cells::node_id(&ryo_language::CellsService, file.file, id)
                            == row.id
                    })
                    .expect("field must belong to one of the three input literals");
                (
                    literal,
                    i64::from(row.segment_ordinal),
                    i64::from(row.ordinal),
                    i64::from(row.segment_field_ordinal),
                )
            })
            .collect::<Vec<_>>();
        observed = Some(Value::Fields(out.partials, Cow::Owned(rows)));
    });
    observed.expect("raw format fixture visited")
}
