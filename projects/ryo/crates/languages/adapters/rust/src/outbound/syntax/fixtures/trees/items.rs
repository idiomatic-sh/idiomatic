//! The trees of the sources the tests of the domain read, for structs, enums and impls.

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
        source: "impl T { fn f() {} }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Impl {
                        ImplKw("impl"),
                        Whitespace(" "),
                        PathType { Path { PathSegment { NameRef { Ident("T") } } } },
                        Whitespace(" "),
                        AssocItemList {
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
        source: "struct S { a: u8 }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Struct {
                        StructKw("struct"),
                        Whitespace(" "),
                        Name { Ident("S") },
                        Whitespace(" "),
                        RecordFieldList {
                            LCurly("{"),
                            Whitespace(" "),
                            RecordField {
                                Name { Ident("a") },
                                Colon(":"),
                                Whitespace(" "),
                                PathType { Path { PathSegment { NameRef { Ident("u8") } } } },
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
        source: "struct S(u8);",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Struct {
                        StructKw("struct"),
                        Whitespace(" "),
                        Name { Ident("S") },
                        TupleFieldList {
                            LParen("("),
                            TupleField { PathType { Path { PathSegment { NameRef { Ident("u8") } } } } },
                            RParen(")"),
                        },
                        Semicolon(";"),
                    },
                }
            )
        },
    },
    Script {
        source: "enum E { A }",
        build: || {
            crate::scripted_tree!(
                SourceFile {
                    Enum {
                        EnumKw("enum"),
                        Whitespace(" "),
                        Name { Ident("E") },
                        Whitespace(" "),
                        VariantList {
                            LCurly("{"),
                            Whitespace(" "),
                            Variant { Name { Ident("A") } },
                            Whitespace(" "),
                            RCurly("}"),
                        },
                    },
                }
            )
        },
    },
];
