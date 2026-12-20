//! What the parser gives, which the adapter does not control, and its conversion into the language's words: the one declaration of what
//! each of the library's kinds, fields and spellings is in Go, and in `go/ast` and `go/token`. Every named kind of the grammar is
//! mapped to a form, or is a kind the adapter does not know; every anonymous kind to the token of `go/token` that spells it. The tests
//! hold both to the grammar's own list of kinds, so a kind the grammar gains is a failing test until it is mapped.

use super::constants::{
    FIELD_ALIAS, FIELD_LEFT, FIELD_NAME, FIELD_PARAMETERS, FIELD_RESULT, FIELD_TYPE,
    FIELD_TYPE_ARGUMENTS, FIELD_VALUE, KIND_ARGUMENT_LIST, KIND_ARRAY_TYPE,
    KIND_ASSIGNMENT_STATEMENT, KIND_BINARY_EXPRESSION, KIND_BLANK_IDENTIFIER, KIND_BLOCK,
    KIND_BREAK_STATEMENT, KIND_CALL_EXPRESSION, KIND_CHANNEL_TYPE, KIND_COMMENT,
    KIND_COMMUNICATION_CASE, KIND_COMPOSITE_LITERAL, KIND_CONST_DECLARATION, KIND_CONST_SPEC,
    KIND_CONTINUE_STATEMENT, KIND_DEC_STATEMENT, KIND_DEFAULT_CASE, KIND_DEFER_STATEMENT, KIND_DOT,
    KIND_EMPTY_STATEMENT, KIND_ERROR, KIND_ESCAPE_SEQUENCE, KIND_EXPRESSION_CASE,
    KIND_EXPRESSION_LIST, KIND_EXPRESSION_STATEMENT, KIND_EXPRESSION_SWITCH_STATEMENT,
    KIND_FALLTHROUGH_STATEMENT, KIND_FALSE, KIND_FIELD_DECLARATION, KIND_FIELD_DECLARATION_LIST,
    KIND_FIELD_IDENTIFIER, KIND_FIELD_NAME_LIST, KIND_FLOAT_LITERAL, KIND_FOR_CLAUSE,
    KIND_FOR_STATEMENT, KIND_FUNC_LITERAL, KIND_FUNCTION_DECLARATION, KIND_FUNCTION_TYPE,
    KIND_GENERIC_TYPE, KIND_GO_STATEMENT, KIND_GOTO_STATEMENT, KIND_IDENTIFIER, KIND_IF_STATEMENT,
    KIND_IMAGINARY_LITERAL, KIND_IMPLICIT_LENGTH_ARRAY_TYPE, KIND_IMPORT_DECLARATION,
    KIND_IMPORT_SPEC, KIND_IMPORT_SPEC_LIST, KIND_INC_STATEMENT, KIND_INDEX_EXPRESSION,
    KIND_INT_LITERAL, KIND_INTERFACE_TYPE, KIND_INTERPRETED_STRING_CONTENT,
    KIND_INTERPRETED_STRING_LITERAL, KIND_IOTA, KIND_KEYED_ELEMENT, KIND_LABEL_NAME,
    KIND_LABELED_STATEMENT, KIND_LITERAL_ELEMENT, KIND_LITERAL_VALUE, KIND_MAP_TYPE,
    KIND_METHOD_DECLARATION, KIND_METHOD_ELEM, KIND_NEGATED_TYPE, KIND_NIL, KIND_PACKAGE_CLAUSE,
    KIND_PACKAGE_IDENTIFIER, KIND_PARAMETER_DECLARATION, KIND_PARAMETER_LIST,
    KIND_PARENTHESIZED_EXPRESSION, KIND_PARENTHESIZED_TYPE, KIND_POINTER_TYPE, KIND_QUALIFIED_TYPE,
    KIND_RANGE_CLAUSE, KIND_RAW_STRING_CONTENT, KIND_RAW_STRING_LITERAL, KIND_RECEIVE_STATEMENT,
    KIND_RETURN_STATEMENT, KIND_RUNE_LITERAL, KIND_SELECT_STATEMENT, KIND_SELECTOR_EXPRESSION,
    KIND_SEND_STATEMENT, KIND_SHORT_VAR_DECLARATION, KIND_SLICE_EXPRESSION, KIND_SLICE_TYPE,
    KIND_SOURCE_FILE, KIND_STATEMENT_LIST, KIND_STRUCT_TYPE, KIND_TRUE, KIND_TYPE_ALIAS,
    KIND_TYPE_ARGUMENTS, KIND_TYPE_ASSERTION_EXPRESSION, KIND_TYPE_CASE, KIND_TYPE_CONSTRAINT,
    KIND_TYPE_CONVERSION_EXPRESSION, KIND_TYPE_DECLARATION, KIND_TYPE_ELEM, KIND_TYPE_IDENTIFIER,
    KIND_TYPE_INSTANTIATION_EXPRESSION, KIND_TYPE_PARAMETER_DECLARATION, KIND_TYPE_PARAMETER_LIST,
    KIND_TYPE_SPEC, KIND_TYPE_SWITCH_STATEMENT, KIND_UNARY_EXPRESSION, KIND_VAR_DECLARATION,
    KIND_VAR_SPEC, KIND_VAR_SPEC_LIST, KIND_VARIADIC_ARGUMENT, KIND_VARIADIC_PARAMETER_DECLARATION,
    TOK_ADD, TOK_ADD_ASSIGN, TOK_AND, TOK_AND_ASSIGN, TOK_AND_NOT, TOK_AND_NOT_ASSIGN, TOK_ARROW,
    TOK_ASSIGN, TOK_BREAK, TOK_CASE, TOK_CHAN, TOK_COLON, TOK_COMMA, TOK_CONST, TOK_CONTINUE,
    TOK_DEC, TOK_DEFAULT, TOK_DEFER, TOK_DEFINE, TOK_ELLIPSIS, TOK_ELSE, TOK_EQL, TOK_FALLTHROUGH,
    TOK_FOR, TOK_FUNC, TOK_GEQ, TOK_GO, TOK_GOTO, TOK_GTR, TOK_IF, TOK_IMPORT, TOK_INC,
    TOK_INTERFACE, TOK_LAND, TOK_LBRACE, TOK_LBRACK, TOK_LEQ, TOK_LOR, TOK_LPAREN, TOK_LSS,
    TOK_MAP, TOK_MUL, TOK_MUL_ASSIGN, TOK_NEQ, TOK_NOT, TOK_OR, TOK_OR_ASSIGN, TOK_PACKAGE,
    TOK_PERIOD, TOK_QUO, TOK_QUO_ASSIGN, TOK_RANGE, TOK_RBRACE, TOK_RBRACK, TOK_REM,
    TOK_REM_ASSIGN, TOK_RETURN, TOK_RPAREN, TOK_SELECT, TOK_SEMICOLON, TOK_SHL, TOK_SHL_ASSIGN,
    TOK_SHR, TOK_SHR_ASSIGN, TOK_STRUCT, TOK_SUB, TOK_SUB_ASSIGN, TOK_SWITCH, TOK_TILDE, TOK_TYPE,
    TOK_VAR, TOK_XOR, TOK_XOR_ASSIGN,
};
use super::types::{CommaState, Misreading, Unrecognized, Unspelled};
use crate::domain::grammar::types::{GrammarForm, Role};
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::NameText;
use tree_sitter::Node as Library;
/// A named kind of the library's tree.
pub(super) struct KindSchema<'a>(pub &'a str);

/// The name of a field of the library's grammar.
pub(super) struct FieldSchema<'a>(pub &'a str);

/// Maps named grammar kinds that correspond directly to a `go/ast` `Node` over the same bytes.
fn direct_node(kind: NameText<'_>) -> Option<Node> {
    Some(match <&str>::from(kind) {
        KIND_IMPORT_SPEC => Node::ImportSpec,
        KIND_CONST_SPEC | KIND_VAR_SPEC => Node::ValueSpec,
        KIND_TYPE_SPEC | KIND_TYPE_ALIAS => Node::TypeSpec,
        KIND_PARENTHESIZED_TYPE | KIND_PARENTHESIZED_EXPRESSION => Node::ParenExpr,
        KIND_POINTER_TYPE => Node::StarExpr,
        KIND_ARRAY_TYPE | KIND_SLICE_TYPE => Node::ArrayType,
        KIND_MAP_TYPE => Node::MapType,
        KIND_CHANNEL_TYPE => Node::ChanType,
        KIND_NEGATED_TYPE => Node::UnaryExpr,
        KIND_QUALIFIED_TYPE | KIND_SELECTOR_EXPRESSION => Node::SelectorExpr,
        KIND_TYPE_PARAMETER_LIST | KIND_FIELD_DECLARATION_LIST => Node::FieldList,
        KIND_PARAMETER_DECLARATION | KIND_TYPE_PARAMETER_DECLARATION => Node::Field,
        KIND_BLOCK => Node::BlockStmt,
        KIND_EXPRESSION_STATEMENT => Node::ExprStmt,
        KIND_SEND_STATEMENT => Node::SendStmt,
        KIND_INC_STATEMENT | KIND_DEC_STATEMENT => Node::IncDecStmt,
        KIND_ASSIGNMENT_STATEMENT | KIND_SHORT_VAR_DECLARATION => Node::AssignStmt,
        KIND_RETURN_STATEMENT => Node::ReturnStmt,
        KIND_GO_STATEMENT => Node::GoStmt,
        KIND_DEFER_STATEMENT => Node::DeferStmt,
        KIND_IF_STATEMENT => Node::IfStmt,
        KIND_EMPTY_STATEMENT => Node::EmptyStmt,
        KIND_EXPRESSION_CASE | KIND_DEFAULT_CASE | KIND_TYPE_CASE => Node::CaseClause,
        KIND_COMMUNICATION_CASE => Node::CommClause,
        KIND_BINARY_EXPRESSION => Node::BinaryExpr,
        KIND_INDEX_EXPRESSION => Node::IndexExpr,
        KIND_SLICE_EXPRESSION => Node::SliceExpr,
        KIND_TYPE_ASSERTION_EXPRESSION => Node::TypeAssertExpr,
        KIND_COMPOSITE_LITERAL => Node::CompositeLit,
        KIND_KEYED_ELEMENT => Node::KeyValueExpr,
        KIND_STRUCT_TYPE => Node::StructType,
        _other => return None,
    })
}

impl<'a> TryFrom<KindSchema<'a>> for GrammarForm {
    type Error = Unrecognized<'a>;

    /// What the named kind of the library is in Go; a kind the adapter does not know is refused, named.
    fn try_from(schema: KindSchema<'a>) -> Result<Self, Self::Error> {
        if let Some(node) = direct_node(NameText::from(schema.0)) {
            return Ok(Self::Node(node));
        }
        Ok(match schema.0 {
            KIND_SOURCE_FILE => Self::Source,
            KIND_ERROR => Self::Broken,
            KIND_COMMENT => Self::Comment,
            KIND_TYPE_IDENTIFIER => Self::TypeName,
            KIND_IDENTIFIER
            | KIND_FIELD_IDENTIFIER
            | KIND_PACKAGE_IDENTIFIER
            | KIND_LABEL_NAME
            | KIND_BLANK_IDENTIFIER
            | KIND_NIL
            | KIND_TRUE
            | KIND_FALSE
            | KIND_IOTA => Self::Name,
            KIND_DOT => Self::Dot,
            KIND_INT_LITERAL => Self::Literal(Token::Int),
            KIND_FLOAT_LITERAL => Self::Literal(Token::Float),
            KIND_IMAGINARY_LITERAL => Self::Literal(Token::Imag),
            KIND_RUNE_LITERAL => Self::Literal(Token::Char),
            KIND_RAW_STRING_LITERAL | KIND_INTERPRETED_STRING_LITERAL => Self::Text,
            KIND_ESCAPE_SEQUENCE | KIND_INTERPRETED_STRING_CONTENT | KIND_RAW_STRING_CONTENT => {
                Self::Inside
            }
            KIND_STATEMENT_LIST => Self::StatementList,
            KIND_RANGE_CLAUSE => Self::RangeClause,
            KIND_EXPRESSION_LIST
            | KIND_IMPORT_SPEC_LIST
            | KIND_VAR_SPEC_LIST
            | KIND_ARGUMENT_LIST
            | KIND_VARIADIC_ARGUMENT
            | KIND_LITERAL_ELEMENT
            | KIND_FOR_CLAUSE
            | KIND_PACKAGE_CLAUSE
            | KIND_TYPE_ARGUMENTS
            | KIND_FIELD_NAME_LIST => Self::Transparent,
            KIND_PARAMETER_LIST => Self::Parameters,
            KIND_FUNCTION_DECLARATION => Self::Function,
            KIND_METHOD_DECLARATION => Self::Method,
            KIND_FUNC_LITERAL => Self::Closure,
            KIND_FUNCTION_TYPE => Self::Signature,
            KIND_METHOD_ELEM => Self::MethodElement,
            KIND_TYPE_ELEM | KIND_TYPE_CONSTRAINT => Self::Union,
            KIND_GENERIC_TYPE => Self::GenericType,
            KIND_TYPE_INSTANTIATION_EXPRESSION => Self::Instantiation,
            KIND_CALL_EXPRESSION => Self::Call,
            KIND_TYPE_CONVERSION_EXPRESSION => Self::Conversion,
            KIND_UNARY_EXPRESSION => Self::Unary,
            KIND_INTERFACE_TYPE => Self::Interface,
            KIND_FIELD_DECLARATION => Self::FieldDeclaration,
            KIND_VARIADIC_PARAMETER_DECLARATION => Self::Variadic,
            KIND_IMPLICIT_LENGTH_ARRAY_TYPE => Self::ImplicitArray,
            KIND_CONST_DECLARATION | KIND_VAR_DECLARATION | KIND_TYPE_DECLARATION => {
                Self::Declaration
            }
            KIND_IMPORT_DECLARATION => Self::Import,
            KIND_EXPRESSION_SWITCH_STATEMENT => Self::Switch,
            KIND_TYPE_SWITCH_STATEMENT => Self::TypeSwitch,
            KIND_SELECT_STATEMENT => Self::Select,
            KIND_FOR_STATEMENT => Self::Loop,
            KIND_RECEIVE_STATEMENT => Self::Receive,
            KIND_LITERAL_VALUE => Self::Elements,
            KIND_BREAK_STATEMENT => Self::Branch(Token::Break),
            KIND_CONTINUE_STATEMENT => Self::Branch(Token::Continue),
            KIND_GOTO_STATEMENT => Self::Branch(Token::Goto),
            KIND_FALLTHROUGH_STATEMENT => Self::Branch(Token::Fallthrough),
            KIND_LABELED_STATEMENT => Self::Labeled,
            unseen => return Err(Unrecognized(unseen)),
        })
    }
}

impl From<FieldSchema<'_>> for Option<Role> {
    /// The part the library's field of that name is; none for a field the language reads nothing from.
    fn from(schema: FieldSchema<'_>) -> Self {
        match schema.0 {
            FIELD_NAME => Some(Role::Name),
            FIELD_TYPE => Some(Role::Type),
            FIELD_RESULT => Some(Role::Result),
            FIELD_PARAMETERS => Some(Role::Parameters),
            FIELD_TYPE_ARGUMENTS => Some(Role::TypeArguments),
            FIELD_VALUE => Some(Role::Value),
            FIELD_ALIAS => Some(Role::Alias),
            FIELD_LEFT => Some(Role::Left),
            _other => None,
        }
    }
}

/// The form of the anonymous node the library names `text`: the token that spells it, or a spelling the language has no token for.
pub(super) fn spelling(text: NameText<'_>) -> GrammarForm {
    Token::try_from(<&str>::from(text)).map_or(GrammarForm::Unspelled, GrammarForm::Spelled)
}

/// The form of a node of the library: what a named kind is in Go, or what an anonymous one spells.
pub(super) fn form_of(node: &Library<'_>) -> GrammarForm {
    if node.is_named() {
        match GrammarForm::try_from(KindSchema(node.kind())) {
            Ok(kind) => kind,
            Err(_) => GrammarForm::Unknown,
        }
    } else {
        spelling(NameText::from(node.kind()))
    }
}

/// The part the node plays in its parent, by the name of the field the parent holds it in.
pub(super) fn role_of(field: Option<NameText<'_>>) -> Option<Role> {
    let name = field?;
    Option::<Role>::from(FieldSchema(<&str>::from(name)))
}

impl<'a> TryFrom<&'a str> for Token {
    type Error = Unspelled<'a>;

    /// The token the library writes `spelling` for: an operator, a delimiter or a keyword. The library names its anonymous nodes by
    /// their text, which is open, so a spelling the language has no token for is refused, named.
    fn try_from(spelling: &'a str) -> Result<Self, Self::Error> {
        Ok(match spelling {
            TOK_ADD => Token::Add,
            TOK_SUB => Token::Sub,
            TOK_MUL => Token::Mul,
            TOK_QUO => Token::Quo,
            TOK_REM => Token::Rem,
            TOK_AND => Token::And,
            TOK_OR => Token::Or,
            TOK_XOR => Token::Xor,
            TOK_SHL => Token::Shl,
            TOK_SHR => Token::Shr,
            TOK_AND_NOT => Token::AndNot,
            TOK_ADD_ASSIGN => Token::AddAssign,
            TOK_SUB_ASSIGN => Token::SubAssign,
            TOK_MUL_ASSIGN => Token::MulAssign,
            TOK_QUO_ASSIGN => Token::QuoAssign,
            TOK_REM_ASSIGN => Token::RemAssign,
            TOK_AND_ASSIGN => Token::AndAssign,
            TOK_OR_ASSIGN => Token::OrAssign,
            TOK_XOR_ASSIGN => Token::XorAssign,
            TOK_SHL_ASSIGN => Token::ShlAssign,
            TOK_SHR_ASSIGN => Token::ShrAssign,
            TOK_AND_NOT_ASSIGN => Token::AndNotAssign,
            TOK_LAND => Token::Land,
            TOK_LOR => Token::Lor,
            TOK_ARROW => Token::Arrow,
            TOK_INC => Token::Inc,
            TOK_DEC => Token::Dec,
            TOK_EQL => Token::Eql,
            TOK_LSS => Token::Lss,
            TOK_GTR => Token::Gtr,
            TOK_ASSIGN => Token::Assign,
            TOK_NOT => Token::Not,
            TOK_NEQ => Token::Neq,
            TOK_LEQ => Token::Leq,
            TOK_GEQ => Token::Geq,
            TOK_DEFINE => Token::Define,
            TOK_ELLIPSIS => Token::Ellipsis,
            TOK_LPAREN => Token::Lparen,
            TOK_LBRACK => Token::Lbrack,
            TOK_LBRACE => Token::Lbrace,
            TOK_COMMA => Token::Comma,
            TOK_PERIOD => Token::Period,
            TOK_RPAREN => Token::Rparen,
            TOK_RBRACK => Token::Rbrack,
            TOK_RBRACE => Token::Rbrace,
            TOK_SEMICOLON => Token::Semicolon,
            TOK_COLON => Token::Colon,
            TOK_TILDE => Token::Tilde,
            TOK_BREAK => Token::Break,
            TOK_CASE => Token::Case,
            TOK_CHAN => Token::Chan,
            TOK_CONST => Token::Const,
            TOK_CONTINUE => Token::Continue,
            TOK_DEFAULT => Token::Default,
            TOK_DEFER => Token::Defer,
            TOK_ELSE => Token::Else,
            TOK_FALLTHROUGH => Token::Fallthrough,
            TOK_FOR => Token::For,
            TOK_FUNC => Token::Func,
            TOK_GO => Token::Go,
            TOK_GOTO => Token::Goto,
            TOK_IF => Token::If,
            TOK_IMPORT => Token::Import,
            TOK_INTERFACE => Token::Interface,
            TOK_MAP => Token::Map,
            TOK_PACKAGE => Token::Package,
            TOK_RANGE => Token::Range,
            TOK_RETURN => Token::Return,
            TOK_SELECT => Token::Select,
            TOK_STRUCT => Token::Struct,
            TOK_SWITCH => Token::Switch,
            TOK_TYPE => Token::Type,
            TOK_VAR => Token::Var,
            refused => return Err(Unspelled(refused)),
        })
    }
}

/// The last child of `node`: the delimiter that closes a list.
pub(super) fn closing<'tree>(node: &Library<'tree>) -> Option<Library<'tree>> {
    let Ok(last) = u32::try_from(node.child_count().checked_sub(1)?) else {
        return None;
    };
    node.child(last)
}

/// Whether the list `node` ends with a line break after its last element and no comma there: Go makes the line break a `;`, and
/// refuses a list that has one where it wants a comma.
fn lacks_comma(node: &Library<'_>) -> CommaState {
    let Some(closing) = closing(node) else {
        return CommaState::Present;
    };
    let mut last = closing.prev_sibling();
    while last.is_some_and(|each| each.kind() == KIND_COMMENT) {
        last = last.and_then(|each| each.prev_sibling());
    }
    if last.is_some_and(|last| {
        last.is_named() && closing.start_position().row > last.end_position().row
    }) {
        CommaState::Missing
    } else {
        CommaState::Present
    }
}

/// What the library reads at `node` that Go does not allow, and the library does not call an error.
pub(super) fn misreading(node: &Library<'_>) -> Misreading {
    let outside = node.is_named()
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == KIND_SOURCE_FILE)
        && !matches!(
            node.kind(),
            KIND_PACKAGE_CLAUSE
                | KIND_IMPORT_DECLARATION
                | KIND_CONST_DECLARATION
                | KIND_VAR_DECLARATION
                | KIND_TYPE_DECLARATION
                | KIND_FUNCTION_DECLARATION
                | KIND_METHOD_DECLARATION
                | KIND_EMPTY_STATEMENT
                | KIND_COMMENT
                | KIND_ERROR
        );
    if outside {
        Misreading::Statement
    } else if matches!(
        node.kind(),
        KIND_LITERAL_VALUE | KIND_ARGUMENT_LIST | KIND_PARAMETER_LIST
    ) && lacks_comma(node) == CommaState::Missing
    {
        Misreading::Comma
    } else {
        Misreading::Fits
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
