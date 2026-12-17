//! Unit cases for `VisibilitiesService`.
use super::interface::VisibilitiesServicePort;
use super::interface::VisibilityRowsServicePort as _;
use super::types::Visible;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::WordBuffer;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::contracts as fixture;
use fixture::Element::{Branch, Leaf};
use ryo_language::ByteSpan;
use ryo_language::Offset;
use ryo_language::Position;
use ryo_language::VisibilityRow;

type Input = ();
type Value = (u32, u32);
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("visible_span_preserves_start_and_end_offsets"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value((4_u32, 10_u32)),
}];

fn subject(service: &impl VisibilitiesServicePort, (): Input) -> Value {
    let visible = Visible {
        holder: Position::from(0_u32),
        occurrence: Position::from(1_u32),
        declaration: Position::from(2_u32),
        from: Offset::from(4_u32),
        to: Offset::from(10_u32),
    };
    let ByteSpan { start, end } = service.span(&visible);
    (u32::from(start), u32::from(end))
}

#[test]
fn succeeds() {
    let (views, syntax, names) = fixture::names();
    let assembly = crate::domain::word_assembly::factory::new(
        QuietKit,
        ryo_provider_fixtures::dictionaries(QuietKit),
    );
    check(&super::factory::new(
        QuietKit,
        views.clone(),
        syntax.clone(),
        names.clone(),
        assembly.clone(),
    ));
    let service = super::factory::new(QuietKit, views, syntax, names, assembly);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(&service, input)));
}

/// Associate the export keyword with the class it introduces.
fn check<Provider>(service: &Provider)
where
    Provider: VisibilitiesServicePort,
{
    let mut sample = fixture::sample(
        b"export class C{}",
        &[Branch(
            Node::ExportNamedDeclaration,
            0,
            16,
            &[
                Leaf(Token::Keyword, 0, 6),
                Branch(
                    Node::ClassDeclaration,
                    7,
                    16,
                    &[Branch(Node::Identifier, 13, 14, &[])],
                ),
            ],
        )],
    );

    let input = sample.file();
    let mut words = fixture::dictionary(QuietKit, &["export"]);
    let mut buf = WordBuffer::default();
    let mut sink = fixture::sink(&mut words, &mut buf);

    let mark = Visible {
        holder: 1_u32.into(),
        occurrence: 4_u32.into(),
        declaration: 2_u32.into(),
        from: 0_u32.into(),
        to: 6_u32.into(),
    };
    assert_eq!(
        service.visible(&input, 1_u32.into()).collect::<Vec<_>>(),
        [mark]
    );
    assert_eq!(
        service.span(&mark),
        ByteSpan {
            start: 0_u32.into(),
            end: 6_u32.into()
        }
    );
    assert_eq!(service.written(&input, &mut sink, &mark), 0_u32.into());
    let mut visibility_out = fixture::rows([]);
    let visibility_expected = fixture::rows([VisibilityRow {
        file: 0_u32.into(),
        occurrence: 4_u64.into(),
        declaration: 2_u64.into(),
        text: 0_u32.into(),
        span: fixture::span(0, 6),
    }]);
    assert_ne!(visibility_out, visibility_expected);
    Provider::VisibilityRows::from((service, &mut visibility_out))
        .visibility_rows(&input, &mut words);
    assert_eq!(visibility_out, visibility_expected);
}
