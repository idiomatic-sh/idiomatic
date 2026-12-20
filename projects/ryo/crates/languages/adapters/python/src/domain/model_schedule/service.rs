//! The `schedule` service of the model: bound to the provider's semantic operations. One walk of the parser's nodes in
//! the language's evaluation order writes the steps.
use super::interface::ModelScheduleServicePort;
use super::types::ScheduleSource;
use crate::domain::model::types::{
    BindingAction, BindingAnnotationTiming, BindingPhase, BindingPhaseKind, BindingSchedule,
    BindingStep,
};
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_lexical::constants::MODULE;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{AnnotationMark, NameUse, NodeClass, SyntaxForm};
use ruff_python_ast::{AnyNodeRef, Comprehension, Expr, Stmt};
use ryo_language::Count;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::Position;

/// Writes one step.
fn push(model: &mut BindingSchedule, at: Position, phase: Position, action: BindingAction) {
    model.steps.push(BindingStep {
        occurrence: at,
        phase,
        action,
    });
}

/// The first child of the node `at`; the node's subtree end when it has none.
fn first_child(at: Position) -> Position {
    Position::from(u32::from(at).saturating_add(1))
}

/// Bound schedule pass for a whole file.
#[derive(Clone, Debug)]
pub(super) struct ModelScheduleService<I, L, D> {
    /// Lexical operations.
    lexical: L,
    /// Definition lookup.
    definitions: D,
    /// Kit selected by the provider.
    instruments: I,
}
impl<I: Instruments, L: ModelLexicalServicePort, D: ModelDefinitionsServicePort>
    ModelScheduleService<I, L, D>
{
    /// Bind the provider's semantic operations and measuring kit.
    #[must_use = "returns the bound schedule pass"]
    pub(super) const fn new(lexical: L, definitions: D, instruments: I) -> Self {
        Self {
            lexical,
            definitions,
            instruments,
        }
    }

    /// Records the phase the position `at` is evaluated in; a later visit (a deferred phase's own walk)
    /// overwrites the first.
    fn record(&self, model: &mut BindingSchedule, at: Position, phase: Position) {
        let place = usize::from(self.lexical.index_of(at));
        if model.region.len() <= place {
            model.region.resize(place + 1, Position::from(u32::MAX));
        }
        if let Some(slot) = model.region.get_mut(place) {
            *slot = phase;
        }
    }

    /// Walks one expression.
    fn walk_expression(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        expression: &Expr,
        phase: Position,
    ) {
        self.walk(model, source, self.lexical.id_of(expression), phase);
    }

    /// Walks the statements of a body, in order.
    fn walk_body(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        body: &[Stmt],
        phase: Position,
    ) {
        for statement in body {
            self.walk(model, source, self.lexical.id_of(statement), phase);
        }
    }

    /// Walks every child of the node `at`, in source order.
    fn walk_children(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        let end = self.lexical.subtree_end_of(source.tree, at);
        let mut child = first_child(at);
        while child < end {
            self.walk(model, source, child, phase);
            child = self.lexical.subtree_end_of(source.tree, child);
        }
    }

    /// Walks the expressions under `at` that run before a callable is entered: its defaults and annotations.
    fn parameter_values(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        self.record(model, at, phase);
        if self
            .lexical
            .syntax_form(self.lexical.entry(&source.lexical.class, at))
            == SyntaxForm::Expression
        {
            self.walk(model, source, at, phase);
            return;
        }
        let end = self.lexical.subtree_end_of(source.tree, at);
        let mut child = first_child(at);
        while child < end {
            self.parameter_values(model, source, child, phase);
            child = self.lexical.subtree_end_of(source.tree, child);
        }
    }

    /// Binds the parameters under `at`: they are bound when the body is entered.
    fn parameters(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        let class = self.lexical.entry(&source.lexical.class, at);
        if class == NodeClass::Parameter {
            self.record(model, at, phase);
            push(model, at, phase, BindingAction::Bind);
            return;
        }
        if self.lexical.syntax_form(class) == SyntaxForm::Expression {
            return;
        }
        let end = self.lexical.subtree_end_of(source.tree, at);
        let mut child = first_child(at);
        while child < end {
            self.parameters(model, source, child, phase);
            child = self.lexical.subtree_end_of(source.tree, child);
        }
    }

    /// Walks a comprehension: its first iterable where it stands, then its body, now or (a generator's) in a later phase.
    fn comprehension(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        generators: &[Comprehension],
        phase: Position,
        kind: Option<BindingPhaseKind>,
    ) {
        if let Some(first) = generators.first() {
            self.walk_expression(model, source, &first.iter, phase);
        }
        if let Some(kind) = kind {
            model.phases.push(BindingPhase {
                root: at,
                parent: phase,
                kind,
            });
            return;
        }
        self.comprehension_body(model, source, at, phase);
    }

    /// Walks the body of the comprehension `at`: its clauses after the first iterable, then its results; it may run no time at all.
    fn comprehension_body(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        let crate::domain::node::types::FoundNode::Present(node) =
            self.lexical.node_at(source.tree, at)
        else {
            return;
        };
        push(model, at, phase, BindingAction::BeginAlternatives);
        let (generators, results): (&[Comprehension], [Option<&Expr>; 2]) =
            if let AnyNodeRef::ExprListComp(typed) = node {
                (&typed.generators, [Some(&*typed.elt), None])
            } else if let AnyNodeRef::ExprSetComp(typed) = node {
                (&typed.generators, [Some(&*typed.elt), None])
            } else if let AnyNodeRef::ExprGenerator(typed) = node {
                (&typed.generators, [Some(&*typed.elt), None])
            } else if let AnyNodeRef::ExprDictComp(typed) = node {
                (
                    &typed.generators,
                    [typed.key.as_deref(), Some(&*typed.value)],
                )
            } else {
                (&[], [None, None])
            };
        for (number, clause) in generators.iter().enumerate() {
            if number != 0 {
                self.walk_expression(model, source, &clause.iter, phase);
            }
            self.walk_expression(model, source, &clause.target, phase);
            for condition in &clause.ifs {
                self.walk_expression(model, source, condition, phase);
            }
        }
        for result in results.into_iter().flatten() {
            self.walk_expression(model, source, result, phase);
        }
        push(model, at, phase, BindingAction::NextAlternative);
        push(model, at, phase, BindingAction::EndAlternatives);
    }

    /// Walks a function or a lambda where it stands: everything but its body (decorators, type parameters, defaults, annotations),
    /// then the function's own binding; its body is a later phase.
    fn callable(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        let crate::domain::node::types::FoundNode::Present(node) =
            self.lexical.node_at(source.tree, at)
        else {
            return;
        };
        let body = if let AnyNodeRef::StmtFunctionDef(function) = node {
            function.body.first().map(|stmt| self.lexical.id_of(stmt))
        } else if let AnyNodeRef::ExprLambda(lambda) = node {
            Some(self.lexical.id_of(&*lambda.body))
        } else {
            None
        };
        let end = self.lexical.subtree_end_of(source.tree, at);
        let mut child = first_child(at);
        while child < end && Some(child) != body {
            self.parameter_values(model, source, child, phase);
            child = self.lexical.subtree_end_of(source.tree, child);
        }
        if self.lexical.entry(&source.lexical.class, at) == NodeClass::FunctionDef {
            push(model, at, phase, BindingAction::Bind);
        }
        model.phases.push(BindingPhase {
            root: at,
            parent: phase,
            kind: BindingPhaseKind::Callable,
        });
    }

    /// Walks control-flow statements (`if`, `match`, `for`, `while`, `try`, `except`) in evaluation order; returns whether handled.
    fn walk_control_flow(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        node: AnyNodeRef<'_>,
        at: Position,
        phase: Position,
    ) -> Flag {
        if let AnyNodeRef::StmtIf(statement) = node {
            self.walk_expression(model, source, &statement.test, phase);
            push(model, at, phase, BindingAction::BeginAlternatives);
            self.walk_body(model, source, &statement.body, phase);
            for clause in &statement.elif_else_clauses {
                push(model, at, phase, BindingAction::NextAlternative);
                self.walk(model, source, self.lexical.id_of(clause), phase);
            }
            if statement
                .elif_else_clauses
                .last()
                .is_none_or(|clause| clause.test.is_some())
            {
                push(model, at, phase, BindingAction::NextAlternative);
            }
            push(model, at, phase, BindingAction::EndAlternatives);
        } else if let AnyNodeRef::StmtMatch(statement) = node {
            self.walk_expression(model, source, &statement.subject, phase);
            push(model, at, phase, BindingAction::BeginAlternatives);
            for case in &statement.cases {
                self.walk(model, source, self.lexical.id_of(case), phase);
                push(model, at, phase, BindingAction::NextAlternative);
            }
            push(model, at, phase, BindingAction::EndAlternatives);
        } else if let AnyNodeRef::StmtFor(statement) = node {
            self.walk_expression(model, source, &statement.iter, phase);
            push(model, at, phase, BindingAction::BeginAlternatives);
            self.walk_expression(model, source, &statement.target, phase);
            self.walk_body(model, source, &statement.body, phase);
            push(model, at, phase, BindingAction::NextAlternative);
            push(model, at, phase, BindingAction::EndAlternatives);
            self.walk_body(model, source, &statement.orelse, phase);
        } else if let AnyNodeRef::StmtWhile(statement) = node {
            self.walk_expression(model, source, &statement.test, phase);
            push(model, at, phase, BindingAction::BeginAlternatives);
            self.walk_body(model, source, &statement.body, phase);
            push(model, at, phase, BindingAction::NextAlternative);
            push(model, at, phase, BindingAction::EndAlternatives);
            self.walk_body(model, source, &statement.orelse, phase);
        } else if let AnyNodeRef::StmtTry(statement) = node {
            push(model, at, phase, BindingAction::BeginAlternatives);
            self.walk_body(model, source, &statement.body, phase);
            self.walk_body(model, source, &statement.orelse, phase);
            for handler in &statement.handlers {
                push(model, at, phase, BindingAction::NextAlternative);
                self.walk(model, source, self.lexical.id_of(handler), phase);
            }
            push(model, at, phase, BindingAction::EndAlternatives);
            self.walk_body(model, source, &statement.finalbody, phase);
        } else if let AnyNodeRef::ExceptHandlerExceptHandler(handler) = node {
            if let Some(caught) = &handler.type_ {
                self.walk_expression(model, source, caught, phase);
            }
            let named = matches!(
                self.definitions.definition_of(source.definitions, at),
                crate::domain::model_definitions::types::FoundDefinition::Defined(_)
            );
            if named {
                push(model, at, phase, BindingAction::Bind);
            }
            self.walk_body(model, source, &handler.body, phase);
            if named {
                push(model, at, phase, BindingAction::Cleanup);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Walks assignments, conditional expressions, and boolean chains; returns whether handled.
    fn walk_assignment_or_branch(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        node: AnyNodeRef<'_>,
        at: Position,
        phase: Position,
    ) -> Flag {
        if let AnyNodeRef::StmtAssign(statement) = node {
            self.walk_expression(model, source, &statement.value, phase);
            for target in &statement.targets {
                self.walk_expression(model, source, target, phase);
            }
        } else if let AnyNodeRef::ExprNamed(expression) = node {
            self.walk_expression(model, source, &expression.value, phase);
            self.walk_expression(model, source, &expression.target, phase);
        } else if let AnyNodeRef::StmtAnnAssign(statement) = node {
            if let Some(value) = &statement.value {
                self.walk_expression(model, source, value, phase);
            }
            self.walk_expression(model, source, &statement.annotation, phase);
            if statement.value.is_none() && statement.target.is_name_expr() {
                push(
                    model,
                    self.lexical.id_of(&*statement.target),
                    phase,
                    BindingAction::Annotation,
                );
            } else {
                self.walk_expression(model, source, &statement.target, phase);
            }
        } else if let AnyNodeRef::StmtAugAssign(statement) = node {
            if statement.target.is_name_expr() {
                push(
                    model,
                    self.lexical.id_of(&*statement.target),
                    phase,
                    BindingAction::Read,
                );
            } else {
                self.walk_expression(model, source, &statement.target, phase);
            }
            self.walk_expression(model, source, &statement.value, phase);
            self.walk_expression(model, source, &statement.target, phase);
        } else if let AnyNodeRef::ExprIf(expression) = node {
            self.walk_expression(model, source, &expression.test, phase);
            push(model, at, phase, BindingAction::BeginAlternatives);
            self.walk_expression(model, source, &expression.body, phase);
            push(model, at, phase, BindingAction::NextAlternative);
            self.walk_expression(model, source, &expression.orelse, phase);
            push(model, at, phase, BindingAction::EndAlternatives);
        } else if let AnyNodeRef::ExprBoolOp(expression) = node {
            let mut values = expression.values.iter();
            if let Some(first) = values.next() {
                self.walk_expression(model, source, first, phase);
            }
            for value in values {
                push(model, at, phase, BindingAction::BeginAlternatives);
                self.walk_expression(model, source, value, phase);
                push(model, at, phase, BindingAction::NextAlternative);
                push(model, at, phase, BindingAction::EndAlternatives);
            }
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Walks expressions, assignments, comprehensions, and leaf nodes with custom evaluation order; returns whether handled.
    fn walk_special(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        node: AnyNodeRef<'_>,
        at: Position,
        phase: Position,
    ) -> Flag {
        if self.walk_assignment_or_branch(model, source, node, at, phase) == Flag::Raised {
            return Flag::Raised;
        }
        if matches!(
            node,
            AnyNodeRef::StmtFunctionDef(_) | AnyNodeRef::ExprLambda(_)
        ) {
            self.callable(model, source, at, phase);
        } else if matches!(node, AnyNodeRef::StmtClassDef(_)) {
            self.walk_children(model, source, at, phase);
            push(model, at, phase, BindingAction::Bind);
        } else if let AnyNodeRef::ExprGenerator(typed) = node {
            self.comprehension(
                model,
                source,
                at,
                &typed.generators,
                phase,
                Some(BindingPhaseKind::Generator),
            );
        } else if let AnyNodeRef::ExprListComp(typed) = node {
            self.comprehension(model, source, at, &typed.generators, phase, None);
        } else if let AnyNodeRef::ExprSetComp(typed) = node {
            self.comprehension(model, source, at, &typed.generators, phase, None);
        } else if let AnyNodeRef::ExprDictComp(typed) = node {
            self.comprehension(model, source, at, &typed.generators, phase, None);
        } else if matches!(node, AnyNodeRef::ExprName(_)) {
            let action = match self.lexical.entry(&source.lexical.usage, at) {
                NameUse::Load => BindingAction::Read,
                NameUse::Store => BindingAction::Bind,
                NameUse::Delete => BindingAction::Delete,
            };
            push(model, at, phase, action);
        } else if matches!(node, AnyNodeRef::StmtGlobal(_)) {
            push(model, at, phase, BindingAction::Global);
        } else if matches!(node, AnyNodeRef::StmtNonlocal(_)) {
            push(model, at, phase, BindingAction::Nonlocal);
        } else if matches!(node, AnyNodeRef::Parameter(_)) {
            self.parameter_values(model, source, at, phase);
        } else {
            return Flag::Lowered;
        }
        Flag::Raised
    }

    /// Walks the node `at` in the language's evaluation order.
    fn walk(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        at: Position,
        phase: Position,
    ) {
        let crate::domain::node::types::FoundNode::Present(node) =
            self.lexical.node_at(source.tree, at)
        else {
            return;
        };
        self.record(model, at, phase);
        let mark = self.lexical.entry(&source.lexical.annotation, at);
        let deferred = source.timing == BindingAnnotationTiming::Deferred
            && mark == AnnotationMark::Annotation;
        if at != phase && (deferred || mark == AnnotationMark::Unevaluated) {
            model.phases.push(BindingPhase {
                root: at,
                parent: phase,
                kind: BindingPhaseKind::Type,
            });
            return;
        }
        if self.walk_control_flow(model, source, node, at, phase) == Flag::Raised
            || self.walk_special(model, source, node, at, phase) == Flag::Raised
        {
            return;
        }
        self.walk_children(model, source, at, phase);
        if matches!(
            self.definitions.definition_of(source.definitions, at),
            crate::domain::model_definitions::types::FoundDefinition::Defined(_)
        ) {
            push(model, at, phase, BindingAction::Bind);
        }
    }

    /// Walks the body of the later phase `task`.
    fn later(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        task: BindingPhase,
    ) {
        match task.kind {
            BindingPhaseKind::Generator => {
                return self.comprehension_body(model, source, task.root, task.root);
            }
            BindingPhaseKind::Type => return self.walk(model, source, task.root, task.root),
            BindingPhaseKind::Callable => {}
        }
        let crate::domain::node::types::FoundNode::Present(node) =
            self.lexical.node_at(source.tree, task.root)
        else {
            return;
        };
        if let AnyNodeRef::StmtFunctionDef(function) = node {
            self.parameters(
                model,
                source,
                self.lexical.id_of(&*function.parameters),
                task.root,
            );
            self.walk_body(model, source, &function.body, task.root);
        } else if let AnyNodeRef::ExprLambda(lambda) = node {
            if let Some(typed) = &lambda.parameters {
                self.parameters(model, source, self.lexical.id_of(&**typed), task.root);
            }
            self.walk_expression(model, source, &lambda.body, task.root);
        } else {
            // Non-callable phases were handled above.
        }
    }

    /// Writes every later phase not yet written, in the order they were defined: a phase may define more.
    fn drain(
        &self,
        model: &mut BindingSchedule,
        source: ScheduleSource<'_, '_, '_>,
        next: &mut Count,
    ) {
        while let Some(task) = model.phases.get(usize::from(*next)).copied() {
            *next = Count::from(usize::from(*next).saturating_add(1_usize));
            push(model, task.root, task.root, BindingAction::BeginPhase);
            self.later(model, source, task);
            push(model, task.root, task.root, BindingAction::EndPhase);
        }
    }

    /// The finished phase the expression of the string at `host` inherits: the embedded segment that holds the string, or the
    /// nearest scope around it that is a phase (the module, a callable, a generator).
    fn enclosing_phase(&self, source: ScheduleSource<'_, '_, '_>, host: Position) -> Position {
        let held = source.tree.segments.iter().find(|segment| {
            segment.first <= host && host < self.lexical.subtree_end_of(source.tree, segment.first)
        });
        if let Some(segment) = held {
            return segment.first;
        }
        let mut scope = self.lexical.scope_at(source.lexical, host);
        loop {
            if scope == MODULE
                || matches!(
                    self.lexical.entry(&source.lexical.class, scope),
                    NodeClass::FunctionDef | NodeClass::Lambda | NodeClass::Generator
                )
            {
                return scope;
            }
            scope = self.lexical.scope_at(source.lexical, scope);
        }
    }
}
impl<I: Instruments, L: ModelLexicalServicePort, D: ModelDefinitionsServicePort>
    ModelScheduleServicePort for ModelScheduleService<I, L, D>
{
    fn build(&self, model: &mut BindingSchedule, source: ScheduleSource<'_, '_, '_>) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModelScheduleService.build)
        )));
        model.steps.clear();
        model.phases.clear();
        model.region.clear();
        model.annotations = source.timing;
        push(model, MODULE, MODULE, BindingAction::BeginPhase);
        self.walk(model, source, MODULE, MODULE);
        push(model, MODULE, MODULE, BindingAction::EndPhase);
        let mut next = Count::from(0_usize);
        self.drain(model, source, &mut next);
        // The expression of a string the language reads as a type runs after the file's own schedule, a phase of its own that
        // inherits the finished phase around its string; the segments stand parent first.
        for segment in source.tree.segments {
            model.phases.push(BindingPhase {
                root: segment.first,
                parent: self.enclosing_phase(source, segment.host),
                kind: BindingPhaseKind::Type,
            });
            self.drain(model, source, &mut next);
        }
        self.instruments.leave(mark, &[]);
    }
}
