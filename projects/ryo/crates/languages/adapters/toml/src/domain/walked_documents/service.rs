//! Implementation of `WalkedDocuments`: it works out, in one pass over a walked file's tree, the mappings, entries and sequence elements its TOML
//! declares, and answers each reader from that pass. A key is an entry where it first opens its mapping, or where it is the last
//! part of a key-value; a key a later header or dotted key says again is the same entry, and writes none. Every logical table has
//! one identity, whether a header, a dotted key or a longer header opens it, and a path through an array of tables resolves within
//! its most recent member, as TOML says. An ordinal counts among the entries of the owner the entry resolves to.
//! The pass is made once for a file, by the first fill that needs it.

use super::interface::WalkedDocuments;
use crate::domain::documents::interface::Documents;
use crate::domain::documents::types::{Header, Keyness};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{Modelled, ModelledFile, TomlFile, TomlSyntax};
use crate::domain::key_slots::interface::KeySlots;
use crate::domain::key_slots::types::{
    Child, ChildKey, KeyDigestKind, KeyProbe, KeySlot, NamedKey,
};
use crate::domain::model::interface::Model;
use crate::domain::model::types::{ElementFact, EntryFact, MappingFact, Readability, TomlModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::interface::Values;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Count, Integer, MappingKind, Position, ValueKind};
use std::collections::HashMap;

/// Builds and caches each document using the provider's selected readers.
#[derive(Debug)]
pub(crate) struct WalkedDocumentsService<I, V, D, S, M, G> {
    /// Measures the first model request.
    instruments: I,
    /// Classifies the values in a numbered document.
    grammar: G,
    /// Access to the walked syntax.
    view: V,
    /// Traversal of top-level entries.
    documents: D,
    /// Key lookup and insertion.
    slots: S,
    /// Reusable model storage management.
    model: M,
}

impl<I: ryo_language::Instruments, V: FileView, D: Documents, S: KeySlots, M: Model, G: Values>
    WalkedDocumentsService<I, V, D, S, M, G>
{
    /// Bind dependencies for the lifetime of the provider.
    pub(crate) const fn new(
        instruments: I,
        grammar: G,
        view: V,
        documents: D,
        slots: S,
        model: M,
    ) -> Self {
        Self {
            instruments,
            grammar,
            view,
            documents,
            slots,
            model,
        }
    }

    /// The parts of the key of the header or key-value `holder`, in order.
    fn parts<K>(&self, tree: &TomlSyntax<'_, K>, holder: Position) -> impl Iterator<Item = Position>
    where
        K: ryo_language::Instruments,
    {
        let tree = *tree;
        let key = self
            .view
            .children(&tree, holder)
            .find(|each| self.view.kind(&tree, *each) == Kind::Node(Node::Key));
        key.into_iter()
            .flat_map(move |key_node| self.view.children(&tree, key_node))
            .filter(move |each| {
                self.documents.keyness(self.view.kind(&tree, *each)) == Keyness::Part
            })
    }

    /// The value of the key-value `pair`: the element after its equals sign that is a value, or what the parser could not read there.
    fn value_of(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        pair: Position,
    ) -> Option<Position> {
        self.view
            .children(tree, pair)
            .skip_while(|each| self.view.kind(tree, *each) != Kind::Token(Token::KeyvalSep))
            .find(|each| {
                let found = self.view.kind(tree, *each);
                self.grammar.value_kind(found).is_some() || found == Kind::Extra(Extra::Error)
            })
    }

    /// The mapping a part of a key that is not the last opens within `owner`, opening it as `opened` when nothing has; nothing when the
    /// key names a value, which nothing extends (the library reports it). A path through an array of tables goes on in its last member.
    fn open(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        owner: Position,
        part: Position,
        opened: MappingKind,
    ) -> Option<Position> {
        let found_slot = self.find_slot(tree, &model.children, model.hash, owner, part);
        match found_slot.child {
            Some(Child::Table(id)) => Some(id),
            Some(Child::Sequence { last: element, .. }) => Some(element),
            Some(Child::Value) => None,
            None => {
                record_entry(
                    model,
                    part,
                    ValueKind::Mapping,
                    owner,
                    None,
                    Readability::Readable,
                );
                record_mapping(model, part, opened, part, Count::from(0_usize));
                self.slots
                    .put(&mut model.children, found_slot, part, Child::Table(part));
                Some(part)
            }
        }
    }

    /// Reads the key-value `pair` within the mapping `owner`.
    fn pair(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        owner: Position,
        pair: Position,
    ) {
        let mut within = owner;
        let mut last = None;
        for part in self.parts(tree, pair) {
            if let Some(before) = last {
                let Some(opened) = self.open(tree, model, within, before, MappingKind::Dotted)
                else {
                    return;
                };
                within = opened;
            }
            last = Some(part);
        }
        let Some(part) = last else {
            return;
        };
        let found_slot = self.find_slot(tree, &model.children, model.hash, within, part);
        if found_slot.child.is_some() {
            return;
        }
        self.slots
            .put(&mut model.children, found_slot, part, Child::Value);
        let value = self.value_of(tree, pair);
        let Some(found) =
            value.and_then(|each| self.grammar.value_kind(self.view.kind(tree, each)))
        else {
            record_entry(
                model,
                part,
                ValueKind::String,
                within,
                value,
                Readability::Unreadable,
            );
            return;
        };
        // Refused strings retain their token and spelling. Only a successful
        // decode records a slice, including the zero-length slice for "".
        let readability = match (found, value) {
            (ValueKind::String, Some(at)) if self.view.decoded(tree, at).is_none() => {
                Readability::Unreadable
            }
            _ => Readability::Readable,
        };
        record_entry(model, part, found, within, value, readability);
        match (found, value) {
            (ValueKind::InlineMapping, Some(table_pos)) => {
                record_mapping(
                    model,
                    table_pos,
                    MappingKind::Inline,
                    part,
                    Count::from(0_usize),
                );
                self.inline(tree, model, table_pos);
            }
            (ValueKind::Sequence, Some(array_pos)) => self.sequence(tree, model, array_pos, part),
            (
                ValueKind::String
                | ValueKind::Integer
                | ValueKind::Float
                | ValueKind::Boolean
                | ValueKind::Datetime
                | ValueKind::Mapping
                | ValueKind::SequenceOfMappings
                | ValueKind::Null
                | ValueKind::InlineMapping
                | ValueKind::Sequence,
                _,
            ) => {}
        }
    }

    /// Reads the entries of the inline table `table`.
    fn inline(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        table: Position,
    ) {
        for each in self.view.children(tree, table) {
            if self.view.kind(tree, each) == Kind::Node(Node::Keyval) {
                self.pair(tree, model, table, each);
            }
        }
    }

    /// Reads the values of the array `array`, whose sequence the element `owner` holds.
    fn sequence(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        array: Position,
        owner: Position,
    ) {
        let mut place = 0_usize;
        for each in self.view.children(tree, array) {
            let Some(found) = self.grammar.value_kind(self.view.kind(tree, each)) else {
                continue;
            };
            let count = Count::from(place);
            record_element(model, each, found, owner, count);
            match found {
                ValueKind::InlineMapping => {
                    record_mapping(model, each, MappingKind::Inline, each, count);
                    self.inline(tree, model, each);
                }
                ValueKind::Sequence => self.sequence(tree, model, each, each),
                ValueKind::String
                | ValueKind::Integer
                | ValueKind::Float
                | ValueKind::Boolean
                | ValueKind::Datetime
                | ValueKind::Mapping
                | ValueKind::SequenceOfMappings
                | ValueKind::Null => {}
            }
            place += 1;
        }
    }

    /// Reads the header of the table `table`, and answers the mapping its entries go in.
    fn table(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        table: Position,
    ) -> Option<Position> {
        let mut within = Position::from(0_u32);
        let mut last = None;
        for part in self.parts(tree, table) {
            if let Some(before) = last {
                within = self.open(tree, model, within, before, MappingKind::Implicit)?;
            }
            last = Some(part);
        }
        let part = last?;
        let found_slot = self.find_slot(tree, &model.children, model.hash, within, part);
        match found_slot.child {
            // A mapping a longer header implied is opened by its own header now, and keeps its anchor and its kind of first writing.
            Some(Child::Table(id)) => Some(id),
            Some(Child::Sequence { last: element, .. }) => Some(element),
            Some(Child::Value) => None,
            None => {
                record_entry(
                    model,
                    part,
                    ValueKind::Mapping,
                    within,
                    None,
                    Readability::Readable,
                );
                record_mapping(
                    model,
                    table,
                    MappingKind::Standard,
                    part,
                    Count::from(0_usize),
                );
                self.slots
                    .put(&mut model.children, found_slot, part, Child::Table(table));
                Some(table)
            }
        }
    }

    /// Reads the header of the member `member` of an array of tables, and answers the mapping its entries go in.
    fn member(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        model: &mut TomlModel,
        member: Position,
    ) -> Option<Position> {
        let mut within = Position::from(0_u32);
        let mut last = None;
        for part in self.parts(tree, member) {
            if let Some(before) = last {
                within = self.open(tree, model, within, before, MappingKind::Implicit)?;
            }
            last = Some(part);
        }
        let part = last?;
        let found_slot = self.find_slot(tree, &model.children, model.hash, within, part);
        let (opener, place) = match found_slot.child {
            Some(Child::Sequence { entry, members, .. }) => (entry, members),
            Some(Child::Table(_) | Child::Value) => return None,
            None => {
                record_entry(
                    model,
                    part,
                    ValueKind::SequenceOfMappings,
                    within,
                    None,
                    Readability::Readable,
                );
                (part, Count::from(0_usize))
            }
        };
        self.slots.put(
            &mut model.children,
            found_slot,
            part,
            Child::Sequence {
                entry: opener,
                members: Count::from(usize::from(place) + 1),
                last: member,
            },
        );
        record_mapping(model, member, MappingKind::SequenceMember, member, place);
        record_element(model, member, ValueKind::Mapping, opener, place);
        Some(member)
    }

    /// The slot of the key the part at `part` says within the mapping `owner`: found by the hash of its text, and the same key only when
    /// its text is the same, compared in place; a key of the same hash and another text takes the next probe.
    fn find_slot(
        &self,
        tree: &TomlSyntax<'_, impl ryo_language::Instruments>,
        children: &HashMap<ChildKey, NamedKey>,
        how: KeyDigestKind,
        owner: Position,
        part: Position,
    ) -> KeySlot {
        let text = self.view.key_text(tree, part);
        let key = self.slots.hashed(how, text);
        let mut probe = KeyProbe(0);
        loop {
            let at = ChildKey { owner, key, probe };
            match children.get(&at) {
                None => {
                    return KeySlot {
                        key: at,
                        child: None,
                    };
                }
                Some(named) if self.view.key_text(tree, named.at) == text => {
                    return KeySlot {
                        key: at,
                        child: Some(named.child),
                    };
                }
                Some(_) => probe.0 += 1,
            }
        }
    }
}

impl<I: ryo_language::Instruments, V: FileView, D: Documents, S: KeySlots, M: Model, G: Values>
    WalkedDocuments for WalkedDocumentsService<I, V, D, S, M, G>
{
    fn modelled<'a, K>(&self, file: &'a mut TomlFile<'_, K>) -> ModelledFile<'a, K>
    where
        K: ryo_language::Instruments,
    {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            self.build(&syntax, file.model);
            file.modelled = Modelled::Done;
        }
        ModelledFile {
            model: &*file.model,
            syntax,
        }
    }

    fn build(&self, tree: &TomlSyntax<'_, impl ryo_language::Instruments>, model: &mut TomlModel) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FileViews.build)
            )));
        self.model.clear(model);
        let root = Position::from(0_u32);
        // The document is a table of keys: its root mapping, `standard`, anchored at the root and owned by it.
        record_mapping(
            model,
            root,
            MappingKind::Standard,
            root,
            Count::from(0_usize),
        );
        self.documents.visit_document(
            tree,
            root,
            model,
            |model, header| match header {
                Header::Table(at) => self.table(tree, model, at),
                Header::Member(at) => self.member(tree, model, at),
            },
            |model, owner, at| self.pair(tree, model, owner, at),
        );
        model.mappings.sort_unstable_by_key(|each| each.id);
        model.entries.sort_unstable_by_key(|each| each.occurrence);
        model.elements.sort_unstable_by_key(|each| each.occurrence);
        self.instruments.leave(start, &[]);
    }
}

/// The next ordinal among the entries of `owner`.
fn next_ordinal(model: &mut TomlModel, owner: Position) -> Integer {
    let count = model.counts.entry(owner).or_insert(Integer::from(0_i64));
    let ordinal = *count;
    *count = Integer::from(i64::from(ordinal) + 1);
    ordinal
}

/// Records an entry.
fn record_entry(
    model: &mut TomlModel,
    occurrence: Position,
    kind: ValueKind,
    owner: Position,
    value: Option<Position>,
    readability: Readability,
) {
    let ordinal = next_ordinal(model, owner);
    model.entries.push(EntryFact {
        occurrence,
        kind,
        owner,
        ordinal,
        value,
        readability,
    });
}

/// Records a mapping.
fn record_mapping(
    model: &mut TomlModel,
    id: Position,
    kind: MappingKind,
    owner: Position,
    ordinal: Count,
) {
    model.mappings.push(MappingFact {
        id,
        kind,
        owner,
        ordinal: Integer::from(i64::try_from(usize::from(ordinal)).unwrap_or(i64::MAX)),
    });
}

/// Records an element of a sequence.
fn record_element(
    model: &mut TomlModel,
    occurrence: Position,
    kind: ValueKind,
    owner: Position,
    ordinal: Count,
) {
    model.elements.push(ElementFact {
        occurrence,
        kind,
        owner,
        ordinal: Integer::from(i64::try_from(usize::from(ordinal)).unwrap_or(i64::MAX)),
    });
}
