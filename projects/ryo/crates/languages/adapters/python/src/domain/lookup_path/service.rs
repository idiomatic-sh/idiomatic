//! The lookup path: for each read or deletion, the namespaces Python looks the name up in, nearest first (Language Reference
//! 4.2.2, 7.12; PEP 695). Only the path is stated: which event of the name is in effect in a namespace is the reader's lookup
//! over binding-event, at the instant and under the rules the reader chooses.
//!
//! The path is walked over each of the two readings of a file: `paths` over today's parse, for the readers, and `stepped`
//! over the semantic model, for the walk's fillers. The walk's contract holds the two to the same rows.
//! Replay captures identify these operations by their original `PathWriter.*` point names.
use super::interface::LookupPath;
use crate::domain::lexical_facts::interface::LexicalFacts;
use crate::domain::model_declarations::interface::ModelDeclarations;
use crate::domain::model_definitions::interface::ModelDefinitions;
use crate::domain::model_flow::types::{FlowContext, FlowRead};
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::types::{NodeClass, ScopeRedirect};
use crate::domain::model_names::interface::ModelNames;
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::types::ModelRead;
use ruff_python_ast::{AnyNodeRef, TypeParam};
use ryo_language::{Dictionary, Integer, LookupScopeRow, NameText, Position, Rows};

/// `LookupPath` operations selected for the linked worker.
#[derive(Clone, Debug)]
pub(crate) struct LookupPathService<F, N, L, C, A, I> {
    /// Source locations and lexical rows.
    facts: F,
    /// Name dictionary operations.
    names: N,
    /// Lexical model operations.
    lexical: L,
    /// Scope redirects.
    declarations: C,
    /// Definitions of type parameters.
    definitions: A,
    /// Measuring kit supplied by the provider.
    instruments: I,
}

impl<
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    C: ModelDeclarations,
    A: ModelDefinitions,
    I: ryo_language::Instruments,
> LookupPathService<F, N, L, C, A, I>
{
    /// Bind the worker's readers and recording kit at link time.
    #[must_use = "returns the worker selected for this provider"]
    pub(crate) const fn new(
        facts: F,
        names: N,
        lexical: L,
        declarations: C,
        definitions: A,
        instruments: I,
    ) -> Self {
        Self {
            facts,
            names,
            lexical,
            declarations,
            definitions,
            instruments,
        }
    }

    /// The type parameters the definition `owner` declares: a function's, a class's or a type alias's; none for any other node. A
    /// definition that declares one has an annotation scope between itself and its own namespace.
    fn type_parameters<'a>(
        &self,
        read: ModelRead<'a, impl ryo_language::Instruments>,
        owner: Position,
    ) -> &'a [TypeParam] {
        if !matches!(
            self.lexical.entry(&read.model.lexical.class, owner),
            NodeClass::FunctionDef | NodeClass::ClassDef | NodeClass::TypeAlias
        ) {
            return &[];
        }
        let Some(node) = self.lexical.node_at(read.tree, owner) else {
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

    /// Tells `step` the scope of each of the type parameters `parameters` named as the read, at `depth` (PEP 695).
    fn named_in<V>(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        parameters: &[TypeParam],
        each: &FlowRead,
        depth: Integer,
        step: &mut V,
    ) where
        V: FnMut(Position, Integer),
    {
        for parameter in parameters {
            let id = self.lexical.id_of(parameter);
            if self
                .definitions
                .definition_of(&read.model.definitions, id)
                .is_some_and(|found| found.name == each.name)
            {
                step(id, depth);
            }
        }
    }

    /// Tells `step` the type parameters the read sees from a header: of each definition between the read and the scope it is
    /// evaluated in whose bases, annotations, return, type parameters or alias value hold the read, not its decorators and not its
    /// own parameters' defaults. Answers the depth of the read's own scope: 1 after such a definition's type parameters, which are
    /// a namespace before it whether or not one of them has the name, and 0 with none.
    fn headed<V>(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        each: &FlowRead,
        step: &mut V,
    ) -> Integer
    where
        V: FnMut(Position, Integer),
    {
        let (lexical, tree) = (&read.model.lexical, read.tree);
        let mut own = Integer::from(0);
        // The callable whose parameter's default holds the read: a default's parameter, its parameters, then the callable.
        let mut defaulted = None;
        let mut child = each.at;
        let mut above = self.lexical.parent_of(tree, child);
        while above != each.scope && above != child {
            if self.lexical.entry(&lexical.class, above) == NodeClass::ParameterWithDefault
                && self.lexical.entry(&lexical.class, child) != NodeClass::Parameter
            {
                defaulted = Some(
                    self.lexical
                        .parent_of(tree, self.lexical.parent_of(tree, above)),
                );
            }
            let parameters = self.type_parameters(read, above);
            if !parameters.is_empty()
                && defaulted != Some(above)
                && !matches!(
                    self.lexical.node_at(tree, child),
                    Some(AnyNodeRef::Decorator(_))
                )
            {
                own = Integer::from(1);
                self.named_in(read, parameters, each, Integer::from(0), step);
            }
            child = above;
            above = self.lexical.parent_of(tree, above);
        }
        own
    }
}
impl<
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    C: ModelDeclarations,
    A: ModelDefinitions,
    I: ryo_language::Instruments,
> LookupPath for LookupPathService<F, N, L, C, A, I>
{
    fn context_word(&self, context: FlowContext) -> NameText<'static> {
        NameText::from(match context {
            FlowContext::Value => super::constants::VALUE,
            FlowContext::Type => super::constants::TYPE,
            FlowContext::Deletion => super::constants::DELETION,
        })
    }

    fn path_rows(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        each: &FlowRead,
        rows: &mut impl Rows<LookupScopeRow>,
    ) {
        let reference = self.facts.node(read, each.at);
        let name = self
            .names
            .name_word(&read.model.names, words, &mut known.names, each.name);
        let context =
            self.names
                .fixed_word(words, &mut known.fixed, self.context_word(each.context));
        let span = self.facts.span_at(read, each.at);
        self.stepped(read, each, &mut |scope, depth| {
            rows.write(LookupScopeRow {
                reference,
                name,
                scope: self.facts.node(read, scope),
                depth,
                context,
                file: read.file,
                span,
            });
        });
    }
    fn stepped<V>(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        each: &FlowRead,
        step: &mut V,
    ) where
        V: FnMut(Position, Integer),
    {
        let lexical = &read.model.lexical;
        let mut depth = self.headed(read, each, step);
        let mut scope = each.scope;
        loop {
            // 4.2.2: a class block's names are not visible from the blocks nested in it.
            let skipped = scope != each.scope
                && self.lexical.entry(&lexical.class, scope) == NodeClass::ClassDef;
            if !skipped {
                step(scope, depth);
                depth = Integer::from(i64::from(depth).saturating_add(1));
                // 7.12: after a block that declares the name global, the name is the module's.
                if scope != MODULE
                    && self.declarations.redirect_of(lexical, scope, each.name)
                        == Some(ScopeRedirect::Global)
                {
                    step(MODULE, depth);
                    return;
                }
            }
            // 4.2.2, 7.5: a deletion binds; a name a block deletes and declares neither global nor nonlocal is the block's own.
            if each.context == FlowContext::Deletion
                && self
                    .declarations
                    .redirect_of(lexical, scope, each.name)
                    .is_none()
            {
                return;
            }
            if scope == MODULE {
                return;
            }
            let parameters = self.type_parameters(read, scope);
            if !parameters.is_empty() {
                self.named_in(read, parameters, each, depth, step);
                depth = Integer::from(i64::from(depth).saturating_add(1));
            }
            scope = self.lexical.scope_at(lexical, scope);
        }
    }
}

impl<
    F: LexicalFacts,
    N: ModelNames,
    L: ModelLexical,
    C: ModelDeclarations,
    A: ModelDefinitions,
    I: ryo_language::Instruments,
> super::interface::WriteLookupPath for LookupPathService<F, N, L, C, A, I>
{
    fn paths(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<LookupScopeRow>,
    ) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PathWriter.paths)
            )));
        let mut known = read.model.words.borrow_mut();
        for each in &read.model.flow.reads {
            self.path_rows(read, words, &mut known, each, rows);
        }
        self.instruments.leave(mark, &[]);
    }
}
