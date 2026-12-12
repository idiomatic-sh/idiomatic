//! Implementation of `WalkedDocuments`: it works out, in one pass over a walked file's tree, the mappings, entries and sequence elements its TOML
//! declares, and answers each reader from that pass. A key is an entry where it first opens its mapping, or where it is the last
//! part of a key-value; a key a later header or dotted key says again is the same entry, and writes none. Every logical table has
//! one identity, whether a header, a dotted key or a longer header opens it, and a path through an array of tables resolves within
//! its most recent member, as TOML says. An ordinal counts among the entries of the owner the entry resolves to.
//! The pass is made once for a file, by the first fill that needs it.

use super::interface::{BuildDocument, WalkedDocuments};
use crate::domain::documents::interface::Documents as _;
use crate::domain::documents::service::DocumentsService;
use crate::domain::documents::types::Keyness;
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::FileViews;
use crate::domain::file_view::types::{Modelled, ModelledFile, TomlFile, TomlSyntax};
use crate::domain::key_slots::interface::KeySlots as _;
use crate::domain::key_slots::service::KeySlotsService;
use crate::domain::key_slots::types::{
    Child, ChildKey, KeyDigestKind, KeyProbe, KeySlot, KeyText, NamedKey,
};
use crate::domain::model::interface::Model as _;
use crate::domain::model::types::{ElementFact, EntryFact, MappingFact, Readability, TomlModel};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::value_kind;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use ryo_language::{Count, Integer, MappingKind, Position, ValueKind};
use std::collections::HashMap;

/// Stateless service implementing `WalkedDocuments`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkedDocumentsService;

impl WalkedDocuments for WalkedDocumentsService {
    fn modelled<'a, V>(&self, file: &'a mut TomlFile<'_, V>) -> ModelledFile<'a>
    where
        V: BuildDocument,
    {
        let syntax = file.syntax;
        if file.modelled == Modelled::Waiting {
            file.views.build(&syntax, file.model);
            file.modelled = Modelled::Done;
        }
        ModelledFile {
            model: &*file.model,
            syntax,
        }
    }

    fn key_text<'a>(&self, tree: &TomlSyntax<'a>, at: Position) -> KeyText<'a> {
        KeyText(
            if FileViewService.kind(tree, at) == Kind::Token(Token::UnquotedKey) {
                FileViewService.written(tree, at).0
            } else {
                FileViewService
                    .decoded(tree, at)
                    .map_or_else(|| FileViewService.written(tree, at).0, |slice| slice.0)
            },
        )
    }
}

/// The parts of the key of the header or key-value `holder`, in order.
fn parts<'a>(tree: &TomlSyntax<'a>, holder: Position) -> impl Iterator<Item = Position> + use<'a> {
    let tree = *tree;
    let key = FileViewService
        .children(&tree, holder)
        .find(|each| FileViewService.kind(&tree, *each) == Kind::Node(Node::Key));
    key.into_iter()
        .flat_map(move |key_node| FileViewService.children(&tree, key_node))
        .filter(move |each| {
            DocumentsService.keyness(FileViewService.kind(&tree, *each)) == Keyness::Part
        })
}

/// The value of the key-value `pair`: the element after its equals sign that is a value, or what the parser could not read there.
fn value_of(tree: &TomlSyntax<'_>, pair: Position) -> Option<Position> {
    FileViewService
        .children(tree, pair)
        .skip_while(|each| FileViewService.kind(tree, *each) != Kind::Token(Token::KeyvalSep))
        .find(|each| {
            let found = FileViewService.kind(tree, *each);
            value_kind(found).is_some() || found == Kind::Extra(Extra::Error)
        })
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

/// The mapping a part of a key that is not the last opens within `owner`, opening it as `opened` when nothing has; nothing when the
/// key names a value, which nothing extends (the library reports it). A path through an array of tables goes on in its last member.
fn open(
    tree: &TomlSyntax<'_>,
    model: &mut TomlModel,
    owner: Position,
    part: Position,
    opened: MappingKind,
) -> Option<Position> {
    let found_slot = find_slot(tree, &model.children, model.hash, owner, part);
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
            KeySlotsService.put(&mut model.children, found_slot, part, Child::Table(part));
            Some(part)
        }
    }
}

/// Reads the key-value `pair` within the mapping `owner`.
fn pair(tree: &TomlSyntax<'_>, model: &mut TomlModel, owner: Position, pair: Position) {
    let mut within = owner;
    let mut last = None;
    for part in parts(tree, pair) {
        if let Some(before) = last {
            let Some(opened) = open(tree, model, within, before, MappingKind::Dotted) else {
                return;
            };
            within = opened;
        }
        last = Some(part);
    }
    let Some(part) = last else {
        return;
    };
    let found_slot = find_slot(tree, &model.children, model.hash, within, part);
    if found_slot.child.is_some() {
        return;
    }
    KeySlotsService.put(&mut model.children, found_slot, part, Child::Value);
    let value = value_of(tree, pair);
    let Some(found) = value.and_then(|each| value_kind(FileViewService.kind(tree, each))) else {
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
        (ValueKind::String, Some(at)) if FileViewService.decoded(tree, at).is_none() => {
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
            inline(tree, model, table_pos);
        }
        (ValueKind::Sequence, Some(array_pos)) => sequence(tree, model, array_pos, part),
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
fn inline(tree: &TomlSyntax<'_>, model: &mut TomlModel, table: Position) {
    for each in FileViewService.children(tree, table) {
        if FileViewService.kind(tree, each) == Kind::Node(Node::Keyval) {
            pair(tree, model, table, each);
        }
    }
}

/// Reads the values of the array `array`, whose sequence the element `owner` holds.
fn sequence(tree: &TomlSyntax<'_>, model: &mut TomlModel, array: Position, owner: Position) {
    let mut place = 0_usize;
    for each in FileViewService.children(tree, array) {
        let Some(found) = value_kind(FileViewService.kind(tree, each)) else {
            continue;
        };
        let count = Count::from(place);
        record_element(model, each, found, owner, count);
        match found {
            ValueKind::InlineMapping => {
                record_mapping(model, each, MappingKind::Inline, each, count);
                inline(tree, model, each);
            }
            ValueKind::Sequence => sequence(tree, model, each, each),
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
fn table(tree: &TomlSyntax<'_>, model: &mut TomlModel, table: Position) -> Option<Position> {
    let mut within = Position::from(0_u32);
    let mut last = None;
    for part in parts(tree, table) {
        if let Some(before) = last {
            within = open(tree, model, within, before, MappingKind::Implicit)?;
        }
        last = Some(part);
    }
    let part = last?;
    let found_slot = find_slot(tree, &model.children, model.hash, within, part);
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
            KeySlotsService.put(&mut model.children, found_slot, part, Child::Table(table));
            Some(table)
        }
    }
}

/// Reads the header of the member `member` of an array of tables, and answers the mapping its entries go in.
fn member(tree: &TomlSyntax<'_>, model: &mut TomlModel, member: Position) -> Option<Position> {
    let mut within = Position::from(0_u32);
    let mut last = None;
    for part in parts(tree, member) {
        if let Some(before) = last {
            within = open(tree, model, within, before, MappingKind::Implicit)?;
        }
        last = Some(part);
    }
    let part = last?;
    let found_slot = find_slot(tree, &model.children, model.hash, within, part);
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
    KeySlotsService.put(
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
    tree: &TomlSyntax<'_>,
    children: &HashMap<ChildKey, NamedKey>,
    how: KeyDigestKind,
    owner: Position,
    part: Position,
) -> KeySlot {
    let text = WalkedDocumentsService.key_text(tree, part);
    let key = KeySlotsService.hashed(how, text);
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
            Some(named) if WalkedDocumentsService.key_text(tree, named.at) == text => {
                return KeySlot {
                    key: at,
                    child: Some(named.child),
                };
            }
            Some(_) => probe.0 += 1,
        }
    }
}

impl<I: ryo_language::Instruments> BuildDocument for FileViews<I> {
    fn build(&self, tree: &TomlSyntax<'_>, model: &mut TomlModel) {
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
        let mut within = Some(root);
        for each in FileViewService.children(tree, root) {
            let found = FileViewService.kind(tree, each);
            if found == Kind::Node(Node::Keyval) {
                if let Some(owner) = within {
                    pair(tree, model, owner, each);
                }
            } else if found == Kind::Node(Node::StdTable) {
                within = table(tree, model, each);
            } else if found == Kind::Node(Node::ArrayTable) {
                within = member(tree, model, each);
            } else {
                continue;
            }
            // A header's node holds the key-values below it.
            if let Some(owner) = within
                && FileViewService.kind(tree, each) != Kind::Node(Node::Keyval)
            {
                for below in FileViewService.children(tree, each) {
                    if FileViewService.kind(tree, below) == Kind::Node(Node::Keyval) {
                        pair(tree, model, owner, below);
                    }
                }
            }
        }
        model.mappings.sort_unstable_by_key(|each| each.id);
        model.entries.sort_unstable_by_key(|each| each.occurrence);
        model.elements.sort_unstable_by_key(|each| each.occurrence);
        self.instruments.leave(start, &[]);
    }
}
