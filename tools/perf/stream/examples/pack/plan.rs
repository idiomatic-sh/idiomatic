//! The pack owns one path trie. A path is selected once even when many
//! clauses need its event. Each clause separately seals its quantifiers.
use super::normalize::Reduction;
use super::publication::Policy;
use super::routing::{Gate, Routes, Selector, Vocabulary};
use super::shape::{Column, Fold, Rule, Seal, Shape, Via};
use std::io::{self, Read};

pub struct Action {
    pub requirements: Vec<usize>,
    pub seal: Seal,
    pub fold: Fold,
    pub project: bool,
    pub group: bool,
    pub capture: Option<(Column, String)>,
    pub index: bool,
    pub intersect: bool,
    pub local_parent: bool,
    pub output: Option<usize>,
    pub wake: Option<usize>,
    pub target: usize,
    pub distance: usize,
    pub conditional: bool,
}
pub struct Path {
    pub gate: Gate,
    pub actions: Vec<usize>,
    pub children: Routes,
    pub descendants: Routes,
}
pub struct Program {
    pub policy: Policy,
    pub roots: Routes,
    pub paths: Vec<Path>,
    pub actions: Vec<Action>,
    pub rules: usize,
    pub union: Vec<bool>,
    vocabulary: Vocabulary,
    sources: hashbrown::HashMap<(Option<usize>, bool, Selector), usize>,
}

impl Program {
    pub fn compile(data: impl Read, vocabulary: Vocabulary) -> io::Result<Self> {
        let mut rules: Vec<Rule> = serde_json::from_reader(data)?;
        let first = rules
            .first()
            .ok_or_else(|| io::Error::other("empty pack"))?;
        let (directive, entry) = (first.directive.clone(), first.entry.clone());
        if rules
            .iter()
            .any(|r| r.clauses.is_empty() || r.directive != directive || r.entry != entry)
        {
            return Err(io::Error::other(
                "pack requires one comment grammar and nonempty rules",
            ));
        }
        let (names, keys) = rules
            .iter_mut()
            .map(|r| (std::mem::take(&mut r.name), std::mem::take(&mut r.keys)))
            .unzip();
        let policy = Policy::new(names, keys, directive.as_deref(), entry.as_deref())?;
        let mut plan = Self {
            policy,
            roots: Routes::default(),
            paths: Vec::new(),
            actions: Vec::new(),
            rules: rules.len(),
            union: rules.iter().map(union_index).collect(),
            vocabulary,
            sources: hashbrown::HashMap::new(),
        };
        let clauses = rules.into_iter().enumerate().flat_map(|(ordinal, rule)| {
            rule.clauses
                .into_iter()
                .map(move |clause| (ordinal, clause))
        });
        for (ordinal, clause) in clauses {
            plan.add(Reduction::orient(clause)?, ordinal)?;
        }
        plan.sources = hashbrown::HashMap::new();
        Ok(plan)
    }

    fn add(&mut self, mut r: Reduction, rule: usize) -> io::Result<()> {
        let mut paths = vec![0; r.nodes.len()];
        let mut actions = vec![0; r.nodes.len()];
        r.order.iter().try_for_each(|&(id, parent)| {
            let node = &mut r.nodes[id];
            let action = self.actions.len();
            actions[id] = action;
            let local_parent =
                parent.is_some_and(|p| matches!(self.actions[actions[p]].fold, Fold::Only));
            if !matches!(node.fold, Fold::Only) {
                paths[id] = self.path(node, parent.filter(|_| !local_parent).map(|p| paths[p]))?;
            }
            self.actions.push(Action {
                requirements: Vec::with_capacity(node.edges.len()),
                seal: node.seal,
                fold: std::mem::take(&mut node.fold),
                project: node.slot == Some(0),
                group: node.group,
                capture: node.capture.take(),
                index: node.index,
                intersect: false,
                local_parent,
                output: parent.is_none().then_some(rule),
                wake: None,
                target: action,
                distance: 0,
                conditional: false,
            });
            Ok::<_, io::Error>(())
        })?;
        r.order.iter().for_each(|&(id, parent)| {
            let index = actions[id];
            if self.actions[index].index
                && let Some(p) = parent
            {
                let target = &self.actions[actions[p]];
                self.actions[index].intersect = self.actions[index].seal != Seal::Absent
                    && (target.intersect || matches!(target.fold, Fold::Intersection));
            }
            self.connect(&r.nodes, &actions, id, paths[id]);
        });
        Ok(())
    }
    fn connect(&mut self, nodes: &[Shape], actions: &[usize], id: usize, path: usize) {
        let node = &nodes[id];
        let action = actions[id];
        let op = &mut self.actions[action];
        op.requirements
            .extend(node.edges.iter().map(|&edge| actions[edge]));
        // A positive, unprojected chain needs no per-level intermediate rows.
        // Keep endpoints at counts, negative tests and nonlocal axes.
        if let [child] = node.edges.as_slice()
            && !op.project
            && !op.group
            && !op.index
            && op.capture.is_none()
            && !op.local_parent
            && op.seal == Seal::Exists
            && node.via != Via::Descendant
            && nodes[*child].via != Via::Descendant
            && nodes[*child].seal == Seal::Exists
        {
            if matches!(op.fold, Fold::None) {
                let (target, distance) = (op.target, op.distance);
                let next = &mut self.actions[actions[*child]];
                next.target = target;
                next.distance = distance + 1;
                return;
            }
            // When a field is the complete projection, its own closing
            // token defines the directive line, even for multiline parents.
            if op.output.is_some()
                && matches!(nodes[*child].via, Via::Field(_))
                && matches!(op.fold, Fold::Distinct(_) | Fold::Previous(..))
            {
                op.conditional = true;
                self.paths[path].actions.push(action);
                self.actions[actions[*child]].target = action;
                return;
            }
        }
        let trigger = if node.via == Via::Descendant
            || op.capture.is_some()
            || matches!(
                op.fold,
                Fold::Distinct(_) | Fold::Previous(..) | Fold::Prior(_)
            ) {
            None
        } else {
            node.edges
                .iter()
                .copied()
                .find(|&e| matches!(nodes[e].seal, Seal::Exists | Seal::First) && !nodes[e].index)
        };
        if let Some(child) = trigger {
            self.actions[actions[child]].wake = Some(action);
        } else {
            self.paths[path].actions.push(action);
        }
    }
    fn path(&mut self, node: &mut Shape, parent: Option<usize>) -> io::Result<usize> {
        let below = node.via == Via::Descendant;
        let selector = Selector {
            token: node.token,
            kinds: std::mem::take(&mut node.kinds),
            tests: std::mem::take(&mut node.tests),
            parents: std::mem::take(&mut node.parents)
                .into_iter()
                .map(|kinds| kinds.into_iter().collect())
                .collect(),
            field: if let Via::Field(field) = &node.via {
                Some(field.to_owned())
            } else {
                None
            },
        };
        let key = (parent, below, selector);
        if let Some(&id) = self.sources.get(&key) {
            return Ok(id);
        }
        let id = self.paths.len();
        let gate = Gate::compile(key.2.clone())?;
        self.sources.insert(key, id);
        let routes = match parent {
            None => &mut self.roots,
            Some(id) if below => &mut self.paths[id].descendants,
            Some(id) => &mut self.paths[id].children,
        };
        routes.add(id, &gate, self.vocabulary)?;
        self.paths.push(Path {
            gate,
            actions: Vec::new(),
            children: Routes::default(),
            descendants: Routes::default(),
        });
        Ok(id)
    }
}

fn union_index(rule: &Rule) -> bool {
    rule.clauses[0].group.is_some()
        || (rule.clauses.len() > 1
            && rule
                .clauses
                .iter()
                .any(|c| c.nodes.first().is_none_or(|n| n.slot != Some(0))))
}
