//! The `token_links` service's cases: the name each kind of link is stated by.

use super::interface::TokenLinksServicePort;
use super::types::LinkKind;
use crate::cases::{Case, CaseName, Expect, Word, run};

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
    let links = super::factory::new(crate::fixtures::contract::QuietKit);
    let names: Vec<&str> = [LinkKind::Next, LinkKind::Matching, LinkKind::Enclosing]
        .into_iter()
        .map(|kind| <&str>::from(links.link_kind(kind)))
        .collect();
    Box::leak(names.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    check(&super::factory::new(crate::fixtures::contract::QuietKit));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Delimiters pair in source order, and a later bad stream discards the stack.
fn check(service: &impl TokenLinksServicePort) {
    use super::types::{Pairing, TokenAt, TokenLink};
    use crate::domain::tokens::types::Token;
    use ryo_language::{NameText, Position};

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
    let mut stack = Vec::new();
    let mut links = Vec::new();
    assert_eq!(
        service.scan(tokens.into_iter(), &mut stack, &mut |link| links.push(link)),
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
        service.scan(tokens.into_iter().take(1), &mut stack, &mut |link| links
            .push(link)),
        Pairing::Lost
    );
    assert_eq!(links, Vec::<TokenLink>::new());
    assert_eq!(stack, Vec::<super::types::Opener>::new());
}
