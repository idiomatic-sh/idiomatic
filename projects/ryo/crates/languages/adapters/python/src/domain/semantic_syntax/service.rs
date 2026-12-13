//! Select parsed annotation expressions using lexical typing context, never lint rules.

/// Stable replay identifier retained when the writer moved into the service.
const POINT_EMBEDDED_ROWS: &str = concat!(
    module_path!(),
    stringify!(::),
    stringify!(EmbeddedExpressionWriter.embedded_rows)
);

use super::constants::{
    ANNOTATED, CAST, LITERAL, NEW_TYPE, TYPE_ALIAS, TYPE_VAR, TYPING, TYPING_EXTENSIONS,
};
use super::constants::{DEFERRED_CONTEXT, EXACT_MAPPING, HOST_MAPPING};
use super::interface::SemanticSyntax;
use super::types::{TypeContext, TypingForm};
use crate::domain::model_names::interface::ModelNames;
use crate::domain::node_projection::interface::{NodeIdentity, NodeRows};
use crate::domain::node_projection::types::RowProjection;
use ryo_language::TreeRead as _;

use crate::domain::model_names::types::FixedWords;
use crate::domain::node_projection::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use ryo_language::Position;

use super::constants::{
    ABSTRACT_SET, ASYNC_CONTEXT_MANAGER, ASYNC_GENERATOR, ASYNC_ITERABLE, ASYNC_ITERATOR,
    AWAITABLE, BUILTIN_DICT, BUILTIN_FROZENSET, BUILTIN_LIST, BUILTIN_SET, BUILTIN_TUPLE,
    BUILTIN_TYPE, BUILTINS, CALLABLE, CHAIN_MAP, CLASS_VAR, COLLECTION, COLLECTIONS_ABSTRACT,
    COLLECTIONS_CHAIN_MAP, COLLECTIONS_COUNTER, COLLECTIONS_DEFAULTDICT, COLLECTIONS_DEQUE,
    COLLECTIONS_ORDERED_DICT, CONCATENATE, CONTAINER, CONTEXT_MANAGER,
    CONTEXTLIB_ABSTRACT_ASYNC_CONTEXT_MANAGER, CONTEXTLIB_ABSTRACT_CONTEXT_MANAGER, COROUTINE,
    COUNTER, DEFAULT_DICT, DEQUE, DICT, FINAL, FROZEN_SET, GENERATOR, GENERIC, IO, ITEMS_VIEW,
    ITERABLE, ITERATOR, KEYS_VIEW, LIST, MAPPING, MAPPING_VIEW, MATCH, MUTABLE_MAPPING,
    MUTABLE_SEQUENCE, MUTABLE_SET, NOT_REQUIRED, OPTIONAL, ORDERED_DICT, PATTERN, PROTOCOL,
    RE_MATCH, RE_PATTERN, REQUIRED, REVERSIBLE, SEQUENCE, SET, TUPLE, TYPE, TYPE_GUARD, TYPE_IS,
    UNION, UNPACK, VALUES_VIEW, WEAKREF_WEAK_KEY_DICTIONARY, WEAKREF_WEAK_SET,
    WEAKREF_WEAK_VALUE_DICTIONARY,
};
/// Whether a `typing` / `typing_extensions` member name takes type subscription operands.
fn typing_subscription_operands(name: ryo_language::NameText<'_>) -> TypeContext {
    if matches!(
        <&str>::from(name),
        ABSTRACT_SET
            | ASYNC_CONTEXT_MANAGER
            | ASYNC_GENERATOR
            | ASYNC_ITERABLE
            | ASYNC_ITERATOR
            | AWAITABLE
            | CALLABLE
            | CHAIN_MAP
            | CLASS_VAR
            | COLLECTION
            | CONCATENATE
            | CONTAINER
            | CONTEXT_MANAGER
            | COROUTINE
            | COUNTER
            | DEFAULT_DICT
            | DEQUE
            | DICT
            | FINAL
            | FROZEN_SET
            | GENERATOR
            | GENERIC
            | IO
            | ITEMS_VIEW
            | ITERABLE
            | ITERATOR
            | KEYS_VIEW
            | LIST
            | MAPPING
            | MATCH
            | MUTABLE_MAPPING
            | MUTABLE_SEQUENCE
            | MUTABLE_SET
            | NOT_REQUIRED
            | OPTIONAL
            | ORDERED_DICT
            | PATTERN
            | PROTOCOL
            | REQUIRED
            | REVERSIBLE
            | SEQUENCE
            | SET
            | TUPLE
            | TYPE
            | TYPE_GUARD
            | TYPE_IS
            | UNION
            | UNPACK
            | VALUES_VIEW
    ) {
        TypeContext::Type
    } else {
        TypeContext::Value
    }
}

/// Whether subscription operands of this resolved standard-library object are types.
/// Literal and Annotated have distinct value-operand rules handled by the caller.
fn generic_subscription_operands(path: ryo_language::NameText<'_>) -> TypeContext {
    let path = <&str>::from(path);
    if let Some(name) = path.strip_prefix(BUILTINS) {
        return if matches!(
            name,
            BUILTIN_DICT
                | BUILTIN_FROZENSET
                | BUILTIN_LIST
                | BUILTIN_SET
                | BUILTIN_TUPLE
                | BUILTIN_TYPE
        ) {
            TypeContext::Type
        } else {
            TypeContext::Value
        };
    }
    if let Some(name) = path
        .strip_prefix(TYPING)
        .or_else(|| path.strip_prefix(TYPING_EXTENSIONS))
    {
        return typing_subscription_operands(ryo_language::NameText::from(name));
    }
    if let Some(name) = path.strip_prefix(COLLECTIONS_ABSTRACT) {
        return if matches!(
            name,
            ASYNC_GENERATOR
                | ASYNC_ITERABLE
                | ASYNC_ITERATOR
                | AWAITABLE
                | CALLABLE
                | COLLECTION
                | CONTAINER
                | COROUTINE
                | GENERATOR
                | ITEMS_VIEW
                | ITERABLE
                | ITERATOR
                | KEYS_VIEW
                | MAPPING
                | MAPPING_VIEW
                | MUTABLE_MAPPING
                | MUTABLE_SEQUENCE
                | MUTABLE_SET
                | REVERSIBLE
                | SEQUENCE
                | SET
                | VALUES_VIEW
        ) {
            TypeContext::Type
        } else {
            TypeContext::Value
        };
    }
    if matches!(
        path,
        COLLECTIONS_CHAIN_MAP
            | COLLECTIONS_COUNTER
            | COLLECTIONS_ORDERED_DICT
            | COLLECTIONS_DEFAULTDICT
            | COLLECTIONS_DEQUE
            | CONTEXTLIB_ABSTRACT_CONTEXT_MANAGER
            | CONTEXTLIB_ABSTRACT_ASYNC_CONTEXT_MANAGER
            | RE_MATCH
            | RE_PATTERN
            | WEAKREF_WEAK_KEY_DICTIONARY
            | WEAKREF_WEAK_VALUE_DICTIONARY
            | WEAKREF_WEAK_SET
    ) {
        TypeContext::Type
    } else {
        TypeContext::Value
    }
}

/// The `semantic_syntax` concept's implementation.
#[derive(Clone, Debug)]
pub(crate) struct SemanticSyntaxService<I, N, W> {
    /// Row policies selected at the provider root.
    projection: RowProjection<N, W>,
    /// Recording kit selected at provider construction.
    instruments: I,
}

impl<I: ryo_language::Instruments, N, W> SemanticSyntaxService<I, N, W> {
    /// Bind row projection and instrumentation once for all files.
    pub(crate) const fn new(projection: RowProjection<N, W>, instruments: I) -> Self {
        Self {
            projection,
            instruments,
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeIdentity, W: ModelNames> SemanticSyntax
    for SemanticSyntaxService<I, N, W>
{
    fn typing_form(&self, path: ryo_language::NameText<'_>) -> TypingForm {
        if generic_subscription_operands(path) == TypeContext::Type {
            return TypingForm::Generic;
        }
        match <&str>::from(path)
            .strip_prefix(TYPING)
            .or_else(|| <&str>::from(path).strip_prefix(TYPING_EXTENSIONS))
        {
            Some(LITERAL) => TypingForm::Literal,
            Some(ANNOTATED) => TypingForm::Annotated,
            Some(CAST) => TypingForm::Cast,
            Some(NEW_TYPE) => TypingForm::NewType,
            Some(TYPE_VAR) => TypingForm::TypeVar,
            Some(TYPE_ALIAS) => TypingForm::TypeAlias,
            Some(_) | None => TypingForm::Other,
        }
    }

    fn operand_place(
        &self,
        mut operands: impl Iterator<Item = Position>,
        argument: Position,
        form: TypingForm,
        mut category: impl FnMut(Position) -> Category,
    ) -> TypeContext {
        let is_type = match form {
            TypingForm::Cast => operands.next() == Some(argument),
            TypingForm::NewType => operands.nth(1) == Some(argument),
            TypingForm::TypeVar => {
                category(argument) == Category::Expression
                    && operands.find(|at| category(*at) == Category::Expression) != Some(argument)
            }
            TypingForm::Literal
            | TypingForm::Annotated
            | TypingForm::TypeAlias
            | TypingForm::Other
            | TypingForm::Generic => false,
        };
        if is_type {
            TypeContext::Type
        } else {
            TypeContext::Value
        }
    }
}

impl<I: ryo_language::Instruments, N: NodeRows + NodeIdentity, W: ModelNames>
    super::interface::WriteSemanticSyntax for SemanticSyntaxService<I, N, W>
{
    fn embedded_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        memo: &mut FixedWords,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::EmbeddedExpressionRow>,
    ) {
        /// One row of the relation.
        type Row = <ryo_language::EmbeddedExpression as ryo_language::RelationsItem>::Row;
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(POINT_EMBEDDED_ROWS));
        let segments = syntax.tree.segments;
        for segment in segments {
            let span = (syntax.table).span_of(segment.root);
            rows.write(Row {
                root: self.projection.nodes.node_cell(syntax, segment.root),
                host: self.projection.nodes.node_cell(
                    syntax,
                    self.projection.nodes.table_id(segments, segment.host),
                ),
                context: self.projection.names.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(DEFERRED_CONTEXT),
                ),
                mapping: self.projection.names.fixed_word(
                    words,
                    memo,
                    ryo_language::NameText::from(match segment.mapping {
                        ryo_language::EmbeddedMapping::Exact(_) => EXACT_MAPPING,
                        ryo_language::EmbeddedMapping::WholeHost => HOST_MAPPING,
                    }),
                ),
                file: syntax.file,
                span: ryo_language::ByteSpan {
                    start: span.start,
                    end: span.end,
                },
            });
        }

        self.instruments.leave(mark, &[]);
    }
}
