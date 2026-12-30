//! Orient a bounded, flat clause into forward dependencies. The planner
//! supplies slots and edges. No rule identity is needed in this pass.
use super::shape::{Clause, Column, Fold, Op, Operand, Seal, Shape, Test, Via};
use hashbrown::HashMap;
use std::io;

fn require(ok: bool) -> io::Result<()> {
    ok.then_some(())
        .ok_or_else(|| io::Error::other("invalid or unsupported dependency in clause"))
}
pub struct Reduction {
    pub nodes: Vec<Shape>,
    pub order: Vec<(usize, Option<usize>)>,
    slots: HashMap<usize, usize>,
    root: usize,
    owner: Vec<Option<usize>>,
    edge_slot: Vec<usize>,
}

impl Reduction {
    pub fn orient(clause: Clause) -> io::Result<Self> {
        let nodes = clause.nodes;
        require(
            nodes
                .first()
                .is_some_and(|n| n.via == Via::Root && !n.kinds.is_empty()),
        )?;
        let mut this = Self {
            order: Vec::with_capacity(nodes.len() + 1),
            slots: HashMap::new(),
            owner: vec![None; nodes.len()],
            edge_slot: vec![0; nodes.len()],
            root: 0,
            nodes,
        };
        this.bind()?;
        if let Some(group) = clause.group {
            let id = this.slot(group)?;
            this.nodes[id].group = true;
        }
        let mut comparisons = Vec::with_capacity(clause.conditions.len());
        for condition in clause.conditions {
            if matches!(condition.rhs, Operand::Read(..)) {
                comparisons.push(condition);
            } else {
                this.condition(condition)?;
            }
        }
        this.downward()?;
        if let Some((owner, prev)) = this.edge(Via::After) {
            this.nodes[owner].edges.retain(|&id| id != prev);
            this.siblings(owner, prev, comparisons, clause.any)?;
        } else {
            require(comparisons.is_empty() && clause.any.is_empty())?;
        }
        this.walk()?;
        this.joins()?;
        Ok(this)
    }

    fn bind(&mut self) -> io::Result<()> {
        let owned = &mut self.owner;
        for (id, node) in self.nodes.iter().enumerate() {
            if let Some(slot) = node.slot {
                require(self.slots.insert(slot, id).is_none())?;
            }
            node.edges.iter().enumerate().try_for_each(|(at, &child)| {
                require(child > id && child < owned.len() && owned[child].is_none())?;
                owned[child] = Some(id);
                self.edge_slot[child] = at;
                Ok::<_, io::Error>(())
            })?;
        }
        require(self.slots.contains_key(&0) && owned[1..].iter().all(Option::is_some))
    }
    fn slot(&self, slot: usize) -> io::Result<usize> {
        self.slots
            .get(&slot)
            .copied()
            .ok_or_else(|| io::Error::other("unbound slot"))
    }
    fn condition(&mut self, mut t: Test) -> io::Result<()> {
        let id = self.slot(
            t.slot
                .take()
                .ok_or_else(|| io::Error::other("missing test slot"))?,
        )?;
        let node = &mut self.nodes[id];
        if t.prior {
            require(t.op == Op::Greater && t.rhs == Operand::Number(0) && node.edges.is_empty())?;
            node.fold = Fold::Prior(t.property);
        } else {
            node.tests.push(t);
        }
        Ok(())
    }
    fn edge(&self, via: Via) -> Option<(usize, usize)> {
        let child = self.nodes.iter().position(|node| node.via == via)?;
        self.owner[child].map(|id| (id, child))
    }
    fn lift(&mut self, owner: usize, up: usize, via: Via) -> io::Result<()> {
        require(self.nodes[up].seal == Seal::Exists)?;
        self.nodes[owner].edges.retain(|&child| child != up);
        self.nodes[up].via = Via::Root;
        self.nodes[self.root].via = via;
        self.nodes[up].edges.push(self.root);
        self.root = up;
        Ok(())
    }
    fn downward(&mut self) -> io::Result<()> {
        if self.edge(Via::Before).is_some() {
            self.only(Via::Before)?;
            self.only(Via::After)?;
            self.nodes[0].via = Via::Child;
            self.root = self.nodes.len();
            self.nodes.push(Shape {
                fold: Fold::Only,
                edges: vec![0],
                ..Shape::default()
            });
        }
        // Collapse pure kind constraints into a short parent test, deepest first.
        for child in (1..self.owner.len()).rev() {
            let p = &self.nodes[child];
            if p.via != Via::Parent
                || p.seal != Seal::Exists
                || !p.edges.is_empty()
                || p.slot.is_some()
                || !p.tests.is_empty()
                || p.key.is_some()
                || p.token
            {
                continue;
            }
            let id = self.owner[child].unwrap();
            let at = self.edge_slot[child];
            require(self.nodes[id].edges.get(at) == Some(&child))?;
            self.nodes[id].edges.swap_remove(at);
            let mut p = std::mem::take(&mut self.nodes[child]);
            self.nodes[id].parents.push(p.kinds);
            self.nodes[id].parents.append(&mut p.parents);
        }
        if let Some((owner, up)) = self.edge(Via::Parent) {
            require(owner == self.root)?;
            self.lift(owner, up, Via::Child)?;
        }
        if let Some((owner, up)) = self.edge(Via::Ancestor) {
            self.lift(owner, up, Via::Descendant)?;
        }
        Ok(())
    }
    fn only(&mut self, via: Via) -> io::Result<()> {
        let (owner, id) = self
            .edge(via)
            .ok_or_else(|| io::Error::other("missing sibling boundary"))?;
        let e = &self.nodes[id];
        require(
            owner == 0
                && e.seal == Seal::Absent
                && e.kinds.is_empty()
                && e.edges.is_empty()
                && e.tests.is_empty()
                && e.key.is_none(),
        )?;
        self.nodes[owner].edges.retain(|&n| n != id);
        self.owner[id] = None;
        Ok(())
    }
    fn siblings(
        &mut self,
        id: usize,
        prev: usize,
        mut tests: Vec<Test>,
        mut any: Vec<Vec<Vec<Test>>>,
    ) -> io::Result<()> {
        let (node, prior) = (&self.nodes[id], &self.nodes[prev]);
        require(
            matches!(node.fold, Fold::None) && prior.tests.is_empty() && node.tests.is_empty(),
        )?;
        if prior.seal == Seal::Last {
            require(tests.len() == 1 && any.is_empty())?;
            let test = tests.pop().unwrap();
            let Operand::Read(right, prop) = test.rhs else {
                unreachable!()
            };
            require(
                node.slot == test.slot
                    && prior.slot == Some(right)
                    && node.kinds == prior.kinds
                    && prior.edges.is_empty()
                    && test.property == prop,
            )?;
            self.nodes[id].fold = Fold::Previous(prop, test.op);
            return Ok(());
        }
        require(prior.seal == Seal::Exists)?;
        let (a, b, prop) = self.nodes[prev]
            .key
            .take()
            .ok_or_else(|| io::Error::other("missing sibling key"))?;
        let (node, prior) = (&self.nodes[id], &self.nodes[prev]);
        if prior.edges.is_empty() {
            require(
                node.slot == Some(a)
                    && prior.slot == Some(b)
                    && (node.kinds == prior.kinds || prior.kinds.is_empty())
                    && tests.is_empty()
                    && any.is_empty(),
            )?;
            self.nodes[id].fold = Fold::Distinct(prop);
            return Ok(());
        }
        let pairs = self.parallel(id, prev)?;
        require(
            (1..=2).contains(&tests.len())
                && tests[0].slot == Some(a)
                && tests[0].rhs == Operand::Read(b, prop),
        )?;
        self.nodes[id].fold = Fold::Tuple;
        tests.into_iter().enumerate().try_for_each(|(n, test)| {
            let left = test
                .slot
                .ok_or_else(|| io::Error::other("missing comparison slot"))?;
            let Operand::Read(right, p) = test.rhs else {
                unreachable!()
            };
            let key = self.slot(left)?;
            require(test.property == p && pairs.get(&key) == Some(&self.slot(right)?))?;
            if test.op == Op::Unequal && n == 1 {
                self.nodes[id].fold = exception(&any, left, right, &p)?;
                any.clear();
            } else {
                require(test.op == Op::Equal)?;
            }
            self.nodes[key].capture = Some((if n == 0 { Column::Key } else { Column::Detail }, p));
            Ok::<_, io::Error>(())
        })?;
        require(any.is_empty())
    }
    /// Only symmetric sibling selections admit a single running index.
    fn parallel(&self, id: usize, prev: usize) -> io::Result<HashMap<usize, usize>> {
        let mut todo = vec![(id, prev)];
        let mut pairs = HashMap::new();
        while let Some((x, y)) = todo.pop() {
            let (a, b) = (&self.nodes[x], &self.nodes[y]);
            require(
                a.kinds == b.kinds
                    && a.tests == b.tests
                    && a.token == b.token
                    && a.edges.len() == b.edges.len()
                    && (x == id || (a.seal == b.seal && a.via == b.via)),
            )?;
            pairs.insert(x, y);
            todo.extend(a.edges.iter().copied().zip(b.edges.iter().copied()));
        }
        Ok(pairs)
    }
    fn walk(&mut self) -> io::Result<()> {
        self.order.push((self.root, None));
        let mut next = 0;
        while next < self.order.len() {
            let (id, parent) = self.order[next];
            if let Some(parent) = parent {
                self.direction(id, parent)?;
            }
            self.order
                .extend(self.nodes[id].edges.iter().map(|&e| (e, Some(id))));
            next += 1;
        }
        Ok(())
    }
    fn direction(&mut self, id: usize, parent: usize) -> io::Result<()> {
        let node = &self.nodes[id];
        require(matches!(
            node.via,
            Via::Child | Via::Field(_) | Via::Descendant
        ))?;
        if !node.outside.is_empty() {
            require(
                node.via == Via::Descendant
                    && node.outside == self.nodes[parent].kinds
                    && node.parents.first() == Some(&node.outside),
            )?;
            self.nodes[id].via = Via::Child;
        }
        Ok(())
    }
    fn joins(&mut self) -> io::Result<()> {
        let mut pairs = HashMap::new();
        for &(id, _) in &self.order {
            if let Some((left, right, property)) = self.nodes[id].key.take() {
                pairs.insert(self.slot(right)?, (left, property));
            }
            let tests = &mut self.nodes[id].tests;
            let mut valid = true;
            tests.retain_mut(|test| {
                if !matches!(test.rhs, Operand::Read(..)) {
                    return true;
                }
                let Operand::Read(slot, property) =
                    std::mem::replace(&mut test.rhs, Operand::Number(0))
                else {
                    unreachable!()
                };
                valid &= test.op == Op::Equal && property == test.property;
                if let Some((old, name)) = pairs.insert(id, (slot, property)) {
                    valid &= slot == old && name == test.property;
                }
                false
            });
            require(valid)?;
        }
        for (right, (slot, property)) in pairs {
            let key = self.slot(slot)?;
            self.nodes[key].capture = Some((Column::Key, property.as_str().into()));
            self.nodes[right].capture = Some((Column::Index, property));
            self.nodes[right].index = true;
        }
        let mut left = vec![false; self.nodes.len()];
        let mut negative = vec![false; self.nodes.len()];
        let mut absence = vec![0usize; self.nodes.len()];
        for &(id, parent) in self.order.iter().rev() {
            let node = &mut self.nodes[id];
            left[id] |= matches!(node.capture, Some((Column::Key, _)));
            if left[id] && node.index {
                require(matches!(node.fold, Fold::None) && absence[id] == 1)?;
                node.index = false;
                left[id] = false;
                node.fold = if negative[id] {
                    Fold::Except
                } else {
                    Fold::Intersection
                };
            }
            if let Some(p) = parent {
                left[p] |= left[id];
                if node.index {
                    let absent = node.seal == Seal::Absent;
                    absence[p] += absence[id] + usize::from(absent);
                    negative[p] |= absent;
                }
                self.nodes[p].index |= self.nodes[id].index;
            }
        }
        require(!self.nodes[self.root].index)
    }
}
fn exception(any: &[Vec<Vec<Test>>], a: usize, b: usize, prop: &str) -> io::Result<Fold> {
    let [pair] = any else {
        return Err(io::Error::other("missing comparison disjunction"));
    };
    require(pair.len() == 2 && pair[0].len() == 1 && pair[1].len() == 1)?;
    let (x, y) = (&pair[0][0], &pair[1][0]);
    let slots = (x.slot, y.slot);
    require(
        x.op == Op::NotIn
            && y.op == Op::NotIn
            && x.property == prop
            && y.property == prop
            && y.rhs == x.rhs
            && (slots == (Some(a), Some(b)) || slots == (Some(b), Some(a))),
    )?;
    let Operand::Set(set) = &x.rhs else {
        return Err(io::Error::other("expected an equivalence set"));
    };
    Ok(Fold::Conflict(set.iter().cloned().collect()))
}
