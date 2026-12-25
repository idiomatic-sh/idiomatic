//! Policy suppression evaluation (lazy per-file annotation scan + suppression request).

use crate::direct_match::schema::{BoundSlot, DirectHit};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::AnnotationKind;
use ryo_language::ByteSpan;
use ryo_plan::pattern_plan::types::{PolicyRequest, PolicyScope};
use std::cell::OnceCell;

pub(super) fn policy_disposition<T: SyntaxTreeServicePort, Pol: PolicyServicePort>(
    tree: &T,
    policy: &Pol,
    req: &PolicyRequest,
    bindings: &[BoundSlot<T::Node>],
    cand: DirectHit,
    src: &[u8],
    cell: &OnceCell<Pol::Facts>,
) -> Result<Disposition, WalkError> {
    let shared = cell.get_or_init(|| {
        let mut prep = Pol::Facts::default();
        let anns = match tree.annotation_kind() {
            AnnotationKind::Absent => Vec::new(),
            AnnotationKind::Kind(ak) => {
                let (mut acc, root) = (Vec::new(), tree.root());
                let (mut st, mut kids) = (vec![(root, tree.node(root).span)], Vec::new());
                while let Some((n, owner)) = st.pop() {
                    kids.clear();
                    tree.children(n, &mut kids);
                    for &c in &kids {
                        let f = tree.node(c);
                        if f.kind == ak {
                            acc.push(ScopedAnnotation {
                                span: f.span,
                                owner,
                            });
                        }
                    }
                    for &c in kids.iter().rev() {
                        st.push((c, tree.node(c).span));
                    }
                }
                acc
            }
        };
        policy.prepare(ByteSlice::from(src), &anns, &mut prep);
        prep
    });
    let span = match req.owner {
        PolicyScope::Binding(idx) => {
            let o = bindings
                .iter()
                .find(|b| b.slot == idx)
                .ok_or(WalkError::Library)?;
            ByteSpan {
                start: o.start,
                end: o.end,
            }
        }
        PolicyScope::Finding => ByteSpan {
            start: cand.start,
            end: cand.end,
        },
    };
    Ok(policy.decide(
        shared,
        SuppressionRequest {
            kind: req.kind,
            argument: req.argument.as_ref().into(),
            span,
        },
    ))
}
