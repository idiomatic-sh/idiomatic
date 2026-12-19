//! The trees of the sources the tests of the domain read, for use declarations.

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
        source: "use a as b;",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path { PathSegment { NameRef { Ident("a") } } },
                            Whitespace(" "),
                            Rename { AsKw("as"), Whitespace(" "), Name { Ident("b") } },
                        },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "use a::{b};",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path { PathSegment { NameRef { Ident("a") } } },
                            Colon2("::"),
                            UseTreeList {
                                LCurly("{"),
                                UseTree { Path { PathSegment { NameRef { Ident("b") } } } },
                                RCurly("}"),
                            },
                        },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "use a;",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree { Path { PathSegment { NameRef { Ident("a") } } } },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "use a::{b, c, d};",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path { PathSegment { NameRef { Ident("a") } } },
                            Colon2("::"),
                            UseTreeList {
                                LCurly("{"),
                                UseTree { Path { PathSegment { NameRef { Ident("b") } } } },
                                Comma(","),
                                Whitespace(" "),
                                UseTree { Path { PathSegment { NameRef { Ident("c") } } } },
                                Comma(","),
                                Whitespace(" "),
                                UseTree { Path { PathSegment { NameRef { Ident("d") } } } },
                                RCurly("}"),
                            },
                        },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "use a::b;",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path {
                                Path { PathSegment { NameRef { Ident("a") } } },
                                Colon2("::"),
                                PathSegment { NameRef { Ident("b") } },
                            },
                        },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "use crate::a::{b, c as d, self};\nuse super::*;\nfn f() { crate::m::g(); Self::x(); single(); <T as Tr>::f(); }\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path {
                                Path { PathSegment { NameRef { CrateKw("crate") } } },
                                Colon2("::"),
                                PathSegment { NameRef { Ident("a") } },
                            },
                            Colon2("::"),
                            UseTreeList {
                                LCurly("{"),
                                UseTree { Path { PathSegment { NameRef { Ident("b") } } } },
                                Comma(","),
                                Whitespace(" "),
                                UseTree {
                                    Path { PathSegment { NameRef { Ident("c") } } },
                                    Whitespace(" "),
                                    Rename { AsKw("as"), Whitespace(" "), Name { Ident("d") } },
                                },
                                Comma(","),
                                Whitespace(" "),
                                UseTree { Path { PathSegment { NameRef { SelfKw("self") } } } },
                                RCurly("}"),
                            },
                        },
                        Semicolon(";"),
                    },
                    Whitespace("\n"),
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree { Path { PathSegment { NameRef { SuperKw("super") } } }, Colon2("::"), Star("*") },
                        Semicolon(";"),
                    },
                    Whitespace("\n"),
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
                                                    Path { PathSegment { NameRef { CrateKw("crate") } } },
                                                    Colon2("::"),
                                                    PathSegment { NameRef { Ident("m") } },
                                                },
                                                Colon2("::"),
                                                PathSegment { NameRef { Ident("g") } },
                                            },
                                        },
                                        ArgList { LParen("("), RParen(")") },
                                    },
                                    Semicolon(";"),
                                },
                                Whitespace(" "),
                                ExprStmt {
                                    CallExpr {
                                        PathExpr {
                                            Path {
                                                Path { PathSegment { NameRef { SelfTypeKw("Self") } } },
                                                Colon2("::"),
                                                PathSegment { NameRef { Ident("x") } },
                                            },
                                        },
                                        ArgList { LParen("("), RParen(")") },
                                    },
                                    Semicolon(";"),
                                },
                                Whitespace(" "),
                                ExprStmt {
                                    CallExpr {
                                        PathExpr { Path { PathSegment { NameRef { Ident("single") } } } },
                                        ArgList { LParen("("), RParen(")") },
                                    },
                                    Semicolon(";"),
                                },
                                Whitespace(" "),
                                ExprStmt {
                                    CallExpr {
                                        PathExpr {
                                            Path {
                                                Path {
                                                    PathSegment {
                                                        TypeAnchor {
                                                            LAngle("<"),
                                                            PathType { Path { PathSegment { NameRef { Ident("T") } } } },
                                                            Whitespace(" "),
                                                            AsKw("as"),
                                                            Whitespace(" "),
                                                            PathType { Path { PathSegment { NameRef { Ident("Tr") } } } },
                                                            RAngle(">"),
                                                        },
                                                    },
                                                },
                                                Colon2("::"),
                                                PathSegment { NameRef { Ident("f") } },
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
                    Whitespace("\n"),
                }
            )
        },
    },
    Script {
        source: "use crate::a::{b, c};\nfn f() { crate :: m\n    ::g::<u8>(); }\n",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Use {
                        UseKw("use"),
                        Whitespace(" "),
                        UseTree {
                            Path {
                                Path { PathSegment { NameRef { CrateKw("crate") } } },
                                Colon2("::"),
                                PathSegment { NameRef { Ident("a") } },
                            },
                            Colon2("::"),
                            UseTreeList {
                                LCurly("{"),
                                UseTree { Path { PathSegment { NameRef { Ident("b") } } } },
                                Comma(","),
                                Whitespace(" "),
                                UseTree { Path { PathSegment { NameRef { Ident("c") } } } },
                                RCurly("}"),
                            },
                        },
                        Semicolon(";"),
                    },
                    Whitespace("\n"),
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
                                                    Path { PathSegment { NameRef { CrateKw("crate") } } },
                                                    Whitespace(" "),
                                                    Colon2("::"),
                                                    Whitespace(" "),
                                                    PathSegment { NameRef { Ident("m") } },
                                                },
                                                Whitespace("\n    "),
                                                Colon2("::"),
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
                    Whitespace("\n"),
                }
            )
        },
    },
    Script {
        source: "fn f() { use a; { use b; } mod m { use c; } }",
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
                                Use {
                                    UseKw("use"),
                                    Whitespace(" "),
                                    UseTree { Path { PathSegment { NameRef { Ident("a") } } } },
                                    Semicolon(";"),
                                },
                                Whitespace(" "),
                                ExprStmt {
                                    BlockExpr {
                                        StmtList {
                                            LCurly("{"),
                                            Whitespace(" "),
                                            Use {
                                                UseKw("use"),
                                                Whitespace(" "),
                                                UseTree { Path { PathSegment { NameRef { Ident("b") } } } },
                                                Semicolon(";"),
                                            },
                                            Whitespace(" "),
                                            RCurly("}"),
                                        },
                                    },
                                },
                                Whitespace(" "),
                                Module {
                                    ModKw("mod"),
                                    Whitespace(" "),
                                    Name { Ident("m") },
                                    Whitespace(" "),
                                    ItemList {
                                        LCurly("{"),
                                        Whitespace(" "),
                                        Use {
                                            UseKw("use"),
                                            Whitespace(" "),
                                            UseTree { Path { PathSegment { NameRef { Ident("c") } } } },
                                            Semicolon(";"),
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
];
