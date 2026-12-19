//! The trees of the sources the tests of the domain read, for module declarations and paths.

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
        source: "fn f() { a::b(); }",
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
                                        PathExpr {
                                            Path {
                                                Path { PathSegment { NameRef { Ident("a") } } },
                                                Colon2("::"),
                                                PathSegment { NameRef { Ident("b") } },
                                            },
                                        },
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
        source: "fn f() { g::<u8>(); }",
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
                                        PathExpr {
                                            Path {
                                                PathSegment {
                                                    NameRef { Ident("g") },
                                                    GenericArgList {
                                                        Colon2("::"),
                                                        LAngle("<"),
                                                        TypeArg {
                                                            PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                                                        },
                                                        RAngle(">"),
                                                    },
                                                },
                                            },
                                        },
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
        source: "mod m { fn f() {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Module {
                        ModKw("mod"),
                        Whitespace(" "),
                        Name { Ident("m") },
                        Whitespace(" "),
                        ItemList {
                            LCurly("{"),
                            Whitespace(" "),
                            Fn {
                                FnKw("fn"),
                                Whitespace(" "),
                                Name { Ident("f") },
                                ParamList { LParen("("), RParen(")") },
                                Whitespace(" "),
                                BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                            },
                            Whitespace(" "),
                            RCurly("}"),
                        },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() { a::g(); }",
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
                                        PathExpr {
                                            Path {
                                                Path { PathSegment { NameRef { Ident("a") } } },
                                                Colon2("::"),
                                                PathSegment { NameRef { Ident("g") } },
                                            },
                                        },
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
        source: "mod r#type;\nuse crate::r#type::r#enum;\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Module { ModKw("mod"), Whitespace(" "), Name { Ident("r#type") }, Semicolon(";") },
                    Whitespace("\n"),
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path {
                                Path {
                                    Path { PathSegment { NameRef { CrateKw("crate") } } },
                                    Colon2("::"),
                                    PathSegment { NameRef { Ident("r#type") } },
                                },
                                Colon2("::"),
                                PathSegment { NameRef { Ident("r#enum") } },
                            },
                        },
                        Semicolon(";"),
                    },
                    Whitespace("\n"),
                }
            )
        },
    },
    Script {
        source: "mod a;\nmod b { mod c; }\n#[path = \"x/y.rs\"] mod d;\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Module { ModKw("mod"), Whitespace(" "), Name { Ident("a") }, Semicolon(";") },
                    Whitespace("\n"),
                    Module {
                        ModKw("mod"),
                        Whitespace(" "),
                        Name { Ident("b") },
                        Whitespace(" "),
                        ItemList {
                            LCurly("{"),
                            Whitespace(" "),
                            Module { ModKw("mod"), Whitespace(" "), Name { Ident("c") }, Semicolon(";") },
                            Whitespace(" "),
                            RCurly("}"),
                        },
                    },
                    Whitespace("\n"),
                    Module {
                        Attr {
                            Pound("#"),
                            LBrack("["),
                            KeyValueMeta {
                                Path { PathSegment { NameRef { Ident("path") } } },
                                Whitespace(" "),
                                Eq("="),
                                Whitespace(" "),
                                Literal { String("\"x/y.rs\"") },
                            },
                            RBrack("]"),
                        },
                        Whitespace(" "),
                        ModKw("mod"),
                        Whitespace(" "),
                        Name { Ident("d") },
                        Semicolon(";"),
                    },
                    Whitespace("\n"),
                }
            )
        },
    },
    Script {
        source: "mod outer { mod inner { fn f() { self::a::b(); } } }\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Module {
                        ModKw("mod"),
                        Whitespace(" "),
                        Name { Ident("outer") },
                        Whitespace(" "),
                        ItemList {
                            LCurly("{"),
                            Whitespace(" "),
                            Module {
                                ModKw("mod"),
                                Whitespace(" "),
                                Name { Ident("inner") },
                                Whitespace(" "),
                                ItemList {
                                    LCurly("{"),
                                    Whitespace(" "),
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
                                                        PathExpr {
                                                            Path {
                                                                Path {
                                                                    Path { PathSegment { NameRef { SelfKw("self") } } },
                                                                    Colon2("::"),
                                                                    PathSegment { NameRef { Ident("a") } },
                                                                },
                                                                Colon2("::"),
                                                                PathSegment { NameRef { Ident("b") } },
                                                            },
                                                        },
                                                        ArgList { LParen("("), RParen(")") },
                                                    },
                                                    Semicolon(";"),
                                                },
                                                Whitespace(" "),
                                                RCurly("}"),
                                            },
                                        },
                                    },
                                    Whitespace(" "),
                                    RCurly("}"),
                                },
                            },
                            Whitespace(" "),
                            RCurly("}"),
                        },
                    },
                    Whitespace("\n"),
                }
            )
        },
    },
];
