//! The trees of the sources the tests of the domain read, for control flow: conditions, loops and matches.

use super::super::script::Piece;
use super::super::script::Script;

/// Match exact source text before constructing this group's expected tree.
#[must_use = "looks up a scripted syntax tree by source text"]
pub(super) fn tree_of(source: &str) -> Option<Piece> {
    SCRIPTS
        .iter()
        .find(|case| case.source == source)
        .map(|case| (case.build)())
}

/// The syntax cases of this group, independent of the parser.
const SCRIPTS: &[Script] = &[
    Script {
        source: "fn f() { 'a: loop {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                LoopExpr {
                                    Label { Lifetime { LifetimeIdent("'a") }, Colon(":") },
                                    Whitespace(" "),
                                    LoopKw("loop"),
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { match x { _ => 1 } }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                MatchExpr {
                                    MatchKw("match"),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("x") } } } },
                                    Whitespace(" "),
                                    MatchArmList {
                                        LCurly("{"),
                                        Whitespace(" "),
                                        MatchArm {
                                            WildcardPat { Underscore("_") },
                                            Whitespace(" "),
                                            FatArrow("=>"),
                                            Whitespace(" "),
                                            Literal { IntNumber("1") },
                                        },
                                        Whitespace(" "),
                                        RCurly("}"),
                                    },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { let a = b else { return }; }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                LetStmt {
                                    LetKw("let"),
                                    Whitespace(" "),
                                    IdentPat { Name { Ident("a") } },
                                    Whitespace(" "),
                                    Eq("="),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("b") } } } },
                                    Whitespace(" "),
                                    LetElse {
                                        ElseKw("else"),
                                        Whitespace(" "),
                                        BlockExpr {
                                            StmtList {
                                                LCurly("{"),
                                                Whitespace(" "),
                                                ReturnExpr { ReturnKw("return") },
                                                Whitespace(" "),
                                                RCurly("}"),
                                            },
                                        },
                                    },
                                    Semicolon(";"),
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { if a {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                IfExpr {
                                    IfKw("if"),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { if a {} else {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                IfExpr {
                                    IfKw("if"),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                    Whitespace(" "),
                                    ElseKw("else"),
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { loop {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                LoopExpr {
                                    LoopKw("loop"),
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { for a in b {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                ForExpr {
                                    ForKw("for"),
                                    Whitespace(" "),
                                    IdentPat { Name { Ident("a") } },
                                    Whitespace(" "),
                                    InKw("in"),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("b") } } } },
                                    Whitespace(" "),
                                    BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { match x { _ if y => 1 } }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                MatchExpr {
                                    MatchKw("match"),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("x") } } } },
                                    Whitespace(" "),
                                    MatchArmList {
                                        LCurly("{"),
                                        Whitespace(" "),
                                        MatchArm {
                                            WildcardPat { Underscore("_") },
                                            Whitespace(" "),
                                            MatchGuard {
                                                IfKw("if"),
                                                Whitespace(" "),
                                                PathExpr { Path { PathSegment { NameRef { Ident("y") } } } },
                                            },
                                            Whitespace(" "),
                                            FatArrow("=>"),
                                            Whitespace(" "),
                                            Literal { IntNumber("1") },
                                        },
                                        Whitespace(" "),
                                        RCurly("}"),
                                    },
                                },
                                Whitespace(" "),
                                RCurly("}"),
                            },
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "impl A for B {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Impl {
                        ImplKw("impl"),
                        Whitespace(" "),
                        PathType { Path { PathSegment { NameRef { Ident("A") } } } },
                        Whitespace(" "),
                        ForKw("for"),
                        Whitespace(" "),
                        PathType { Path { PathSegment { NameRef { Ident("B") } } } },
                        Whitespace(" "),
                        AssocItemList { LCurly("{"), RCurly("}") },
                    },
                }
            )
        },
    },
];
