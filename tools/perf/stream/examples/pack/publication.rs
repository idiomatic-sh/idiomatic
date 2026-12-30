//! Stage findings until the input is valid and each line's trailing comments are known.
use super::blocks::Blocks;
use hashbrown::HashSet;
use regex::Regex;
use std::io;
use std::path::Path;
use stream_proof::interface::{FindingsOutboundPort, Group, Span};
use stream_proof::outbound::findings::adapters::journal::JournalAdapter;
use stream_proof::outbound::findings::adapters::journal::Records;

/// Compiled once per pack. A suppression name may govern several output rules.
pub struct Policy {
    names: Vec<String>,
    ordinals: Vec<u32>,
    admitted: Vec<bool>,
    aliases: Vec<(String, usize)>,
    grammar: Option<(Regex, Regex)>,
}

impl Policy {
    pub fn new(
        names: Vec<String>,
        keys: Vec<Vec<String>>,
        directive: Option<&str>,
        entry: Option<&str>,
    ) -> io::Result<Self> {
        if names.len() != keys.len() {
            return Err(io::Error::other(
                "missing suppression keys for output rules",
            ));
        }
        let count = u32::try_from(names.len()).map_err(io::Error::other)?;
        let mut aliases: Vec<_> = keys
            .into_iter()
            .enumerate()
            .flat_map(|(rule, keys)| keys.into_iter().map(move |key| (key, rule)))
            .collect();
        aliases.sort_unstable();
        Ok(Self {
            admitted: vec![true; names.len()],
            ordinals: (0..count).collect(),
            names,
            aliases,
            grammar: match (directive, entry) {
                (Some(a), Some(b)) => Some((
                    Regex::new(a).map_err(io::Error::other)?,
                    Regex::new(b).map_err(io::Error::other)?,
                )),
                (None, None) => None,
                _ => return Err(io::Error::other("incomplete directive grammar")),
            },
        })
    }

    fn targets(&self, name: &str) -> &[(String, usize)] {
        let first = self.aliases.partition_point(|(key, _)| key.as_str() < name);
        let end = self
            .aliases
            .partition_point(|(key, _)| key.as_str() <= name);
        &self.aliases[first..end]
    }
}

/// A blanket directive resets previous exceptions. Named directives affect only their targets.
#[derive(Default)]
struct Mask {
    blanket: bool,
    exceptions: HashSet<usize>,
}

impl Mask {
    fn suppressed(&self, rule: usize) -> bool {
        self.blanket != self.exceptions.contains(&rule)
    }

    fn set(&mut self, rule: usize, suppress: bool) {
        if self.blanket == suppress {
            self.exceptions.remove(&rule);
        } else {
            self.exceptions.insert(rule);
        }
    }
}

/// Line directives can extend through a bracket expression. Only the first active
/// occurrence of a target needs storage, since later scopes close no later.
#[derive(Default)]
struct Brackets {
    depth: usize,
    floor: usize,
    scopes: Vec<(usize, usize)>,
    order: Vec<Option<usize>>,
    active: HashSet<Option<usize>>,
}

impl Brackets {
    fn suppressed(&self, rule: usize) -> bool {
        self.active.contains(&None) || self.active.contains(&Some(rule))
    }

    fn hold(&mut self, target: Option<usize>) {
        if self.active.insert(target) {
            self.order.push(target);
        }
    }

    fn finish(&mut self, line: Mask) {
        // A close followed by another open on this line continues the same scope.
        // Rebase all scopes crossed on the line at its lowest depth.
        let mut first = self.order.len();
        while let Some(&(base, mark)) = self.scopes.last()
            && base >= self.floor
        {
            self.scopes.pop();
            first = mark;
        }
        if self.depth == self.floor {
            for target in self.order.drain(first..) {
                self.active.remove(&target);
            }
        } else {
            if line.blanket {
                self.hold(None);
            }
            for rule in line.exceptions {
                self.hold(Some(rule));
            }
            if first < self.order.len() {
                self.scopes.push((self.floor, first));
            }
        }
        self.floor = self.depth;
    }
}

pub struct Publication<'a, W: Records> {
    policy: &'a Policy,
    journal: JournalAdapter<W>,
    disabled: Blocks,
    current: Mask,
    next: Mask,
    next_after: u64,
    brackets: Brackets,
    has_content: bool,
    comment_end: u64,
    code: bool,
    groups: Vec<Option<Group>>,
    touched: Vec<usize>,
}

impl<'a, W: Records> Publication<'a, W> {
    pub fn new(policy: &'a Policy, output: W, path: &Path) -> io::Result<Self> {
        Ok(Self {
            policy,
            journal: JournalAdapter::new(output, path)?,
            disabled: Blocks::default(),
            current: Mask::default(),
            next: Mask::default(),
            next_after: 0,
            brackets: Brackets::default(),
            has_content: false,
            comment_end: 0,
            code: false,
            groups: vec![None; policy.names.len()],
            touched: Vec::with_capacity(policy.names.len()),
        })
    }

    pub fn emit(&mut self, rule: usize, span: Span) -> io::Result<()> {
        let Some(&id) = self.policy.ordinals.get(rule) else {
            return Err(io::Error::other("unknown output rule"));
        };
        if self.policy.grammar.is_none() {
            return self.journal.stage(id, span, None);
        }
        if (!self.disabled.undecided() && self.disabled.suppressed(rule))
            || self.current.suppressed(rule)
            || self.brackets.suppressed(rule)
        {
            return Ok(());
        }
        let group = &mut self.groups[rule];
        if group.is_none() {
            *group = Some(self.journal.reserve()?);
            self.touched.push(rule);
        }
        self.journal.stage(id, span, *group)
    }

    /// A non-whitespace token makes subsequent directives on this line trailing.
    pub fn content(&mut self) {
        if !self.has_content && !self.code && self.policy.grammar.is_some() {
            self.disabled.code(|g| self.journal.approve(g));
            self.code = true;
        }
        self.has_content = true;
    }

    pub fn physical_line(&mut self, indent: &str) {
        if self.policy.grammar.is_some() {
            for byte in indent.bytes() {
                self.disabled.space(byte);
            }
            self.disabled.code(|g| self.journal.approve(g));
            self.code = true;
        }
    }
    pub fn space(&mut self, byte: u8) {
        if !matches!(byte, b' ' | b'\t' | 0x0c) {
            self.content();
        } else if !self.has_content && self.policy.grammar.is_some() {
            self.disabled.space(byte);
        }
    }
    pub fn open(&mut self) {
        self.content();
        self.brackets.depth += 1;
    }

    pub fn close(&mut self) {
        self.content();
        self.brackets.depth = self.brackets.depth.saturating_sub(1);
        self.brackets.floor = self.brackets.floor.min(self.brackets.depth);
    }

    pub fn comment(&mut self, body: &str, span: Span) -> io::Result<()> {
        self.comment_end = span.end;
        let trailing = std::mem::replace(&mut self.has_content, true);
        let policy = self.policy;
        let Some((directive, entry)) = &policy.grammar else {
            return Ok(());
        };
        let Some(caps) = directive.captures(body) else {
            return Ok(());
        };
        let next = caps.name("next").is_some();
        let names: Vec<String> = caps
            .name("list")
            .into_iter()
            .flat_map(|list| entry.captures_iter(list.as_str()))
            .filter_map(|e| e.name("name").map(|n| n.as_str().to_owned()))
            .collect();
        let blanket = caps.name("list").is_none_or(|m| m.is_empty());
        let rules: Vec<usize> = names
            .iter()
            .flat_map(|n| policy.targets(n))
            .map(|(_, rule)| *rule)
            .collect();
        let mask = if caps.name("same").is_some() || (next && trailing) {
            &mut self.current
        } else if next {
            self.next_after = span.end;
            &mut self.next
        } else {
            if !trailing {
                let disable = caps.name("disable").is_some();
                if !disable && caps.name("enable").is_none() {
                    return Err(io::Error::other("unsupported comment directive"));
                }
                self.disabled.directive(names, rules, disable, blanket);
            }
            return Ok(());
        };
        if blanket {
            *mask = Mask {
                blanket: true,
                ..Mask::default()
            };
        }
        for rule in rules {
            mask.set(rule, true);
        }
        Ok(())
    }

    /// Only rules with staged findings on this line need a decision.
    pub fn newline(&mut self, offset: u64) {
        if self.policy.grammar.is_none() {
            return;
        }
        for rule in self.touched.drain(..) {
            if let Some(group) = self.groups[rule].take()
                && !self.current.suppressed(rule)
            {
                if self.disabled.undecided() {
                    self.disabled.defer(rule, group);
                } else {
                    self.journal.approve(group);
                }
            }
        }
        let line = std::mem::take(&mut self.current);
        if offset >= self.next_after {
            self.current = std::mem::take(&mut self.next);
        }
        self.brackets.finish(line);
        self.has_content = offset < self.comment_end;
        self.code = false;
        self.disabled.newline();
    }

    pub fn commit(mut self) -> io::Result<()> {
        self.newline(u64::MAX);
        self.disabled.finish(|g| self.journal.approve(g));
        let policy = self.policy;
        let names: Vec<_> = policy.names.iter().map(String::as_str).collect();
        self.journal.commit(&policy.admitted, &names, |rule| {
            std::slice::from_ref(&policy.ordinals[rule])
        })
    }
}
