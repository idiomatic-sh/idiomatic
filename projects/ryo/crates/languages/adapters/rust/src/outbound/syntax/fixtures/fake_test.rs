//! The `syntax` port's fake makes the tree it was given, every element with its kind and the text it spans.
use super::SyntaxFake;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::fixtures::contract::{Decoding, ElementSource, Made, Want};
use crate::outbound::syntax::fixtures::script;
use crate::outbound::syntax::fixtures::script::{space, token};

#[test]
fn succeeds() {
    let tree = script::node(
        Kind::Node(Node::SourceFile),
        vec![script::node(
            Kind::Node(Node::Fn),
            vec![
                token(Kind::Token(Token::FnKw), "fn"),
                space(" "),
                script::node(
                    Kind::Node(Node::Name),
                    vec![token(Kind::Token(Token::Ident), "main")],
                ),
            ],
        )],
    );
    let made = crate::outbound::syntax::fixtures::contract::made_by(
        &SyntaxFake::new(vec![tree.clone()]),
        &script::text_of(&tree),
    );
    let want = |kind, text| Made {
        origin: ElementSource::File,
        element: Want { kind, text },
        value: Decoding::Plain,
    };
    assert_eq!(
        made,
        vec![
            want(Kind::Node(Node::SourceFile), "fn main"),
            want(Kind::Node(Node::Fn), "fn main"),
            want(Kind::Token(Token::FnKw), "fn"),
            want(Kind::Token(Token::Whitespace), " "),
            want(Kind::Node(Node::Name), "main"),
            want(Kind::Token(Token::Ident), "main"),
        ]
    );
}

#[test]
fn passes_contract() {
    crate::outbound::syntax::fixtures::contract::check(|opaque| {
        let function = crate::scripted_tree!(SourceFile {
            Fn {
                FnKw("fn"), Whitespace(" "), Name { Ident("main") },
                ParamList { LParen("("), RParen(")") }, Whitespace(" "),
                BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
            }
        });
        let constant = crate::scripted_tree!(SourceFile {
            Const {
                ConstKw("const"), Whitespace(" "), Name { Ident("S") },
                Colon(":"), Whitespace(" "),
                RefType { Amp("&"), PathType { Path { PathSegment { NameRef { Ident("str") } } } } },
                Whitespace(" "), Eq("="), Whitespace(" "),
                Literal { String("\"a\\nb\"", "a\nb") }, Semicolon(";"),
            }
        });
        let mut scripts = vec![function, constant];
        if opaque.0.contains(&"println") {
            scripts.push(crate::scripted_tree!(SourceFile {
                MacroCall {
                    Path { PathSegment { NameRef { Ident("println") } } },
                    Bang("!"), TokenTree { LParen("("), String("\"hi\""), RParen(")") },
                    Semicolon(";"),
                }
            }));
        }
        SyntaxFake::new(scripts)
    });
}
