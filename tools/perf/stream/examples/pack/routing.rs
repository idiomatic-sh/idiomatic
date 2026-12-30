//! Compile predicates once. Exact literal alternatives share a dispatch
//! table, so an event only wakes paths that can consume its kind and value.
use super::shape::{Op, Operand, Test};
use hashbrown::HashMap;
use regex::Regex;
use std::cmp::Ordering;
use std::io;

pub enum Value<'a> {
    Deferred,
    Missing,
    Number(i64),
    Text(&'a str),
}
pub trait Facts {
    fn read(&self, property: &str) -> Value<'_>;
}
pub struct Event<'a, F> {
    pub kind: &'static str,
    pub index: usize,
    pub field: Option<&'static str>,
    pub token: bool,
    pub start: u64,
    pub facts: &'a F,
}
pub fn compare(order: Ordering, op: Op) -> bool {
    match op {
        Op::Equal => order.is_eq(),
        Op::Unequal => order.is_ne(),
        Op::Less => order.is_lt(),
        Op::Greater => order.is_gt(),
        Op::AtMost => order.is_le(),
        Op::AtLeast => order.is_ge(),
        _ => false,
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Selector {
    pub token: bool,
    pub kinds: Vec<String>,
    pub field: Option<String>,
    pub tests: Vec<Test>,
    pub parents: Vec<std::collections::BTreeSet<String>>,
}
pub struct Gate {
    pub selector: Selector,
    patterns: Vec<Option<Regex>>,
    dispatch: Option<usize>,
    pub unconditional: bool,
}
fn pattern(test: &Test) -> io::Result<Option<Regex>> {
    match (test.op, &test.rhs) {
        (Op::Matches | Op::Excludes, Operand::Text(value)) => {
            Regex::new(value).map(Some).map_err(io::Error::other)
        }
        (Op::In | Op::NotIn, Operand::Set(_)) => Ok(None),
        (Op::Matches | Op::Excludes | Op::In | Op::NotIn, _)
        | (_, Operand::Read(..) | Operand::Set(_)) => {
            Err(io::Error::other("unsupported predicate"))
        }
        _ => Ok(None),
    }
}
impl Gate {
    pub fn compile(selector: Selector) -> io::Result<Self> {
        let patterns = selector
            .tests
            .iter()
            .map(pattern)
            .collect::<io::Result<_>>()?;
        let dispatch = selector.tests.iter().position(|test| {
            matches!(
                (test.op, &test.rhs),
                (Op::In, Operand::Set(_)) | (Op::Equal, Operand::Text(_))
            )
        });
        Ok(Self {
            unconditional: !selector.kinds.is_empty()
                && selector.field.is_none()
                && selector.parents.is_empty()
                && selector.tests.len() == usize::from(dispatch.is_some()),
            selector,
            patterns,
            dispatch,
        })
    }
    pub fn accepts<F: Facts>(&self, event: &Event<'_, F>, parents: &[&str]) -> bool {
        let sel = &self.selector;
        if sel.token != event.token
            || sel
                .field
                .as_deref()
                .is_some_and(|field| event.field != Some(field))
            || sel.parents.len() > parents.len()
        {
            return false;
        }
        for (kinds, p) in sel.parents.iter().zip(parents.iter().rev()) {
            if !kinds.is_empty() && kinds.get(*p).is_none() {
                return false;
            }
        }
        for (n, test) in sel.tests.iter().enumerate() {
            if self.dispatch == Some(n) {
                continue;
            }
            let op = test.op;
            let pass = match (event.facts.read(&test.property), &test.rhs) {
                (Value::Number(a), Operand::Number(b)) => compare(a.cmp(b), op),
                (Value::Text(a), Operand::Text(b)) => match &self.patterns[n] {
                    Some(p) => p.is_match(a) == (op == Op::Matches),
                    None => compare(a.cmp(b), op),
                },
                (Value::Text(a), Operand::Set(set)) => set.get(a).is_some() == (op == Op::In),
                _ => false,
            };
            if !pass {
                return false;
            }
        }
        true
    }
}

#[derive(Default)]
struct Targets(Vec<usize>);
#[derive(Default)]
struct Dispatch {
    values: HashMap<String, Targets>,
}
#[derive(Default)]
struct Bucket {
    all: Vec<usize>,
    by_value: HashMap<String, Dispatch>,
}
impl Bucket {
    fn add(&mut self, id: usize, gate: &Gate) {
        let Some(n) = gate.dispatch else {
            self.all.push(id);
            return;
        };
        let test = &gate.selector.tests[n];
        let values = &mut self
            .by_value
            .entry_ref(test.property.as_str())
            .or_default()
            .values;
        let mut push = |key: &String| values.entry_ref(key.as_str()).or_default().0.push(id);
        match &test.rhs {
            Operand::Text(x) => push(x),
            Operand::Set(xs) => xs.iter().for_each(push),
            _ => unreachable!(),
        }
    }
    #[inline]
    fn visit(&self, facts: &impl Facts, emit: &mut impl FnMut(usize)) {
        self.all.iter().copied().for_each(&mut *emit);
        for (prop, table) in &self.by_value {
            if let Value::Text(value) = facts.read(prop)
                && let Some(list) = table.values.get(value)
            {
                list.0.iter().copied().for_each(&mut *emit);
            }
        }
    }
}
pub type Vocabulary = fn(&str) -> Option<usize>;

#[derive(Default)]
pub struct Routes {
    pub mask: u128,
    by_kind: Vec<Option<Box<Bucket>>>,
    wildcard: Option<Box<Bucket>>,
}
impl Routes {
    pub fn empty(&self) -> bool {
        self.by_kind.is_empty() && self.wildcard.is_none()
    }
    pub fn add(&mut self, id: usize, gate: &Gate, kind: Vocabulary) -> io::Result<()> {
        if gate.selector.kinds.is_empty() {
            self.mask = u128::MAX;
            self.wildcard.get_or_insert_default().add(id, gate);
        }
        for name in &gate.selector.kinds {
            let index = kind(name).ok_or_else(|| io::Error::other("unknown syntax kind"))?;
            self.mask |= 1u128 << index.min(127);
            if self.by_kind.len() <= index {
                self.by_kind.resize_with(index + 1, || None);
            }
            self.by_kind[index].get_or_insert_default().add(id, gate);
        }
        Ok(())
    }
    #[inline]
    pub fn visit<F: Facts>(&self, event: &Event<'_, F>, mut emit: impl FnMut(usize)) {
        if let Some(Some(bucket)) = self.by_kind.get(event.index) {
            bucket.visit(event.facts, &mut emit);
        }
        if let Some(bucket) = &self.wildcard {
            bucket.visit(event.facts, &mut emit);
        }
    }
}
