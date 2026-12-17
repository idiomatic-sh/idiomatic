//! The schemas' cases: each of the library's node and token kinds is the language's kind of the same meaning, the standards' names:
//! a keyword is a `NAME`, an interpolation is the kind of the string it is in, and the library's nodes the standard lacks are extras.
use super::schemas;
use crate::domain::language::types::PythonSourceKind;
use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use std::io::Result as IoResult;
use std::path::{Path, PathBuf};

use crate::outbound::syntax::adapters::ruff_python_parser::passes::future;
use crate::outbound::syntax::adapters::ruff_python_parser::passes::options as options_service;

use crate::settings::Settings;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, TraversalSignal};
use ruff_python_ast::{AnyNodeRef, HasNodeIndex as _, Mod, NodeIndex};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged as _;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::SyntaxAcceptance;
use ryo_language::TreeReadServicePort as TreeRead;

use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::outbound::syntax::adapters::ruff_python_parser::types::Strings;
use ruff_python_ast::NodeKind as RuffNode;
use ruff_python_ast::token::TokenKind;

/// A kind the library gives.
#[derive(Clone, Copy, Debug)]
enum Piece {
    /// A kind of node of its tree, inside the kind of string the second says.
    Node(RuffNode, Strings),
    /// A kind of token of its lexer.
    Token(TokenKind),
}

/// What the library gave: one kind of it, or all of them.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// One kind of the library.
    One(Piece),
    /// Every kind the library names.
    Every,
}

type Input = Given;
/// The kind of the language it is, or whether every kind of the library is accounted for.
type Value = Seen;
type Failure = ();

/// What a case looks at.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    /// The kind of the language.
    Kind(Kind),
    /// Whether every kind of the library is mapped to a kind of the language or dropped with a reason.
    Accounted(bool),
}

/// The library's own enumeration of its kinds, written once: `RuffNode` and `TokenKind` have no iterator, so the list is the one
/// source of both the kinds the test walks and a `match` that names each of them with no wildcard, so a kind the library adds is
/// a compile error here until it is listed.
macro_rules! every {
    ($kinds:ty, $listed:ident, $all:ident; $($kind:ident),+ $(,)?) => {
        /// Every kind of the library, once.
        const $all: &[$kinds] = &[$(<$kinds>::$kind),+];

        /// Whether the library names `kind`: a `match` of every kind it has.
        const fn $listed(kind: $kinds) -> bool {
            match kind {
                $(<$kinds>::$kind)|+ => true,
            }
        }
    };
}

every! { RuffNode, node_listed, NODES;
        ModModule, ModExpression, StmtFunctionDef, StmtClassDef, StmtReturn, StmtDelete, StmtTypeAlias, StmtAssign,
        StmtAugAssign, StmtAnnAssign, StmtFor, StmtWhile, StmtIf, StmtWith, StmtMatch, StmtRaise, StmtTry, StmtAssert,
        StmtImport, StmtImportFrom, StmtGlobal, StmtNonlocal, StmtExpr, StmtPass, StmtBreak, StmtContinue, StmtIpyEscapeCommand,
        ExprBoolOp, ExprNamed, ExprBinOp, ExprUnaryOp, ExprLambda, ExprIf, ExprDict, ExprSet, ExprListComp, ExprSetComp,
        ExprDictComp, ExprGenerator, ExprAwait, ExprYield, ExprYieldFrom, ExprCompare, ExprCall, ExprFString, ExprTString,
        ExprStringLiteral, ExprBytesLiteral, ExprNumberLiteral, ExprBooleanLiteral, ExprNoneLiteral, ExprEllipsisLiteral,
        ExprAttribute, ExprSubscript, ExprStarred, ExprName, ExprList, ExprTuple, ExprSlice, ExprIpyEscapeCommand,
        ExceptHandlerExceptHandler, InterpolatedElement, InterpolatedStringLiteralElement, PatternMatchValue,
        PatternMatchSingleton, PatternMatchSequence, PatternMatchMapping, PatternMatchClass, PatternMatchStar, PatternMatchAs,
        PatternMatchOr, TypeParamTypeVar, TypeParamTypeVarTuple, TypeParamParamSpec, InterpolatedStringFormatSpec,
        PatternArguments, PatternKeyword, Comprehension, Arguments, Parameters, Parameter, ParameterWithDefault, Keyword, Alias,
        WithItem, MatchCase, Decorator, ElifElseClause, TypeParams, FString, TString, StringLiteral, BytesLiteral, Identifier,
}

every! { TokenKind, token_listed, TOKENS;
        Identifier, Int, Float, Complex, String, FStringStart, FStringMiddle, FStringEnd, TStringStart, TStringMiddle,
        TStringEnd, IpyEscapeCommand, Comment, Newline, NonLogicalNewline, Indent, Dedent, EndOfFile, Question, Exclamation,
        Lpar, Rpar, Lsqb, Rsqb, Colon, Comma, Semi, Plus, Minus, Star, Slash, Vbar, Amper, Less, Greater, Equal, Dot, Percent,
        Lbrace, Rbrace, EqEqual, NotEqual, LessEqual, GreaterEqual, Tilde, CircumFlex, LeftShift, RightShift, DoubleStar,
        DoubleStarEqual, PlusEqual, MinusEqual, StarEqual, SlashEqual, PercentEqual, AmperEqual, VbarEqual, CircumflexEqual,
        LeftShiftEqual, RightShiftEqual, DoubleSlash, DoubleSlashEqual, ColonEqual, At, AtEqual, Rarrow, Ellipsis, And, As,
        Assert, Async, Await, Break, Class, Continue, Def, Del, Elif, Else, Except, False, Finally, For, From, Global, If,
        Import, In, Is, Lambda, None, Nonlocal, Not, Or, Pass, Raise, Return, True, Try, While, With, Yield, Case, Lazy, Match,
        Type, Unknown,
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_module_is_a_module"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Node(RuffNode::ModModule, Strings::Formatted)),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::Module))),
    },
    Case {
        name: CaseName("a_function_definition_is_one"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Node(RuffNode::StmtFunctionDef, Strings::Formatted)),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::FunctionDef))),
    },
    Case {
        name: CaseName("a_parameter_is_an_arg"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Node(RuffNode::Parameter, Strings::Formatted)),
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::Arg))),
    },
    Case {
        name: CaseName("the_nodes_of_the_library_the_standard_lacks_are_extras"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Node(RuffNode::Identifier, Strings::Formatted)),
        expect: Expect::Value(Seen::Kind(Kind::Extra(Extra::Identifier))),
    },
    Case {
        name: CaseName("an_interpolation_in_an_f_string_is_a_formatted_value"),
        word: Word::Succeeds,
        input: || {
            Given::One(Piece::Node(
                RuffNode::InterpolatedElement,
                Strings::Formatted,
            ))
        },
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::FormattedValue))),
    },
    Case {
        name: CaseName("an_interpolation_in_a_t_string_is_an_interpolation"),
        word: Word::Succeeds,
        input: || {
            Given::One(Piece::Node(
                RuffNode::InterpolatedElement,
                Strings::Template,
            ))
        },
        expect: Expect::Value(Seen::Kind(Kind::Node(Node::Interpolation))),
    },
    Case {
        name: CaseName("the_token_identifier_is_a_name"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Token(TokenKind::Identifier)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Name))),
    },
    Case {
        name: CaseName("a_keyword_token_is_a_name_as_pythons_tokenizer_gives_it"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Token(TokenKind::Def)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Name))),
    },
    Case {
        name: CaseName("an_operator_token_is_its_operator"),
        word: Word::Succeeds,
        input: || Given::One(Piece::Token(TokenKind::DoubleStarEqual)),
        expect: Expect::Value(Seen::Kind(Kind::Token(Token::Doublestarequal))),
    },
    Case {
        name: CaseName("every_kind_of_the_library_is_mapped_or_dropped"),
        word: Word::Succeeds,
        input: || Given::Every,
        expect: Expect::Value(Seen::Accounted(true)),
    },
];

/// Why the language has no kind for a kind of the library, or none when it has one. The language drops no kind of the library: the
/// matches of `schemas.rs` name every one and map it, and a kind it could not map would be named here with the reason.
const fn dropped(piece: Piece) -> Option<&'static str> {
    match piece {
        Piece::Node(..) | Piece::Token(..) => None,
    }
}

/// The language's kind of a kind of the library.
fn kind_of_piece(piece: Piece) -> Kind {
    match piece {
        Piece::Node(kind, strings) => schemas::node_kind(kind, strings),
        Piece::Token(kind) => schemas::token_kind(kind),
    }
}

/// Whether the language answers for `piece`: it is dropped with a reason, or it is mapped to a kind the language has.
fn accounted(piece: Piece) -> bool {
    if let Some(reason) = dropped(piece) {
        return !reason.is_empty();
    }
    let kind = kind_of_piece(piece);
    syntax_types::kind_of(syntax_types::kind_bits(kind)) == kind
}

/// Every kind the library names, from the library's own enumeration: one entry for each kind, so that a kind the library adds is
/// tested the day it is added and not when a file first meets it. An interpolation is met in an f-string and in a t-string.
fn library_kinds() -> Vec<Piece> {
    let nodes = NODES
        .iter()
        .filter(|kind| node_listed(**kind))
        .flat_map(|kind| {
            [Strings::Formatted, Strings::Template]
                .into_iter()
                .map(|strings| Piece::Node(*kind, strings))
        });
    let tokens = TOKENS
        .iter()
        .filter(|kind| token_listed(**kind))
        .map(|kind| Piece::Token(*kind));
    nodes.chain(tokens).collect()
}

fn subject(given: Input) -> Value {
    match given {
        Given::One(piece) => Seen::Kind(kind_of_piece(piece)),
        Given::Every => Seen::Accounted(library_kinds().into_iter().all(accounted)),
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
/// The walk: every node the library's source-order visit enters, numbered as it opens.
struct Walker<'b, 'a, T> {
    /// The table's builder.
    builder: &'b mut T,
    /// The library's node of each id so far.
    nodes: Vec<AnyNodeRef<'a>>,
    /// What the module's future-annotations property says.
    future: NameText<'static>,
}

impl<'a, T: TreeRead> SourceOrderVisitor<'a> for Walker<'_, 'a, T> {
    fn enter_node(&mut self, node: AnyNodeRef<'a>) -> TraversalSignal {
        let id = u32::try_from(self.nodes.len()).unwrap_or(u32::MAX);
        node.node_index().set(NodeIndex::from(id));
        self.builder.enter_node(
            syntax_types::kind_bits(schemas::concrete_node_kind(node, Strings::Formatted)),
            FieldCode::from(0_u16),
            Offset::from(node.start().to_u32()),
        );
        if matches!(node, AnyNodeRef::ModModule(_)) {
            self.builder
                .node_property(MODULE_FUTURE_ANNOTATIONS, self.future);
            self.builder.node_property(
                crate::domain::syntax::constants::MODULE_ANNOTATION_TIMING,
                future::annotation_timing(
                    if <&str>::from(self.future) == MODULE_FUTURE_ANNOTATIONS_ENABLED {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    },
                ),
            );
        }
        self.nodes.push(node);
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, node: AnyNodeRef<'a>) {
        self.builder.leave_node(Offset::from(node.end().to_u32()));
    }
}

/// Keep the parsed module alive while a contract borrows its semantic view.
pub(crate) fn parsed(source: &str, settings: Settings) -> Parsed<Mod> {
    ruff_python_parser::parse_unchecked(
        source,
        options_service::options(PythonSourceKind::Python, settings.target_version()),
    )
}

/// Number each syntax node in the same order as the model builder.
pub(crate) fn walked<'a>(
    table: &mut impl TreeRead,
    parsed: &'a Parsed<Mod>,
) -> Vec<AnyNodeRef<'a>> {
    let module = parsed.syntax();
    let enabled = match module {
        Mod::Module(body) => future::module_future_annotations(body, &mut Vec::new()).0,
        Mod::Expression(_) => false,
    };
    let future = NameText::from(if enabled {
        MODULE_FUTURE_ANNOTATIONS_ENABLED
    } else {
        MODULE_FUTURE_ANNOTATIONS_DISABLED
    });
    let table_builder = TreeRead::writer(table, Count::from(syntax_types::kinds().count()));
    table_builder.set_syntax_acceptance(if parsed.errors().is_empty() {
        SyntaxAcceptance::Accepted
    } else {
        SyntaxAcceptance::Rejected
    });
    let mut walker = Walker {
        builder: &mut *table_builder,
        nodes: Vec::new(),
        future,
    };
    let root = AnyNodeRef::from(module);
    if walker.enter_node(root).is_traverse() {
        match module {
            Mod::Module(body) => walker.visit_body(&body.body),
            Mod::Expression(body) => walker.visit_expr(&body.body),
        }
    }
    walker.leave_node(root);
    let nodes = walker.nodes;
    let _published = TreeRead::finished(table_builder).as_ref();
    nodes
}

/// Every Python source under the language's fixtures, with its path under them: the relations' inputs, the corpus and the
/// parser's suite, the files it refuses among them. In the order of their paths.
///
/// # Errors
///
/// When a fixture folder or file cannot be read.
pub(crate) fn fixture_sources() -> IoResult<Vec<(String, Vec<u8>)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut folders: Vec<PathBuf> = vec![root.clone()];
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "py" || extension == "pyi")
            {
                let shown = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                found.push((shown, std::fs::read(&path)?));
            } else {
                // Any other file is no Python source: an expected-rows file, a notice, a manifest.
            }
        }
    }
    found.sort();
    Ok(found)
}
