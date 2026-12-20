//! The `model_lexical` pass records each node's class, evaluation scope, names and import hazards.
//! It visits in tree order, so parents and preceding siblings are available when a node opens.
use super::constants::{MODULE, WILDCARD};
use super::interface::{BuildLexicalServicePort, ModelLexicalServicePort};
use super::types::FoundNode;
use super::types::{
    AliasOrigin, AnnotationMark, ImportLevel, ImportOrigin, ImportRename, LexicalModel, NameHazard,
    NameUse, NodeClass, ScopeForm, ScopeOpening, SyntaxForm, TypedTree,
};
use crate::domain::model_names::constants::NO_NAME;
use crate::domain::model_names::interface::InternNamesServicePort;
use crate::domain::model_names::types::{NameCode, NameSlot, NameTable};
use crate::domain::syntax::constants::DOT;
use ruff_python_ast::{AnyNodeRef, Expr, ExprContext, HasNodeIndex as _, NodeKind};
use ruff_text_size::Ranged as _;
use ryo_language::ByteSpan;
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::TableOrdinal;

/// What the parser's node is to the name rules.
fn class_of(node: AnyNodeRef<'_>) -> NodeClass {
    const CLASSES: &[(NodeKind, NodeClass)] = &[
        (NodeKind::ModModule, NodeClass::Module),
        (NodeKind::ModExpression, NodeClass::Module),
        (NodeKind::StmtFunctionDef, NodeClass::FunctionDef),
        (NodeKind::StmtClassDef, NodeClass::ClassDef),
        (NodeKind::ExprLambda, NodeClass::Lambda),
        (NodeKind::ExprListComp, NodeClass::ListComp),
        (NodeKind::ExprSetComp, NodeClass::SetComp),
        (NodeKind::ExprDictComp, NodeClass::DictComp),
        (NodeKind::ExprGenerator, NodeClass::Generator),
        (NodeKind::Comprehension, NodeClass::Comprehension),
        (NodeKind::ExprName, NodeClass::Name),
        (NodeKind::ExprAttribute, NodeClass::Attribute),
        (NodeKind::Identifier, NodeClass::Identifier),
        (NodeKind::Alias, NodeClass::Alias),
        (NodeKind::Parameter, NodeClass::Parameter),
        (NodeKind::Parameters, NodeClass::Parameters),
        (
            NodeKind::ParameterWithDefault,
            NodeClass::ParameterWithDefault,
        ),
        (
            NodeKind::ExceptHandlerExceptHandler,
            NodeClass::ExceptHandler,
        ),
        (NodeKind::PatternMatchAs, NodeClass::MatchAs),
        (NodeKind::PatternMatchStar, NodeClass::MatchStar),
        (NodeKind::PatternMatchMapping, NodeClass::MatchMapping),
        (NodeKind::TypeParamTypeVar, NodeClass::TypeVar),
        (NodeKind::TypeParamTypeVarTuple, NodeClass::TypeVarTuple),
        (NodeKind::TypeParamParamSpec, NodeClass::ParamSpec),
        (NodeKind::TypeParams, NodeClass::TypeParams),
        (NodeKind::StmtGlobal, NodeClass::Global),
        (NodeKind::StmtNonlocal, NodeClass::Nonlocal),
        (NodeKind::ExprNamed, NodeClass::NamedExpr),
        (NodeKind::StmtTypeAlias, NodeClass::TypeAlias),
        (NodeKind::StmtAnnAssign, NodeClass::AnnAssign),
        (NodeKind::StmtAssign, NodeClass::Assign),
        (NodeKind::StmtImportFrom, NodeClass::ImportFrom),
        (NodeKind::StmtImport, NodeClass::Import),
    ];
    let kind = node.kind();
    for &(entry_kind, class) in CLASSES {
        if entry_kind == kind {
            return class;
        }
    }
    if node.is_statement() {
        NodeClass::Statement
    } else if node.is_expression() {
        NodeClass::Expression
    } else {
        NodeClass::Other
    }
}

/// Clears `model` and `names` while preserving heap capacities for reuse across files.
fn reset_lexical(model: &mut LexicalModel, names: &mut NameTable) {
    names.texts.0.clear();
    names.entries.clear();
    names.slots.fill(NameSlot(0));
    model.nodes = Count::from(0);
    model.class.clear();
    model.scope_of.clear();
    model.name.clear();
    model.usage.clear();
    model.annotation.clear();
    model.declared.clear();
    model.targets.clear();
    model.binders.clear();
    model.deleted.clear();
    model.hazards.clear();
    model.imports.clear();
}

/// Whether the node `child` is the annotation its parent `parent` holds: a function's return annotation, a parameter's or
/// an annotated assignment's annotation.
fn annotation_of(parent: AnyNodeRef<'_>, child: AnyNodeRef<'_>) -> AnnotationMark {
    let matches_child = |expr: &Expr| {
        let candidate = AnyNodeRef::from(expr);
        candidate.range() == child.range() && candidate.kind() == child.kind()
    };
    let held = if let AnyNodeRef::StmtFunctionDef(function) = parent {
        function.returns.as_deref().is_some_and(matches_child)
    } else if let AnyNodeRef::Parameter(parameter) = parent {
        parameter.annotation.as_deref().is_some_and(matches_child)
    } else if let AnyNodeRef::StmtAnnAssign(assignment) = parent {
        matches_child(&assignment.annotation)
    } else {
        false
    };
    if held {
        AnnotationMark::Annotation
    } else {
        AnnotationMark::Plain
    }
}

/// The `model_lexical` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct ModelLexicalService<I, N> {
    /// Selected spelling index.
    names: N,
    /// Recorder shared by all passes.
    instruments: I,
}
impl<I: Instruments, N: InternNamesServicePort> ModelLexicalService<I, N> {
    /// Bind spelling and measurement for one worker.
    pub(super) const fn new(names: N, instruments: I) -> Self {
        Self { names, instruments }
    }
    /// The scope a child of the scope node `parent` is evaluated in: the scope itself for what runs inside it (a definition's body
    /// and type parameters, a lambda's expressions), the scope around it for the rest.
    fn evaluated(
        &self,
        model: &LexicalModel,
        parent: Position,
        parent_class: NodeClass,
        child_class: NodeClass,
    ) -> Position {
        let inside = if matches!(parent_class, NodeClass::FunctionDef | NodeClass::ClassDef) {
            self.syntax_form(child_class) == SyntaxForm::Statement
                || child_class == NodeClass::TypeParams
        } else if parent_class == NodeClass::Lambda {
            self.syntax_form(child_class) == SyntaxForm::Expression
        } else {
            true
        };
        if inside {
            parent
        } else {
            self.scope_at(model, parent)
        }
    }

    /// The comprehension whose first clause is `clause`, when `child` is that clause's iterable: it is evaluated around the
    /// comprehension. Read as `child` opens: the owner's children before `clause` are closed, so their subtree ends are final,
    /// and `clause` is itself a comprehension, so the search ends there at the latest.
    fn first_iterable(
        &self,
        model: &LexicalModel,
        nodes: &[AnyNodeRef<'_>],
        parents: &[Position],
        ends: &[Position],
        clause: Position,
        child: Position,
    ) -> Option<Position> {
        let Some(AnyNodeRef::Comprehension(typed)) =
            nodes.get(usize::from(self.index_of(clause))).copied()
        else {
            return None;
        };
        if self.id_of(&typed.iter) != child {
            return None;
        }
        let owner = parents
            .get(usize::from(self.index_of(clause)))
            .copied()
            .unwrap_or(clause);
        let mut first = Position::from(u32::from(owner).saturating_add(1));
        while first <= clause {
            if self.entry(&model.class, first) == NodeClass::Comprehension {
                return (first == clause).then_some(owner);
            }
            first = ends
                .get(usize::from(self.index_of(first)))
                .copied()
                .unwrap_or(Position::from(u32::from(first).saturating_add(1)));
        }
        None
    }
    /// Reads the node `at` into the model: its name, what it does with it, the annotations it holds, and whether it may define a name.
    fn read(
        &self,
        model: &mut LexicalModel,
        nodes: &[AnyNodeRef<'_>],
        at: Position,
        scope: Position,
    ) {
        let Some(node) = nodes.get(usize::from(self.index_of(at))).copied() else {
            return;
        };
        if let AnyNodeRef::ExprName(name) = node {
            match name.ctx {
                ExprContext::Load | ExprContext::Invalid => {}
                ExprContext::Store => {
                    self.put(&mut model.usage, at, NameUse::Store);
                    model.binders.push(at);
                }
                ExprContext::Del => {
                    self.put(&mut model.usage, at, NameUse::Delete);
                    model.deleted.push(at);
                }
            }
        } else if let AnyNodeRef::ExprAttribute(attribute) = node {
            match attribute.ctx {
                ExprContext::Load | ExprContext::Invalid => {}
                ExprContext::Store => self.put(&mut model.usage, at, NameUse::Store),
                ExprContext::Del => self.put(&mut model.usage, at, NameUse::Delete),
            }
        } else if matches!(
            node,
            AnyNodeRef::StmtFunctionDef(_)
                | AnyNodeRef::Parameter(_)
                | AnyNodeRef::StmtClassDef(_)
                | AnyNodeRef::TypeParamTypeVar(_)
                | AnyNodeRef::TypeParamTypeVarTuple(_)
                | AnyNodeRef::TypeParamParamSpec(_)
        ) {
            model.binders.push(at);
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node
            && handler.name.is_some()
        {
            model.binders.push(at);
        } else if let AnyNodeRef::PatternMatchAs(pattern) = node
            && pattern.name.is_some()
        {
            model.binders.push(at);
        } else if let AnyNodeRef::PatternMatchStar(pattern) = node
            && pattern.name.is_some()
        {
            model.binders.push(at);
        } else if let AnyNodeRef::PatternMatchMapping(pattern) = node
            && pattern.rest.is_some()
        {
            model.binders.push(at);
        } else if let AnyNodeRef::Alias(alias) = node {
            if alias.name.as_str() == <&str>::from(WILDCARD) {
                model.hazards.push(NameHazard {
                    scope,
                    at,
                    name: NO_NAME,
                });
            }
            model.binders.push(at);
        } else {
            // Other node kinds carry no binder, usage, or import hazard.
        }
    }
}
impl<I: Instruments, N: InternNamesServicePort> ModelLexicalServicePort
    for ModelLexicalService<I, N>
{
    fn index_of(&self, at: Position) -> Count {
        Count::from(usize::try_from(u32::from(at)).unwrap_or(usize::MAX))
    }

    fn id_of<'a>(&self, node: impl Into<AnyNodeRef<'a>>) -> Position {
        Position::from(node.into().node_index().load().as_u32().unwrap_or(u32::MAX))
    }

    fn parent_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        tree.parents
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or(at)
    }

    fn subtree_end_of(&self, tree: TypedTree<'_, '_>, at: Position) -> Position {
        tree.ends
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or(Position::from(u32::from(at).saturating_add(1)))
    }

    fn span_of(&self, tree: TypedTree<'_, '_>, at: Position) -> ByteSpan {
        let (start, end) = match self.node_at(tree, at) {
            FoundNode::Present(node) => (
                Offset::from(node.start().to_u32()),
                Offset::from(node.end().to_u32()),
            ),
            FoundNode::Absent => (Offset::from(0), Offset::from(0)),
        };
        ByteSpan { start, end }
    }

    fn node_at<'a>(&self, tree: TypedTree<'_, 'a>, at: Position) -> FoundNode<'a> {
        FoundNode::from(tree.nodes.get(usize::from(self.index_of(at))).copied())
    }

    fn entry<T>(&self, column: &[T], at: Position) -> T
    where
        T: Copy + Default,
    {
        column
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or_default()
    }

    fn put<T>(&self, column: &mut [T], at: Position, value: T) {
        if let Some(slot) = column.get_mut(usize::from(self.index_of(at))) {
            *slot = value;
        }
    }

    fn scope_at(&self, model: &LexicalModel, at: Position) -> Position {
        model
            .scope_of
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or(MODULE)
    }

    fn name_of(&self, model: &LexicalModel, at: Position) -> NameCode {
        model
            .name
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or(NO_NAME)
    }

    fn scope_form(&self, class: NodeClass) -> ScopeOpening {
        if matches!(
            class,
            NodeClass::ListComp | NodeClass::SetComp | NodeClass::DictComp
        ) {
            return ScopeOpening::Opens(ScopeForm::Comprehension);
        }
        if matches!(class, NodeClass::Module) {
            ScopeOpening::Opens(ScopeForm::Module)
        } else if matches!(class, NodeClass::FunctionDef) {
            ScopeOpening::Opens(ScopeForm::Function)
        } else if matches!(class, NodeClass::ClassDef) {
            ScopeOpening::Opens(ScopeForm::Class)
        } else if matches!(class, NodeClass::Lambda) {
            ScopeOpening::Opens(ScopeForm::Lambda)
        } else if matches!(class, NodeClass::Generator) {
            ScopeOpening::Opens(ScopeForm::Generator)
        } else {
            ScopeOpening::NotScope
        }
    }

    fn syntax_form(&self, class: NodeClass) -> SyntaxForm {
        if matches!(
            class,
            NodeClass::Statement
                | NodeClass::FunctionDef
                | NodeClass::ClassDef
                | NodeClass::Global
                | NodeClass::Nonlocal
                | NodeClass::TypeAlias
                | NodeClass::AnnAssign
                | NodeClass::Assign
                | NodeClass::ImportFrom
                | NodeClass::Import
        ) {
            SyntaxForm::Statement
        } else if matches!(
            class,
            NodeClass::Expression
                | NodeClass::Name
                | NodeClass::Attribute
                | NodeClass::Lambda
                | NodeClass::ListComp
                | NodeClass::SetComp
                | NodeClass::DictComp
                | NodeClass::Generator
                | NodeClass::NamedExpr
        ) {
            SyntaxForm::Expression
        } else {
            SyntaxForm::Neither
        }
    }

    fn opened(
        &self,
        model: &mut LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
        origin: AliasOrigin,
    ) {
        let origin = Option::<ImportOrigin>::from(origin);
        let nodes = tree.nodes;
        let parents = tree.parents;
        let ends = tree.ends;
        let Some(node) = nodes.get(usize::from(self.index_of(at))).copied() else {
            return;
        };
        debug_assert_eq!(
            origin.as_ref().map(|import| import.at),
            matches!(node, AnyNodeRef::Alias(_)).then_some(at),
            "import origin must identify exactly the opened alias"
        );
        let class = class_of(node);
        model.class.push(class);
        model.name.push(name);
        model.usage.push(NameUse::Load);
        model.nodes = Count::from(model.class.len());
        let parent = parents
            .get(usize::from(self.index_of(at)))
            .copied()
            .unwrap_or(at);
        if at == MODULE {
            model.annotation.push(AnnotationMark::Plain);
            model.scope_of.push(MODULE);
            return;
        }
        let held = nodes.get(usize::from(self.index_of(parent))).copied();
        let mark = held.map_or(AnnotationMark::Plain, |held| annotation_of(held, node));
        // a function variable's annotation is never evaluated (PEP 526; redo-binding 7ece413c1): the annotated assignment's
        // own scope is a function or a lambda
        let unevaluated = mark == AnnotationMark::Annotation
            && matches!(held, Some(AnyNodeRef::StmtAnnAssign(_)))
            && matches!(
                self.entry(&model.class, self.scope_at(model, parent)),
                NodeClass::FunctionDef | NodeClass::Lambda
            );
        model.annotation.push(if unevaluated {
            AnnotationMark::Unevaluated
        } else {
            mark
        });
        let parent_class = self.entry(&model.class, parent);
        let scope = if parent == MODULE {
            MODULE
        } else if let Some(owner) = (parent_class == NodeClass::Comprehension)
            .then(|| self.first_iterable(model, nodes, parents, ends, parent, at))
            .flatten()
        {
            self.scope_at(model, owner)
        } else if matches!(self.scope_form(parent_class), ScopeOpening::Opens(_)) {
            self.evaluated(model, parent, parent_class, class)
        } else {
            self.scope_at(model, parent)
        };
        model.scope_of.push(scope);
        self.read(model, nodes, at, scope);
        if let (AnyNodeRef::Alias(_), Some(import)) = (node, origin)
            && import.at == at
        {
            model.imports.push(import);
        }
    }
}

impl<I: Instruments, N: InternNamesServicePort> BuildLexicalServicePort
    for ModelLexicalService<I, N>
{
    fn build(&self, model: &mut LexicalModel, names: &mut NameTable, tree: TypedTree<'_, '_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LexicalBuilder.build)
        )));
        reset_lexical(model, names);
        for (index, node) in tree.nodes.iter().copied().enumerate() {
            let at = Position::from(TableOrdinal::from_index(index).0);
            let name = if let AnyNodeRef::ExprName(name) = node {
                self.names.intern(names, NameText::from(name.id.as_str()))
            } else if let AnyNodeRef::ExprAttribute(attribute) = node {
                self.names
                    .intern(names, NameText::from(attribute.attr.as_str()))
            } else if let AnyNodeRef::Identifier(identifier) = node {
                self.names
                    .intern(names, NameText::from(identifier.id.as_str()))
            } else {
                NO_NAME
            };
            let origin = if let AnyNodeRef::Alias(alias) = node {
                let written = alias.name.as_str();
                let head = written.split(DOT).next().unwrap_or_default();
                let parent = self.parent_of(tree, at);
                let (level, module) = if let FoundNode::Present(AnyNodeRef::StmtImportFrom(from)) =
                    self.node_at(tree, parent)
                {
                    (
                        Some(ImportLevel(from.level)),
                        from.module.as_ref().map_or(NO_NAME, |module| {
                            self.names.intern(names, NameText::from(module.as_str()))
                        }),
                    )
                } else {
                    (None, NO_NAME)
                };
                AliasOrigin::Imported(ImportOrigin {
                    at,
                    level,
                    module,
                    name: self.names.intern(names, NameText::from(written)),
                    head: self.names.intern(names, NameText::from(head)),
                    rename: if alias.asname.is_some() {
                        ImportRename::Renamed
                    } else {
                        ImportRename::Kept
                    },
                })
            } else {
                AliasOrigin::NotAlias
            };
            self.opened(model, tree, at, name, origin);
        }
        self.instruments.leave(mark, &[]);
    }
}
