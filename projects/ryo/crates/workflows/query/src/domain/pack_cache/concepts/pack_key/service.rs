//! Canonical serialization of `(PackVersion, PackBuildIdentity, PackGroup)` into deterministic key bytes.

use super::super::super::constants::{V1_FRAME, V1_PAYLOAD, VERSIONED_KEY_PREFIX};
use super::super::super::types::PackVersion;
use super::super::pack_relations::interface::PackRelationsServicePort;
use super::interface::PackKeyServicePort;
use crate::domain::pack_cache::types::PackRelationLookup;
use crate::domain::pack_cache::types::{
    CachedPackRule, CanonicalKeyBytes, PackBuildIdentity, PackBundle, PackGroup,
};
use instrumentation::Instruments;
use ryo_operators::compare::types::{PlanConstant, PlanNumber};
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::types::{ContextObservation, ContextTable};
use ryo_programs::load::types::{LinkedLanguage, Parameter, Supply};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::types::{HostKind, HostedRelation};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::ryo_ql_syntax::schema::CatalogSources;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count};

/// Typed byte slice appended to [`KeyBuffer`].
#[derive(Clone, Copy)]
struct KeyBytesChunk<'a>(&'a [u8]);

/// Typed discriminator byte fed into the canonical key buffer.
#[derive(Clone, Copy)]
struct KeyTag(u8);

/// Borrowed UTF-8 slice fed into the canonical key buffer.
#[derive(Clone, Copy)]
struct KeyText<'a>(&'a str);

/// Typed byte buffer accumulating canonical key bytes prior to adapter hashing.
#[derive(Debug, Default)]
struct KeyBuffer(Vec<u8>);

impl KeyBuffer {
    /// Appends raw bytes to the canonical key buffer.
    fn write(&mut self, bytes: KeyBytesChunk<'_>) {
        self.0.extend_from_slice(bytes.0);
    }

    /// Write a [`Count`] length as an 8-byte little-endian integer.
    fn hash_len(&mut self, len: Count) {
        let encoded = u64::try_from(usize::from(len)).unwrap_or(u64::MAX);
        self.write(KeyBytesChunk(&encoded.to_le_bytes()));
    }

    /// Write a length-prefixed UTF-8 string slice.
    fn hash_str(&mut self, text: KeyText<'_>) {
        self.hash_len(Count::from(text.0.len()));
        self.write(KeyBytesChunk(text.0.as_bytes()));
    }

    /// Write a single-byte discriminator tag.
    fn hash_tag(&mut self, tag: KeyTag) {
        self.write(KeyBytesChunk(&[tag.0]));
    }

    /// Write a [`CellKind`] discriminator.
    fn hash_cell_kind(&mut self, kind: CellKind) {
        let tag = match kind {
            CellKind::Node => 0_u8,
            CellKind::Symbol => 1_u8,
            CellKind::File => 2_u8,
            CellKind::Span => 3_u8,
            CellKind::Number => 4_u8,
            CellKind::Flag => 5_u8,
        };
        self.hash_tag(KeyTag(tag));
    }

    /// Write every column name and cell kind of `shape`.
    fn hash_shape(&mut self, shape: &Shape) {
        let cols = Shape::as_ref(shape);
        self.hash_len(Count::from(cols.len()));
        for col in cols {
            self.hash_str(KeyText(col.name.as_ref()));
            self.hash_cell_kind(col.kind);
        }
    }

    /// Recursively write a [`PlanConstant`] preserving exact numeric bits and map entry order.
    fn hash_constant(&mut self, value: &PlanConstant) {
        match value {
            PlanConstant::Text(lit) => {
                self.hash_tag(KeyTag(0_u8));
                self.hash_str(KeyText(lit.as_ref()));
            }
            PlanConstant::Number(PlanNumber::Whole(whole)) => {
                self.hash_tag(KeyTag(1_u8));
                self.write(KeyBytesChunk(&i64::from(*whole).to_le_bytes()));
            }
            PlanConstant::Number(PlanNumber::Fraction(frac)) => {
                self.hash_tag(KeyTag(2_u8));
                self.write(KeyBytesChunk(&u64::from(*frac).to_le_bytes()));
            }
            PlanConstant::List(items) => {
                self.hash_tag(KeyTag(3_u8));
                self.hash_len(Count::from(items.len()));
                for item in items {
                    self.hash_constant(item);
                }
            }
            PlanConstant::Map(entries) => {
                self.hash_tag(KeyTag(4_u8));
                self.hash_len(Count::from(entries.len()));
                for entry in entries {
                    self.hash_str(KeyText(entry.key.as_ref()));
                    self.hash_constant(&entry.value);
                }
            }
            PlanConstant::Absent => self.hash_tag(KeyTag(5_u8)),
        }
    }

    /// Write one [`Parameter`].
    fn hash_parameter(&mut self, param: &Parameter) {
        self.hash_str(KeyText(param.name.as_ref()));
        self.hash_constant(&param.value);
    }

    /// Write one [`ContextObservation`].
    fn hash_observation(&mut self, obs: &ContextObservation) {
        let obs_name: &str = obs.name.as_ref();
        self.hash_str(KeyText(obs_name));
        self.hash_len(Count::from(obs.columns.len()));
        for col in &obs.columns {
            self.hash_str(KeyText(col.as_ref()));
        }
        self.hash_len(Count::from(obs.producers.len()));
        for producer in &obs.producers {
            self.write(KeyBytesChunk(&u32::from(producer.rule).to_le_bytes()));
            let output: &str = producer.output.as_ref();
            self.hash_str(KeyText(output));
        }
    }

    /// Write one [`ContextTable`].
    fn hash_table(&mut self, table: &ContextTable) {
        self.hash_str(KeyText(table.relation.as_ref()));
        self.hash_len(Count::from(table.columns.len()));
        for col in &table.columns {
            self.hash_str(KeyText(col.as_ref()));
        }
        self.hash_len(Count::from(table.entries.len()));
        for entry in &table.entries {
            self.hash_len(Count::from(entry.0.len()));
            for value in &entry.0 {
                self.hash_str(KeyText(value.as_ref()));
            }
        }
    }

    /// Write every field of one [`CachedPackRule`].
    fn hash_rule(&mut self, rule: &CachedPackRule<'_>) {
        let rule_name = rule.rule.to_string();
        self.hash_str(KeyText(rule_name.as_str()));
        let role_tag = match rule.role {
            RuleRole::Emits => 0_u8,
            RuleRole::Observed => 1_u8,
        };
        self.hash_tag(KeyTag(role_tag));
        match rule.text {
            RuleText::Missing => self.hash_tag(KeyTag(0_u8)),
            RuleText::Written(query_text) => {
                self.hash_tag(KeyTag(1_u8));
                let text: &str = query_text.as_ref();
                self.hash_str(KeyText(text));
            }
        }
        self.hash_len(Count::from(rule.parameters.len()));
        for param in rule.parameters {
            self.hash_parameter(param);
        }
        self.hash_len(Count::from(rule.observes.len()));
        for obs in rule.observes {
            self.hash_observation(obs);
        }
        self.write(KeyBytesChunk(&u32::from(rule.ordinal).to_le_bytes()));
        self.hash_len(Count::from(rule.tables.len()));
        for table in rule.tables {
            self.hash_table(table);
        }
    }

    /// Write every module document and rule in one [`PackBundle`].
    fn hash_pack(&mut self, pack: &PackBundle<'_>) {
        let sources: Vec<_> = CatalogSources::from(pack.modules).collect();
        self.hash_len(Count::from(sources.len()));
        for source in sources {
            let id: &str = source.id.as_ref();
            let name: &str = source.name.as_ref();
            let text: &str = source.text.into();
            self.hash_str(KeyText(id));
            self.hash_str(KeyText(name));
            self.hash_str(KeyText(text));
        }
        self.hash_len(Count::from(pack.rules.len()));
        for rule in pack.rules {
            self.hash_rule(rule);
        }
    }

    /// Write one [`HostedRelation`].
    fn hash_hosted(&mut self, rel: &HostedRelation) {
        self.hash_str(KeyText(rel.name.as_ref()));
        self.hash_len(Count::from(rel.columns.len()));
        for col in &rel.columns {
            self.hash_str(KeyText(col.name.as_ref()));
            let kind_tag = match col.kind {
                HostKind::File => 0_u8,
                HostKind::Number => 1_u8,
                HostKind::Text => 2_u8,
            };
            self.hash_tag(KeyTag(kind_tag));
        }
    }

    /// Write one [`LinkedLanguage`] vocabulary and declared shapes (supplies hashed by caller).
    fn hash_language_vocabulary(&mut self, lang: &LinkedLanguage) {
        self.hash_str(KeyText(lang.vocabulary.language.as_ref()));
        self.hash_len(Count::from(lang.vocabulary.roots.len()));
        for root in &lang.vocabulary.roots {
            self.hash_str(KeyText(root.as_ref()));
        }
        self.hash_len(Count::from(lang.vocabulary.kinds.len()));
        for kind in &lang.vocabulary.kinds {
            self.hash_str(KeyText(kind.as_ref()));
        }
        self.hash_len(Count::from(lang.vocabulary.fields.len()));
        for field in &lang.vocabulary.fields {
            self.hash_str(KeyText(field.as_ref()));
        }
        self.hash_len(Count::from(lang.vocabulary.fixed.len()));
        for fixed in &lang.vocabulary.fixed {
            self.hash_str(KeyText(fixed.as_ref()));
        }
    }
}

/// Computes canonical persisted cache key bytes with the recorder chosen by the composition root.
#[derive(Debug)]
pub(super) struct PackKeyService<I, PackKeyKeyFormat> {
    /// Shared load instrumentation.
    instruments: I,
    /// Only non-v1 catalogs require an additional address discriminator.
    numbering: Option<KeyBuffer>,
    /// Key format.
    format: PackKeyKeyFormat,
}
/// Key format.
pub(super) struct PackKeyKeyFormat<C, V> {
    /// Relation numbering used by the loader.
    catalog: C,
    /// Closed catalog defining the original persistent identities.
    canonical: V,
}

impl<C: PackRelationsServicePort, V: CatalogServicePort + Send + Sync, I: Instruments>
    PackKeyService<I, PackKeyKeyFormat<C, V>>
{
    /// Bind the selected relation catalog and recorder when the cache is configured.
    /// The v1 order enumerates every variant of the closed `Relation` enum, even for
    /// groups with no supplies. Extra lookup slots can only alias existing variants.
    /// The decoder rejects aliases by checking the ordinal in both directions.
    #[must_use = "supply the keys to the cached programs adapter"]
    pub(super) fn new(catalog: C, canonical: V, instruments: I) -> Self {
        let mut numbering_buf = KeyBuffer::default();
        let mut original = true;
        for (index, relation) in canonical.all().iter().enumerate() {
            let ordinal = catalog.ordinal(*relation);
            original &= usize::from(ordinal) == index
                && catalog.relation_at(ordinal) == PackRelationLookup::Found(*relation);
            numbering_buf.hash_len(ordinal);
        }
        let numbering = if original { None } else { Some(numbering_buf) };
        Self {
            instruments,
            numbering,
            format: PackKeyKeyFormat { catalog, canonical },
        }
    }
}

impl<C: PackRelationsServicePort, V: CatalogServicePort + Send + Sync, I: Instruments>
    PackKeyServicePort for PackKeyService<I, PackKeyKeyFormat<C, V>>
{
    type Instruments = I;

    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &PackGroup<'_>,
    ) -> CanonicalKeyBytes {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::compute_group_key)).into(),
            || {
                let mut buf = KeyBuffer::default();
                if version.frame.0 == V1_FRAME
                    && version.payload.0 == V1_PAYLOAD
                    && self.numbering.is_none()
                {
                    buf.write(KeyBytesChunk(&V1_FRAME));
                } else {
                    buf.write(KeyBytesChunk(VERSIONED_KEY_PREFIX));
                    buf.write(KeyBytesChunk(&version.frame.0));
                    buf.write(KeyBytesChunk(&version.payload.0));
                    if let Some(numbering) = &self.numbering {
                        buf.write(KeyBytesChunk(&[1]));
                        buf.hash_len(Count::from(numbering.0.len()));
                        buf.write(KeyBytesChunk(&numbering.0));
                    } else {
                        buf.write(KeyBytesChunk(&[0]));
                    }
                }
                buf.hash_str(KeyText(build.as_ref()));
                buf.hash_len(Count::from(group.packs.len()));
                for pack in group.packs {
                    buf.hash_pack(pack);
                }
                buf.hash_len(Count::from(group.hosted.len()));
                for rel in group.hosted {
                    buf.hash_hosted(rel);
                }
                buf.hash_len(Count::from(group.languages.len()));
                for lang in group.languages {
                    buf.hash_language_vocabulary(lang);
                    buf.hash_len(Count::from(lang.supplies.len()));
                    for supply in &lang.supplies {
                        let rel_num = u64::try_from(usize::from(
                            self.format.catalog.ordinal(supply.relation),
                        ))
                        .unwrap_or(u64::MAX);
                        buf.write(KeyBytesChunk(&rel_num.to_le_bytes()));
                        // Custom catalogs can alias ordinals even when a plan never serializes
                        // the affected relation. Keep the declared identity in the address too.
                        // Canonical numbering is injective and retains the original v1 bytes.
                        if self.numbering.is_some() {
                            buf.hash_len(self.format.canonical.ordinal(supply.relation));
                        }
                        let supply_tag = match supply.supply {
                            Supply::Embedded => 0_u8,
                            Supply::Filled => 1_u8,
                            Supply::Tree => 2_u8,
                            Supply::Unavailable => 3_u8,
                        };
                        buf.hash_tag(KeyTag(supply_tag));
                    }
                    buf.hash_len(Count::from(lang.declares.len()));
                    for decl in &lang.declares {
                        buf.hash_str(KeyText(decl.name.as_ref()));
                        buf.hash_shape(&decl.shape);
                    }
                }
                CanonicalKeyBytes(buf.0)
            },
        )
    }
}
