//! The `token_links` service's cases: the name each kind of link is stated by.
use super::interface::TokenLinksServicePort;
use super::interface::TokenScanServicePort as _;
use super::types::{LinkKind, Opener, OpenerStack, Pairing, TokenAt, TokenLink};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::NameText;
use ryo_language::Position;

/// Every kind, in order.
type Input = ();
/// The names, joined by `|`.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("each_kind_of_link_has_its_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("next-token|matching-delimiter|enclosing-delimiter"),
}];

fn subject((): Input) -> &'static str {
    let links = super::factory::new(QuietKit);
    let names: Vec<&str> = [LinkKind::Next, LinkKind::Matching, LinkKind::Enclosing]
        .into_iter()
        .map(|kind| <&str>::from(links.link_kind(kind)))
        .collect();
    Box::leak(names.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Each structural edge has a distinct public label.
fn check_labels(service: &impl TokenLinksServicePort) {
    assert_eq!(
        service.link_kind(LinkKind::Next),
        NameText::from("next-token")
    );
    assert_eq!(
        service.link_kind(LinkKind::Matching),
        NameText::from("matching-delimiter")
    );
    assert_eq!(
        service.link_kind(LinkKind::Enclosing),
        NameText::from("enclosing-delimiter")
    );
}

/// Delimiters pair in source order, and a later bad stream discards the stack.
fn check<S>(service: &S)
where
    S: TokenLinksServicePort,
{
    check_labels(service);
    let left = Position::from(3);
    let name = Position::from(4);
    let right = Position::from(5);
    let tokens = [
        TokenAt {
            id: left,
            token: Token::Lpar,
        },
        TokenAt {
            id: name,
            token: Token::Name,
        },
        TokenAt {
            id: right,
            token: Token::Rpar,
        },
    ];
    // Admission must discard an opener left by a previous file.
    let mut stack = OpenerStack(vec![Opener {
        token: Token::Lsqb,
        at: Position::from(1),
    }]);
    let mut links = Vec::new();
    assert_eq!(
        S::Scan::from((service, &mut |link| links.push(link))).scan(tokens.into_iter(), &mut stack),
        Pairing::Whole
    );
    assert_eq!(
        links,
        [
            TokenLink {
                source: left,
                target: name,
                kind: LinkKind::Next
            },
            TokenLink {
                source: name,
                target: left,
                kind: LinkKind::Enclosing
            },
            TokenLink {
                source: name,
                target: right,
                kind: LinkKind::Next
            },
            TokenLink {
                source: left,
                target: right,
                kind: LinkKind::Matching
            },
        ]
    );
    links.clear();
    assert_eq!(
        S::Scan::from((service, &mut |link| links.push(link)))
            .scan(tokens.into_iter().take(1), &mut stack),
        Pairing::Lost
    );
    assert_eq!(links, Vec::<TokenLink>::new());
    assert_eq!(stack, OpenerStack::default());

    // A different destination sees only its own stream, even with reused stack storage.
    let after = Position::from(6);
    let broken = [
        TokenAt {
            id: left,
            token: Token::Lpar,
        },
        TokenAt {
            id: name,
            token: Token::Errortoken,
        },
        TokenAt {
            id: right,
            token: Token::Name,
        },
        TokenAt {
            id: after,
            token: Token::Name,
        },
    ];
    let mut recovered = Vec::new();
    assert_eq!(
        S::Scan::from((service, &mut |link| recovered.push(link)))
            .scan(broken.into_iter(), &mut stack),
        Pairing::Lost
    );
    assert_eq!(
        recovered,
        [TokenLink {
            source: right,
            target: after,
            kind: LinkKind::Next
        }]
    );
    assert_eq!(links, Vec::<TokenLink>::new());
    assert_eq!(stack, OpenerStack::default());
}
