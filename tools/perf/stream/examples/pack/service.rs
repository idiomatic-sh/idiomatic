//! A reader owns one open stack. Parent routes live for one level,
//! descendant routes live until their subscribing frame seals.
use super::evidence::{Inbox, Payload};
use super::plan::Program;
use super::publication::Publication;
use super::routing::{Event, Facts, Routes, Value, compare};
use super::shape::Fold;
use hashbrown::DefaultHashBuilder;
use std::io;
use std::path::Path;
use std::rc::Rc;
use stream_proof::interface::Span;
use stream_proof::outbound::findings::adapters::journal::Records;

struct Active {
    id: usize,
    destination: usize,
    value: Option<Rc<str>>,
    deferred: bool,
}
#[derive(Default)]
struct Frame {
    start: u64,
    children: usize,
    before: usize,
    mask: u128,
    active_mask: u128,
    paths: Vec<usize>,
    watches: Vec<usize>,
    active: Vec<Active>,
    inbox: Inbox,
}
pub struct Session<'a, W: Records> {
    plan: &'a Program,
    stack: Vec<Frame>,
    kinds: Vec<&'static str>,
    subscriptions: Vec<(usize, usize)>,
    hash: DefaultHashBuilder,
    last: Vec<Option<Span>>,
    witnesses: hashbrown::HashSet<(usize, u64, u64)>,
    pub output: Publication<'a, W>,
}

fn text<'a>(facts: &'a impl Facts, prop: &str) -> io::Result<&'a str> {
    match facts.read(prop) {
        Value::Text(s) => Ok(s),
        _ => Err(io::Error::other("missing text fact")),
    }
}

impl<'a, W: Records> Session<'a, W> {
    pub fn new(plan: &'a Program, path: &Path, writer: W) -> io::Result<Self> {
        Ok(Self {
            plan,
            stack: vec![Frame::default()],
            kinds: Vec::new(),
            subscriptions: Vec::new(),
            hash: DefaultHashBuilder::default(),
            last: vec![None; plan.rules],
            witnesses: hashbrown::HashSet::new(),
            output: Publication::new(&plan.policy, writer, path)?,
        })
    }
    #[inline]
    pub fn observes(&self, kind: usize) -> bool {
        self.stack[self.kinds.len()].mask & (1u128 << kind.min(127)) != 0
    }
    /// A fact that depends on a whole subtree is requested only on a hit.
    pub fn enter<F: Facts>(&mut self, event: Event<'_, F>) -> io::Result<bool> {
        let depth = self.kinds.len() + 1;
        if self.stack.len() == depth {
            self.stack.push(Frame::default());
        }
        let (parents, frames) = self.stack.split_at_mut(depth);
        let current = &mut frames[0];
        let parent = &mut parents[depth - 1];
        parent.children += 1;
        current.start = event.start;
        current.before = self.subscriptions.len();
        current.active_mask = parent.active_mask;
        current.mask = parent.active_mask | self.plan.roots.mask;
        let plan = self.plan;
        let mut route = |routes: &Routes, destination| {
            routes.visit(&event, |path| {
                let p = &plan.paths[path];
                if !p.gate.unconditional && !p.gate.accepts(&event, &self.kinds) {
                    return;
                }
                if !p.children.empty() {
                    current.paths.push(path);
                    current.mask |= p.children.mask;
                }
                if !p.descendants.empty() {
                    current.watches.push(path);
                    current.active_mask |= p.descendants.mask;
                    current.mask |= p.descendants.mask;
                }
                for &id in &p.actions {
                    current.active.push(Active {
                        id,
                        destination,
                        value: None,
                        deferred: false,
                    });
                }
            });
        };
        route(&plan.roots, 0);
        for &path in &parent.paths {
            route(&plan.paths[path].children, depth - 1);
        }
        for &(path, dest) in &self.subscriptions {
            route(&plan.paths[path].descendants, dest);
        }
        self.subscriptions
            .extend(current.watches.drain(..).map(|path| (path, depth)));
        self.kinds.push(event.kind);
        let mut requested = false;
        let mut kept = 0;
        for i in 0..current.active.len() {
            let item = &mut current.active[i];
            let id = item.id;
            let op = &plan.actions[id];
            if op.local_parent {
                item.destination = depth - 1;
            }
            if let Some((_, prop)) = &op.capture {
                item.value = Some(Rc::from(text(event.facts, prop)?));
            }
            let (scope, property, comparison) = match &op.fold {
                Fold::Previous(prop, cmp) => (depth - 1, prop, Some(*cmp)),
                Fold::Prior(prop) => (0, prop, None),
                Fold::Distinct(prop) => (depth - 1, prop, None),
                _ => {
                    current.active.swap(kept, i);
                    kept += 1;
                    continue;
                }
            };
            let pass = match event.facts.read(property) {
                Value::Text(key) => {
                    let history = &mut parents[scope]
                        .inbox
                        .histories
                        .entry(id)
                        .or_default()
                        .history;
                    let (seen, order) = history.advance(key, comparison.is_none(), &self.hash)?;
                    comparison.map_or(seen, |cmp| order.is_some_and(|o| compare(o, cmp)))
                }
                Value::Deferred if matches!(op.fold, Fold::Distinct(_)) => {
                    requested = true;
                    item.deferred = true;
                    true
                }
                _ => return Err(io::Error::other("missing history property")),
            };
            if pass && op.conditional {
                current.inbox.receive(id, Payload::Guard, op);
            } else if pass {
                current.active.swap(kept, i);
                kept += 1;
            }
        }
        current.active.truncate(kept);
        Ok(requested)
    }
    pub fn leave(&mut self, end: u64, deferred: Option<&str>) -> io::Result<()> {
        let depth = self.kinds.len();
        let (parents, frames) = self.stack.split_at_mut(depth);
        let current = &mut frames[0];
        let span = Span {
            start: current.start,
            end,
        };
        self.kinds.pop();
        self.subscriptions.truncate(current.before);
        for item in current.active.drain(..) {
            let action = &self.plan.actions[item.id];
            if matches!(action.fold, Fold::Only) && current.children != 1 {
                continue;
            }
            if item.deferred {
                let key = deferred.ok_or_else(|| io::Error::other("expected closed fact"))?;
                let history = &mut parents[depth - 1]
                    .inbox
                    .histories
                    .entry(item.id)
                    .or_default()
                    .history;
                if !history.advance(key, true, &self.hash)?.0 {
                    continue;
                }
            }
            let mut batch = if action.requirements.is_empty() && action.capture.is_none() {
                if action.project {
                    Payload::Span(span)
                } else {
                    Payload::Guard
                }
            } else {
                let Some(batch) = current.inbox.seal(self.plan, action, span, item.value)? else {
                    continue;
                };
                batch
            };
            if (action.group || matches!(action.fold, Fold::Tuple | Fold::Conflict(_)))
                && !parents[depth - 1]
                    .inbox
                    .finish(item.id, action, &mut batch, &self.hash)?
            {
                continue;
            }
            let receiver = &self.plan.actions[action.target];
            if let Some(rule) = receiver.output {
                if receiver.conditional && !parents[item.destination].inbox.has(action.target) {
                    continue;
                }
                batch.emit(|at| {
                    if self.last[rule] != Some(at)
                        && (!self.plan.union[rule]
                            || self.witnesses.insert((rule, at.start, at.end)))
                    {
                        self.output.emit(rule, at)?;
                        self.last[rule] = Some(at);
                    }
                    Ok(())
                })?;
            } else {
                let destination = item.destination - action.distance;
                let dest = &mut parents[destination];
                if dest.inbox.receive(action.target, batch, receiver)
                    && let Some(id) = receiver.wake
                {
                    dest.active.push(Active {
                        id,
                        destination: destination - 1,
                        value: None,
                        deferred: false,
                    });
                }
            }
        }
        current.paths.clear();
        current.children = 0;
        current.inbox.clear();
        Ok(())
    }
}
