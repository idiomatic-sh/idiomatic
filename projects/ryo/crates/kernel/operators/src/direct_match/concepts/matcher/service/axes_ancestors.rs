//! Ancestor axis adapter (`parent`, `nearest`, `ancestor`) unified over static `KindSpec`.

use super::MatcherSessionService;
use super::local;
use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{AncDelta, AncMode, AxisSession, AxisStep, Cand, MatchFlow, VmRun};
use crate::direct_match::concepts::vm_ir::schema::{AncScope, KindSpec};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag, KindBits};

impl<Owner: MatcherServicePort, T: SyntaxTreeServicePort> MatcherSessionService<'_, Owner, T> {
    #[inline]
    pub(super) fn exec_anc_axis(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        owner: Cand<T::Node>,
        kinds: KindSpec<'_>,
        stops: &[KindBits],
        mode: AncMode,
        anc: AncScope,
        mut sess: AxisSession,
    ) -> Result<MatchFlow, WalkError> {
        let (el, bl) = (run.step.extra_ancestors.len(), run.step.base_ancestors.len());
        let to = match owner {
            Cand::Token { owner: t, .. }
                if run
                    .step
                    .extra_ancestors
                    .last()
                    .or_else(|| run.step.base_ancestors.last())
                    .is_none_or(|l| l.node != t.node) =>
            {
                Some(t)
            }
            _ => None,
        };
        let sb = run.step.base_ancestors;
        let total = usize::from(to.is_some()) + el + bl;
        let mut step_res = AxisStep::More;
        for s in 0..total {
            let (aframe, nb, ne) = if let Some(t) = to {
                if s == 0 {
                    (t, bl, el)
                } else if s - 1 < el {
                    let i = el - s;
                    (run.step.extra_ancestors[i], bl, i)
                } else {
                    let i = bl - 1 - (s - 1 - el);
                    (sb[i], i, 0)
                }
            } else if s < el {
                let i = el - 1 - s;
                (run.step.extra_ancestors[i], bl, i)
            } else {
                let i = bl - 1 - (s - el);
                (sb[i], i, 0)
            };
            if !stops.is_empty() && stops.contains(&aframe.facts.kind) {
                break;
            }
            let kh = local::kind_spec_matches(kinds, aframe.facts.kind);
            if kh == Flag::Raised {
                let r = if anc == AncScope::Track {
                    let tail_start = self.state.anc_save.len();
                    let tail_len = run.step.extra_ancestors.len() - ne;
                    if tail_len > 0 {
                        self.state
                            .anc_save
                            .extend_from_slice(&run.step.extra_ancestors[ne..]);
                        run.step.extra_ancestors.truncate(ne);
                    }
                    sess.anc_delta = AncDelta::Truncated {
                        saved_base_len: Count(sb.len()),
                        ne: Count(ne),
                        tail_start: Count(tail_start),
                        tail_len: Count(tail_len),
                    };
                    run.step.base_ancestors = &sb[..nb];
                    let res = self.step_cand(
                        run,
                        &mut sess,
                        Cand::Node {
                            node: aframe.node,
                            facts: aframe.facts,
                            fi: UNRESOLVED_FI,
                        },
                    );
                    run.step.base_ancestors = sb;
                    if tail_len > 0 {
                        run.step.extra_ancestors.extend_from_slice(
                            &self.state.anc_save[tail_start..tail_start + tail_len],
                        );
                        self.state.anc_save.truncate(tail_start);
                    }
                    sess.anc_delta = AncDelta::Unchanged;
                    res?
                } else {
                    self.step_cand(
                        run,
                        &mut sess,
                        Cand::Node {
                            node: aframe.node,
                            facts: aframe.facts,
                            fi: UNRESOLVED_FI,
                        },
                    )?
                };
                if r != AxisStep::More {
                    step_res = r;
                    break;
                }
            }
            if mode == AncMode::Parent || (mode == AncMode::Nearest && kh == Flag::Raised) {
                break;
            }
        }
        self.finish_axis(run, sess, step_res)
    }
}
