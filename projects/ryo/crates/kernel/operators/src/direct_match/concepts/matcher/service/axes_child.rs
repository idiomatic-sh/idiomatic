//! General child/field/token/`through` axis navigation (`exec_child_axis`).

use super::MatcherSessionService;
use super::local;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, CachedDirectItem, Cand, MatchFlow, VmRun,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, ChildAxisData, CompiledChildThrough, CompiledWrapperBranch, FieldScope, KindFilter,
    OpSpellingFilter, SibPosFilter,
};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, NodeFacts, NodeOperator, TokenSelection,
};
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::{MatchElement, WrapperField};

#[inline]
const fn field_allows(scope: FieldScope, actual: FieldCode) -> Flag {
    match scope {
        FieldScope::Any => Flag::Raised,
        FieldScope::Field(want) => {
            if actual.0 == want.0 {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    fn wrapper_branch_matches(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        node: T::Node,
        facts: NodeFacts,
        branch: &CompiledWrapperBranch,
    ) -> Result<Flag, WalkError> {
        if !branch.tags.is_empty()
            && !matches!(
                self.tree.operator(node),
                NodeOperator::Present { kind, .. } if branch.tags.contains(&kind)
            )
        {
            return Ok(Flag::Lowered);
        }
        if !matches!(branch.op_spellings, OpSpellingFilter::Any)
            || !branch.exclude_op_spellings.is_empty()
        {
            if matches!(branch.op_spellings, OpSpellingFilter::Impossible) {
                return Ok(Flag::Lowered);
            }
            let NodeOperator::Present { span, .. } = self.tree.operator(node) else {
                return Ok(Flag::Lowered);
            };
            let op_bytes = local::slice_of(run.step.source, span)?;
            if let OpSpellingFilter::OneOf(al) = &branch.op_spellings
                && !al.iter().any(|e| e.as_ref() == op_bytes.0)
            {
                return Ok(Flag::Lowered);
            }
            if branch
                .exclude_op_spellings
                .iter()
                .any(|f| f.as_ref() == op_bytes.0)
            {
                return Ok(Flag::Lowered);
            }
        }
        if !branch.source_one_of.is_empty()
            || !branch.exclude_source_one_of.is_empty()
            || !branch.matches.is_empty()
            || !branch.excludes.is_empty()
        {
            let src = local::slice_of(run.step.source, facts.span)?;
            if !branch
                .source_one_of
                .iter()
                .all(|group| group.iter().any(|item| item.as_ref() == src.0))
                || branch
                    .exclude_source_one_of
                    .iter()
                    .any(|item| item.as_ref() == src.0)
                || !branch
                    .matches
                    .iter()
                    .all(|re| local::regex_is_match(re, src) == Flag::Raised)
                || branch
                    .excludes
                    .iter()
                    .any(|re| local::regex_is_match(re, src) == Flag::Raised)
            {
                return Ok(Flag::Lowered);
            }
        }
        for test in &branch.fact_tests {
            let val = self.tree.fact(node, test.property)?;
            if local::check_fact_test(val, test) == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    fn eval_through_children(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        node: T::Node,
        facts: NodeFacts,
        field: WrapperField,
        fi: Count,
        kinds: &KindFilter,
        through: &CompiledChildThrough,
        anc: AncScope,
        sess: &mut AxisSession,
    ) -> Result<AxisStep, WalkError> {
        let saved_anc = run.step.extra_ancestors.len();
        if anc == AncScope::Track {
            run.step
                .extra_ancestors
                .push(AncestorFrame { node, facts });
        }
        let nb = self.state.nodes_buf.len();
        let res = match field {
            WrapperField::Field(f) => match self.tree.field_child(node, f) {
                FieldChild::Absent => Ok(AxisStep::More),
                FieldChild::Single(ch) => {
                    let cf = self.tree.node(ch);
                    self.eval_through(run, ch, cf, fi, kinds, through, anc, sess)
                }
                FieldChild::Multiple => {
                    self.tree.field_children(node, f, &mut self.state.nodes_buf);
                    let ne = self.state.nodes_buf.len();
                    let mut step = Ok(AxisStep::More);
                    for i in nb..ne {
                        let ch = self.state.nodes_buf[i];
                        let cf = self.tree.node(ch);
                        step = self.eval_through(run, ch, cf, fi, kinds, through, anc, sess);
                        if !matches!(step, Ok(AxisStep::More)) {
                            break;
                        }
                    }
                    step
                }
            },
            WrapperField::Any => {
                self.tree.children(node, &mut self.state.nodes_buf);
                let ne = self.state.nodes_buf.len();
                let mut step = Ok(AxisStep::More);
                for i in nb..ne {
                    let ch = self.state.nodes_buf[i];
                    let cf = self.tree.node(ch);
                    step = self.eval_through(run, ch, cf, fi, kinds, through, anc, sess);
                    if !matches!(step, Ok(AxisStep::More)) {
                        break;
                    }
                }
                step
            }
        };
        self.state.nodes_buf.truncate(nb);
        if anc == AncScope::Track {
            run.step.extra_ancestors.truncate(saved_anc);
        }
        res
    }

    fn eval_through(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        node: T::Node,
        facts: NodeFacts,
        fi: Count,
        kinds: &KindFilter,
        through: &CompiledChildThrough,
        anc: AncScope,
        sess: &mut AxisSession,
    ) -> Result<AxisStep, WalkError> {
        if local::kind_filter_matches(kinds, facts.kind) == Flag::Raised {
            let r = self.step_cand(run, sess, Cand::Node { node, facts, fi })?;
            if r != AxisStep::More {
                return Ok(r);
            }
        }
        match through {
            CompiledChildThrough::Direct => Ok(AxisStep::More),
            CompiledChildThrough::Through(w) if facts.kind == w.kind => self.eval_through_children(
                run,
                node,
                facts,
                WrapperField::Field(w.field),
                fi,
                kinds,
                through,
                anc,
                sess,
            ),
            CompiledChildThrough::Through(_) => Ok(AxisStep::More),
            CompiledChildThrough::ThroughAny(branches) => {
                for branch in branches {
                    if branch.kind != facts.kind {
                        continue;
                    }
                    if self.wrapper_branch_matches(run, node, facts, branch)? == Flag::Lowered {
                        continue;
                    }
                    let res = self.eval_through_children(
                        run,
                        node,
                        facts,
                        branch.field,
                        fi,
                        kinds,
                        through,
                        anc,
                        sess,
                    )?;
                    if res != AxisStep::More {
                        return Ok(res);
                    }
                }
                Ok(AxisStep::More)
            }
        }
    }

    pub(super) fn exec_child_axis(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        spec: &ChildAxisData,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let Cand::Node {
            node: on,
            facts: of,
            ..
        } = owner
        else {
            return self.finish_axis(run, sess, AxisStep::More);
        };
        let owner_frame = AncestorFrame {
            node: on,
            facts: of,
        };
        if spec.anc == AncScope::Track {
            sess.anc_delta = AncDelta::Pushed {
                saved_extra_len: Count(run.step.extra_ancestors.len()),
            };
            run.step.extra_ancestors.push(owner_frame);
        }
        let step_res = (|| -> Result<AxisStep, WalkError> {
            let mut fp = 0_usize;
            match spec.element {
                MatchElement::Element => {
                    let mut items = Vec::new();
                    self.collect_direct_into(run.step, on, TokenSelection::All, &mut items);
                    for it in items {
                        match it {
                            CachedDirectItem::Node { node, facts, .. }
                                if field_allows(spec.field, facts.field) == Flag::Raised =>
                            {
                                let fi = Count(fp);
                                fp += 1;
                                let r = self.eval_through(
                                    run,
                                    node,
                                    facts,
                                    fi,
                                    &spec.kinds,
                                    &spec.through,
                                    spec.anc,
                                    &mut sess,
                                )?;
                                if r != AxisStep::More {
                                    return Ok(r);
                                }
                            }
                            CachedDirectItem::Token { token, idx }
                                if field_allows(spec.field, token.field) == Flag::Raised =>
                            {
                                let fi = Count(fp);
                                fp += 1;
                                if local::kind_filter_matches(&spec.kinds, token.kind)
                                    == Flag::Raised
                                {
                                    let r = self.step_cand(
                                        run,
                                        &mut sess,
                                        Cand::Token {
                                            owner: owner_frame,
                                            token,
                                            fi,
                                            pos: idx,
                                        },
                                    )?;
                                    if r != AxisStep::More {
                                        return Ok(r);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    Ok(AxisStep::More)
                }
                MatchElement::Node => {
                    let req_prev = matches!(
                        spec.pos_filter,
                        SibPosFilter::NeedsPrev | SibPosFilter::NeedsBoth
                    );
                    let req_next = matches!(
                        spec.pos_filter,
                        SibPosFilter::NeedsNext | SibPosFilter::NeedsBoth
                    );
                    if spec.pos_filter == SibPosFilter::Any
                        && let FieldScope::Field(f) = spec.field
                    {
                        match self.tree.field_child(on, f) {
                            FieldChild::Absent => return Ok(AxisStep::More),
                            FieldChild::Single(ch) => {
                                let cf = self.tree.node(ch);
                                return self.eval_through(
                                    run,
                                    ch,
                                    cf,
                                    Count(0),
                                    &spec.kinds,
                                    &spec.through,
                                    spec.anc,
                                    &mut sess,
                                );
                            }
                            FieldChild::Multiple => {}
                        }
                    }
                    let field_direct = spec.pos_filter == SibPosFilter::Any
                        && matches!(spec.field, FieldScope::Field(_));
                    let nb = self.state.nodes_buf.len();
                    if field_direct && let FieldScope::Field(f) = spec.field {
                        self.tree.field_children(on, f, &mut self.state.nodes_buf);
                    } else {
                        self.tree.children(on, &mut self.state.nodes_buf);
                    }
                    let len = self.state.nodes_buf.len() - nb;
                    let mut res = AxisStep::More;
                    for i in 0..len {
                        let ch = self.state.nodes_buf[nb + i];
                        let cf = self.tree.node(ch);
                        if !field_direct && field_allows(spec.field, cf.field) == Flag::Lowered {
                            continue;
                        }
                        let fi = Count(fp);
                        fp += 1;
                        if (req_prev && i == 0) || (req_next && i + 1 == len) {
                            continue;
                        }
                        res = self.eval_through(
                            run,
                            ch,
                            cf,
                            fi,
                            &spec.kinds,
                            &spec.through,
                            spec.anc,
                            &mut sess,
                        )?;
                        if res != AxisStep::More {
                            break;
                        }
                    }
                    self.state.nodes_buf.truncate(nb);
                    Ok(res)
                }
                MatchElement::Token => {
                    let sel = TokenSelection::from(&spec.tok_scope);
                    let tb = self.load_toks(run.step, on, sel).0;
                    let te = self.state.toks_buf.len();
                    let mut res = AxisStep::More;
                    for i in tb..te {
                        let tok = self.state.toks_buf[i];
                        if field_allows(spec.field, tok.field) == Flag::Lowered {
                            continue;
                        }
                        let fi = Count(fp);
                        fp += 1;
                        if local::kind_filter_matches(&spec.kinds, tok.kind) == Flag::Lowered {
                            continue;
                        }
                        res = self.step_cand(
                            run,
                            &mut sess,
                            Cand::Token {
                                owner: owner_frame,
                                token: tok,
                                fi,
                                pos: Count(i - tb),
                            },
                        )?;
                        if res != AxisStep::More {
                            break;
                        }
                    }
                    self.state.toks_buf.truncate(tb);
                    Ok(res)
                }
                MatchElement::File | MatchElement::Line => Ok(AxisStep::More),
            }
        })();
        if spec.anc == AncScope::Track {
            run.step
                .extra_ancestors
                .truncate(run.step.extra_ancestors.len().saturating_sub(1));
        }
        self.finish_axis(run, sess, step_res?)
    }
}
