//! Hash-cons requested JSON expressions bottom-up. Children are stable
//! IDs, independent of position. Equal IDs require exact byte equality.
//! Arrays combine adjacent equal-size ranges like a binary carry, retaining
//! at most one ID per level. Objects sort by field and original ordinal.
use super::names::History;
use hashbrown::DefaultHashBuilder;
use std::fmt::Write;
use std::io;

#[derive(Default)]
struct Scope {
    requested: bool,
    map: bool,
    name: usize,
    members: Vec<(usize, usize, usize)>,
    sequence: Vec<Option<usize>>,
}
#[derive(Default)]
struct Dictionary {
    records: History,
    hash: DefaultHashBuilder,
    buffer: String,
}
impl Dictionary {
    fn intern(&mut self) -> io::Result<usize> {
        let id = self.records.intern(&self.buffer, &self.hash)?;
        self.buffer.clear();
        self.buffer.shrink_to(256 * 1024);
        Ok(id)
    }
    fn append(&mut self, scope: &mut Scope, mut id: usize) -> io::Result<()> {
        if scope.map {
            scope.members.push((scope.name, scope.members.len(), id));
            return Ok(());
        }
        for place in &mut scope.sequence {
            let Some(left) = place.take() else {
                *place = Some(id);
                return Ok(());
            };
            write!(self.buffer, "p{left}:{id}").unwrap();
            id = self.intern()?;
        }
        scope.sequence.push(Some(id));
        Ok(())
    }
    fn reduce(&mut self, scope: Scope) -> io::Result<usize> {
        if scope.map {
            let mut members = scope.members;
            members.sort_unstable();
            self.buffer.push('m');
            for (name, _, id) in members {
                write!(self.buffer, "{name}:{id},").unwrap();
            }
        } else {
            self.buffer.push('a');
            for (level, part) in scope.sequence.into_iter().enumerate() {
                if let Some(id) = part {
                    write!(self.buffer, "{level}:{id},").unwrap();
                }
            }
        }
        self.intern()
    }
}

#[derive(Default)]
pub struct Values {
    stack: Vec<Scope>,
    dictionary: Dictionary,
    event: String,
}
impl Values {
    pub fn open(&mut self, map: bool, requested: bool) {
        if requested || !self.stack.is_empty() {
            self.stack.push(Scope {
                map,
                requested,
                ..Scope::default()
            });
        }
    }
    pub fn name(&mut self, name: &str) -> io::Result<()> {
        if let Some(scope) = self.stack.last_mut() {
            self.dictionary.buffer.push('s');
            self.dictionary.buffer.push_str(name);
            scope.name = self.dictionary.intern()?;
        }
        Ok(())
    }
    pub fn scalar(
        &mut self,
        raw: &str,
        text: Option<&str>,
        requested: bool,
    ) -> io::Result<Option<&str>> {
        if !requested && self.stack.is_empty() {
            return Ok(None);
        }
        self.event.clear();
        self.event.shrink_to(256 * 1024);
        self.event.push(if text.is_some() { 's' } else { 'v' });
        self.event.push_str(text.unwrap_or(raw));
        if let Some(scope) = self.stack.last_mut() {
            let id = self
                .dictionary
                .records
                .intern(&self.event, &self.dictionary.hash)?;
            self.dictionary.append(scope, id)?;
        }
        Ok(requested.then_some(&self.event))
    }
    pub fn close(&mut self) -> io::Result<Option<&str>> {
        let Some(scope) = self.stack.pop() else {
            // Closing the sibling sequence ends the interning domain.
            if self.dictionary.records.watermark() != 0 {
                self.dictionary.records.close();
            }
            return Ok(None);
        };
        let requested = scope.requested;
        let id = self.dictionary.reduce(scope)?;
        if let Some(parent) = self.stack.last_mut() {
            self.dictionary.append(parent, id)?;
        }
        if !requested {
            return Ok(None);
        }
        self.event.clear();
        self.event.shrink_to(256 * 1024);
        write!(self.event, "g{id}").unwrap();
        Ok(Some(&self.event))
    }
}
