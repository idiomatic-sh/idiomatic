//! Exhaustive `tree-sitter-go 0.25.0` symbol/field schemas, lookup tables, and parse-error extraction.

use super::constants::{FIELD_OPERATOR, KIND_COMMENT};
use super::types::{GoGrammarTables, MappedNode, MappedToken, MappedTsField, TsKindId};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use core::num::NonZeroU16;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use strum::EnumCount as _;
use tree_sitter::{Language, Node as TsNode};

/// Named concrete grammar symbol exported by `tree-sitter-go`.
pub(super) struct KindSchema<'a>(pub &'a str);

/// Anonymous token or comment spelling exported by `tree-sitter-go`.
pub(super) struct TokenSchema<'a>(pub &'a str);

/// Named grammar field exported by `tree-sitter-go`.
pub(super) struct FieldSchema<'a>(pub &'a str);

/// Obtain the pinned `tree_sitter::Language` for Go.
pub(super) fn go_language() -> Language {
    Language::from(tree_sitter_go::LANGUAGE)
}

/// Map first half of `tree-sitter-go` named kinds (`argument_list`..`method_elem`).
fn map_node_first_half(name: &str) -> MappedNode {
    match name {
        "argument_list" => MappedNode::Known(Node::ArgumentList),
        "array_type" => MappedNode::Known(Node::ArrayType),
        "assignment_statement" => MappedNode::Known(Node::AssignmentStatement),
        "binary_expression" => MappedNode::Known(Node::BinaryExpression),
        "blank_identifier" => MappedNode::Known(Node::BlankIdentifier),
        "block" => MappedNode::Known(Node::Block),
        "break_statement" => MappedNode::Known(Node::BreakStatement),
        "call_expression" => MappedNode::Known(Node::CallExpression),
        "channel_type" => MappedNode::Known(Node::ChannelType),
        "communication_case" => MappedNode::Known(Node::CommunicationCase),
        "composite_literal" => MappedNode::Known(Node::CompositeLiteral),
        "const_declaration" => MappedNode::Known(Node::ConstDeclaration),
        "const_spec" => MappedNode::Known(Node::ConstSpec),
        "continue_statement" => MappedNode::Known(Node::ContinueStatement),
        "dec_statement" => MappedNode::Known(Node::DecStatement),
        "default_case" => MappedNode::Known(Node::DefaultCase),
        "defer_statement" => MappedNode::Known(Node::DeferStatement),
        "dot" => MappedNode::Known(Node::Dot),
        "empty_statement" => MappedNode::Known(Node::EmptyStatement),
        "escape_sequence" => MappedNode::Known(Node::EscapeSequence),
        "expression_case" => MappedNode::Known(Node::ExpressionCase),
        "expression_list" => MappedNode::Known(Node::ExpressionList),
        "expression_statement" => MappedNode::Known(Node::ExpressionStatement),
        "expression_switch_statement" => MappedNode::Known(Node::ExpressionSwitchStatement),
        "fallthrough_statement" => MappedNode::Known(Node::FallthroughStatement),
        "false" => MappedNode::Known(Node::False),
        "field_declaration" => MappedNode::Known(Node::FieldDeclaration),
        "field_declaration_list" => MappedNode::Known(Node::FieldDeclarationList),
        "field_identifier" => MappedNode::Known(Node::FieldIdentifier),
        "float_literal" => MappedNode::Known(Node::FloatLiteral),
        "for_clause" => MappedNode::Known(Node::ForClause),
        "for_statement" => MappedNode::Known(Node::ForStatement),
        "func_literal" => MappedNode::Known(Node::FuncLiteral),
        "function_declaration" => MappedNode::Known(Node::FunctionDeclaration),
        "function_type" => MappedNode::Known(Node::FunctionType),
        "generic_type" => MappedNode::Known(Node::GenericType),
        "go_statement" => MappedNode::Known(Node::GoStatement),
        "goto_statement" => MappedNode::Known(Node::GotoStatement),
        "identifier" => MappedNode::Known(Node::Identifier),
        "if_statement" => MappedNode::Known(Node::IfStatement),
        "imaginary_literal" => MappedNode::Known(Node::ImaginaryLiteral),
        "implicit_length_array_type" => MappedNode::Known(Node::ImplicitLengthArrayType),
        "import_declaration" => MappedNode::Known(Node::ImportDeclaration),
        "import_spec" => MappedNode::Known(Node::ImportSpec),
        "import_spec_list" => MappedNode::Known(Node::ImportSpecList),
        "inc_statement" => MappedNode::Known(Node::IncStatement),
        "index_expression" => MappedNode::Known(Node::IndexExpression),
        "int_literal" => MappedNode::Known(Node::IntLiteral),
        "interface_type" => MappedNode::Known(Node::InterfaceType),
        "interpreted_string_literal" => MappedNode::Known(Node::InterpretedStringLiteral),
        "interpreted_string_literal_content" => {
            MappedNode::Known(Node::InterpretedStringLiteralContent)
        }
        "iota" => MappedNode::Known(Node::Iota),
        "keyed_element" => MappedNode::Known(Node::KeyedElement),
        "label_name" => MappedNode::Known(Node::LabelName),
        "labeled_statement" => MappedNode::Known(Node::LabeledStatement),
        "literal_element" => MappedNode::Known(Node::LiteralElement),
        "literal_value" => MappedNode::Known(Node::LiteralValue),
        "map_type" => MappedNode::Known(Node::MapType),
        "method_declaration" => MappedNode::Known(Node::MethodDeclaration),
        "method_elem" => MappedNode::Known(Node::MethodElem),
        unmapped => {
            debug_assert!(
                unmapped.len() < usize::MAX,
                "unmapped symbol name fits memory"
            );
            MappedNode::NotNode
        }
    }
}

impl From<KindSchema<'_>> for MappedNode {
    fn from(KindSchema(name): KindSchema<'_>) -> Self {
        if let Self::Known(node) = map_node_first_half(name) {
            return Self::Known(node);
        }
        match name {
            "negated_type" => Self::Known(Node::NegatedType),
            "nil" => Self::Known(Node::Nil),
            "package_clause" => Self::Known(Node::PackageClause),
            "package_identifier" => Self::Known(Node::PackageIdentifier),
            "parameter_declaration" => Self::Known(Node::ParameterDeclaration),
            "parameter_list" => Self::Known(Node::ParameterList),
            "parenthesized_expression" => Self::Known(Node::ParenthesizedExpression),
            "parenthesized_type" => Self::Known(Node::ParenthesizedType),
            "pointer_type" => Self::Known(Node::PointerType),
            "qualified_type" => Self::Known(Node::QualifiedType),
            "range_clause" => Self::Known(Node::RangeClause),
            "raw_string_literal" => Self::Known(Node::RawStringLiteral),
            "raw_string_literal_content" => Self::Known(Node::RawStringLiteralContent),
            "receive_statement" => Self::Known(Node::ReceiveStatement),
            "return_statement" => Self::Known(Node::ReturnStatement),
            "rune_literal" => Self::Known(Node::RuneLiteral),
            "select_statement" => Self::Known(Node::SelectStatement),
            "selector_expression" => Self::Known(Node::SelectorExpression),
            "send_statement" => Self::Known(Node::SendStatement),
            "short_var_declaration" => Self::Known(Node::ShortVarDeclaration),
            "slice_expression" => Self::Known(Node::SliceExpression),
            "slice_type" => Self::Known(Node::SliceType),
            "source_file" => Self::Known(Node::SourceFile),
            "statement_list" => Self::Known(Node::StatementList),
            "struct_type" => Self::Known(Node::StructType),
            "true" => Self::Known(Node::True),
            "type_alias" => Self::Known(Node::TypeAlias),
            "type_arguments" => Self::Known(Node::TypeArguments),
            "type_assertion_expression" => Self::Known(Node::TypeAssertionExpression),
            "type_case" => Self::Known(Node::TypeCase),
            "type_constraint" => Self::Known(Node::TypeConstraint),
            "type_conversion_expression" => Self::Known(Node::TypeConversionExpression),
            "type_declaration" => Self::Known(Node::TypeDeclaration),
            "type_elem" => Self::Known(Node::TypeElem),
            "type_identifier" => Self::Known(Node::TypeIdentifier),
            "type_instantiation_expression" => Self::Known(Node::TypeInstantiationExpression),
            "type_parameter_declaration" => Self::Known(Node::TypeParameterDeclaration),
            "type_parameter_list" => Self::Known(Node::TypeParameterList),
            "type_spec" => Self::Known(Node::TypeSpec),
            "type_switch_statement" => Self::Known(Node::TypeSwitchStatement),
            "unary_expression" => Self::Known(Node::UnaryExpression),
            "var_declaration" => Self::Known(Node::VarDeclaration),
            "var_spec" => Self::Known(Node::VarSpec),
            "var_spec_list" => Self::Known(Node::VarSpecList),
            "variadic_argument" => Self::Known(Node::VariadicArgument),
            "variadic_parameter_declaration" => Self::Known(Node::VariadicParameterDeclaration),
            unmapped => {
                debug_assert!(
                    unmapped.len() < usize::MAX,
                    "unmapped symbol name fits memory"
                );
                Self::NotNode
            }
        }
    }
}

impl From<TokenSchema<'_>> for MappedToken {
    fn from(TokenSchema(spelling): TokenSchema<'_>) -> Self {
        match spelling {
            KIND_COMMENT => Self::Known(Token::Comment),
            "+" => Self::Known(Token::Add),
            "-" => Self::Known(Token::Sub),
            "*" => Self::Known(Token::Mul),
            "/" => Self::Known(Token::Quo),
            "%" => Self::Known(Token::Rem),
            "&" => Self::Known(Token::And),
            "|" => Self::Known(Token::Or),
            "^" => Self::Known(Token::Xor),
            "<<" => Self::Known(Token::Shl),
            ">>" => Self::Known(Token::Shr),
            "&^" => Self::Known(Token::AndNot),
            "+=" => Self::Known(Token::AddAssign),
            "-=" => Self::Known(Token::SubAssign),
            "*=" => Self::Known(Token::MulAssign),
            "/=" => Self::Known(Token::QuoAssign),
            "%=" => Self::Known(Token::RemAssign),
            "&=" => Self::Known(Token::AndAssign),
            "|=" => Self::Known(Token::OrAssign),
            "^=" => Self::Known(Token::XorAssign),
            "<<=" => Self::Known(Token::ShlAssign),
            ">>=" => Self::Known(Token::ShrAssign),
            "&^=" => Self::Known(Token::AndNotAssign),
            "&&" => Self::Known(Token::Land),
            "||" => Self::Known(Token::Lor),
            "<-" => Self::Known(Token::Arrow),
            "++" => Self::Known(Token::Inc),
            "--" => Self::Known(Token::Dec),
            "==" => Self::Known(Token::Eql),
            "<" => Self::Known(Token::Lss),
            ">" => Self::Known(Token::Gtr),
            "=" => Self::Known(Token::Assign),
            "!" => Self::Known(Token::Not),
            "!=" => Self::Known(Token::Neq),
            "<=" => Self::Known(Token::Leq),
            ">=" => Self::Known(Token::Geq),
            ":=" => Self::Known(Token::Define),
            "..." => Self::Known(Token::Ellipsis),
            "(" => Self::Known(Token::Lparen),
            "[" => Self::Known(Token::Lbrack),
            "{" => Self::Known(Token::Lbrace),
            "," => Self::Known(Token::Comma),
            "." => Self::Known(Token::Period),
            ")" => Self::Known(Token::Rparen),
            "]" => Self::Known(Token::Rbrack),
            "}" => Self::Known(Token::Rbrace),
            ";" => Self::Known(Token::Semicolon),
            ":" => Self::Known(Token::Colon),
            "~" => Self::Known(Token::Tilde),
            "\"" => Self::Known(Token::DoubleQuote),
            "`" => Self::Known(Token::Backtick),
            "break" => Self::Known(Token::Break),
            "case" => Self::Known(Token::Case),
            "chan" => Self::Known(Token::Chan),
            "const" => Self::Known(Token::Const),
            "continue" => Self::Known(Token::Continue),
            "default" => Self::Known(Token::Default),
            "defer" => Self::Known(Token::Defer),
            "else" => Self::Known(Token::Else),
            "fallthrough" => Self::Known(Token::Fallthrough),
            "for" => Self::Known(Token::For),
            "func" => Self::Known(Token::Func),
            "go" => Self::Known(Token::Go),
            "goto" => Self::Known(Token::Goto),
            "if" => Self::Known(Token::If),
            "import" => Self::Known(Token::Import),
            "interface" => Self::Known(Token::Interface),
            "map" => Self::Known(Token::Map),
            "package" => Self::Known(Token::Package),
            "range" => Self::Known(Token::Range),
            "return" => Self::Known(Token::Return),
            "select" => Self::Known(Token::Select),
            "struct" => Self::Known(Token::Struct),
            "switch" => Self::Known(Token::Switch),
            "type" => Self::Known(Token::Type),
            "var" => Self::Known(Token::Var),
            unmapped => {
                debug_assert!(
                    unmapped.len() < usize::MAX,
                    "unmapped token spelling fits memory"
                );
                Self::NotToken
            }
        }
    }
}

impl From<FieldSchema<'_>> for Role {
    fn from(FieldSchema(name): FieldSchema<'_>) -> Self {
        match name {
            "alias" => Self::Alias,
            "alternative" => Self::Alternative,
            "arguments" => Self::Arguments,
            "body" => Self::Body,
            "capacity" => Self::Capacity,
            "channel" => Self::Channel,
            "communication" => Self::Communication,
            "condition" => Self::Condition,
            "consequence" => Self::Consequence,
            "element" => Self::Element,
            "end" => Self::End,
            "field" => Self::Field,
            "function" => Self::Function,
            "index" => Self::Index,
            "initializer" => Self::Initializer,
            "key" => Self::Key,
            "label" => Self::Label,
            "left" => Self::Left,
            "length" => Self::Length,
            "name" => Self::Name,
            "operand" => Self::Operand,
            "operator" => Self::Operator,
            "package" => Self::Package,
            "parameters" => Self::Parameters,
            "path" => Self::Path,
            "receiver" => Self::Receiver,
            "result" => Self::Result,
            "right" => Self::Right,
            "start" => Self::Start,
            "tag" => Self::Tag,
            "type" => Self::Type,
            "type_arguments" => Self::TypeArguments,
            "type_parameters" => Self::TypeParameters,
            "update" => Self::Update,
            "value" => Self::Value,
            unmapped => {
                debug_assert!(
                    unmapped.len() < usize::MAX,
                    "unmapped field name fits memory"
                );
                Self::None
            }
        }
    }
}

/// Whether `node` is guaranteed to have zero direct named child productions in `tree-sitter-go`.
pub(super) const fn is_leaf_node(node: Node) -> Flag {
    if matches!(
        node,
        Node::BlankIdentifier
            | Node::Dot
            | Node::EmptyStatement
            | Node::EscapeSequence
            | Node::FallthroughStatement
            | Node::False
            | Node::FieldIdentifier
            | Node::FloatLiteral
            | Node::Identifier
            | Node::ImaginaryLiteral
            | Node::IntLiteral
            | Node::InterpretedStringLiteralContent
            | Node::Iota
            | Node::LabelName
            | Node::Nil
            | Node::PackageIdentifier
            | Node::RawStringLiteralContent
            | Node::RuneLiteral
            | Node::True
            | Node::TypeIdentifier
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Build the O(1) lookup tables once at provider construction from `tree_sitter_go::LANGUAGE`.
pub(super) fn build_tables() -> GoGrammarTables {
    let lang = go_language();
    let kind_count = lang.node_kind_count();
    let mut node_by_id = vec![MappedNode::NotNode; kind_count];
    let mut token_by_id = vec![MappedToken::NotToken; kind_count];
    let mut leaf_by_id = vec![Flag::Lowered; kind_count];
    let mut comment_kind_id = TsKindId(u16::MAX);

    for raw_id in 0..kind_count {
        let Ok(kind_id) = u16::try_from(raw_id) else {
            break;
        };
        let Some(name) = lang.node_kind_for_id(kind_id) else {
            continue;
        };
        if lang.node_kind_is_named(kind_id) {
            if name == KIND_COMMENT {
                comment_kind_id = TsKindId(kind_id);
                if let Some(slot) = token_by_id.get_mut(raw_id) {
                    *slot = MappedToken::Known(Token::Comment);
                }
            } else if let MappedNode::Known(node) = MappedNode::from(KindSchema(name)) {
                if let Some(slot) = node_by_id.get_mut(raw_id) {
                    *slot = MappedNode::Known(node);
                }
                if let Some(slot) = leaf_by_id.get_mut(raw_id) {
                    *slot = is_leaf_node(node);
                }
            } else {
                // Supertype or unnamed hidden grammar rule; not emitted as a concrete node.
            }
        } else if let MappedToken::Known(tok) = MappedToken::from(TokenSchema(name))
            && let Some(slot) = token_by_id.get_mut(raw_id)
        {
            *slot = MappedToken::Known(tok);
        } else {
            // Unmapped anonymous sentinel such as NUL.
        }
    }

    let field_count = lang.field_count();
    let mut field_by_ts_id = vec![FieldCode::NO_FIELD; field_count + 1];
    let mut ts_field_by_code = vec![MappedTsField::Absent; Role::COUNT];
    for raw_id in 1..=field_count {
        let Ok(ts_id) = u16::try_from(raw_id) else {
            break;
        };
        let Some(name) = lang.field_name_for_id(ts_id) else {
            continue;
        };
        let mapped = Role::from(FieldSchema(name));
        let code = FieldCode::from(mapped);
        if let Some(slot) = field_by_ts_id.get_mut(raw_id) {
            *slot = code;
        }
        if let Some(nz) = NonZeroU16::new(ts_id)
            && let Some(slot) = ts_field_by_code.get_mut(usize::from(code.0))
        {
            *slot = MappedTsField::Present(nz);
        }
    }

    let operator_field_id = lang
        .field_id_for_name(FIELD_OPERATOR)
        .map_or(MappedTsField::Absent, MappedTsField::Present);

    GoGrammarTables {
        node_by_id: node_by_id.into_boxed_slice(),
        token_by_id: token_by_id.into_boxed_slice(),
        leaf_by_id: leaf_by_id.into_boxed_slice(),
        field_by_ts_id: field_by_ts_id.into_boxed_slice(),
        ts_field_by_code: ts_field_by_code.into_boxed_slice(),
        comment_kind_id,
        operator_field_id,
    }
}

/// Convert a `tree_sitter::Node` byte range into a `ByteSpan` shifted by optional BOM length.
#[inline]
pub(super) fn node_span(node: TsNode<'_>, bom: Offset) -> ByteSpan {
    let shift = u32::from(bom);
    let start = u32::try_from(node.start_byte())
        .unwrap_or(u32::MAX)
        .saturating_add(shift);
    let end = u32::try_from(node.end_byte())
        .unwrap_or(u32::MAX)
        .saturating_add(shift);
    ByteSpan {
        start: Offset::from(start),
        end: Offset::from(end),
    }
}

/// Collect syntax error and missing-token spans when `root.has_error()` is raised.
pub(super) fn collect_parse_errors(root: TsNode<'_>, bom: Offset, out: &mut Vec<ByteSpan>) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            out.push(node_span(node, bom));
            continue;
        }
        if !node.has_error() {
            continue;
        }
        let mut cursor = node.walk();
        let children: Vec<TsNode<'_>> = node.children(&mut cursor).collect();
        for child in children.into_iter().rev() {
            if child.has_error() || child.is_error() || child.is_missing() {
                stack.push(child);
            }
        }
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
