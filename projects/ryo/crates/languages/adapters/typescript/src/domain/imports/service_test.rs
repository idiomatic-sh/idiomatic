//! Unit cases for `ImportsService`.
use super::interface::ImportsServicePort;
use super::interface::StaticImportRowsServicePort as _;
use super::types::TypeScriptImportSource;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::{DecodedEntry, TokenOrdinal, TokenSpellings, TypeScriptFile};
use crate::domain::model::types::{ReadIndexes, WordBuffer};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Kind, PatternNode};
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort as _;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::{Branch, Leaf};
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::FileId;
use ryo_language::FrozenDictionary;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::StaticImportRow;
use ryo_language::TreeEventsServicePort as _;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::types::ByteSlice;
use strum::EnumCount as _;

type Input = ();
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("non_import_node_has_no_import_source"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(true),
}];

fn subject(service: &impl ImportsServicePort, (): ()) -> bool {
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let builder = TreeRead::writer(&mut tree, kind_count);
    builder.enter_node(
        syntax_types::kind_bits(Kind::Node(Node::Program)),
        FieldCode::from(0_u16),
        Offset::from(0_u32),
    );
    builder.leave_node(Offset::from(0_u32));
    let table = TreeRead::finished(builder).as_ref();
    let mut model = ReadIndexes::default();
    let decoded = TokenSpellings::default();
    let file = TypeScriptFile {
        table,
        source: ByteSlice::from(&[][..]),
        file: FileId::from(0_u32),
        model: &mut model,
        semantics: None,
        flow: None,
        patterns: None,
        decoded: &decoded,
    };
    let mut dict = Dictionaries::layer(
        &ryo_provider_fixtures::dictionaries(QuietKit),
        &FrozenDictionary::default(),
    );
    let mut buf = WordBuffer::default();
    let (_, syntax) = crate::fixtures::contracts::tree_readers(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
    );
    let mut sink = syntax.word_sink(&mut dict, &mut buf);
    service.import_source(&file, &mut sink, Position::from(0_u32)) == TypeScriptImportSource::Absent
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let scopes =
        crate::domain::scopes::factory::new(QuietKit, views.clone(), syntax.clone(), names.clone());
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        scopes.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names, scopes);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Read the decoded module specifier and default binding in source order.
fn check<Provider>(service: &Provider)
where
    Provider: ImportsServicePort,
{
    let mut sample = fixture::sample(
        b"import A from 'm';",
        &[Branch(
            Node::ImportDeclaration,
            0,
            18,
            &[
                Branch(
                    Node::ImportDefaultSpecifier,
                    7,
                    8,
                    &[Branch(Node::Identifier, 7, 8, &[])],
                ),
                Branch(Node::Literal, 14, 17, &[Leaf(Token::String, 14, 17)]),
            ],
        )],
    );

    sample.decoded.texts.0.push('m');
    sample.decoded.places.push(DecodedEntry {
        token: TokenOrdinal(0),
        start: 0_u32.into(),
        end: 1_u32.into(),
    });
    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["A", "m"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    assert_eq!(
        service.imports(&input, 1_u32.into()).collect::<Vec<_>>(),
        [Position::from(2_u32)]
    );
    assert_eq!(
        service.import_name(&input, &mut sink, 2_u32.into()),
        0_u32.into()
    );
    assert_eq!(
        service.import_source(&input, &mut sink, 1_u32.into()),
        TypeScriptImportSource::Present(1_u32.into())
    );
    let mut static_import_out = fixture::rows([]);
    let static_import_expected = fixture::rows([StaticImportRow {
        file: 0_u32.into(),
        occurrence: 1_u64.into(),
        owner: 0_u64.into(),
        binding: 0_u32.into(),
        target: 1_u32.into(),
        span: fixture::span(0, 18),
    }]);
    assert_ne!(static_import_out, static_import_expected);
    Provider::StaticImportRows::from((service, &mut static_import_out))
        .static_import_rows(&input, &mut words);
    assert_eq!(static_import_out, static_import_expected);
}
