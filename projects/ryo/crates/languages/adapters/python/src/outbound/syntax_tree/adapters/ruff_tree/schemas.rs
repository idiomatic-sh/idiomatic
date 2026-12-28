//! Wire-shape conversions between `ruff_python_parser` / `ruff_python_ast` and Ryo's Python vocabulary.

use super::constants::{PYPROJECT_NAME, PYPROJECT_SUFFIX, STUB_EXTENSION, UNREADABLE_BYTE};
use super::types::{ManifestDiagnostic, ManifestFileKind, SourceText, StringContext};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::settings::{PythonTargetVersion, Settings};
use pyproject_toml::PyProjectToml;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_ast::{
    AnyNodeRef, BoolOp, CmpOp, NodeKind as RuffNode, Operator, PySourceType, PythonVersion, UnaryOp,
};
use ruff_python_parser::ParseOptions;
use ruff_text_size::Ranged as _;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, OperatorTag};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, NameText, Offset};
use serde::Deserialize as _;
use std::borrow::Cow;
use toml::de::{DeTable, Deserializer, Error as DeError};
use unicode_normalization::UnicodeNormalization as _;

/// Wire shape pairing a native Ruff node kind with the active interpolation context.
#[derive(Clone, Copy, Debug)]
pub(super) struct RuffNodeSchema {
    /// Native Ruff AST node kind.
    pub(super) kind: RuffNode,
    /// Active f-string / t-string interpolation context.
    pub(super) strings: StringContext,
}

impl From<RuffNodeSchema> for Kind {
    fn from(schema: RuffNodeSchema) -> Self {
        map_ruff_node(schema.kind, schema.strings)
    }
}

/// Wire shape wrapping a native Ruff lexical `TokenKind`.
#[derive(Clone, Copy, Debug)]
pub(super) struct RuffTokenSchema(pub(super) TokenKind);

impl From<RuffTokenSchema> for Kind {
    fn from(schema: RuffTokenSchema) -> Self {
        token_kind(schema.0)
    }
}

/// Wire shape pairing a file path and target Python settings for `ParseOptions` conversion.
#[derive(Clone, Copy, Debug)]
pub(super) struct ParseInputSchema<'a> {
    /// Logical source file name.
    pub(super) file: NameText<'a>,
    /// Target Python version settings.
    pub(super) settings: Settings,
}

impl From<ParseInputSchema<'_>> for ParseOptions {
    fn from(schema: ParseInputSchema<'_>) -> Self {
        parse_options(schema.file, schema.settings)
    }
}

/// Normalize a Python identifier to NFKC per PEP 3131, borrowing ASCII directly.
pub(super) fn nfkc_ident(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.nfkc().collect())
    }
}

/// Map provider target-version settings onto Ruff's `PythonVersion`.
pub(super) const fn python_version(settings: Settings) -> PythonVersion {
    match settings.target_version() {
        PythonTargetVersion::Py37 => PythonVersion::PY37,
        PythonTargetVersion::Py38 => PythonVersion::PY38,
        PythonTargetVersion::Py39 => PythonVersion::PY39,
        PythonTargetVersion::Py310 => PythonVersion::PY310,
        PythonTargetVersion::Py311 => PythonVersion::PY311,
        PythonTargetVersion::Py312 => PythonVersion::PY312,
        PythonTargetVersion::Py313 => PythonVersion::PY313,
        PythonTargetVersion::Py314 => PythonVersion::PY314,
        PythonTargetVersion::Py315 => PythonVersion::PY315,
        PythonTargetVersion::Latest => PythonVersion::latest(),
    }
}

/// Map Python file name and provider settings onto Ruff `ParseOptions`.
pub(super) fn parse_options(file: NameText<'_>, settings: Settings) -> ParseOptions {
    let source_type = if file.0.as_bytes().ends_with(STUB_EXTENSION.as_bytes()) {
        PySourceType::Stub
    } else {
        PySourceType::Python
    };
    ParseOptions::from(source_type).with_target_version(python_version(settings))
}

/// Borrow valid UTF-8 source or replace invalid bytes 1-for-1 preserving byte offsets.
pub(super) fn readable(source: ByteSlice<'_>) -> Cow<'_, str> {
    let bytes = <&[u8]>::from(source);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut repaired = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        repaired.push_str(chunk.valid());
        repaired.extend(std::iter::repeat_n(UNREADABLE_BYTE, chunk.invalid().len()));
    }
    Cow::Owned(repaired)
}

mod node_map;
mod token_map;

pub(super) use node_map::{StmtKindInfo, map_ruff_node, node_kind_bits, stmt_kind_info};
pub(super) use token_map::{token_kind, token_kind_bits};

/// Extract O(1) operator tag directly from operator-bearing Python AST nodes.
#[inline]
pub(super) fn operator_tag(node: AnyNodeRef<'_>) -> OperatorTag {
    let bits = if let AnyNodeRef::ExprBinOp(expr) = node {
        binary_operator_bits(expr.op)
    } else if let AnyNodeRef::StmtAugAssign(stmt) = node {
        aug_operator_bits(stmt.op)
    } else if let AnyNodeRef::ExprUnaryOp(expr) = node {
        match expr.op {
            UnaryOp::Invert => const { syntax_types::kind_bits(Kind::Token(Token::Tilde)) },
            UnaryOp::Not => const { syntax_types::kind_bits(Kind::Token(Token::Name)) },
            UnaryOp::UAdd => const { syntax_types::kind_bits(Kind::Token(Token::Plus)) },
            UnaryOp::USub => const { syntax_types::kind_bits(Kind::Token(Token::Minus)) },
        }
    } else if let AnyNodeRef::ExprBoolOp(expr) = node {
        match expr.op {
            BoolOp::And | BoolOp::Or => const { syntax_types::kind_bits(Kind::Token(Token::Name)) },
        }
    } else if let AnyNodeRef::ExprCompare(expr) = node {
        match expr.ops.first().copied() {
            Some(CmpOp::Eq) => const { syntax_types::kind_bits(Kind::Token(Token::Eqequal)) },
            Some(CmpOp::NotEq) => const { syntax_types::kind_bits(Kind::Token(Token::Notequal)) },
            Some(CmpOp::Lt) => const { syntax_types::kind_bits(Kind::Token(Token::Less)) },
            Some(CmpOp::LtE) => const { syntax_types::kind_bits(Kind::Token(Token::Lessequal)) },
            Some(CmpOp::Gt) => const { syntax_types::kind_bits(Kind::Token(Token::Greater)) },
            Some(CmpOp::GtE) => const { syntax_types::kind_bits(Kind::Token(Token::Greaterequal)) },
            Some(CmpOp::Is | CmpOp::IsNot | CmpOp::In | CmpOp::NotIn) => {
                const { syntax_types::kind_bits(Kind::Token(Token::Name)) }
            }
            None => return OperatorTag::Absent,
        }
    } else {
        return OperatorTag::Absent;
    };
    OperatorTag::Kind(bits)
}

/// Extract direct operator token metadata in O(log N) directly from native Ruff AST + token slice.
pub(super) fn node_operator(node: AnyNodeRef<'_>, tokens: &[RuffToken]) -> NodeOperator {
    let OperatorTag::Kind(kind) = operator_tag(node) else {
        return NodeOperator::Absent;
    };
    let (lo, hi) = if let AnyNodeRef::ExprBinOp(expr) = node {
        (expr.left.end().to_u32(), expr.right.start().to_u32())
    } else if let AnyNodeRef::StmtAugAssign(stmt) = node {
        (stmt.target.end().to_u32(), stmt.value.start().to_u32())
    } else if let AnyNodeRef::ExprUnaryOp(expr) = node {
        (expr.start().to_u32(), expr.operand.start().to_u32())
    } else if let AnyNodeRef::ExprBoolOp(expr) = node {
        let Some((first, second)) = expr.values.first().zip(expr.values.get(1)) else {
            return NodeOperator::Absent;
        };
        (first.end().to_u32(), second.start().to_u32())
    } else if let AnyNodeRef::ExprCompare(expr) = node {
        let Some((left, first_cmp)) = expr.operands.first().zip(expr.operands.get(1)) else {
            return NodeOperator::Absent;
        };
        (left.end().to_u32(), first_cmp.start().to_u32())
    } else {
        return NodeOperator::Absent;
    };
    let idx = tokens.partition_point(|tok| tok.start().to_u32() < lo);
    let Some(tail) = tokens.get(idx..) else {
        return NodeOperator::Absent;
    };
    for tok in tail {
        let t_start = tok.start().to_u32();
        let t_end = tok.end().to_u32();
        if t_start >= hi {
            break;
        }
        if t_end <= hi
            && !matches!(
                tok.kind(),
                TokenKind::NonLogicalNewline
                    | TokenKind::Comment
                    | TokenKind::Lpar
                    | TokenKind::Rpar
            )
        {
            return NodeOperator::Present {
                kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(t_start),
                    end: Offset::from(t_end),
                },
            };
        }
    }
    NodeOperator::Absent
}

/// Map a Python binary operator enum directly onto its compile-time `KindBits`.
#[inline]
const fn binary_operator_bits(op: Operator) -> KindBits {
    match op {
        Operator::Add => const { syntax_types::kind_bits(Kind::Token(Token::Plus)) },
        Operator::Sub => const { syntax_types::kind_bits(Kind::Token(Token::Minus)) },
        Operator::Mult => const { syntax_types::kind_bits(Kind::Token(Token::Star)) },
        Operator::MatMult => const { syntax_types::kind_bits(Kind::Token(Token::At)) },
        Operator::Div => const { syntax_types::kind_bits(Kind::Token(Token::Slash)) },
        Operator::Mod => const { syntax_types::kind_bits(Kind::Token(Token::Percent)) },
        Operator::Pow => const { syntax_types::kind_bits(Kind::Token(Token::Doublestar)) },
        Operator::LShift => const { syntax_types::kind_bits(Kind::Token(Token::Leftshift)) },
        Operator::RShift => const { syntax_types::kind_bits(Kind::Token(Token::Rightshift)) },
        Operator::BitOr => const { syntax_types::kind_bits(Kind::Token(Token::Vbar)) },
        Operator::BitXor => const { syntax_types::kind_bits(Kind::Token(Token::Circumflex)) },
        Operator::BitAnd => const { syntax_types::kind_bits(Kind::Token(Token::Amper)) },
        Operator::FloorDiv => const { syntax_types::kind_bits(Kind::Token(Token::Doubleslash)) },
    }
}

/// Map a Python augmented-assignment operator enum directly onto its compile-time `KindBits`.
#[inline]
const fn aug_operator_bits(op: Operator) -> KindBits {
    match op {
        Operator::Add => const { syntax_types::kind_bits(Kind::Token(Token::Plusequal)) },
        Operator::Sub => const { syntax_types::kind_bits(Kind::Token(Token::Minequal)) },
        Operator::Mult => const { syntax_types::kind_bits(Kind::Token(Token::Starequal)) },
        Operator::MatMult => const { syntax_types::kind_bits(Kind::Token(Token::Atequal)) },
        Operator::Div => const { syntax_types::kind_bits(Kind::Token(Token::Slashequal)) },
        Operator::Mod => const { syntax_types::kind_bits(Kind::Token(Token::Percentequal)) },
        Operator::Pow => const { syntax_types::kind_bits(Kind::Token(Token::Doublestarequal)) },
        Operator::LShift => const { syntax_types::kind_bits(Kind::Token(Token::Leftshiftequal)) },
        Operator::RShift => const { syntax_types::kind_bits(Kind::Token(Token::Rightshiftequal)) },
        Operator::BitOr => const { syntax_types::kind_bits(Kind::Token(Token::Vbarequal)) },
        Operator::BitXor => const { syntax_types::kind_bits(Kind::Token(Token::Circumflexequal)) },
        Operator::BitAnd => const { syntax_types::kind_bits(Kind::Token(Token::Amperequal)) },
        Operator::FloorDiv => {
            const { syntax_types::kind_bits(Kind::Token(Token::Doubleslashequal)) }
        }
    }
}

/// Whether `node` is guaranteed to have zero direct child AST productions.
#[inline]
pub(super) const fn is_leaf(node: AnyNodeRef<'_>) -> Flag {
    if matches!(
        node,
        AnyNodeRef::ExprName(_)
            | AnyNodeRef::ExprNumberLiteral(_)
            | AnyNodeRef::ExprBooleanLiteral(_)
            | AnyNodeRef::ExprNoneLiteral(_)
            | AnyNodeRef::ExprEllipsisLiteral(_)
            | AnyNodeRef::StmtPass(_)
            | AnyNodeRef::StmtBreak(_)
            | AnyNodeRef::StmtContinue(_)
            | AnyNodeRef::Identifier(_)
            | AnyNodeRef::StringLiteral(_)
            | AnyNodeRef::BytesLiteral(_)
            | AnyNodeRef::InterpolatedStringLiteralElement(_)
            | AnyNodeRef::PatternMatchSingleton(_)
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect raw `#` comments from Ruff's pre-lexed token stream lazily on demand.
pub(super) fn collect_comments(tokens: &[RuffToken], source: &str) -> Box<[RawComment]> {
    let comment_count = tokens
        .iter()
        .filter(|tok| tok.kind() == TokenKind::Comment)
        .count();
    let mut out = Vec::with_capacity(comment_count);
    for tok in tokens {
        if tok.kind() != TokenKind::Comment {
            continue;
        }
        let start = tok.start().to_u32();
        let end = tok.end().to_u32();
        let body_end = match source.get(
            usize::try_from(start).unwrap_or(usize::MAX)
                ..usize::try_from(end).unwrap_or(usize::MAX),
        ) {
            Some(text) => end.saturating_sub(u32::from(text.ends_with('\r'))),
            None => end,
        };
        out.push(RawComment {
            span: ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            },
            body: ByteSpan {
                start: Offset::from(start.saturating_add(1)),
                end: Offset::from(body_end),
            },
        });
    }
    out.into_boxed_slice()
}

/// Classify whether an input path is a Python `pyproject.toml` package manifest.
pub(super) fn classify_manifest_file(file: NameText<'_>) -> ManifestFileKind {
    if file.0 == PYPROJECT_NAME || file.0.ends_with(PYPROJECT_SUFFIX) {
        ManifestFileKind::PyProject
    } else {
        ManifestFileKind::PythonSource
    }
}

/// Validate a `pyproject.toml` document against TOML syntax and the PEP 621 schema.
pub(super) fn validate_pyproject(source: SourceText<'_>) -> ManifestDiagnostic {
    let document = match DeTable::parse(source.0) {
        Ok(doc) => doc,
        Err(err) => return manifest_error_span(source, &err),
    };
    match PyProjectToml::deserialize(Deserializer::from(document)) {
        Ok(parsed) => {
            drop(parsed);
            ManifestDiagnostic::Valid
        }
        Err(err) => manifest_error_span(source, &err),
    }
}

/// Extract a valid byte span from a TOML parse or PEP 621 deserialization error.
fn manifest_error_span(source: SourceText<'_>, err: &DeError) -> ManifestDiagnostic {
    let Some(range) = err.span() else {
        return ManifestDiagnostic::Invalid(ByteSpan {
            start: Offset::from(0),
            end: Offset::from(0),
        });
    };
    if range.start <= range.end
        && source.0.get(range.clone()).is_some()
        && let (Ok(start), Ok(end)) = (u32::try_from(range.start), u32::try_from(range.end))
    {
        return ManifestDiagnostic::Invalid(ByteSpan {
            start: Offset::from(start),
            end: Offset::from(end),
        });
    }
    ManifestDiagnostic::Invalid(ByteSpan {
        start: Offset::from(0),
        end: Offset::from(0),
    })
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
