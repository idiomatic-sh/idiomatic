//! Classify CSS tokens and stream only decoded rows, in traversal order.
use super::interface::TokensServicePort;
use super::types::{MirrorToken, Token, UrlRowCandidate};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::ByteSpan;
use ryo_language::FileId;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::ReferenceRow;
use ryo_language::Symbol;
use ryo_replay::PointProbe;

type Input = Token;
type Value = MirrorToken;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("mirror_left_square_to_right_square"),
    word: Word::Succeeds,
    input: || Token::LeftSquare,
    expect: Expect::Value(MirrorToken::Closing(Token::RightSquare)),
}];

fn check(service: &impl TokensServicePort) {
    assert_eq!(
        service.mirror(Token::LeftSquare),
        MirrorToken::Closing(Token::RightSquare)
    );
    let first = ReferenceRow {
        occurrence: NodeId::from(3_u64),
        owner: NodeId::from(2_u64),
        target: Symbol::from(7_u32),
        file: FileId::from(1_u32),
        span: ByteSpan {
            start: Offset::from(4_u32),
            end: Offset::from(7_u32),
        },
    };
    let last = ReferenceRow {
        occurrence: NodeId::from(9_u64),
        ..first
    };
    let expected = vec![first, last];
    let candidates = [
        UrlRowCandidate::Row(first),
        UrlRowCandidate::Skip,
        UrlRowCandidate::Row(last),
    ]
    .into_iter();
    assert_eq!(
        service.emit_url_rows(candidates).collect::<Vec<_>>(),
        expected
    );
    check_pulls(first, last);
}

/// The caller may stop at a yield or request exhaustion repeatedly.
fn check_pulls(first: ReferenceRow, last: ReferenceRow) {
    let point = PointProbe::new("ryo_css::domain::tokens::service::emit_url_rows");
    let service = super::factory::new(point.worker());
    let items = [
        UrlRowCandidate::Row(first),
        UrlRowCandidate::Skip,
        UrlRowCandidate::Row(last),
    ];
    let mut rows = service.emit_url_rows(items.into_iter());
    assert_eq!(
        point
            .verify_once(|| rows.next())
            .expect("a closed first pull"),
        Some(first)
    );
    assert_eq!(
        point
            .verify_once(|| rows.next())
            .expect("skip the missing row"),
        Some(last)
    );
    assert_eq!(
        point
            .verify_once(|| {
                let end = rows.next();
                assert_eq!(rows.next(), None);
                end
            })
            .expect("one terminal pull"),
        None
    );
    assert_eq!(
        point
            .verify_once(|| service.emit_url_rows(items.into_iter()).next())
            .expect("dropping a partially consumed stream"),
        Some(first)
    );
}

#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(service.mirror(input)));
}
