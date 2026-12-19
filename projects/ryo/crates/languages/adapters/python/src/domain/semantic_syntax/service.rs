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
use super::interface::{SemanticSyntaxProjectionServicePort, SemanticSyntaxServicePort};
use super::types::Operand;
use super::types::SemanticSyntaxInputs;
use super::types::{TypeContext, TypingForm};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node::types::SyntaxFile;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::EmbeddedExpression;
use ryo_language::EmbeddedExpressionRow;
use ryo_language::EmbeddedMapping;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;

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
pub(super) struct SemanticSyntaxService<I, Source, Out = ()> {
    /// Provider recorder.
    instruments: I,
    /// Dependencies of the worker or a reference to that worker for one request.
    syntax: Source,
    /// Row destination for one request.
    rows: Out,
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort>
    SemanticSyntaxService<I, SemanticSyntaxInputs<N, Voc>>
{
    /// Bind the node reader and recorder for this worker.
    pub(super) const fn new(spelling: Voc, nodes: N, instruments: I) -> Self {
        Self {
            instruments,
            syntax: SemanticSyntaxInputs { spelling, nodes },
            rows: (),
        }
    }
}

impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort> SemanticSyntaxServicePort
    for SemanticSyntaxService<I, SemanticSyntaxInputs<N, Voc>>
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
        mut operands: impl Iterator<Item = Operand>,
        argument: Operand,
        form: TypingForm,
    ) -> TypeContext {
        let is_type = match form {
            TypingForm::Cast => operands.next() == Some(argument),
            TypingForm::NewType => operands.nth(1) == Some(argument),
            TypingForm::TypeVar => {
                matches!(argument, Operand::Expression(_))
                    && operands.find(|at| matches!(at, Operand::Expression(_))) != Some(argument)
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

    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = SemanticSyntaxService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: 'a;
}
impl<'a, Out, I: Instruments, Worker: SemanticSyntaxServicePort<Recorder = I>>
    From<(&'a Worker, &'a mut Out)> for SemanticSyntaxService<&'a I, &'a Worker, &'a mut Out>
{
    fn from((syntax, rows): (&'a Worker, &'a mut Out)) -> Self {
        Self {
            syntax,
            rows,
            instruments: syntax.instruments(),
        }
    }
}
impl<Voc: NameBatchServicePort, I: Instruments, N: NodeServicePort, Out>
    SemanticSyntaxProjectionServicePort<Out>
    for SemanticSyntaxService<&I, &SemanticSyntaxService<I, SemanticSyntaxInputs<N, Voc>>, &mut Out>
{
    fn embedded_rows(
        &mut self,
        syntax: &SyntaxFile<'_>,
        memo: &mut FixedWords,
        words: &mut Dictionary,
    ) where
        Out: Rows<EmbeddedExpressionRow>,
    {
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
            self.rows.write(Row {
                root: self.syntax.syntax.nodes.node_cell(syntax, segment.root),
                host: self.syntax.syntax.nodes.node_cell(
                    syntax,
                    self.syntax.syntax.nodes.table_id(segments, segment.host),
                ),
                context: self.syntax.syntax.spelling.fixed_word(
                    words,
                    memo,
                    NameText::from(DEFERRED_CONTEXT),
                ),
                mapping: self.syntax.syntax.spelling.fixed_word(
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
