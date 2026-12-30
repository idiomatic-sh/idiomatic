//! Block directives pair by the ordered list of codes. A code line closes
//! deeper scopes. Blank and comment-only lines do not end a scope.
use hashbrown::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use stream_proof::interface::Group;

enum Pending {
    Change(Directive),
    Line(usize, Group),
}

struct Directive {
    line: u64,
    names: Rc<[String]>,
    rules: Vec<usize>,
    indent: Rc<str>,
    disable: bool,
    blanket: bool,
}

#[derive(Default)]
struct Open {
    order: BTreeSet<(usize, usize)>,
}
#[derive(Default)]
pub struct Blocks {
    pending: Vec<Pending>,
    levels: BTreeMap<(usize, usize), Directive>,
    keys: HashMap<Rc<[String]>, Open>,
    next: usize,
    indent: String,
    line: u64,
    previous: Option<(u64, String)>,
    blanket: usize,
    counts: Vec<usize>,
}
fn effective(prev: Option<&str>, indent: &str, next: &str) -> Option<usize> {
    let Some(prev) = prev else {
        return Some(indent.len());
    };
    if indent.is_empty() || prev == indent {
        return Some(indent.len());
    }
    if prev.len() > indent.len() && next.len() > indent.len()
        || prev == next && !next.starts_with(indent)
    {
        return None;
    }
    if prev.len() < indent.len() && next.len() > indent.len() {
        return Some(prev.len());
    }
    Some(indent.len())
}
impl Blocks {
    pub fn suppressed(&self, rule: usize) -> bool {
        self.blanket != 0 || self.counts.get(rule).is_some_and(|&count| count != 0)
    }
    pub fn space(&mut self, byte: u8) {
        self.indent.push(char::from(byte));
    }
    pub fn newline(&mut self) {
        self.line += 1;
        self.indent.clear();
        self.indent.shrink_to(4096);
    }
    pub fn directive(
        &mut self,
        names: Vec<String>,
        rules: Vec<usize>,
        disable: bool,
        blanket: bool,
    ) {
        self.pending.push(Pending::Change(Directive {
            line: self.line,
            names: names.into(),
            rules,
            indent: Rc::from(self.indent.as_str()),
            disable,
            blanket,
        }));
    }
    /// A comment-first line may contain findings before the next code
    /// line establishes whether the directive indentation was valid.
    pub fn undecided(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn defer(&mut self, rule: usize, group: Group) {
        self.pending.push(Pending::Line(rule, group));
    }
    fn resolve(&mut self, next: Option<&str>, mut approve: impl FnMut(Group)) {
        for item in std::mem::take(&mut self.pending) {
            match item {
                Pending::Line(rule, group) => {
                    if !self.suppressed(rule) {
                        approve(group);
                    }
                }
                Pending::Change(cmd) if cmd.disable => {
                    // A prefix on the directive's own line cannot set its outer indent.
                    let previous = self
                        .previous
                        .as_ref()
                        .and_then(|(line, indent)| (*line < cmd.line).then_some(indent.as_str()));
                    let level = match next {
                        Some(next) => effective(previous, &cmd.indent, next),
                        None => Some(cmd.indent.len()),
                    };
                    if let Some(level) = level {
                        self.open(cmd, level);
                    }
                }
                Pending::Change(cmd) => {
                    if let Some(&(id, level)) =
                        self.keys.get(&cmd.names).and_then(|x| x.order.last())
                    {
                        self.close(level, id);
                    }
                }
            }
        }
    }
    pub fn finish(&mut self, approve: impl FnMut(Group)) {
        self.resolve(None, approve);
    }
    pub fn code(&mut self, approve: impl FnMut(Group)) {
        let line = std::mem::take(&mut self.indent);
        if self.undecided() {
            self.resolve(Some(&line), approve);
        }
        while let Some((&(level, id), _)) = self.levels.last_key_value()
            && level > line.len()
        {
            self.close(level, id);
        }
        self.indent = self
            .previous
            .replace((self.line, line))
            .map(|(_, indent)| indent)
            .unwrap_or_default();
    }
    fn open(&mut self, cmd: Directive, level: usize) {
        let id = self.next;
        self.next += 1;
        if cmd.blanket {
            self.blanket += 1;
        }
        for &rule in &cmd.rules {
            if rule >= self.counts.len() {
                self.counts.resize(rule + 1, 0);
            }
            self.counts[rule] += 1;
        }
        self.keys
            .entry(Rc::clone(&cmd.names))
            .or_default()
            .order
            .insert((id, level));
        self.levels.insert((level, id), cmd);
    }
    fn close(&mut self, level: usize, id: usize) {
        let Some(cmd) = self.levels.remove(&(level, id)) else {
            return;
        };
        if let Some(open) = self.keys.get_mut(&cmd.names) {
            open.order.remove(&(id, level));
            if open.order.is_empty() {
                self.keys.remove(&cmd.names);
            }
        }
        if cmd.blanket {
            self.blanket -= 1;
        }
        for rule in cmd.rules {
            self.counts[rule] -= 1;
        }
    }
}
