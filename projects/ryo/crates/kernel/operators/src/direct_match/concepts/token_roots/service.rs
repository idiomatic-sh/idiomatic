//! Profiled `TokenRootsServicePort` implementation.

use super::interface::{
    TokenRootHit, TokenRootInput, TokenRootsServicePort, TokenRootsSessionServicePort,
};
use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::{ClauseFastGate, CompiledNeedle, RequiredNeedle};
use crate::direct_match::schema::{
    ClauseId, DirectProgram, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, SourceBytes,
    TokenRootPattern, TokenRootPresence,
};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::{Instruments, PointName};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{ByteSpan, Count, Flag};

#[inline]
fn slice_span(src: SourceBytes<'_>, sp: ByteSpan) -> Result<SourceBytes<'_>, WalkError> {
    let lo = usize::try_from(sp.start.0).map_err(|_| WalkError::Library)?;
    let hi = usize::try_from(sp.end.0).map_err(|_| WalkError::Library)?;
    src.0.get(lo..hi).map(SourceBytes).ok_or(WalkError::Library)
}

#[inline]
fn needle_is_in(needle: &CompiledNeedle, hay: SourceBytes<'_>) -> Flag {
    let matched = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(b) => memchr::memchr(*b, hay.0).is_some(),
        CompiledNeedle::NonAscii => !hay.0.is_ascii(),
        CompiledNeedle::Finder(_, f) => f.find(hay.0).is_some(),
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(ps) in needles {
        if !ps.iter().any(|p| needle_is_in(p, hay) == Flag::Raised) {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

fn may_match(
    program: &DirectProgram,
    active: ActiveScreenView<'_>,
    nbytes: SourceBytes<'_>,
) -> Flag {
    for &cid in active.active_token_roots {
        let c = &program.clauses[cid.0];
        let g = program.fast_gates[cid.0];
        if nbytes.0.len() < usize::from(g.min_len) {
            continue;
        }
        if g.needle_a != 0 {
            let found = if g.needle_b != 0 {
                memchr::memchr2(g.needle_a, g.needle_b, nbytes.0).is_some()
            } else {
                memchr::memchr(g.needle_a, nbytes.0).is_some()
            };
            if !found {
                continue;
            }
        }
        if !c.root_needles.is_empty() {
            if needles_ok(&c.root_needles, nbytes) == Flag::Raised {
                return Flag::Raised;
            }
            continue;
        }
        if let TokenRootPresence::Token(tr) = &c.token_root
            && let TokenRootPattern::Unanchored(re) = &tr.unanchored_regex
        {
            if re.is_match(nbytes.0) {
                return Flag::Raised;
            }
            continue;
        }
        return Flag::Raised;
    }
    Flag::Lowered
}

#[inline]
fn admit_token_gate(
    program: &DirectProgram,
    cid: ClauseId,
    gate: ClauseFastGate,
    tok: SyntaxToken,
    tbytes: SourceBytes<'_>,
) -> Flag {
    if tbytes.0.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, tbytes.0).is_some()
        } else {
            memchr::memchr(gate.needle_a, tbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let c = &program.clauses[cid.0];
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&b) = tbytes.0.first()
        && b < 128
        && (c.first_byte[usize::from(b >> 6)] & (1_u64 << (b & 63))) == 0
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0 && needles_ok(&c.root_needles, tbytes) == Flag::Lowered {
        return Flag::Lowered;
    }
    Flag::Raised
}

pub(super) struct TokenRootsService<I> {
    instruments: I,
    scratch_tokens: Vec<SyntaxToken>,
}

impl<I: Instruments> TokenRootsService<I> {
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            scratch_tokens: Vec::new(),
        }
    }
}

impl<I: Instruments> TokenRootsServicePort for TokenRootsService<I> {
    type Session<'a, T: SyntaxTreeServicePort + 'a>
        = TokenRootsReader<'a, Self, T>
    where
        Self: 'a;

    #[inline]
    fn subtree_may_match(
        &self,
        program: &DirectProgram,
        active: ActiveScreenView<'_>,
        nbytes: SourceBytes<'_>,
    ) -> Flag {
        may_match(program, active, nbytes)
    }
}

/// Per-file token-root reader borrowing the owning token-roots service and one live syntax tree.
pub(super) struct TokenRootsReader<'a, Owner, T> {
    owner: &'a mut Owner,
    tree: &'a T,
}

impl<'a, Owner, T> TokenRootsReader<'a, Owner, T> {
    #[inline]
    pub(super) fn with(owner: &'a mut Owner, tree: &'a T) -> Self {
        Self { owner, tree }
    }
}

impl<'a, Owner, T> From<(&'a mut Owner, &'a T)> for TokenRootsReader<'a, Owner, T> {
    #[inline]
    fn from((owner, tree): (&'a mut Owner, &'a T)) -> Self {
        Self::with(owner, tree)
    }
}

impl<I: Instruments, T: SyntaxTreeServicePort> TokenRootsSessionServicePort<T::Node>
    for TokenRootsReader<'_, TokenRootsService<I>, T>
{
    #[inline]
    fn eval_node(
        &mut self,
        active: ActiveScreenView<'_>,
        input: TokenRootInput<'_, T::Node>,
        out: &mut Vec<TokenRootHit<T::Node>>,
    ) -> Result<(), WalkError> {
        self.owner
            .instruments
            .measure_leaf(PointName::from(module_path!()), || {
                out.clear();
                if may_match(input.program, active, input.nbytes) == Flag::Lowered {
                    return Ok(());
                }
                self.owner.scratch_tokens.clear();
                self.tree.tokens(
                    input.node,
                    input.token_plan.selection,
                    &mut self.owner.scratch_tokens,
                );
                let owner = AncestorFrame {
                    node: input.node,
                    facts: input.facts,
                };
                for ti in 0..self.owner.scratch_tokens.len() {
                    let tok = self.owner.scratch_tokens[ti];
                    let tbytes = slice_span(input.source, tok.span)?;
                    let tk = usize::from(u16::from(tok.kind));
                    for &cid in input
                        .program
                        .token_by_kind
                        .get(tk)
                        .map_or(&[][..], Box::as_ref)
                        .iter()
                        .chain(&input.program.any_token_clauses)
                    {
                        if active.admitted.get(cid.0) != Some(&Flag::Raised) {
                            continue;
                        }
                        let gate = input.program.fast_gates[cid.0];
                        if admit_token_gate(input.program, cid, gate, tok, tbytes) == Flag::Lowered
                        {
                            continue;
                        }
                        out.push(TokenRootHit {
                            cid,
                            owner,
                            token: tok,
                            field_index: Count(ti),
                        });
                    }
                }
                Ok(())
            })
    }
}
