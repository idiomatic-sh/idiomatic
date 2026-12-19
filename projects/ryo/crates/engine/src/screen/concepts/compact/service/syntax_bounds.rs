//! Monotone syntax-only upper-bound derivation for compiled witness roots.
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{
    ConjunctionKind, DomainId, NeedId, ScreenDomain, ScreenNeed, WitnessProgram,
};
use rustc_hash::FxHashMap;

/// Memoized builder extracting monotone syntax-only upper bounds for every domain and need.
struct SyntaxBoundBuilder<'a> {
    /// Program whose domains and needs are extended with deduplicated syntax-only bounds.
    state: &'a mut WitnessProgram,
    /// Structural deduplication map for domains.
    domain_dedup: FxHashMap<ScreenDomain, DomainId>,
    /// Structural deduplication map for needs.
    need_dedup: FxHashMap<ScreenNeed, NeedId>,
    /// Memoized syntax-only bound per original domain index.
    domain_memo: Vec<Option<DomainId>>,
    /// Memoized syntax-only bound per original need index.
    need_memo: Vec<Option<NeedId>>,
}

impl SyntaxBoundBuilder<'_> {
    /// Interns a simplified syntax-only domain into `self.state.domains` with deduplication.
    fn intern_domain(&mut self, domain: ScreenDomain) -> DomainId {
        match domain {
            ScreenDomain::Any => return DOMAIN_ANY,
            ScreenDomain::Empty => return DOMAIN_EMPTY,
            ScreenDomain::Both { left, right } if left == DOMAIN_EMPTY || right == DOMAIN_EMPTY => {
                return DOMAIN_EMPTY;
            }
            ScreenDomain::Both { left, right } if left == DOMAIN_ANY || left == right => {
                return right;
            }
            ScreenDomain::Both { left, right } if right == DOMAIN_ANY => return left,
            ScreenDomain::Either { left, right } if left == DOMAIN_ANY || right == DOMAIN_ANY => {
                return DOMAIN_ANY;
            }
            ScreenDomain::Either { left, right } if left == DOMAIN_EMPTY || left == right => {
                return right;
            }
            ScreenDomain::Either { left, right } if right == DOMAIN_EMPTY => return left,
            ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. }
            | ScreenDomain::Both { .. }
            | ScreenDomain::Either { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_)
            | ScreenDomain::Ancestors(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_) => {}
        }
        if let Some(&existing) = self.domain_dedup.get(&domain) {
            return existing;
        }
        let id = DomainId(self.state.domains.len());
        self.state.domains.push(domain.clone());
        let _old = self.domain_dedup.insert(domain, id);
        id
    }

    /// Interns a simplified syntax-only need into `self.state.needs` with deduplication.
    fn intern_need(&mut self, need: ScreenNeed) -> NeedId {
        match need {
            ScreenNeed::Any => return NEED_ANY,
            ScreenNeed::Empty => return NEED_EMPTY,
            ScreenNeed::Some(domain) if domain == DOMAIN_ANY => return NEED_ANY,
            ScreenNeed::Some(domain) if domain == DOMAIN_EMPTY => return NEED_EMPTY,
            ScreenNeed::Both { left, right } if left == NEED_EMPTY || right == NEED_EMPTY => {
                return NEED_EMPTY;
            }
            ScreenNeed::Both { left, right } if left == NEED_ANY || left == right => return right,
            ScreenNeed::Both { left, right } if right == NEED_ANY => return left,
            ScreenNeed::Either { left, right } if left == NEED_ANY || right == NEED_ANY => {
                return NEED_ANY;
            }
            ScreenNeed::Either { left, right } if left == NEED_EMPTY || left == right => {
                return right;
            }
            ScreenNeed::Either { left, right } if right == NEED_EMPTY => return left,
            ScreenNeed::Some(_)
            | ScreenNeed::Both { .. }
            | ScreenNeed::Either { .. }
            | ScreenNeed::Terms { .. }
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_) => {}
        }
        if let Some(&existing) = self.need_dedup.get(&need) {
            return existing;
        }
        let id = NeedId(self.state.needs.len());
        self.state.needs.push(need.clone());
        let _old = self.need_dedup.insert(need, id);
        id
    }

    /// Returns the monotone syntax-only upper bound for `id` (replacing all fact leaves with `Any`).
    fn bound_domain(&mut self, id: DomainId) -> DomainId {
        if let Some(Some(cached)) = self.domain_memo.get(id.0) {
            return *cached;
        }
        let Some(domain) = self.state.domains.get(id.0).cloned() else {
            return DOMAIN_ANY;
        };
        let bound = match domain {
            ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. } => DOMAIN_ANY,
            ScreenDomain::Both { left, right } => {
                let lhs = self.bound_domain(left);
                let rhs = self.bound_domain(right);
                if lhs == left && rhs == right {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Both {
                        left: lhs,
                        right: rhs,
                    })
                }
            }
            ScreenDomain::Either { left, right } => {
                let lhs = self.bound_domain(left);
                let rhs = self.bound_domain(right);
                if lhs == left && rhs == right {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Either {
                        left: lhs,
                        right: rhs,
                    })
                }
            }
            ScreenDomain::Parents(inner) => {
                let bound_in = self.bound_domain(inner);
                if bound_in == DOMAIN_ANY {
                    DOMAIN_ANY
                } else if bound_in == inner {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Parents(bound_in))
                }
            }
            ScreenDomain::Children(inner) => {
                let bound_in = self.bound_domain(inner);
                if bound_in == DOMAIN_ANY {
                    DOMAIN_ANY
                } else if bound_in == inner {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Children(bound_in))
                }
            }
            ScreenDomain::Ancestors(inner) => {
                let bound_in = self.bound_domain(inner);
                if bound_in == DOMAIN_ANY {
                    DOMAIN_ANY
                } else if bound_in == inner {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Ancestors(bound_in))
                }
            }
            ScreenDomain::Descendants(inner) => {
                let bound_in = self.bound_domain(inner);
                if bound_in == DOMAIN_ANY {
                    DOMAIN_ANY
                } else if bound_in == inner {
                    id
                } else {
                    self.intern_domain(ScreenDomain::Descendants(bound_in))
                }
            }
            ScreenDomain::SameSpan(inner) => {
                let bound_in = self.bound_domain(inner);
                if bound_in == DOMAIN_ANY {
                    DOMAIN_ANY
                } else if bound_in == inner {
                    id
                } else {
                    self.intern_domain(ScreenDomain::SameSpan(bound_in))
                }
            }
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. } => id,
        };
        if let Some(slot) = self.domain_memo.get_mut(id.0) {
            *slot = Some(bound);
        }
        bound
    }

    /// Returns the monotone syntax-only upper bound for `id` (replacing all fact leaves with `Any`).
    fn bound_need(&mut self, id: NeedId) -> NeedId {
        if let Some(Some(cached)) = self.need_memo.get(id.0) {
            return *cached;
        }
        let Some(need) = self.state.needs.get(id.0).cloned() else {
            return NEED_ANY;
        };
        let bound = match need {
            ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. } => NEED_ANY,
            ScreenNeed::Some(domain) => {
                let bound_dom = self.bound_domain(domain);
                if bound_dom == domain {
                    id
                } else {
                    self.intern_need(ScreenNeed::Some(bound_dom))
                }
            }
            ScreenNeed::Both { left, right } => {
                let lhs = self.bound_need(left);
                let rhs = self.bound_need(right);
                if lhs == left && rhs == right {
                    id
                } else {
                    self.intern_need(ScreenNeed::Both {
                        left: lhs,
                        right: rhs,
                    })
                }
            }
            ScreenNeed::Either { left, right } => {
                let lhs = self.bound_need(left);
                let rhs = self.bound_need(right);
                if lhs == left && rhs == right {
                    id
                } else {
                    self.intern_need(ScreenNeed::Either {
                        left: lhs,
                        right: rhs,
                    })
                }
            }
            ScreenNeed::Terms { kind, terms } => {
                let mut acc = match kind {
                    ConjunctionKind::All => NEED_ANY,
                    ConjunctionKind::Any => NEED_EMPTY,
                };
                let mut unchanged = true;
                for &term in &terms {
                    let bound_term = self.bound_need(term);
                    if bound_term != term {
                        unchanged = false;
                    }
                    acc = match kind {
                        ConjunctionKind::All => self.intern_need(ScreenNeed::Both {
                            left: acc,
                            right: bound_term,
                        }),
                        ConjunctionKind::Any => self.intern_need(ScreenNeed::Either {
                            left: acc,
                            right: bound_term,
                        }),
                    };
                }
                if unchanged { id } else { acc }
            }
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::InvalidPattern(_) => id,
        };
        if let Some(slot) = self.need_memo.get_mut(id.0) {
            *slot = Some(bound);
        }
        bound
    }
}

/// Derives monotone syntax-only upper bounds for every root in `state.roots`.
pub(super) fn derive_root_syntax_bounds(state: &mut WitnessProgram) {
    if state.facts.is_empty() {
        state.root_syntax_bounds = state.roots.clone();
        return;
    }
    let domain_len = state.domains.len();
    let need_len = state.needs.len();
    let roots_snapshot = state.roots.clone();
    let mut builder = SyntaxBoundBuilder {
        state,
        domain_dedup: FxHashMap::default(),
        need_dedup: FxHashMap::default(),
        domain_memo: vec![None; domain_len],
        need_memo: vec![None; need_len],
    };
    let bounds: Vec<NeedId> = roots_snapshot
        .into_iter()
        .map(|root_need| builder.bound_need(root_need))
        .collect();
    builder.state.root_syntax_bounds = bounds;
}
