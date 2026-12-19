//! The trees of the sources the tests of the domain read, for expressions: calls, operators, indexing, ranges and struct literals.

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
        source: "fn f() { g(); }",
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
                                ExprStmt {
                                    CallExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("g") } } } },
                                        ArgList { LParen("("), RParen(")") },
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
        source: "#[a] fn f() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        Attr {
                            Pound("#"),
                            LBrack("["),
                            PathMeta { Path { PathSegment { NameRef { Ident("a") } } } },
                            RBrack("]"),
                        },
                        Whitespace(" "),
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { g(1); }",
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
                                ExprStmt {
                                    CallExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("g") } } } },
                                        ArgList { LParen("("), Literal { IntNumber("1") }, RParen(")") },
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
        source: "fn f() { S { a: 1 }; }",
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
                                ExprStmt {
                                    RecordExpr {
                                        Path { PathSegment { NameRef { Ident("S") } } },
                                        Whitespace(" "),
                                        RecordExprFieldList {
                                            LCurly("{"),
                                            Whitespace(" "),
                                            RecordExprField {
                                                NameRef { Ident("a") },
                                                Colon(":"),
                                                Whitespace(" "),
                                                Literal { IntNumber("1") },
                                            },
                                            Whitespace(" "),
                                            RCurly("}"),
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
        source: "fn f() { 1 }",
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
                                Literal { IntNumber("1") },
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
        source: "fn f() { x.y; }",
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
                                ExprStmt {
                                    FieldExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("x") } } } },
                                        Dot("."),
                                        NameRef { Ident("y") },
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
        source: "fn f() { a.b(); }",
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
                                ExprStmt {
                                    MethodCallExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                        Dot("."),
                                        NameRef { Ident("b") },
                                        ArgList { LParen("("), RParen(")") },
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
        source: "fn f() { a + b; }",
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
                                ExprStmt {
                                    BinExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                        Whitespace(" "),
                                        Plus("+"),
                                        Whitespace(" "),
                                        PathExpr { Path { PathSegment { NameRef { Ident("b") } } } },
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
        source: "fn f() { a[b]; }",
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
                                ExprStmt {
                                    IndexExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                        LBrack("["),
                                        PathExpr { Path { PathSegment { NameRef { Ident("b") } } } },
                                        RBrack("]"),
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
        source: "fn f() { a..b; }",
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
                                ExprStmt {
                                    RangeExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                        Dot2(".."),
                                        PathExpr { Path { PathSegment { NameRef { Ident("b") } } } },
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
        source: "fn f() { S { ..a }; }",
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
                                ExprStmt {
                                    RecordExpr {
                                        Path { PathSegment { NameRef { Ident("S") } } },
                                        Whitespace(" "),
                                        RecordExprFieldList {
                                            LCurly("{"),
                                            Whitespace(" "),
                                            Dot2(".."),
                                            PathExpr { Path { PathSegment { NameRef { Ident("a") } } } },
                                            Whitespace(" "),
                                            RCurly("}"),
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
        source: "#[cfg(unix)] fn f() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        Attr {
                            Pound("#"),
                            LBrack("["),
                            CfgMeta { CfgKw("cfg"), LParen("("), CfgAtom { Ident("unix") }, RParen(")") },
                            RBrack("]"),
                        },
                        Whitespace(" "),
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn one() {}\nstruct S;\nimpl S {\n    fn two(&self) {}\n}\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("one") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                    Whitespace("\n"),
                    Struct { StructKw("struct"), Whitespace(" "), Name { Ident("S") }, Semicolon(";") },
                    Whitespace("\n"),
                    Impl {
                        ImplKw("impl"),
                        Whitespace(" "),
                        PathType { Path { PathSegment { NameRef { Ident("S") } } } },
                        Whitespace(" "),
                        AssocItemList {
                            LCurly("{"),
                            Whitespace("\n    "),
                            Fn {
                                FnKw("fn"),
                                Whitespace(" "),
                                Name { Ident("two") },
                                ParamList { LParen("("), SelfParam { Amp("&"), Name { SelfKw("self") } }, RParen(")") },
                                Whitespace(" "),
                                BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                            },
                            Whitespace("\n"),
                            RCurly("}"),
                        },
                    },
                    Whitespace("\n"),
                }
            )
        },
    },
];
