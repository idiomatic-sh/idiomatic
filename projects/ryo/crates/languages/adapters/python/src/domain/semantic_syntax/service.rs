//! Select parsed annotation expressions using lexical typing context, never lint rules.
use super::constants::{
    ABSTRACT_SET, ANNOTATED, ASYNC_CONTEXT_MANAGER, ASYNC_GENERATOR, ASYNC_ITERABLE,
    ASYNC_ITERATOR, AWAITABLE, BUILTIN_DICT, BUILTIN_FROZENSET, BUILTIN_LIST, BUILTIN_SET,
    BUILTIN_TUPLE, BUILTIN_TYPE, BUILTINS, CALLABLE, CAST, CHAIN_MAP, CLASS_VAR, COLLECTION,
    COLLECTIONS_ABSTRACT, COLLECTIONS_CHAIN_MAP, COLLECTIONS_COUNTER, COLLECTIONS_DEFAULTDICT,
    COLLECTIONS_DEQUE, COLLECTIONS_ORDERED_DICT, CONCATENATE, CONTAINER, CONTEXT_MANAGER,
    CONTEXTLIB_ABSTRACT_ASYNC_CONTEXT_MANAGER, CONTEXTLIB_ABSTRACT_CONTEXT_MANAGER, COROUTINE,
    COUNTER, DEFAULT_DICT, DEFERRED_CONTEXT, DEQUE, DICT, EXACT_MAPPING, FINAL, FROZEN_SET,
    GENERATOR, GENERIC, HOST_MAPPING, IO, ITEMS_VIEW, ITERABLE, ITERATOR, KEYS_VIEW, LIST, LITERAL,
    MAPPING, MAPPING_VIEW, MATCH, MUTABLE_MAPPING, MUTABLE_SEQUENCE, MUTABLE_SET, NEW_TYPE,
    NOT_REQUIRED, OPTIONAL, ORDERED_DICT, PATTERN, PROTOCOL, RE_MATCH, RE_PATTERN, REQUIRED,
    REVERSIBLE, SEQUENCE, SET, TUPLE, TYPE, TYPE_ALIAS, TYPE_GUARD, TYPE_IS, TYPE_VAR, TYPING,
    TYPING_EXTENSIONS, UNION, UNPACK, VALUES_VIEW, WEAKREF_WEAK_KEY_DICTIONARY, WEAKREF_WEAK_SET,
    WEAKREF_WEAK_VALUE_DICTIONARY,
};
use super::interface::SemanticSyntaxServicePort;
use super::types::{TypeContext, TypingForm};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use crate::domain::nodes::types::Category;
use ryo_language::{
    ByteSpan, Cells, CellsService, Dictionary, Element, EmbeddedExpression, EmbeddedExpressionRow,
    EmbeddedMapping, Instruments, NameText, PointName, Position, RelationsItem, Rows,
};

/// Whether a `typing` / `typing_extensions` member name takes type subscription operands.
fn typing_subscription_operands(name: NameText<'_>) -> TypeContext {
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
fn generic_subscription_operands(path: NameText<'_>) -> TypeContext {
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
        return typing_subscription_operands(NameText::from(name));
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

/// Write rows with the syntax reader and recorder selected for this worker.
pub(super) struct SemanticSyntaxService<I, N, Voc> {
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Worker recorder.
    instruments: I,
    /// Syntax reader selected at composition.
    nodes: N,
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    SemanticSyntaxService<I, N, Voc>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            spelling,
            instruments,
            nodes,
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort> SemanticSyntaxServicePort
    for SemanticSyntaxService<I, N, Voc>
{
    fn typing_form(&self, path: NameText<'_>) -> TypingForm {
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

    fn embedded_rows(
        &self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        words: &mut Dictionary,
        rows: &mut impl Rows<EmbeddedExpressionRow>,
    ) {
        /// One row of the relation.
        type Row = <EmbeddedExpression as RelationsItem>::Row;
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(EmbeddedExpressionWriter.embedded_rows)
        )));
        let segments = syntax.tree.segments;
        for segment in segments {
            let span = Element::from((syntax.table, segment.root)).span;
            rows.write(Row {
                root: Cells::node_id(&CellsService, syntax.file, segment.root),
                host: Cells::node_id(
                    &CellsService,
                    syntax.file,
                    self.nodes.table_id(segments, segment.host),
                ),
                context: self
                    .spelling
                    .fixed_word(words, memo, NameText::from(DEFERRED_CONTEXT)),
                mapping: self.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(match segment.mapping {
                        EmbeddedMapping::Exact(_) => EXACT_MAPPING,
                        EmbeddedMapping::WholeHost => HOST_MAPPING,
                    }),
                ),
                file: syntax.file,
                span: ByteSpan {
                    start: span.start,
                    end: span.end,
                },
            });
        }

        self.instruments.leave(mark, &[]);
    }
}
