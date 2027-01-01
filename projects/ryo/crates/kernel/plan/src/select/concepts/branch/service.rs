//! Profiled `BranchServicePort` implementation and fluent `Branch` and `WrapperStep` builders.

use super::interface::BranchServicePort;
use crate::query_builder::types::{
    AstFieldName, BranchCount, ContextAxis, ContextPath, FactProperty, KindName, KindSelection,
    LiteralText, NodeTest, OperatorName, WrapperBranch, WrapperField,
};
use crate::select::types::{
    BoundBranch, Branch, BranchRootKey, Cond, CondGroup, CountBound, CountInput, IntInput, Kinds,
    NodeVar, PropRef, Property, Selector, StepKey, StepNode, SyntaxFact, TextInput, ValueMod,
    VarBinding, WrapperStep,
};
use instrumentation::{Instruments, PointName};
use ryo_relations::table::types::Count;

/// Measured implementation of `BranchServicePort`.
pub(super) struct BranchService<I> {
    /// Exclusive measurement kit injected at construction.
    instruments: I,
}

impl<I> BranchService<I>
where
    I: Instruments,
{
    /// Bind caller instrumentation into the branch grafting service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> BranchServicePort for BranchService<I>
where
    I: Instruments,
{
    fn graft(&self, selector: Selector, branch: Branch, seal: BranchCount) -> Selector {
        self.instruments
            .measure(PointName::from(module_path!()), || match seal {
                BranchCount::Absent => selector.no(branch),
                BranchCount::Exists => selector.has(branch.seal(BranchCount::Exists)),
                BranchCount::First => selector.has(branch.first()),
                BranchCount::Last => selector.has(branch.last()),
                BranchCount::Count(n) => {
                    selector.count(branch, CountBound::Exact(CountInput(usize::from(n))))
                }
                BranchCount::MoreThan(n) => {
                    selector.count(branch, CountBound::MoreThan(CountInput(usize::from(n))))
                }
            })
    }
}

impl Kinds {
    /// Match a single concrete AST node or token kind.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn one(kind: impl Into<TextInput>) -> Self {
        Self {
            selection: KindSelection::Only(vec![KindName::from(kind.into().0)]),
        }
    }
    /// Match any of the listed AST node or token kinds.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn any_of(kinds: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        Self {
            selection: KindSelection::Only(
                kinds
                    .into_iter()
                    .map(|k| KindName::from(k.into().0))
                    .collect(),
            ),
        }
    }
    /// Match any kind (valid on nested edges; rejected on AST roots).
    #[must_use = "attach the returned branch or wrapper value"]
    pub const fn wildcard() -> Self {
        Self {
            selection: KindSelection::Any,
        }
    }
    /// Match every kind except `excluded` (valid on nested edges; rejected on AST roots).
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn not_(excluded: impl Into<TextInput>) -> Self {
        Self {
            selection: KindSelection::Except(vec![KindName::from(excluded.into().0)]),
        }
    }
    /// Match every kind except those in `excluded` (valid on nested edges; rejected on AST roots).
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn not_any(excluded: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        Self {
            selection: KindSelection::Except(
                excluded
                    .into_iter()
                    .map(|k| KindName::from(k.into().0))
                    .collect(),
            ),
        }
    }
}

impl CountBound {
    /// Zero matching targets (`BranchCount::Absent`).
    #[must_use = "attach the returned branch or wrapper value"]
    pub const fn zero() -> Self {
        Self::Zero
    }
    /// At least one matching target (`BranchCount::Exists`).
    #[must_use = "attach the returned branch or wrapper value"]
    pub const fn at_least_one() -> Self {
        Self::AtLeastOne
    }
    /// Exact target count (`= n`).
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn exact(n: impl Into<CountInput>) -> Self {
        Self::Exact(n.into())
    }
    /// Strictly more than `n` targets (`> n`).
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn more_than(n: impl Into<CountInput>) -> Self {
        Self::MoreThan(n.into())
    }
}

/// Replace one promoted branch-local `NodeVar` inside a `StepNode`.
fn replace_branch_node_var(mut node: StepNode, old: NodeVar, fresh: NodeVar) -> StepNode {
    if node.binding == VarBinding::Bound(old) {
        node.binding = VarBinding::Bound(fresh);
    }
    for join in &mut node.joins {
        if join.other == old {
            join.other = fresh;
        }
    }
    node
}

/// Bind node `idx` of `branch` with a 128-bit random auto-bound `NodeVar` that survives grafting (canonicalized deterministically during lowering).
fn bind_branch_node(mut branch: Branch, idx: Count) -> BoundBranch {
    let existing = match branch.target.arena.nodes.get(idx.0) {
        Some(node) => node.binding,
        None => VarBinding::Unbound,
    };
    let var = match existing {
        VarBinding::Bound(var) => {
            if branch.target.arena.local_vars.contains(&var) {
                let promoted = NodeVar::fresh_auto();
                branch.target.arena.local_vars.retain(|&v| v != var);
                for edge in &mut branch.target.arena.edges {
                    if let StepKey::SameProp {
                        owner,
                        sibling,
                        property,
                    } = edge.key
                    {
                        edge.key = StepKey::SameProp {
                            owner: if owner == var { promoted } else { owner },
                            sibling: if sibling == var { promoted } else { sibling },
                            property,
                        };
                    }
                }
                if let BranchRootKey::Explicit {
                    owner,
                    sibling,
                    property,
                } = branch.root_key
                {
                    branch.root_key = BranchRootKey::Explicit {
                        owner: if owner == var { promoted } else { owner },
                        sibling: if sibling == var { promoted } else { sibling },
                        property,
                    };
                }
                branch.target.arena.nodes = branch
                    .target
                    .arena
                    .nodes
                    .into_iter()
                    .map(|node| replace_branch_node_var(node, var, promoted))
                    .collect();
                promoted
            } else {
                var
            }
        }
        VarBinding::Unbound => {
            let allocated = NodeVar::fresh_auto();
            if let Some(node) = branch.target.arena.nodes.get_mut(idx.0) {
                node.binding = VarBinding::Bound(allocated);
            }
            allocated
        }
    };
    BoundBranch { branch, var }
}

impl BoundBranch {
    /// Bind the active cursor node of `branch` to a typed `NodeVar` handle.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn bind_cursor(branch: Branch) -> Self {
        let cur = branch.target.arena.cursor;
        bind_branch_node(branch, cur)
    }
    /// Bind the root node of `branch` to a typed `NodeVar` handle.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn bind_root(branch: Branch) -> Self {
        bind_branch_node(branch, Count::ZERO)
    }
}

impl WrapperStep {
    /// Unwrap any direct child of wrapper production `kind`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn kind(kind: impl Into<TextInput>) -> Self {
        Self {
            branch: WrapperBranch {
                wrapper_kind: KindName::from(kind.into().0),
                wrapper_field: WrapperField::Any,
                wrapper_tests: Vec::new(),
            },
        }
    }

    /// Unwrap named `field` of wrapper production `kind`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn field(kind: impl Into<TextInput>, field: impl Into<TextInput>) -> Self {
        Self {
            branch: WrapperBranch {
                wrapper_kind: KindName::from(kind.into().0),
                wrapper_field: WrapperField::Field(AstFieldName::from(field.into().0)),
                wrapper_tests: Vec::new(),
            },
        }
    }

    /// Gate this wrapper step on exact source text `value`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn text(mut self, value: impl Into<TextInput>) -> Self {
        self.branch
            .wrapper_tests
            .push(NodeTest::Text(LiteralText::from(value.into().0)));
        self
    }

    /// Gate this wrapper step on source text membership in `values`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn text_in(mut self, values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.branch.wrapper_tests.push(NodeTest::TextIn(
            values
                .into_iter()
                .map(|v| LiteralText::from(v.into().0))
                .collect(),
        ));
        self
    }

    /// Gate this wrapper step on operator membership in `ops`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn op_in(mut self, ops: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.branch.wrapper_tests.push(NodeTest::Op(
            ops.into_iter()
                .map(|o| OperatorName::from(o.into().0))
                .collect(),
        ));
        self
    }

    /// Gate this wrapper step on tag membership in `tags`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn tag(mut self, tags: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.branch.wrapper_tests.push(NodeTest::Tag(
            tags.into_iter()
                .map(|t| KindName::from(t.into().0))
                .collect(),
        ));
        self
    }
}

impl Branch {
    /// Build a side branch stepping along any `ContextAxis` into `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub(crate) fn on(axis: ContextAxis, target: Selector) -> Self {
        Self::on_path(axis, ContextPath::Direct, target)
    }

    /// Build a side branch stepping along `(axis, path)`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub(crate) const fn on_path(axis: ContextAxis, path: ContextPath, target: Selector) -> Self {
        Self::on_path_keyed(axis, path, BranchRootKey::Auto, target)
    }

    /// Build a side branch stepping along `(axis, path)` with an explicit `BranchRootKey`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub(crate) const fn on_path_keyed(
        axis: ContextAxis,
        path: ContextPath,
        root_key: BranchRootKey,
        target: Selector,
    ) -> Self {
        Self {
            root_axis: axis,
            root_path: path,
            root_seal: BranchCount::Exists,
            root_key,
            target,
        }
    }

    /// Named-field side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn field(name: impl Into<TextInput>, target: Selector) -> Self {
        Self::on(
            ContextAxis::Field(AstFieldName::from(name.into().0)),
            target,
        )
    }

    /// Direct-child side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn child(target: Selector) -> Self {
        Self::on(ContextAxis::Child, target)
    }

    /// Proper-descendant side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn contains(target: Selector) -> Self {
        Self::on(ContextAxis::Contains, target)
    }

    /// Immediate-parent side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn parent(target: Selector) -> Self {
        Self::on(ContextAxis::Parent, target)
    }

    /// Nearest-ancestor side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn nearest(target: Selector) -> Self {
        Self::on(ContextAxis::Nearest, target)
    }

    /// Enclosing-ancestor side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn ancestor(target: Selector) -> Self {
        Self::on(ContextAxis::Ancestor, target)
    }

    /// Following-sibling side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn after(target: Selector) -> Self {
        Self::on(ContextAxis::After, target)
    }

    /// Preceding-sibling side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn before(target: Selector) -> Self {
        Self::on(ContextAxis::Before, target)
    }

    /// Immediately-preceding sibling or line side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn prev(target: Selector) -> Self {
        Self::on(ContextAxis::Prev, target)
    }

    /// Immediately-following sibling or line side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn next(target: Selector) -> Self {
        Self::on(ContextAxis::Next, target)
    }

    /// Prior-order side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn prior(target: Selector) -> Self {
        Self::on(ContextAxis::Prior, target)
    }

    /// Leading-trivia side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn leading(target: Selector) -> Self {
        Self::on(ContextAxis::Leading, target)
    }

    /// Semantic declaration side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn declaration(target: Selector) -> Self {
        Self::on(ContextAxis::Declaration, target)
    }

    /// Semantic shadowed-binding side branch matching `target`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn shadowed(target: Selector) -> Self {
        Self::on(ContextAxis::Shadowed, target)
    }

    /// Hash-keyed O(1) sibling branch sharing `prop`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub(crate) fn same(axis: ContextAxis, prop: FactProperty, target: Selector) -> Self {
        Self::on_path_keyed(
            axis,
            ContextPath::Direct,
            BranchRootKey::SameProp(prop),
            target,
        )
    }

    /// Hash-keyed O(1) following-sibling branch sharing `prop`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn after_same(prop: Property, target: Selector) -> Self {
        Self::same(ContextAxis::After, prop.into_fact(), target)
    }

    /// Hash-keyed O(1) preceding-sibling branch sharing `prop`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn before_same(prop: Property, target: Selector) -> Self {
        Self::same(ContextAxis::Before, prop.into_fact(), target)
    }

    /// Hash-keyed O(1) following-sibling branch matching explicit `(owner, sibling, prop)`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn after_matching(
        owner: NodeVar,
        sibling: NodeVar,
        prop: Property,
        target: Selector,
    ) -> Self {
        Self::on_path_keyed(
            ContextAxis::After,
            ContextPath::Direct,
            BranchRootKey::Explicit {
                owner,
                sibling,
                property: prop.into_fact(),
            },
            target,
        )
    }

    /// Hash-keyed O(1) preceding-sibling branch matching explicit `(owner, sibling, prop)`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn before_matching(
        owner: NodeVar,
        sibling: NodeVar,
        prop: Property,
        target: Selector,
    ) -> Self {
        Self::on_path_keyed(
            ContextAxis::Before,
            ContextPath::Direct,
            BranchRootKey::Explicit {
                owner,
                sibling,
                property: prop.into_fact(),
            },
            target,
        )
    }

    /// Descendant branch stopping at `barriers`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn contains_outside(
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        target: Selector,
    ) -> Self {
        Self::contains(target).with_outside(barriers)
    }

    /// Ancestor branch stopping at `barriers`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn ancestor_outside(
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        target: Selector,
    ) -> Self {
        Self::ancestor(target).with_outside(barriers)
    }

    /// Nearest-ancestor branch stopping at `barriers`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn nearest_outside(
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
        target: Selector,
    ) -> Self {
        Self::nearest(target).with_outside(barriers)
    }

    /// Child branch unwrapping `(wrapper_kind, field)`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn through(
        wrapper_kind: impl Into<TextInput>,
        field: impl Into<TextInput>,
        target: Selector,
    ) -> Self {
        Self::child(target).with_through(wrapper_kind, field)
    }

    /// Constrain this branch's root edge to stop at `barriers`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn with_outside(
        mut self,
        barriers: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        self.root_path = ContextPath::Outside(
            barriers
                .into_iter()
                .map(|b| KindName::from(b.into().0))
                .collect(),
        );
        self
    }

    /// Constrain this branch's root edge to unwrap `(wrapper_kind, field)` wrappers.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn with_through(
        mut self,
        wrapper_kind: impl Into<TextInput>,
        field: impl Into<TextInput>,
    ) -> Self {
        self.root_path = ContextPath::Through {
            wrapper_kind: KindName::from(wrapper_kind.into().0),
            field: AstFieldName::from(field.into().0),
        };
        self
    }

    /// Constrain this branch's root edge to unwrap any of `wrappers`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn with_through_any(mut self, wrappers: impl IntoIterator<Item = WrapperStep>) -> Self {
        self.root_path =
            ContextPath::ThroughAny(wrappers.into_iter().map(|step| step.branch).collect());
        self
    }

    /// Key this branch's root edge explicitly by `(owner, sibling, property)`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn key_by(mut self, owner: NodeVar, sibling: NodeVar, property: Property) -> Self {
        self.root_key = BranchRootKey::Explicit {
            owner,
            sibling,
            property: property.into_fact(),
        };
        self
    }

    /// Restrict `self` root to its first witness.
    #[must_use = "attach the returned branch or wrapper value"]
    pub const fn first(self) -> Self {
        self.seal(BranchCount::First)
    }

    /// Restrict `self` root to its last witness.
    #[must_use = "attach the returned branch or wrapper value"]
    pub const fn last(self) -> Self {
        self.seal(BranchCount::Last)
    }

    /// Set any explicit root `BranchCount` on `self`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub(crate) const fn seal(mut self, seal: BranchCount) -> Self {
        self.root_seal = seal;
        self
    }

    /// Bind active cursor node inside `self` to `var`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn bind(mut self, var: NodeVar) -> Self {
        self.target = self.target.bind(var);
        self
    }

    /// Require cursor inside `self` to be the first sibling.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn is_first(mut self) -> Self {
        self.target = self.target.is_first();
        self
    }

    /// Require cursor inside `self` to be the last sibling.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn is_last(mut self) -> Self {
        self.target = self.target.is_last();
        self
    }

    /// Require cursor inside `self` to be the sole sibling.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn is_only(mut self) -> Self {
        self.target = self.target.is_only();
        self
    }

    /// Graft a required child branch onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn has(mut self, child: Self) -> Self {
        self.target = self.target.has(child);
        self
    }

    /// Graft an absence child branch onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn no(mut self, child: Self) -> Self {
        self.target = self.target.no(child);
        self
    }

    /// Graft an exact counted child branch onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn count(mut self, child: Self, bound: impl Into<CountBound>) -> Self {
        self.target = self.target.count(child, bound);
        self
    }

    /// Attach exact or `ValueMod` source text predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn text(mut self, value: impl Into<ValueMod<TextInput>>) -> Self {
        self.target = self.target.text(value);
        self
    }

    /// Attach source text membership predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn text_in(mut self, values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.target = self.target.text_in(values);
        self
    }

    /// Attach negated source text membership predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn text_not_in(mut self, values: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.target = self.target.text_not_in(values);
        self
    }

    /// Attach prefix predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn starts_with(mut self, value: impl Into<ValueMod<TextInput>>) -> Self {
        self.target = self.target.starts_with(value);
        self
    }

    /// Attach suffix predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn ends_with(mut self, value: impl Into<ValueMod<TextInput>>) -> Self {
        self.target = self.target.ends_with(value);
        self
    }

    /// Attach regex match or exclusion predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn matches(mut self, pat: impl Into<ValueMod<TextInput>>) -> Self {
        self.target = self.target.matches(pat);
        self
    }

    /// Attach regex capture predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn capture(mut self, pat: impl Into<TextInput>) -> Self {
        self.target = self.target.capture(pat);
        self
    }

    /// Attach 1-based line number predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn line_num(mut self, line: impl Into<CountInput>) -> Self {
        self.target = self.target.line_num(line);
        self
    }

    /// Require cursor inside `self` to sit at line head.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn line_head(mut self) -> Self {
        self.target = self.target.line_head();
        self
    }

    /// Attach operator-tag membership predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn tag(mut self, tags: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.target = self.target.tag(tags);
        self
    }

    /// Attach exact or negated operator predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn op(mut self, value: impl Into<ValueMod<TextInput>>) -> Self {
        self.target = self.target.op(value);
        self
    }

    /// Attach positive operator-set predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn op_in(mut self, ops: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.target = self.target.op_in(ops);
        self
    }

    /// Attach negated operator-set predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn exclude_op(mut self, ops: impl IntoIterator<Item = impl Into<TextInput>>) -> Self {
        self.target = self.target.exclude_op(ops);
        self
    }

    /// Attach text syntax-property predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn fact_text(
        mut self,
        property: SyntaxFact,
        value: impl Into<ValueMod<TextInput>>,
    ) -> Self {
        self.target = self.target.fact_text(property, value);
        self
    }

    /// Attach positive text-set syntax-property predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn fact_in(
        mut self,
        property: SyntaxFact,
        values: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        self.target = self.target.fact_in(property, values);
        self
    }

    /// Attach negated text-set syntax-property predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn fact_not_in(
        mut self,
        property: SyntaxFact,
        values: impl IntoIterator<Item = impl Into<TextInput>>,
    ) -> Self {
        self.target = self.target.fact_not_in(property, values);
        self
    }

    /// Attach numeric syntax-property predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn fact_num(mut self, property: SyntaxFact, value: impl Into<ValueMod<IntInput>>) -> Self {
        self.target = self.target.fact_num(property, value);
        self
    }

    /// Attach regex syntax-property predicate onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn fact_matches(
        mut self,
        property: SyntaxFact,
        pat: impl Into<ValueMod<TextInput>>,
    ) -> Self {
        self.target = self.target.fact_matches(property, pat);
        self
    }

    /// Compare `self_prop` on `self`'s active cursor against `other`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn prop_is(mut self, self_prop: Property, other: impl Into<ValueMod<PropRef>>) -> Self {
        self.target = self.target.prop_is(self_prop, other);
        self
    }

    /// Attach a fluent [`Cond`] onto `self`'s active cursor.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn check(mut self, cond: Cond) -> Self {
        self.target = self.target.check(cond);
        self
    }

    /// Attach a fluent [`CondGroup`] onto `self`.
    #[must_use = "attach the returned branch or wrapper value"]
    pub fn check_any(mut self, group: CondGroup) -> Self {
        self.target = self.target.check_any(group);
        self
    }
}
