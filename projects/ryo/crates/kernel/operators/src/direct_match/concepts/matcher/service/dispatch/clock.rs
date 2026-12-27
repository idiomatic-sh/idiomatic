//! Zero-cost monomorphized observer forwarding helpers for `dispatch::exec_ops`.

use super::super::super::interface::MatcherServicePort;
use super::super::MatcherSessionService;
use crate::direct_match::schema::MatcherObserver;
use instrumentation::Instruments as _;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Capture a start timestamp via the session's monomorphized observer.
#[inline]
pub(super) fn stamp<Owner, T, O>(session: &MatcherSessionService<'_, Owner, T, O>) -> O::Stamp
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session.observer.stamp(|| session.instruments.now_ns())
}

/// Record elapsed local-predicate nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_local(started, || session.instruments.now_ns());
}

/// Record elapsed child/field-axis nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record_child<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_child(started, || session.instruments.now_ns());
}

/// Record elapsed ancestor-axis nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record_anc<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_anc(started, || session.instruments.now_ns());
}

/// Record elapsed descendant-axis nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record_desc<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_desc(started, || session.instruments.now_ns());
}

/// Record elapsed unkeyed sibling-axis nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record_sib<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_sib(started, || session.instruments.now_ns());
}

/// Record elapsed keyed sibling-axis nanoseconds via the session's monomorphized observer.
#[inline]
pub(super) fn record_keyed_sib<Owner, T, O>(
    session: &mut MatcherSessionService<'_, Owner, T, O>,
    started: O::Stamp,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
    O: MatcherObserver,
{
    session
        .observer
        .record_keyed_sib(started, || session.instruments.now_ns());
}
