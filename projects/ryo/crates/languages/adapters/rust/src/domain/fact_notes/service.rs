//! The `fact_notes` service: the facts of one file as the notes the parse leaves for the project to read, and the facts a note holds. The
//! bytes the notes are written as are the port `notes`'s.
use super::interface::FactNotesServicePort;
use super::types::{Note, NoteName, NotePath};
use crate::domain::module_tree::constants::{CRATE, SELF, SUPER};
use crate::domain::module_tree::types::{
    Body, Cleanliness, EnclosingBlock, Exposure, ModDeclaration, ModuleFacts, ModuleSegment,
    ModuleSegmentSet, ModuleSpelling, TestGate, WrittenPathRef,
};
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::WrittenPath;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use std::collections::BTreeSet;

#[cfg(test)]
use std::borrow::Cow;

#[cfg(test)]
use super::types::{DeclaredNote, NoteFlag, NoteOffset, StepNote, WrittenNote};

/// The facts of a file as notes.
#[cfg(test)]
#[must_use = "discarding the returned value drops computed data"]
fn note_of(facts: &ModuleFacts) -> Note<'_> {
    let path = |path: &Section<WrittenPath>| match path {
        Section::Present(path) => Some(NotePath(path.0.to_string())),
        Section::Absent => None,
    };
    Note {
        clean: NoteFlag(facts.clean == Cleanliness::Clean),
        declared: facts
            .declared
            .iter()
            .map(|declared| DeclaredNote {
                around: declared
                    .around
                    .iter()
                    .map(|step| StepNote {
                        name: NoteName(Cow::Borrowed(&step.name)),
                        path: path(&step.path),
                    })
                    .collect(),
                name: NoteName(Cow::Borrowed(&declared.name)),
                inline: NoteFlag(declared.body == Body::Inline),
                path: path(&declared.path),
                test_only: NoteFlag(declared.gate == TestGate::Test),
                exported: NoteFlag(declared.reach == Exposure::Dependents),
            })
            .collect(),
        written: facts
            .written
            .iter()
            .map(|written| WrittenNote {
                segments: written
                    .segments
                    .iter()
                    .map(|each| NoteName(Cow::Borrowed(each)))
                    .collect(),
                enclosing: written
                    .enclosing
                    .iter()
                    .map(|each| NoteName(Cow::Borrowed(each)))
                    .collect(),
                start: NoteOffset(u32::from(written.start)),
                end: NoteOffset(u32::from(written.end)),
                text: NoteName(Cow::Borrowed(&written.text.0)),
                bound: written
                    .bound
                    .as_ref()
                    .map(|each| NoteName(Cow::Borrowed(each))),
                scope: written.scope,
            })
            .collect(),
    }
}

/// The facts a note holds, with the paths written that start with a name `names` does not hold left out: a path that starts with
/// a name no module of the repository bears, and no `crate`, `self` or `super`, names nothing of it.
#[must_use = "discarding the returned value drops computed data"]
fn facts_of(note: &Note<'_>, names: &BTreeSet<ModuleSegment>) -> ModuleFacts {
    let path = |path: &Option<NotePath>| {
        path.as_ref().map_or(Section::Absent, |path| {
            Section::Present(WrittenPath(path.0.as_str().into()))
        })
    };
    let segment = |name: &NoteName<'_>| ModuleSegment(name.0.as_ref().into());
    let declared = note
        .declared
        .iter()
        .map(|each| ModDeclaration {
            around: each
                .around
                .iter()
                .map(|step| EnclosingBlock {
                    name: segment(&step.name),
                    path: path(&step.path),
                })
                .collect(),
            name: segment(&each.name),
            body: if each.inline.0 {
                Body::Inline
            } else {
                Body::File
            },
            path: path(&each.path),
            gate: if each.test_only.0 {
                TestGate::Test
            } else {
                TestGate::Always
            },
            reach: if each.exported.0 {
                Exposure::Dependents
            } else {
                Exposure::Crate
            },
        })
        .collect();
    // A name a `use` of the file binds names what that `use` names: a path that starts with it is kept to be resolved through it.
    let bound: BTreeSet<&NoteName<'_>> = note
        .written
        .iter()
        .filter_map(|each| each.bound.as_ref())
        .collect();
    let keeps = |first: &NoteName<'_>| {
        [CRATE, SELF, SUPER].contains(&&*first.0)
            || bound.contains(first)
            || names.contains(&segment(first))
    };
    // A `use` leaf that binds a name is kept wherever it is rooted: rooted outside the repository (`use std::fmt as helper`), it
    // names nothing, and still shadows the dependency of that name.
    let written = note
        .written
        .iter()
        .filter(|each| each.bound.is_some() || each.segments.first().is_some_and(&keeps))
        .map(|each| WrittenPathRef {
            segments: each.segments.iter().map(segment).collect(),
            enclosing: each.enclosing.iter().map(segment).collect(),
            start: Offset::from(each.start.0),
            end: Offset::from(each.end.0),
            text: ModuleSpelling(each.text.0.as_ref().into()),
            bound: each.bound.as_ref().map(segment),
            scope: each.scope,
        })
        .collect();
    ModuleFacts {
        clean: if note.clean.0 {
            Cleanliness::Clean
        } else {
            Cleanliness::Broken
        },
        declared,
        written,
    }
}

/// Reconstructs one file's module facts from its retained note.
#[derive(Debug)]
pub(super) struct FactNotesService<I> {
    /// Provider kit shared across files.
    instruments: I,
}

impl<I: Instruments> FactNotesService<I> {
    /// Bind the provider kit before project resolution.
    #[must_use = "returns the fact reader"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> FactNotesServicePort for FactNotesService<I> {
    #[cfg(test)]
    fn note_of<'a>(&self, facts: &'a ModuleFacts) -> Note<'a> {
        note_of(facts)
    }

    fn facts_of(&self, note: &Note<'_>, names: &ModuleSegmentSet) -> ModuleFacts {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(FactNotesService.facts_of)
        )));
        let facts = facts_of(note, names);
        self.instruments.leave(mark, &[]);
        facts
    }
}
