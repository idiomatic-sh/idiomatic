//! The trees of the sources the tests of the domain read, for let bindings.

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
        source: "fn f() { let S { a } = s; }",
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
                                    RecordPat {
                                        Path { PathSegment { NameRef { Ident("S") } } },
                                        Whitespace(" "),
                                        RecordPatFieldList {
                                            LCurly("{"),
                                            Whitespace(" "),
                                            RecordPatField { IdentPat { Name { Ident("a") } } },
                                            Whitespace(" "),
                                            RCurly("}"),
                                        },
                                    },
                                    Whitespace(" "),
                                    Eq("="),
                                    Whitespace(" "),
                                    PathExpr { Path { PathSegment { NameRef { Ident("s") } } } },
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
        source: "fn f() { let a = 1; }",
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
                                    Literal { IntNumber("1") },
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
        source: "fn f() { let x = 1; }",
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
                                    IdentPat { Name { Ident("x") } },
                                    Whitespace(" "),
                                    Eq("="),
                                    Whitespace(" "),
                                    Literal { IntNumber("1") },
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
        source: "fn f() { let MAX = 1; }",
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
                                    IdentPat { Name { Ident("MAX") } },
                                    Whitespace(" "),
                                    Eq("="),
                                    Whitespace(" "),
                                    Literal { IntNumber("1") },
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
];
