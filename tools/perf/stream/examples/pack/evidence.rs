//! Return counts for guards and just the projected columns for unsealed
//! results. An exclusion is a set lookup, independent of declaration order.
use super::names::History;
use super::plan::{Action, Program};
use super::shape::{Column, Fold, Seal};
use hashbrown::{DefaultHashBuilder, HashMap, HashSet};
use std::io;
use std::rc::Rc;
use stream_proof::interface::Span;

type Text = Rc<str>;
#[derive(Default)]
pub struct Row {
    pub span: Option<Span>,
    key: Option<Text>,
    detail: Option<Text>,
}

impl Row {
    fn outside(&self, set: &HashSet<Text>) -> bool {
        self.key.as_ref().is_some_and(|key| !set.contains(key))
    }
}
/// Most edges transport a count or one span. Allocate a relation only
/// when a query actually needs a column or a second result.
#[derive(Default)]
pub enum Payload {
    #[default]
    Guard,
    Span(Span),
    Spans(Vec<Span>),
    Rows(Vec<Row>),
    Index(HashSet<Text>),
}
impl Payload {
    fn extend(&mut self, other: Self, intersection: bool) {
        match (self, other) {
            (Self::Guard, Self::Guard) => {}
            (a @ Self::Span(_), Self::Span(b)) => {
                let Self::Span(start) = a else { unreachable!() };
                *a = Self::Spans(vec![*start, b]);
            }
            (a @ Self::Span(_), Self::Spans(b)) => {
                let Self::Span(start) = a else { unreachable!() };
                let mut spans = Vec::with_capacity(b.len() + 1);
                spans.push(*start);
                spans.extend(b);
                *a = Self::Spans(spans);
            }
            (Self::Spans(a), Self::Span(b)) => a.push(b),
            (Self::Spans(a), Self::Spans(b)) => a.extend(b),
            (Self::Rows(a), Self::Rows(b)) => a.extend(b),
            (Self::Index(a), Self::Index(b)) if intersection => {
                *a = a.intersection(&b).map(Rc::clone).collect();
            }
            (Self::Index(a), Self::Index(b)) => a.extend(b),
            _ => unreachable!("one edge has one projection schema"),
        }
    }
    fn rows(self) -> io::Result<Vec<Row>> {
        match self {
            Self::Span(span) => Ok(vec![Row {
                span: Some(span),
                ..Default::default()
            }]),
            Self::Rows(rows) => Ok(rows),
            Self::Guard => Ok(Vec::new()),
            _ => Err(io::Error::other("invalid projected columns")),
        }
    }
    fn constrain(&mut self, mut other: Self) -> io::Result<()> {
        if matches!(other, Self::Guard) {
            return Ok(());
        }
        if matches!(self, Self::Guard) {
            *self = other;
            return Ok(());
        }
        if let Self::Span(at) = other
            && let Self::Rows(rows) = self
        {
            rows.iter_mut().for_each(|r| r.span = Some(at));
            return Ok(());
        }
        if matches!(other, Self::Rows(_)) && matches!(self, Self::Span(_)) {
            std::mem::swap(self, &mut other);
            return self.attach_span(other);
        }
        let mut rows = std::mem::take(self).rows()?;
        let mut extra = other.rows()?;
        // A scalar column may qualify several rows on either side.
        if rows.len() == 1 && extra.len() > 1 {
            std::mem::swap(&mut rows, &mut extra);
        }
        if extra.len() != 1 {
            return Err(io::Error::other(
                "unsupported product of independent bindings",
            ));
        }
        let mut col = extra.pop().unwrap();
        if let [row] = rows.as_mut_slice() {
            if col.span.is_some() {
                row.span = col.span;
            }
            if col.key.is_some() {
                row.key = col.key.take();
            }
            if col.detail.is_some() {
                row.detail = col.detail.take();
            }
        } else {
            for row in &mut rows {
                if col.span.is_some() {
                    row.span = col.span;
                }
                if let Some(key) = &col.key {
                    row.key = Some(Rc::clone(key));
                }
                if let Some(detail) = &col.detail {
                    row.detail = Some(Rc::clone(detail));
                }
            }
        }
        *self = Self::Rows(rows);
        Ok(())
    }
    fn attach_span(&mut self, span: Self) -> io::Result<()> {
        if let (Self::Span(at), Self::Rows(rows)) = (span, self) {
            rows.iter_mut().for_each(|r| r.span = Some(at));
            return Ok(());
        }
        Err(io::Error::other("missing span"))
    }
    pub fn emit(self, mut write: impl FnMut(Span) -> io::Result<()>) -> io::Result<()> {
        match self {
            Self::Span(span) => write(span),
            Self::Spans(spans) => spans.into_iter().try_for_each(write),
            Self::Rows(rows) => rows.into_iter().try_for_each(|r| {
                write(
                    r.span
                        .ok_or_else(|| io::Error::other("missing projection"))?,
                )
            }),
            _ => Err(io::Error::other("missing result")),
        }
    }
}

#[derive(Default)]
pub struct Siblings {
    pub history: History,
    types: HashMap<Text, Option<Text>>,
}

impl Siblings {
    pub fn close(&mut self) {
        self.history.close();
        self.types.clear();
        self.types.shrink_to(128);
    }
    fn tuple(&mut self, rows: &mut Vec<Row>, hash: &DefaultHashBuilder) -> io::Result<()> {
        let mut keep = 0;
        let mut combined = String::with_capacity(64);
        let previous = self.history.watermark();
        for n in 0..rows.len() {
            let row = &rows[n];
            let key = row
                .key
                .as_deref()
                .ok_or_else(|| io::Error::other("missing tuple key"))?;

            use std::fmt::Write;
            combined.clear();
            write!(combined, "{}:{key}", key.len()).unwrap();
            if let Some(detail) = &row.detail {
                combined.push_str(detail);
            }
            if self.history.intern(&combined, hash)? < previous {
                rows.swap(keep, n);
                keep += 1;
            }
        }
        rows.truncate(keep);
        Ok(())
    }
    fn conflicts(
        &mut self,
        rows: &mut Vec<Row>,
        equivalent: &std::collections::BTreeSet<String>,
    ) -> io::Result<()> {
        let mut pending = Vec::with_capacity(rows.len());
        let mut keep = 0;
        for n in 0..rows.len() {
            let row = &mut rows[n];
            let key = row
                .key
                .take()
                .ok_or_else(|| io::Error::other("missing group key"))?;
            let mut detail = row
                .detail
                .take()
                .ok_or_else(|| io::Error::other("missing group value"))?;
            if equivalent.contains(&*detail) {
                detail = Rc::from(equivalent.first().unwrap().as_str());
            }
            let emit = self
                .types
                .get(&key)
                .is_some_and(|v| v.as_ref() != Some(&detail));
            pending.push((key, detail));
            if emit {
                rows.swap(keep, n);
                keep += 1;
            }
        }
        // Two fields in the same sibling must never witness each other.
        for (key, value) in pending {
            self.types
                .entry(key)
                .and_modify(|v| {
                    if v.as_ref() != Some(&value) {
                        *v = None;
                    }
                })
                .or_insert(Some(value));
        }
        rows.truncate(keep);
        Ok(())
    }
}

/// A scope stores only the actions that received evidence. Sparse slots
/// keep a deeply nested query independent of the total number of clauses.
#[derive(Default)]
pub struct Evidence {
    count: usize,
    data: Payload,
}
#[derive(Default)]
pub struct Inbox {
    entries: HashMap<usize, Evidence>,
    pub histories: HashMap<usize, Box<Siblings>>,
}
impl Inbox {
    pub fn has(&self, id: usize) -> bool {
        self.entries.contains_key(&id)
    }
    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.entries.clear();
            self.entries.shrink_to(128);
        }
        self.histories.values_mut().for_each(|state| state.close());
    }
    pub fn receive(&mut self, id: usize, data: Payload, action: &Action) -> bool {
        let entry = self.entries.entry(id).or_default();
        if entry.count != 0 {
            if action.seal != Seal::First {
                entry.count += 1;
                entry.data.extend(data, action.intersect);
            }
            return false;
        }
        entry.count = 1;
        entry.data = data;
        true
    }
    pub fn seal(
        &mut self,
        plan: &Program,
        action: &Action,
        span: Span,
        value: Option<Text>,
    ) -> io::Result<Option<Payload>> {
        let mut batch = if action.project {
            Payload::Span(span)
        } else {
            Payload::Guard
        };
        let mut names = None;
        if let Some((column, _)) = &action.capture {
            let text = value.ok_or_else(|| io::Error::other("missing captured property"))?;
            if *column == Column::Index {
                batch = Payload::Index(HashSet::from([text]));
            } else {
                let mut row = Row {
                    span: action.project.then_some(span),
                    ..Default::default()
                };
                if *column == Column::Key {
                    row.key = Some(text);
                } else {
                    row.detail = Some(text);
                }
                batch = Payload::Rows(vec![row]);
            }
        }
        for &id in &action.requirements {
            let child = &plan.actions[id];
            let entry = self.entries.get_mut(&id);
            let count = entry.as_ref().map_or(0, |e| e.count);
            let ok = match child.seal {
                Seal::Exists | Seal::First => count != 0,
                Seal::Absent => child.index || count == 0,
                Seal::Count(n) => count == n,
                Seal::Last => return Err(io::Error::other("uncompiled sibling relation")),
            };
            if !ok {
                return Ok(None);
            }
            if !child.index
                && entry
                    .as_ref()
                    .is_none_or(|e| matches!(e.data, Payload::Guard))
            {
                continue;
            }
            let data = entry
                .map(|e| std::mem::take(&mut e.data))
                .unwrap_or_default();
            if child.index {
                if let Payload::Index(set) = data {
                    names = Some(set);
                }
            } else {
                batch.constrain(data)?;
            }
        }
        if action.index && !matches!(batch, Payload::Index(_)) {
            return Ok(Some(Payload::Index(names.unwrap_or_default())));
        }
        if let Some(set) = names
            && let Payload::Rows(rows) = &mut batch
        {
            rows.retain(|r| r.outside(&set));
            if rows.is_empty() {
                return Ok(None);
            }
        }
        Ok(Some(batch))
    }
    pub fn finish(
        &mut self,
        id: usize,
        action: &Action,
        batch: &mut Payload,
        hash: &DefaultHashBuilder,
    ) -> io::Result<bool> {
        if let Payload::Rows(rows) = batch {
            match &action.fold {
                Fold::Tuple => self.histories.entry(id).or_default().tuple(rows, hash)?,
                Fold::Conflict(set) => {
                    self.histories.entry(id).or_default().conflicts(rows, set)?
                }
                _ => {}
            }
            return Ok(!rows.is_empty());
        }
        Ok(true)
    }
}
