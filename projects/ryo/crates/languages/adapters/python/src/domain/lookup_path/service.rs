//! The lookup path: for each read or deletion, the namespaces Python looks the name up in, nearest first (Language Reference
//! 4.2.2, 7.12; PEP 695). Only the path is stated: which event of the name is in effect in a namespace is the reader's lookup
//! over binding-event, at the instant and under the rules the reader chooses.
//!
//! The path is walked over each of the two readings of a file: `paths` over today's parse, for the readers, and `stepped`
//! over the semantic model, for the walk's fillers. The walk's contract holds the two to the same rows.
use super::interface::{LookupPathServicePort, ScopeProjectionServicePort, ScopeStepsServicePort};
use super::types::LookupPathInputs;

use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_flow::types::{FlowContext, FlowRead};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{NodeClass, ScopeRedirect};
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::types::ModelRead;
use ruff_python_ast::{AnyNodeRef, TypeParam};
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::LookupScopeRow;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;
use std::sync::Arc;

/// Worker-bound lookup path.
pub(super) struct LookupPathService<I, Source, Consumer = ()> {
    /// Selected worker policies or the worker borrowed for a single read.
    source: Source,
    /// Per-traversal callback or sink.
    consumer: Consumer,
    /// Recorder selected by the provider.
    instruments: I,
}

impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    D: ModelDeclarationsServicePort,
    A: ModelDefinitionsServicePort,
> LookupPathService<I, LookupPathInputs<L, P, D, A, Voc>>
{
    /// Bind the selected collaborators and recorder for this worker.
    pub(super) const fn new(
        spelling: Voc,
        lexical: L,
        facts: Arc<P>,
        declarations: D,
        definitions: A,
        instruments: I,
    ) -> Self {
        Self {
            instruments,
            source: LookupPathInputs {
                spelling,
                lexical,
                facts,
                declarations,
                definitions,
            },
            consumer: (),
        }
    }

    /// The type parameters the definition `owner` declares: a function's, a class's or a type alias's; none for any other node. A
    /// definition that declares one has an annotation scope between itself and its own namespace.
    fn type_parameters<'a>(&self, read: ModelRead<'a>, owner: Position) -> &'a [TypeParam] {
        if !matches!(
            self.source.lexical.entry(&read.model.lexical.class, owner),
            NodeClass::FunctionDef | NodeClass::ClassDef | NodeClass::TypeAlias
        ) {
            return &[];
        }
        let crate::domain::node::types::FoundNode::Present(node) =
            self.source.lexical.node_at(read.tree, owner)
        else {
            return &[];
        };
        let declared = if let AnyNodeRef::StmtFunctionDef(function) = node {
            function.type_params.as_deref()
        } else if let AnyNodeRef::StmtClassDef(class) = node {
            class.type_params.as_deref()
        } else if let AnyNodeRef::StmtTypeAlias(alias) = node {
            alias.type_params.as_deref()
        } else {
            None
        };
        declared.map_or(&[], |parameters| &parameters.type_params)
    }
}
impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    D: ModelDeclarationsServicePort,
    A: ModelDefinitionsServicePort,
> LookupPathServicePort for LookupPathService<I, LookupPathInputs<L, P, D, A, Voc>>
{
    fn context_word(&self, context: FlowContext) -> NameText<'static> {
        NameText::from(match context {
            FlowContext::Value => super::constants::VALUE,
            FlowContext::Type => super::constants::TYPE,
            FlowContext::Deletion => super::constants::DELETION,
        })
    }

    type Steps<'a, F>
        = LookupPathService<&'a I, &'a Self, F>
    where
        Self: 'a,
        F: FnMut(Position, Integer);
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.instruments
    }
    type Projection<'a, Out>
        = LookupPathService<&'a I, &'a Self, &'a mut Out>
    where
        Self: 'a,
        Out: Rows<LookupScopeRow> + 'a;
}
impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    D: ModelDeclarationsServicePort,
    A: ModelDefinitionsServicePort,
    F: FnMut(Position, Integer),
> LookupPathService<&I, &LookupPathService<I, LookupPathInputs<L, P, D, A, Voc>>, F>
{
    /// Tells `step` the scope of each of the type parameters `parameters` named as the read, at `depth` (PEP 695).
    fn named_in(
        &mut self,
        read: ModelRead<'_>,
        parameters: &[TypeParam],
        each: &FlowRead,
        depth: Integer,
    ) {
        for parameter in parameters {
            let id = self.source.source.lexical.id_of(parameter);
            if matches!(
                self.source
                    .source
                    .definitions
                    .definition_of(&read.model.definitions, id),
                crate::domain::model_definitions::types::FoundDefinition::Defined(found)
                    if found.name == each.name
            ) {
                (self.consumer)(id, depth);
            }
        }
    }

    /// Tells `step` the type parameters the read sees from a header: of each definition between the read and the scope it is
    /// evaluated in whose bases, annotations, return, type parameters or alias value hold the read, not its decorators and not its
    /// own parameters' defaults. Answers the depth of the read's own scope: 1 after such a definition's type parameters, which are
    /// a namespace before it whether or not one of them has the name, and 0 with none.
    fn headed(&mut self, read: ModelRead<'_>, each: &FlowRead) -> Integer {
        let (lexical, tree) = (&read.model.lexical, read.tree);
        let mut own = Integer::from(0);
        // The callable whose parameter's default holds the read: a default's parameter, its parameters, then the callable.
        let mut defaulted = None;
        let mut child = each.at;
        let mut above = self.source.source.lexical.parent_of(tree, child);
        while above != each.scope && above != child {
            if self.source.source.lexical.entry(&lexical.class, above)
                == NodeClass::ParameterWithDefault
                && self.source.source.lexical.entry(&lexical.class, child) != NodeClass::Parameter
            {
                defaulted = Some(
                    self.source
                        .source
                        .lexical
                        .parent_of(tree, self.source.source.lexical.parent_of(tree, above)),
                );
            }
            let parameters = self.source.type_parameters(read, above);
            if !parameters.is_empty()
                && defaulted != Some(above)
                && !matches!(
                    self.source.source.lexical.node_at(tree, child),
                    crate::domain::node::types::FoundNode::Present(AnyNodeRef::Decorator(_))
                )
            {
                own = Integer::from(1);
                self.named_in(read, parameters, each, Integer::from(0));
            }
            child = above;
            above = self.source.source.lexical.parent_of(tree, above);
        }
        own
    }
}
impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    D: ModelDeclarationsServicePort,
    A: ModelDefinitionsServicePort,
    F: FnMut(Position, Integer),
> ScopeStepsServicePort
    for LookupPathService<&I, &LookupPathService<I, LookupPathInputs<L, P, D, A, Voc>>, F>
{
    fn stepped(&mut self, read: ModelRead<'_>, each: &FlowRead) {
        let lexical = &read.model.lexical;
        let mut depth = self.headed(read, each);
        let mut scope = each.scope;
        loop {
            // 4.2.2: a class block's names are not visible from the blocks nested in it.
            let skipped = scope != each.scope
                && self.source.source.lexical.entry(&lexical.class, scope) == NodeClass::ClassDef;
            if !skipped {
                (self.consumer)(scope, depth);
                depth = Integer::from(i64::from(depth).saturating_add(1));
                // 7.12: after a block that declares the name global, the name is the module's.
                if scope != MODULE
                    && self
                        .source
                        .source
                        .declarations
                        .redirect_of(lexical, scope, each.name)
                        == crate::domain::model_lexical::types::RedirectTarget::Redirected(
                            ScopeRedirect::Global,
                        )
                {
                    (self.consumer)(MODULE, depth);
                    return;
                }
            }
            // 4.2.2, 7.5: a deletion binds; a name a block deletes and declares neither global nor nonlocal is the block's own.
            if each.context == FlowContext::Deletion
                && self
                    .source
                    .source
                    .declarations
                    .redirect_of(lexical, scope, each.name)
                    == crate::domain::model_lexical::types::RedirectTarget::Unredirected
            {
                return;
            }
            if scope == MODULE {
                return;
            }
            let parameters = self.source.type_parameters(read, scope);
            if !parameters.is_empty() {
                self.named_in(read, parameters, each, depth);
                depth = Integer::from(i64::from(depth).saturating_add(1));
            }
            scope = self.source.source.lexical.scope_at(lexical, scope);
        }
    }
}
impl<
    Voc: NameBatchServicePort,
    I: Instruments,
    L: ModelLexicalServicePort,
    P: LexicalFactsServicePort,
    D: ModelDeclarationsServicePort,
    A: ModelDefinitionsServicePort,
    Out: Rows<LookupScopeRow>,
> ScopeProjectionServicePort
    for LookupPathService<&I, &LookupPathService<I, LookupPathInputs<L, P, D, A, Voc>>, &mut Out>
{
    fn path_rows(
        &mut self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowRead,
    ) {
        let reference = self.source.source.facts.node(read, each.at);
        let name = self.source.source.spelling.name_word(
            &read.model.names,
            words,
            &mut known.names,
            each.name,
        );
        let context = self.source.source.spelling.fixed_word(
            words,
            &mut known.fixed,
            self.source.context_word(each.context),
        );
        let span = self.source.source.facts.span_at(read, each.at);
        LookupPathService::from((self.source, |scope, depth| {
            self.consumer.write(LookupScopeRow {
                reference,
                name,
                scope: self.source.source.facts.node(read, scope),
                depth,
                context,
                file: read.file,
                span,
            });
        }))
        .stepped(read, each);
    }
    fn paths(&mut self, read: ModelRead<'_>, words: &mut Dictionary) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(PathWriter.paths)
        )));
        let mut known = read.model.words.borrow_mut();
        for each in &read.model.flow.reads {
            self.path_rows(read, words, &mut known, each);
        }
        self.instruments.leave(mark, &[]);
    }
}

impl<'a, I: Instruments, S: LookupPathServicePort<Recorder = I>, F> From<(&'a S, F)>
    for LookupPathService<&'a I, &'a S, F>
{
    fn from((source, consumer): (&'a S, F)) -> Self {
        Self {
            instruments: source.instruments(),
            source,
            consumer,
        }
    }
}
