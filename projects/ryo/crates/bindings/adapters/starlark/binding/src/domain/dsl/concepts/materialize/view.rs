//! Pure borrowed views materializing persistent [`StarSelector`] chains into canonical `Selector` with zero `Selector::clone`.

use super::super::super::constants;
use super::super::super::errors::DslError;
use super::super::ir_handle::types::{
    AppliedPred, BranchSealKind, SelectorFootprint, SelectorSeed, SelectorStep, StarAxis,
    StarBoundary, StarBranch, StarBranchKey, StarGlob, StarLineScope, StarPath, StarSelector,
    StarStepKey, StepHandle, StepSlot,
};
use super::super::ir_ids::types::{StarAttr, StarInt, StarText, TickCount};
use super::super::ir_ops::view::{FaultView, SuppressionView};
use super::super::value_text::constants as val_const;
use super::types::{BranchAttachMode, MaterializeFrame, StepLink};
use ryo::query::select::{
    Branch, GlobScope, LanguageScope, PropRef, Property, Selector, SyntaxProperty, ValueMod,
};

/// Pure `Copy` view materializing a persistent [`StarSelector`] into a canonical `Selector`.
#[derive(Clone, Copy)]
pub(crate) struct MaterializeView<'a>(pub(crate) &'a StarSelector);

/// Pure `Copy` view projecting one [`StarLineScope`] onto `Selector::line*` / `LanguageScope::line*` / `GlobScope::line*`.
#[derive(Clone, Copy)]
struct LineScopeView<'a>(&'a StarLineScope);

impl LineScopeView<'_> {
    /// Start an unscoped `Selector::line*`.
    fn start_root(self) -> Selector {
        match self.0 {
            StarLineScope::Any => Selector::line(),
            StarLineScope::Outside(kinds) => {
                Selector::line_outside(kinds.iter().map(AsRef::as_ref))
            }
            StarLineScope::Inside(kinds) => Selector::line_inside(kinds.iter().map(AsRef::as_ref)),
        }
    }

    /// Narrow a `LanguageScope` into `line*`.
    fn start_lang(self, lang: LanguageScope) -> Selector {
        match self.0 {
            StarLineScope::Any => lang.line(),
            StarLineScope::Outside(kinds) => lang.line_outside(kinds.iter().map(AsRef::as_ref)),
            StarLineScope::Inside(kinds) => lang.line_inside(kinds.iter().map(AsRef::as_ref)),
        }
    }

    /// Narrow a `GlobScope` into `line*`.
    fn start_glob(self, glob: GlobScope) -> Selector {
        match self.0 {
            StarLineScope::Any => glob.line(),
            StarLineScope::Outside(kinds) => glob.line_outside(kinds.iter().map(AsRef::as_ref)),
            StarLineScope::Inside(kinds) => glob.line_inside(kinds.iter().map(AsRef::as_ref)),
        }
    }
}

/// Pure `Copy` view applying a text-valued modifier onto a canonical `Selector`.
#[derive(Clone, Copy)]
struct TextModView<'a>(&'a ValueMod<StarText>);

impl TextModView<'_> {
    /// Apply `Selector::text`.
    fn apply_text(self, selector: Selector) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.text(ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.text(ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.text(ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.text(ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.text(ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.text(ValueMod::le(text.as_ref())),
        }
    }

    /// Apply `Selector::starts_with`.
    fn apply_starts_with(self, selector: Selector) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.starts_with(ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.starts_with(ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.starts_with(ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.starts_with(ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.starts_with(ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.starts_with(ValueMod::le(text.as_ref())),
        }
    }

    /// Apply `Selector::ends_with`.
    fn apply_ends_with(self, selector: Selector) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.ends_with(ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.ends_with(ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.ends_with(ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.ends_with(ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.ends_with(ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.ends_with(ValueMod::le(text.as_ref())),
        }
    }

    /// Apply `Selector::matches`.
    fn apply_matches(self, selector: Selector) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.matches(ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.matches(ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.matches(ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.matches(ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.matches(ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.matches(ValueMod::le(text.as_ref())),
        }
    }

    /// Apply `Selector::op`.
    fn apply_op(self, selector: Selector) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.op(ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.op(ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.op(ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.op(ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.op(ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.op(ValueMod::le(text.as_ref())),
        }
    }

    /// Apply `Selector::fact_text`.
    fn apply_fact_text(self, selector: Selector, prop: SyntaxProperty) -> Selector {
        match self.0 {
            ValueMod::Exact(text) => selector.fact_text(prop, ValueMod::exact(text.as_ref())),
            ValueMod::Not(text) => selector.fact_text(prop, ValueMod::not_(text.as_ref())),
            ValueMod::Gt(text) => selector.fact_text(prop, ValueMod::gt(text.as_ref())),
            ValueMod::Ge(text) => selector.fact_text(prop, ValueMod::ge(text.as_ref())),
            ValueMod::Lt(text) => selector.fact_text(prop, ValueMod::lt(text.as_ref())),
            ValueMod::Le(text) => selector.fact_text(prop, ValueMod::le(text.as_ref())),
        }
    }
}

/// Pure `Copy` view applying an integer-valued modifier onto `Selector::fact_num`.
#[derive(Clone, Copy)]
struct IntModView<'a>(&'a ValueMod<StarInt>);

impl IntModView<'_> {
    /// Apply `Selector::fact_num`.
    fn apply_fact_num(self, selector: Selector, prop: SyntaxProperty) -> Selector {
        match self.0 {
            ValueMod::Exact(num) => selector.fact_num(prop, ValueMod::exact(num.0)),
            ValueMod::Not(num) => selector.fact_num(prop, ValueMod::not_(num.0)),
            ValueMod::Gt(num) => selector.fact_num(prop, ValueMod::gt(num.0)),
            ValueMod::Ge(num) => selector.fact_num(prop, ValueMod::ge(num.0)),
            ValueMod::Lt(num) => selector.fact_num(prop, ValueMod::lt(num.0)),
            ValueMod::Le(num) => selector.fact_num(prop, ValueMod::le(num.0)),
        }
    }
}

/// Pure `Copy` view applying a `PropRef` cross-node modifier onto `Selector::prop_is`.
#[derive(Clone, Copy)]
struct PropModView<'a>(&'a ValueMod<PropRef>);

impl PropModView<'_> {
    /// Apply `Selector::prop_is`.
    fn apply_prop_is(self, selector: Selector, prop: Property) -> Selector {
        match self.0 {
            ValueMod::Exact(target) => selector.prop_is(prop, ValueMod::exact(*target)),
            ValueMod::Not(target) => selector.prop_is(prop, ValueMod::not_(*target)),
            ValueMod::Gt(target) => selector.prop_is(prop, ValueMod::gt(*target)),
            ValueMod::Ge(target) => selector.prop_is(prop, ValueMod::ge(*target)),
            ValueMod::Lt(target) => selector.prop_is(prop, ValueMod::lt(*target)),
            ValueMod::Le(target) => selector.prop_is(prop, ValueMod::le(*target)),
        }
    }
}

/// Pure `Copy` view applying one pre-validated [`AppliedPred`] onto a canonical `Selector`.
#[derive(Clone, Copy)]
struct AppliedPredView<'a>(&'a AppliedPred);

impl AppliedPredView<'_> {
    /// Apply `self.0` directly onto `selector`.
    fn apply(self, selector: Selector) -> Selector {
        match self.0 {
            AppliedPred::Text(val) => TextModView(val).apply_text(selector),
            AppliedPred::TextIn(items) => selector.text_in(items.iter().map(AsRef::as_ref)),
            AppliedPred::TextNotIn(items) => selector.text_not_in(items.iter().map(AsRef::as_ref)),
            AppliedPred::StartsWith(val) => TextModView(val).apply_starts_with(selector),
            AppliedPred::EndsWith(val) => TextModView(val).apply_ends_with(selector),
            AppliedPred::Matches(val) => TextModView(val).apply_matches(selector),
            AppliedPred::Capture(pat) => selector.capture(pat.as_ref()),
            AppliedPred::Tag(tags) => selector.tag(tags.iter().map(AsRef::as_ref)),
            AppliedPred::LineNum(line) => selector.line_num(line.0),
            AppliedPred::LineHead => selector.line_head(),
            AppliedPred::Op(val) => TextModView(val).apply_op(selector),
            AppliedPred::OpIn(ops) => selector.op_in(ops.iter().map(AsRef::as_ref)),
            AppliedPred::ExcludeOp(ops) => selector.exclude_op(ops.iter().map(AsRef::as_ref)),
            AppliedPred::PropIs(prop, other) => PropModView(other).apply_prop_is(selector, *prop),
            AppliedPred::FactText(prop, val) => TextModView(val).apply_fact_text(selector, *prop),
            AppliedPred::FactIn(prop, items) => {
                selector.fact_in(*prop, items.iter().map(AsRef::as_ref))
            }
            AppliedPred::FactNotIn(prop, items) => {
                selector.fact_not_in(*prop, items.iter().map(AsRef::as_ref))
            }
            AppliedPred::FactNum(prop, val) => IntModView(val).apply_fact_num(selector, *prop),
            AppliedPred::Check(cond) => selector.check(cond.cond.clone()),
            AppliedPred::CheckAny { group, .. } => selector.check_any(group.clone()),
        }
    }
}

/// Pure `Copy` view applying a slice of pre-validated [`AppliedPred`] values onto a `Selector`.
#[derive(Clone, Copy)]
struct PredSliceView<'a>(&'a [AppliedPred]);

impl PredSliceView<'_> {
    /// Fold every predicate in `self.0` onto `selector`.
    fn apply_all(self, selector: Selector) -> Selector {
        self.0
            .iter()
            .fold(selector, |acc, pred| AppliedPredView(pred).apply(acc))
    }
}

/// Pure `Copy` view materializing a [`SelectorSeed`] into a canonical `Selector`.
#[derive(Clone, Copy)]
struct SeedView<'a>(&'a SelectorSeed);

impl SeedView<'_> {
    /// Materialize `self.0` into a freshly seeded canonical `Selector`.
    fn materialize(self) -> Selector {
        match self.0 {
            SelectorSeed::Ast { kinds, var, preds } => {
                PredSliceView(preds).apply_all(Selector::ast(kinds.clone()).bind(*var))
            }
            SelectorSeed::Line { scope, var, preds } => {
                PredSliceView(preds).apply_all(LineScopeView(scope).start_root().bind(*var))
            }
            SelectorSeed::Contents { var, preds } => {
                PredSliceView(preds).apply_all(Selector::contents().bind(*var))
            }
            SelectorSeed::LangAst {
                lang,
                kinds,
                var,
                preds,
            } => {
                PredSliceView(preds).apply_all(lang.as_ref().clone().ast(kinds.clone()).bind(*var))
            }
            SelectorSeed::LangLine {
                lang,
                scope,
                var,
                preds,
            } => PredSliceView(preds).apply_all(
                LineScopeView(scope)
                    .start_lang(lang.as_ref().clone())
                    .bind(*var),
            ),
            SelectorSeed::LangContents { lang, var, preds } => {
                PredSliceView(preds).apply_all(lang.as_ref().clone().contents().bind(*var))
            }
            SelectorSeed::Glob(glob) => glob.materialize_selector(),
            SelectorSeed::GlobAst {
                glob,
                kinds,
                var,
                preds,
            } => {
                PredSliceView(preds).apply_all(glob.as_ref().clone().ast(kinds.clone()).bind(*var))
            }
            SelectorSeed::GlobLine {
                glob,
                scope,
                var,
                preds,
            } => PredSliceView(preds).apply_all(
                LineScopeView(scope)
                    .start_glob(glob.as_ref().clone())
                    .bind(*var),
            ),
            SelectorSeed::GlobContents { glob, var, preds } => {
                PredSliceView(preds).apply_all(glob.as_ref().clone().contents().bind(*var))
            }
        }
    }
}

/// Pure `Copy` view inspecting a [`StepHandle`] without exposing `Arc`.
#[derive(Clone, Copy)]
struct StepHandleView<'a>(&'a StepHandle);

impl<'a> StepHandleView<'a> {
    /// Borrow the underlying [`SelectorStep`] as a [`StepLink`].
    fn link(self) -> StepLink<'a> {
        match &self.0.0 {
            StepSlot::Empty => StepLink::Broken,
            StepSlot::Node(step) => StepLink::Prev(step.as_ref()),
        }
    }
}

/// Closed step dispatch separating branch attachments from linear steps inside `MaterializeView`.
enum StepDispatch<'a> {
    /// Step attaches a nested [`StarBranch`] under [`BranchAttachMode`].
    Branch(&'a StarBranch, BranchAttachMode),
    /// Step applies linearly to the top selector on the stack.
    Linear,
}

/// Pure `Copy` view inspecting and applying a single [`SelectorStep`].
#[derive(Clone, Copy)]
struct StepView<'a>(&'a SelectorStep);

impl<'a> StepView<'a> {
    /// Classify whether `self.0` attaches a branch or applies linearly.
    fn classify(self) -> StepDispatch<'a> {
        match self.0 {
            SelectorStep::HasBranch { branch, .. } => {
                StepDispatch::Branch(branch.as_ref(), BranchAttachMode::Has)
            }
            SelectorStep::NoBranch { branch, .. } => {
                StepDispatch::Branch(branch.as_ref(), BranchAttachMode::No)
            }
            SelectorStep::CountBranch { branch, bound, .. } => {
                StepDispatch::Branch(branch.as_ref(), BranchAttachMode::Count(*bound))
            }
            SelectorStep::Seed(_)
            | SelectorStep::Nav { .. }
            | SelectorStep::Boundary { .. }
            | SelectorStep::Check { .. }
            | SelectorStep::Flow { .. }
            | SelectorStep::Emit { .. }
            | SelectorStep::EmitLine { .. }
            | SelectorStep::EmitFirst { .. }
            | SelectorStep::Keyed { .. }
            | SelectorStep::Span { .. }
            | SelectorStep::FlowVoid { .. }
            | SelectorStep::WithFields { .. }
            | SelectorStep::Suppress { .. } => StepDispatch::Linear,
        }
    }

    /// Return the predecessor link of `self.0`.
    fn prev(self) -> StepLink<'a> {
        match self.0 {
            SelectorStep::Seed(_) => StepLink::Root,
            SelectorStep::Nav { prev, .. }
            | SelectorStep::Boundary { prev, .. }
            | SelectorStep::HasBranch { prev, .. }
            | SelectorStep::NoBranch { prev, .. }
            | SelectorStep::CountBranch { prev, .. }
            | SelectorStep::Check { prev, .. }
            | SelectorStep::Flow { prev, .. }
            | SelectorStep::Emit { prev, .. }
            | SelectorStep::EmitLine { prev, .. }
            | SelectorStep::EmitFirst { prev, .. }
            | SelectorStep::Keyed { prev, .. }
            | SelectorStep::Span { prev, .. }
            | SelectorStep::FlowVoid { prev, .. }
            | SelectorStep::WithFields { prev, .. }
            | SelectorStep::Suppress { prev, .. } => StepHandleView(prev).link(),
        }
    }

    /// Apply one non-branch [`SelectorStep`] directly onto owned `selector`.
    fn apply_non_branch(self, selector: Selector) -> Result<Selector, DslError> {
        match self.0 {
            SelectorStep::Nav {
                axis,
                key,
                path,
                kinds,
                new_var,
                preds,
                ..
            } => {
                let target_kinds = kinds.clone();
                let stepped = match (axis, *key) {
                    (
                        StarAxis::After,
                        StarStepKey::SameProp {
                            owner,
                            sibling,
                            property,
                        },
                    ) => selector.after_matching(owner, sibling, property, target_kinds),
                    (
                        StarAxis::Before,
                        StarStepKey::SameProp {
                            owner,
                            sibling,
                            property,
                        },
                    ) => selector.before_matching(owner, sibling, property, target_kinds),
                    (StarAxis::Field(name), _) => selector.field_kind(name.as_ref(), target_kinds),
                    (StarAxis::Child, _) => selector.child(target_kinds),
                    (StarAxis::Contains, _) => selector.contains(target_kinds),
                    (StarAxis::Parent, _) => selector.parent(target_kinds),
                    (StarAxis::Nearest, _) => selector.nearest(target_kinds),
                    (StarAxis::Ancestor, _) => selector.ancestor(target_kinds),
                    (StarAxis::After, _) => selector.after(target_kinds),
                    (StarAxis::Before, _) => selector.before(target_kinds),
                    (StarAxis::Prev, _) => selector.prev(target_kinds),
                    (StarAxis::Next, _) => selector.next(target_kinds),
                    (StarAxis::Prior, _) => selector.prior(target_kinds),
                    (StarAxis::Leading, _) => selector.leading(target_kinds),
                    (StarAxis::Declaration, _) => selector.declaration(target_kinds),
                    (StarAxis::Shadowed, _) => selector.shadowed(target_kinds),
                };
                let with_path = match path {
                    StarPath::Direct => stepped,
                    StarPath::Outside(barriers) => {
                        stepped.with_outside(barriers.iter().map(AsRef::as_ref))
                    }
                    StarPath::Through {
                        wrapper_kind,
                        field,
                    } => stepped.with_through(wrapper_kind.as_ref(), field.as_ref()),
                    StarPath::ThroughAny { steps, .. } => {
                        stepped.with_through_any(steps.iter().cloned())
                    }
                };
                let mut bound = with_path.bind(*new_var);
                if let StarStepKey::SameProp {
                    owner, property, ..
                } = *key
                {
                    bound = bound.prop_is(property, ValueMod::Exact(PropRef::of(owner, property)));
                }
                Ok(PredSliceView(preds).apply_all(bound))
            }
            SelectorStep::Boundary { boundary, .. } => Ok(match boundary {
                StarBoundary::First => selector.is_first(),
                StarBoundary::Last => selector.is_last(),
                StarBoundary::Only => selector.is_only(),
            }),
            SelectorStep::Check { cond, .. } => Ok(selector.check(cond.as_ref().clone())),
            SelectorStep::Flow { owner, flow, .. } => {
                Ok(selector.flow(*owner, flow.0.as_ref().clone()))
            }
            SelectorStep::Emit { var, .. } => Ok(selector.emit(*var)),
            SelectorStep::EmitLine { var, .. } => Ok(selector.emit_line_var(*var)),
            SelectorStep::EmitFirst { var, .. } => Ok(selector.emit_first_var(*var)),
            SelectorStep::Keyed { primary, key, .. } => Ok(selector.keyed(*primary, *key)),
            SelectorStep::Span {
                primary,
                start,
                end,
                ..
            } => Ok(selector.emit_range(*primary, *start, *end)),
            SelectorStep::FlowVoid { var, .. } => Ok(selector.flow_void(*var)),
            SelectorStep::WithFields { fields, .. } => {
                Ok(fields.iter().fold(selector, |acc, field| {
                    acc.with_field(field.name.0.as_ref(), field.value.clone())
                }))
            }
            SelectorStep::Suppress { policy, .. } => {
                Ok(SuppressionView(policy.as_ref()).apply_selector(selector))
            }
            SelectorStep::Seed(_)
            | SelectorStep::HasBranch { .. }
            | SelectorStep::NoBranch { .. }
            | SelectorStep::CountBranch { .. } => {
                Err(FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error())
            }
        }
    }
}

/// Pure `Copy` view wrapping a materialized target [`Selector`] into a canonical [`Branch`].
#[derive(Clone, Copy)]
struct BranchWrapView<'a>(&'a StarBranch);

impl BranchWrapView<'_> {
    /// Wrap `target` into a canonical [`Branch`] by value (zero `Selector::clone`).
    fn wrap_target(self, target: Selector) -> Branch {
        let meta = self.0.meta.as_ref();
        let seeded = match (&meta.axis, self.0.root_key) {
            (StarAxis::After, StarBranchKey::SameProp(prop)) => Branch::after_same(prop, target),
            (StarAxis::Before, StarBranchKey::SameProp(prop)) => Branch::before_same(prop, target),
            (
                StarAxis::After,
                StarBranchKey::Explicit {
                    owner,
                    sibling,
                    property,
                },
            ) => Branch::after_matching(owner, sibling, property, target),
            (
                StarAxis::Before,
                StarBranchKey::Explicit {
                    owner,
                    sibling,
                    property,
                },
            ) => Branch::before_matching(owner, sibling, property, target),
            (axis, key) => {
                let base = match axis {
                    StarAxis::Field(name) => Branch::field(name.as_ref(), target),
                    StarAxis::Child => Branch::child(target),
                    StarAxis::Contains => Branch::contains(target),
                    StarAxis::Parent => Branch::parent(target),
                    StarAxis::Nearest => Branch::nearest(target),
                    StarAxis::Ancestor => Branch::ancestor(target),
                    StarAxis::After => Branch::after(target),
                    StarAxis::Before => Branch::before(target),
                    StarAxis::Prev => Branch::prev(target),
                    StarAxis::Next => Branch::next(target),
                    StarAxis::Prior => Branch::prior(target),
                    StarAxis::Leading => Branch::leading(target),
                    StarAxis::Declaration => Branch::declaration(target),
                    StarAxis::Shadowed => Branch::shadowed(target),
                };
                match key {
                    StarBranchKey::Auto | StarBranchKey::SameProp(_) => base,
                    StarBranchKey::Explicit {
                        owner,
                        sibling,
                        property,
                    } => base.key_by(owner, sibling, property),
                }
            }
        };
        let with_path = match &meta.path {
            StarPath::Direct => seeded,
            StarPath::Outside(barriers) => seeded.with_outside(barriers.iter().map(AsRef::as_ref)),
            StarPath::Through {
                wrapper_kind,
                field,
            } => seeded.with_through(wrapper_kind.as_ref(), field.as_ref()),
            StarPath::ThroughAny { steps, .. } => seeded.with_through_any(steps.iter().cloned()),
        };
        match self.0.seal {
            BranchSealKind::Default => with_path,
            BranchSealKind::First => with_path.first(),
            BranchSealKind::Last => with_path.last(),
        }
    }
}

impl MaterializeView<'_> {
    /// Iteratively materialize this persistent [`StarSelector`] into a canonical `Selector`, failing loudly on broken invariants.
    pub(crate) fn materialize(self) -> Result<Selector, DslError> {
        let mut work: Vec<MaterializeFrame<'_>> = Vec::with_capacity(8_usize);
        let mut sel_stack: Vec<Selector> = Vec::with_capacity(1_usize);
        let StepLink::Prev(root_step) = StepHandleView(&self.0.step).link() else {
            return Err(FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error());
        };
        work.push(MaterializeFrame::EnterSelector(root_step));
        while let Some(frame) = work.pop() {
            match frame {
                MaterializeFrame::EnterSelector(cursor) => match StepView(cursor).prev() {
                    StepLink::Prev(prev) => {
                        work.push(MaterializeFrame::ApplyStep(cursor));
                        work.push(MaterializeFrame::EnterSelector(prev));
                    }
                    StepLink::Root => {
                        let SelectorStep::Seed(seed) = cursor else {
                            return Err(
                                FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error()
                            );
                        };
                        sel_stack.push(SeedView(seed).materialize());
                    }
                    StepLink::Broken => {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error()
                        );
                    }
                },
                MaterializeFrame::ApplyStep(step) => {
                    match StepView(step).classify() {
                        StepDispatch::Branch(branch, mode) => {
                            let StepLink::Prev(target_step) =
                                StepHandleView(&branch.target.step).link()
                            else {
                                return Err(FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK))
                                    .into_error());
                            };
                            work.push(MaterializeFrame::FinishBranch(branch, mode));
                            work.push(MaterializeFrame::EnterSelector(target_step));
                        }
                        StepDispatch::Linear => {
                            let Some(current) = sel_stack.pop() else {
                                return Err(FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK))
                                    .into_error());
                            };
                            sel_stack.push(StepView(step).apply_non_branch(current)?);
                        }
                    }
                }
                MaterializeFrame::FinishBranch(branch, mode) => {
                    let (Some(target), Some(parent)) = (sel_stack.pop(), sel_stack.pop()) else {
                        return Err(
                            FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error()
                        );
                    };
                    let built = BranchWrapView(branch).wrap_target(target);
                    let attached = match mode {
                        BranchAttachMode::Has => parent.has(built),
                        BranchAttachMode::No => parent.no(built),
                        BranchAttachMode::Count(bound) => parent.count(built, bound),
                    };
                    sel_stack.push(attached);
                }
            }
        }
        match sel_stack.pop() {
            Some(built) if sel_stack.is_empty() => Ok(built),
            Some(_) | None => {
                Err(FaultView(StarAttr(val_const::ERR_MATERIALIZE_STACK)).into_error())
            }
        }
    }
}

/// Pure `Copy` view pricing complete materialized arena, condition, field, and wrapper bytes for a selector.
#[derive(Clone, Copy)]
pub(crate) struct ArenaCostView {
    /// Aggregate selector arena nodes.
    pub(crate) nodes: TickCount,
    /// Aggregate clause-level conditions.
    pub(crate) conds: TickCount,
    /// Aggregate extra payload fields.
    pub(crate) fields: TickCount,
}

impl ArenaCostView {
    /// Compute complete materialized bytes (`size_of::<Selector>()` + node/edge/cond/field arenas + payload).
    pub(crate) fn footprint_for(self, payload: TickCount) -> SelectorFootprint {
        let node_arena = self
            .nodes
            .0
            .max(1_usize)
            .next_power_of_two()
            .max(4_usize)
            .saturating_mul(constants::MATERIALIZED_NODE_BYTES);
        let edges = self.nodes.0.saturating_sub(1_usize);
        let edge_arena = if edges == 0_usize {
            0_usize
        } else {
            edges
                .next_power_of_two()
                .max(4_usize)
                .saturating_mul(constants::MATERIALIZED_EDGE_BYTES)
        };
        let cond_slots = if self.conds.0 == 0_usize {
            0_usize
        } else {
            let active_nodes = self.nodes.0.min(self.conds.0);
            self.conds
                .0
                .saturating_mul(2_usize)
                .saturating_add(active_nodes.saturating_mul(3_usize))
                .max(self.conds.0.next_power_of_two().max(4_usize))
        };
        let cond_arena = cond_slots.saturating_mul(constants::MATERIALIZED_COND_BYTES);
        let field_arena = if self.fields.0 == 0_usize {
            0_usize
        } else {
            self.fields
                .0
                .next_power_of_two()
                .max(4_usize)
                .saturating_mul(constants::MATERIALIZED_FIELD_BYTES)
        };
        let bytes = constants::MATERIALIZED_SELECTOR_OVERHEAD
            .saturating_add(constants::MATERIALIZED_ARM_SLOT_BYTES)
            .saturating_add(node_arena)
            .saturating_add(edge_arena)
            .saturating_add(cond_arena)
            .saturating_add(field_arena)
            .saturating_add(payload.0);
        SelectorFootprint {
            nodes: self.nodes,
            conds: self.conds,
            fields: self.fields,
            bytes: TickCount(bytes),
        }
    }
}

/// Pure `Copy` view projecting a [`StarSelector`] onto its complete materialized [`SelectorFootprint`].
#[derive(Clone, Copy)]
pub(crate) struct SelectorCostView<'a>(pub(crate) &'a StarSelector);

impl SelectorCostView<'_> {
    /// Return complete materialized bytes, nodes, conds, and fields for `self.0`.
    pub(crate) fn footprint(self) -> SelectorFootprint {
        ArenaCostView {
            nodes: self.0.node_count,
            conds: self.0.cond_count,
            fields: self.0.field_count,
        }
        .footprint_for(self.0.payload_bytes)
    }
}

/// Pure `Copy` view projecting a [`StarGlob`] onto its complete materialized [`SelectorFootprint`].
#[derive(Clone, Copy)]
pub(crate) struct GlobCostView<'a>(pub(crate) &'a StarGlob);

impl GlobCostView<'_> {
    /// Return complete materialized bytes, nodes, conds, and fields for `self.0`.
    pub(crate) fn footprint(self) -> SelectorFootprint {
        ArenaCostView {
            nodes: TickCount(1_usize),
            conds: TickCount(0_usize),
            fields: self.0.field_count,
        }
        .footprint_for(self.0.payload_bytes)
    }
}
