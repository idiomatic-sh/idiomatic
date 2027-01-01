//! Profiled internal lowering service and fluent `Selector` builder.

use super::interface::LowerServicePort;
use super::types::{BoundLowerArena, SelectAffixSide};
use crate::query_builder::schema::{ColumnName, MultiQuerySpec};
use crate::query_builder::types::{
    AstFieldName, BranchCount, ContextAxis, ContextPath, DirectiveArg, FactCondition,
    FactDisjunction, FileFilter, FileFlagFilter, GlobPattern, KindName, KindSelection, LineNumber,
    LineScope, LiteralText, OperatorName, PathQuery, RegexPattern, SetMembership,
    SuppressionPolicy,
};
use crate::select::errors::ArenaLowerError;
use crate::select::types::{
    BoundSelector, Branch, Cond, CondGroup, CountBound, CountInput, EmitField, EmitTarget,
    EmitValue, Flow, GlobScope, IntInput, Kinds, LanguageScope, NodeVar, PropRef, Property, Query,
    RuleScope, Selector, SpanPoint, Stage, StepKey, SyntaxFact, TextInput, ValueMod, VarBinding,
    WrapperStep,
};
use instrumentation::{Instruments, PointName};
use ryo_relations::description::types::{LanguageName, SyntaxProperty};
use ryo_relations::table::types::Count;

mod arena;
mod canon;
mod canon_expr;
mod clause;
mod clause_validate;
mod cross_file;
mod dir_companion;
mod extract;
mod fold;
mod graph;
mod predicates;

/// Measured implementation of `LowerServicePort`.
pub(super) struct LowerService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I: Instruments> LowerService<I> {
    /// Bind caller instrumentation into the internal selector lowering service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LowerServicePort for LowerService<I> {
    fn lower(&self, query: impl Into<Query>) -> Result<MultiQuerySpec, ArenaLowerError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                cross_file::lower_query_multi(query.into())
            })
    }

    fn lower_rule(
        &self,
        query: impl Into<Query>,
        rule_ordinal: Count,
    ) -> Result<MultiQuerySpec, ArenaLowerError> {
        self.instruments
            .measure(PointName::from(module_path!()), || {
                let mut builder = query.into();
                builder.scope = RuleScope::Ordinal(rule_ordinal);
                cross_file::lower_query_multi(builder)
            })
    }
}

impl BoundSelector {
    /// Allocate a fresh unbound `NodeVar` handle on `selector`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fresh_var(mut selector: Selector) -> Self {
        let BoundLowerArena { arena, var } = arena::fresh_arena_var(selector.arena);
        selector.arena = arena;
        Self { selector, var }
    }
    /// Bind the active cursor node of `selector` to a typed `NodeVar` handle.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn bind_cursor(mut selector: Selector) -> Self {
        let cur = selector.arena.cursor;
        let BoundLowerArena { arena, var } = arena::bind_arena_node(selector.arena, cur);
        selector.arena = arena;
        Self { selector, var }
    }
    /// Bind the root node of `selector` to a typed `NodeVar` handle.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn bind_root(mut selector: Selector) -> Self {
        let BoundLowerArena { arena, var } = arena::bind_arena_node(selector.arena, Count::ZERO);
        selector.arena = arena;
        Self { selector, var }
    }
}

impl Selector {
    /// Language starter: bind a registered language first, then narrow forward.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn lang(language: impl Into<TextInput>) -> LanguageScope {
        LanguageScope {
            language: LanguageName::from(language.into().0),
        }
    }
    /// File-glob starter: match files or directories (`trailing '/'`) or narrow forward.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn glob(pattern: impl Into<TextInput>) -> GlobScope {
        predicates::seed_glob(GlobPattern::from(pattern.into().0))
    }
    /// Whole-file starter: inspect raw file bytes without AST parsing.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn contents() -> Self {
        arena::seed_selector(Stage::Contents, FileFilter::any(), KindSelection::Any)
    }
    /// Line starter: inspect source lines across any scope without AST parsing.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn line() -> Self {
        Self::line_in(LineScope::Any)
    }
    /// Scoped line starter: inspect source lines restricted to `scope`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub(crate) fn line_in(scope: LineScope) -> Self {
        arena::seed_selector(Stage::Line(scope), FileFilter::any(), KindSelection::Any)
    }
    /// Line starter: inspect source lines outside any AST node in `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn line_outside(kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::seed_line_outside(kinds.into_iter().map(|k| KindName::from(k.into().0)))
    }
    /// Line starter: inspect source lines inside any AST node in `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn line_inside(kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::seed_line_inside(kinds.into_iter().map(|k| KindName::from(k.into().0)))
    }
    /// AST starter: match one or more syntax node/token kinds.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn ast(kinds: impl Into<Kinds>) -> Self {
        arena::seed_selector(Stage::Ast, FileFilter::any(), kinds.into().selection)
    }
    /// Wildcard target starter for nested `Branch` targets.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn any() -> Self {
        Self::ast(Kinds::wildcard())
    }

    /// Step cursor along any direct `ContextAxis`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub(crate) fn step(self, axis: ContextAxis, kinds: impl Into<Kinds>) -> Self {
        predicates::step_keyed(self, axis, ContextPath::Direct, kinds.into(), StepKey::Auto)
    }
    /// Step cursor into named field `name` (`kind = *`).
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn field(self, name: impl Into<TextInput>) -> Self {
        self.step(
            ContextAxis::Field(AstFieldName::from(name.into().0)),
            Kinds::wildcard(),
        )
    }
    /// Step cursor into named field `name` constrained to `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn field_kind(self, name: impl Into<TextInput>, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Field(AstFieldName::from(name.into().0)), kinds)
    }
    /// Step cursor into direct child matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn child(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Child, kinds)
    }
    /// Step cursor into proper descendant matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn contains(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Contains, kinds)
    }
    /// Step cursor to immediate enclosing parent.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn parent(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Parent, kinds)
    }
    /// Step cursor up to nearest enclosing ancestor matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn nearest(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Nearest, kinds)
    }
    /// Step cursor up to enclosing ancestor matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn ancestor(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Ancestor, kinds)
    }
    /// Step cursor to a following sibling matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn after(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::After, kinds)
    }
    /// Step cursor to a preceding sibling matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn before(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Before, kinds)
    }
    /// Step cursor to immediately preceding sibling or previous line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn prev(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Prev, kinds)
    }
    /// Step cursor to immediately following sibling or next line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn next(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Next, kinds)
    }
    /// Step cursor to an earlier node in prior order matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn prior(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Prior, kinds)
    }
    /// Step cursor to a leading token/trivia immediately before cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn leading(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Leading, kinds)
    }
    /// Step cursor along semantic declaration edge matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn declaration(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Declaration, kinds)
    }
    /// Step cursor along semantic shadowed-binding edge matching `kinds`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn shadowed(self, kinds: impl Into<Kinds>) -> Self {
        self.step(ContextAxis::Shadowed, kinds)
    }
    /// Hash-keyed O(1) following-sibling step sharing `prop` with cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn after_same(self, prop: Property, kinds: impl Into<Kinds>) -> Self {
        arena::step_same(
            self,
            ContextAxis::After,
            prop.into_fact(),
            kinds.into().selection,
        )
    }
    /// Hash-keyed O(1) preceding-sibling step sharing `prop` with cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn before_same(self, prop: Property, kinds: impl Into<Kinds>) -> Self {
        arena::step_same(
            self,
            ContextAxis::Before,
            prop.into_fact(),
            kinds.into().selection,
        )
    }
    /// Hash-keyed O(1) following-sibling step matching explicit `(owner, sibling, prop)`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn after_matching(
        self,
        owner: NodeVar,
        sibling: NodeVar,
        prop: Property,
        kinds: impl Into<Kinds>,
    ) -> Self {
        predicates::step_matching_direct(
            self,
            ContextAxis::After,
            owner,
            sibling,
            prop.into_fact(),
            kinds.into(),
        )
    }
    /// Hash-keyed O(1) preceding-sibling step matching explicit `(owner, sibling, prop)`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn before_matching(
        self,
        owner: NodeVar,
        sibling: NodeVar,
        prop: Property,
        kinds: impl Into<Kinds>,
    ) -> Self {
        predicates::step_matching_direct(
            self,
            ContextAxis::Before,
            owner,
            sibling,
            prop.into_fact(),
            kinds.into(),
        )
    }
    /// Descendant step stopping at `barriers`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn contains_outside(
        self,
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        kinds: impl Into<Kinds>,
    ) -> Self {
        self.contains(kinds).with_outside(barriers)
    }
    /// Ancestor step stopping at `barriers`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn ancestor_outside(
        self,
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        kinds: impl Into<Kinds>,
    ) -> Self {
        self.ancestor(kinds).with_outside(barriers)
    }
    /// Nearest-ancestor step stopping at `barriers`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn nearest_outside(
        self,
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        kinds: impl Into<Kinds>,
    ) -> Self {
        self.nearest(kinds).with_outside(barriers)
    }
    /// Child step unwrapping zero or more `(wrapper_kind, field)` wrappers.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn through(
        self,
        wrapper_kind: impl Into<TextInput>,
        field: impl Into<TextInput>,
        kinds: impl Into<Kinds>,
    ) -> Self {
        self.child(kinds).with_through(wrapper_kind, field)
    }
    /// Constrain the most recently stepped edge to stop at `barriers`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn with_outside(self, barriers: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::set_last_outside(
            self,
            barriers.into_iter().map(|b| KindName::from(b.into().0)),
        )
    }
    /// Constrain the most recently stepped edge to unwrap `(wrapper_kind, field)` wrappers.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn with_through(
        self,
        wrapper_kind: impl Into<TextInput>,
        field: impl Into<TextInput>,
    ) -> Self {
        predicates::set_last_through(
            self,
            KindName::from(wrapper_kind.into().0),
            AstFieldName::from(field.into().0),
        )
    }
    /// Constrain the most recently stepped edge to unwrap any of `wrappers`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn with_through_any(self, wrappers: impl IntoIterator<Item = WrapperStep>) -> Self {
        predicates::set_last_edge_path(self, predicates::wrappers_path(wrappers))
    }

    /// O(1) boundary: current node has no immediately preceding sibling.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn is_first(self) -> Self {
        self.no(Branch::on(ContextAxis::Prev, Self::any()))
    }
    /// O(1) boundary: current node has no immediately following sibling.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn is_last(self) -> Self {
        self.no(Branch::on(ContextAxis::Next, Self::any()))
    }
    /// O(1) boundary: current node is the sole child.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn is_only(self) -> Self {
        self.is_first().is_last()
    }
    /// Attach required side branch at cursor without moving cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn has(self, branch: Branch) -> Self {
        let seal = branch.root_seal;
        arena::graft_branch(self, branch, seal)
    }
    /// Attach absence side branch at cursor without moving cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn no(self, branch: Branch) -> Self {
        arena::graft_branch(self, branch, BranchCount::Absent)
    }
    /// Attach exact counted side branch at cursor without moving cursor.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn count(self, branch: Branch, bound: impl Into<CountBound>) -> Self {
        predicates::graft_counted(self, branch, bound.into())
    }

    /// Attach exact or negated source text predicate across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn text(self, value: impl Into<ValueMod<TextInput>>) -> Self {
        arena::attach_text(self, value.into())
    }
    /// Attach source text membership predicate across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn text_in(self, values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::attach_text_iter(
            self,
            SetMembership::In,
            values.into_iter().map(|v| LiteralText::from(v.into().0)),
        )
    }
    /// Attach negated source text membership predicate across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn text_not_in(self, values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::attach_text_iter(
            self,
            SetMembership::NotIn,
            values.into_iter().map(|v| LiteralText::from(v.into().0)),
        )
    }
    /// Attach exact or negated prefix test across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn starts_with(self, value: impl Into<ValueMod<TextInput>>) -> Self {
        arena::attach_affix(self, SelectAffixSide::Prefix, value.into())
    }
    /// Attach exact or negated suffix test across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn ends_with(self, value: impl Into<ValueMod<TextInput>>) -> Self {
        arena::attach_affix(self, SelectAffixSide::Suffix, value.into())
    }
    /// Attach linear-time regex match or exclusion (`ValueMod::not_`) across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn matches(self, pat: impl Into<ValueMod<TextInput>>) -> Self {
        arena::attach_matches(self, pat.into())
    }
    /// Attach regex capture predicate across `Ast`, `Contents`, and `Line`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn capture(self, pat: impl Into<TextInput>) -> Self {
        predicates::attach_capture(self, RegexPattern::from(pat.into().0))
    }
    /// Attach 1-based line number predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn line_num(self, line: impl Into<CountInput>) -> Self {
        predicates::attach_line_num(self, LineNumber::from(line.into().0))
    }
    /// Require cursor node or line to start at indentation head.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn line_head(self) -> Self {
        predicates::attach_line_head(self)
    }
    /// Attach operator-tag membership predicate on cursor node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn tag(self, tags: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::attach_tag_iter(self, tags.into_iter().map(|t| KindName::from(t.into().0)))
    }
    /// Attach exact or negated operator predicate on cursor node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn op(self, value: impl Into<ValueMod<TextInput>>) -> Self {
        predicates::attach_op(self, value.into())
    }
    /// Attach positive operator-set predicate on cursor node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn op_in(self, ops: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::attach_op_iter(
            self,
            SetMembership::In,
            ops.into_iter().map(|o| OperatorName::from(o.into().0)),
        )
    }
    /// Attach negated operator-set predicate on cursor node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn exclude_op(self, ops: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        predicates::attach_op_iter(
            self,
            SetMembership::NotIn,
            ops.into_iter().map(|o| OperatorName::from(o.into().0)),
        )
    }
    /// Attach exact or `ValueMod` text syntax-property predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact_text(self, property: SyntaxFact, value: impl Into<ValueMod<TextInput>>) -> Self {
        predicates::attach_fact_text(self, SyntaxProperty::from(property), value.into())
    }
    /// Alias for [`Selector::fact_text`].
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact(self, property: SyntaxFact, value: impl Into<ValueMod<TextInput>>) -> Self {
        self.fact_text(property, value)
    }
    /// Attach positive text-set syntax-property predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact_in(
        self,
        property: SyntaxFact,
        values: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        predicates::attach_fact_iter(
            self,
            SyntaxProperty::from(property),
            SetMembership::In,
            values.into_iter().map(|v| LiteralText::from(v.into().0)),
        )
    }
    /// Attach negated text-set syntax-property predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact_not_in(
        self,
        property: SyntaxFact,
        values: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        predicates::attach_fact_iter(
            self,
            SyntaxProperty::from(property),
            SetMembership::NotIn,
            values.into_iter().map(|v| LiteralText::from(v.into().0)),
        )
    }
    /// Attach exact or `ValueMod` numeric syntax-property predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact_num(self, property: SyntaxFact, value: impl Into<ValueMod<IntInput>>) -> Self {
        predicates::attach_fact_num(self, SyntaxProperty::from(property), value.into())
    }
    /// Attach regex match or exclusion syntax-property predicate on cursor node or line.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn fact_matches(self, property: SyntaxFact, pat: impl Into<ValueMod<TextInput>>) -> Self {
        predicates::attach_fact_matches(self, SyntaxProperty::from(property), pat.into())
    }

    /// Add an inclusion path glob filter.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn path_glob(mut self, pattern: impl Into<TextInput>) -> Self {
        self.files
            .path_globs
            .push(GlobPattern::from(pattern.into().0));
        self
    }
    /// Exclude files matching `glob` before reading contents.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn exclude(mut self, glob: impl Into<TextInput>) -> Self {
        self.files
            .exclude_path_globs
            .push(GlobPattern::from(glob.into().0));
        self
    }
    /// Require file path to match regex `pat`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn path_matches(mut self, pat: impl Into<TextInput>) -> Self {
        self.files
            .path_matches
            .push(RegexPattern::from(pat.into().0));
        self
    }
    /// Forbid file path from matching regex `pat`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn path_excludes(mut self, pat: impl Into<TextInput>) -> Self {
        self.files
            .path_excludes
            .push(RegexPattern::from(pat.into().0));
        self
    }
    /// Require file path to start with `prefix`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn path_prefix(mut self, prefix: impl Into<TextInput>) -> Self {
        self.files
            .path_prefixes
            .push(LiteralText::from(prefix.into().0));
        self
    }
    /// Require file path to end with `suffix`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn path_suffix(mut self, suffix: impl Into<TextInput>) -> Self {
        self.files
            .path_suffixes
            .push(LiteralText::from(suffix.into().0));
        self
    }
    /// Require module path to match `pattern`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn module_glob(mut self, pattern: impl Into<TextInput>) -> Self {
        self.files
            .module_globs
            .push(GlobPattern::from(pattern.into().0));
        self
    }
    /// Require the executable permission bit on matched files.
    #[must_use = "chain Selector"]
    pub const fn require_executable(mut self) -> Self {
        self.files.executable = FileFlagFilter::Required;
        self
    }
    /// Forbid the executable permission bit on matched files.
    #[must_use = "chain Selector"]
    pub const fn forbid_executable(mut self) -> Self {
        self.files.executable = FileFlagFilter::Forbidden;
        self
    }
    /// Require the readable permission bit on matched files.
    #[must_use = "chain Selector"]
    pub const fn require_readable(mut self) -> Self {
        self.files.readable = FileFlagFilter::Required;
        self
    }
    /// Forbid the readable permission bit on matched files.
    #[must_use = "chain Selector"]
    pub const fn forbid_readable(mut self) -> Self {
        self.files.readable = FileFlagFilter::Forbidden;
        self
    }
    /// Require companion file `name` inside a matched directory (`glob(".../")`).
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn has_file(mut self, name: impl Into<TextInput>) -> Self {
        self.dir_has_files.push(LiteralText::from(name.into().0));
        self
    }
    /// Forbid companion file `name` inside a matched directory (`glob(".../")`).
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn no_file(mut self, name: impl Into<TextInput>) -> Self {
        self.dir_no_files.push(LiteralText::from(name.into().0));
        self
    }

    /// Bind active cursor node to `var` without marking `var` as branch-local.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn bind(self, var: NodeVar) -> Self {
        predicates::bind_cursor_var(self, var)
    }
    /// Emit `var`'s span instead of root.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit(mut self, var: NodeVar) -> Self {
        self.emit_target = EmitTarget::Var(var);
        self
    }
    /// Emit inclusive hull span covering `start` through `end`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn span(mut self, start: NodeVar, end: NodeVar) -> Self {
        self.emit_target = EmitTarget::Span(start, end);
        self
    }
    /// Emit arbitrary `(start, end)` [`SpanPoint`] bounds anchored at `primary`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_range(self, primary: NodeVar, start: SpanPoint, end: SpanPoint) -> Self {
        predicates::set_emit_range(self, primary, start, end)
    }
    /// Emit span `[start.start, end.end)` anchored at `primary`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_span(self, primary: NodeVar, start: NodeVar, end: NodeVar) -> Self {
        predicates::set_emit_range(self, primary, SpanPoint::Start(start), SpanPoint::End(end))
    }
    /// Emit full line range `[start.line_start, end.next_line)` anchored at `primary`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_line_range(self, primary: NodeVar, start: NodeVar, end: NodeVar) -> Self {
        predicates::set_emit_range(
            self,
            primary,
            SpanPoint::LineStart(start),
            SpanPoint::NextLine(end),
        )
    }
    /// Emit the earliest surviving range per source identity anchored at root.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_first(mut self) -> Self {
        self.emit_target = EmitTarget::First;
        self
    }
    /// Emit the earliest surviving range per source identity anchored at `var`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_first_var(mut self, var: NodeVar) -> Self {
        self.emit_target = EmitTarget::FirstVar(var);
        self
    }
    /// Emit the full source line containing the root node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_line(mut self) -> Self {
        self.emit_target = EmitTarget::FullLine;
        self
    }
    /// Emit the full source line containing `var`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn emit_line_var(mut self, var: NodeVar) -> Self {
        self.emit_target = EmitTarget::LineVar(var);
        self
    }
    /// Emit `primary`'s span deduplicated by `key`'s witness identity.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn keyed(mut self, primary: NodeVar, key: NodeVar) -> Self {
        self.emit_target = EmitTarget::Keyed { primary, key };
        self
    }
    /// Project an extra named payload field onto findings.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn with_field(mut self, name: impl Into<TextInput>, value: impl Into<EmitValue>) -> Self {
        self.payload_fields.push(EmitField {
            name: ColumnName::from(name.into().0),
            value: value.into(),
        });
        self
    }

    /// Attach a per-arm suppression policy.
    #[must_use = "chain the returned selector or pass to Query"]
    pub(crate) fn suppress(mut self, policy: SuppressionPolicy) -> Self {
        self.suppression = policy;
        self
    }
    /// Suppress findings covered by scoped attribute `argument` on the finding range.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn suppress_scoped(self, argument: impl Into<TextInput>) -> Self {
        self.suppress(predicates::scoped_suppression(
            DirectiveArg::from(argument.into().0),
            VarBinding::Unbound,
        ))
    }
    /// Suppress findings covered by scoped attribute `argument` on `binding`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn suppress_scoped_on(self, argument: impl Into<TextInput>, binding: NodeVar) -> Self {
        self.suppress(predicates::scoped_suppression(
            DirectiveArg::from(argument.into().0),
            VarBinding::Bound(binding),
        ))
    }
    /// Suppress findings matching pack-defined comment directives.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn suppress_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(predicates::comments_suppression(
            rules.into_iter().map(|r| LiteralText::from(r.into().0)),
            RegexPattern::from(directive.into().0),
            RegexPattern::from(entry.into().0),
        ))
    }
    /// Audit unused or duplicate comment directives.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn suppress_audit_comments(
        self,
        rules: impl IntoIterator<Item = impl Into<TextInput>>,
        directive: impl Into<TextInput>,
        entry: impl Into<TextInput>,
    ) -> Self {
        self.suppress(predicates::audit_comments_suppression(
            rules.into_iter().map(|r| LiteralText::from(r.into().0)),
            RegexPattern::from(directive.into().0),
            RegexPattern::from(entry.into().0),
        ))
    }
    /// Require control-flow region anchored at `var` to satisfy fluent [`Flow`].
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn flow(self, var: NodeVar, flow: Flow) -> Self {
        predicates::attach_flow_path(self, var, flow.inner)
    }
    /// Require control-flow region anchored at `var` to have a void/implicit fallthrough path.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn flow_void(self, var: NodeVar) -> Self {
        predicates::attach_flow_path(self, var, PathQuery::Void)
    }
    /// Attach a fluent [`Cond`] onto the active cursor node.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn check(self, cond: Cond) -> Self {
        self.cond(cond.inner)
    }
    /// Attach a fluent [`CondGroup`] onto the clause.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn check_any(self, group: CondGroup) -> Self {
        self.or_group(group.inner)
    }
    /// Compare `self_prop` on cursor node against a previously captured `PropRef`.
    #[must_use = "chain the returned selector or pass to Query"]
    pub fn prop_is(self, self_prop: Property, other: impl Into<ValueMod<PropRef>>) -> Self {
        predicates::attach_prop_is(self, self_prop.into_fact(), other.into())
    }
    /// Attach a node-owned `FactCondition` eligible for inline self-node folding during lowering.
    #[must_use = "chain the returned selector or pass to Query"]
    pub(crate) fn cond(mut self, condition: FactCondition) -> Self {
        if let Some(node) = self.arena.nodes.get_mut(self.arena.cursor.0) {
            node.conds.push(condition);
        }
        self
    }
    /// Attach a disjunctive clause-level `FactDisjunction` (`where` OR-group).
    #[must_use = "chain the returned selector or pass to Query"]
    pub(crate) fn or_group(mut self, group: FactDisjunction) -> Self {
        self.or_groups.push(group);
        self
    }
}
