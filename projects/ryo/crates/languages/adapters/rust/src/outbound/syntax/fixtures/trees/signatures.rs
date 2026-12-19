//! The trees of the sources the tests of the domain read, for function signatures: names, parameters, generics, return types, qualifiers and attributes.

use super::super::script::Script;
use super::super::script::{self, Piece};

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
        source: "fn f() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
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
        source: "pub fn f() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        Visibility { PubKw("pub") },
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
        source: "fn f<'a>() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        GenericParamList { LAngle("<"), LifetimeParam { Lifetime { LifetimeIdent("'a") } }, RAngle(">") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "extern \"C\" fn f() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        Abi { ExternKw("extern"), Whitespace(" "), String("\"C\"") },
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
        source: "fn f<T>() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        GenericParamList { LAngle("<"), TypeParam { Name { Ident("T") } }, RAngle(">") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() where T: A {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        WhereClause {
                            WhereKw("where"),
                            Whitespace(" "),
                            WherePred {
                                PathType { Path { PathSegment { NameRef { Ident("T") } } } },
                                Colon(":"),
                                Whitespace(" "),
                                TypeBoundList { TypeBound { PathType { Path { PathSegment { NameRef { Ident("A") } } } } } },
                            },
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f(a: u8) {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList {
                            LParen("("),
                            Param {
                                IdentPat { Name { Ident("a") } },
                                Colon(":"),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                            },
                            RParen(")"),
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f() -> u8 {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        RetType {
                            ThinArrow("->"),
                            Whitespace(" "),
                            PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f<T: A>() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        GenericParamList {
                            LAngle("<"),
                            TypeParam {
                                Name { Ident("T") },
                                Colon(":"),
                                Whitespace(" "),
                                TypeBoundList { TypeBound { PathType { Path { PathSegment { NameRef { Ident("A") } } } } } },
                            },
                            RAngle(">"),
                        },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f<T = u8>() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        GenericParamList {
                            LAngle("<"),
                            TypeParam {
                                Name { Ident("T") },
                                Whitespace(" "),
                                Eq("="),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                            },
                            RAngle(">"),
                        },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f<const N: usize = 1>() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        GenericParamList {
                            LAngle("<"),
                            ConstParam {
                                ConstKw("const"),
                                Whitespace(" "),
                                Name { Ident("N") },
                                Colon(":"),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("usize") } } } },
                                Whitespace(" "),
                                Eq("="),
                                Whitespace(" "),
                                ConstArg { Literal { IntNumber("1") } },
                            },
                            RAngle(">"),
                        },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn run() {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("run") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn run(value: u8) {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("run") },
                        ParamList {
                            LParen("("),
                            Param {
                                IdentPat { Name { Ident("value") } },
                                Colon(":"),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                            },
                            RParen(")"),
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn run() -> u8 { 0 }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("run") },
                        ParamList { LParen("("), RParen(")") },
                        Whitespace(" "),
                        RetType {
                            ThinArrow("->"),
                            Whitespace(" "),
                            PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
                        },
                        Whitespace(" "),
                        BlockExpr {
                            StmtList {
                                LCurly("{"),
                                Whitespace(" "),
                                Literal { IntNumber("0") },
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
        source: "fn f(a: u32) {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList {
                            LParen("("),
                            Param {
                                IdentPat { Name { Ident("a") } },
                                Colon(":"),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("u32") } } } },
                            },
                            RParen(")"),
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f((a, b): (u32, u32)) {}",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList {
                            LParen("("),
                            Param {
                                TuplePat {
                                    LParen("("),
                                    IdentPat { Name { Ident("a") } },
                                    Comma(","),
                                    Whitespace(" "),
                                    IdentPat { Name { Ident("b") } },
                                    RParen(")"),
                                },
                                Colon(":"),
                                Whitespace(" "),
                                TupleType {
                                    LParen("("),
                                    PathType { Path { PathSegment { NameRef { Ident("u32") } } } },
                                    Comma(","),
                                    Whitespace(" "),
                                    PathType { Path { PathSegment { NameRef { Ident("u32") } } } },
                                    RParen(")"),
                                },
                            },
                            RParen(")"),
                        },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{"), RCurly("}") } },
                    },
                }
            )
        },
    },
    Script {
        source: "fn f( {",
        build: || {
            script::with_error(
                crate::scripted_tree!(
                SourceFile {
                    Fn {
                        FnKw("fn"),
                        Whitespace(" "),
                        Name { Ident("f") },
                        ParamList { LParen("(") },
                        Whitespace(" "),
                        BlockExpr { StmtList { LCurly("{") } },
                    },
                }
                ),
                "expected value parameter",
            )
        },
    },
];
