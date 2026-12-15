//! Canonical `blake3` hashing of `(BuildIdentity, LoadGroup)` into a 32-byte [`PackGroupKey`].

use super::super::super::constants::{V1_FRAME, V1_PAYLOAD, VERSIONED_KEY_PREFIX};
use super::super::super::types::{PackGroupKey, PackVersion};
use super::super::operator_codec::service::PackRelations;
use crate::outbound::load::types::{LoadGroup, LoadPack, LoadRule, PackBuildIdentity};
use ryo_operators::{PlanConstant, PlanNumber};
use ryo_plan::lower::types::{ContextObservation, ContextTable, RuleRole};
use ryo_programs::{LinkedLanguage, Parameter, Supply};
use ryo_relations::description::types::{HostKind, HostedRelation};
use ryo_ryoql::RuleText;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, Count},
};

/// Derive the address a persisted group must match on both reads and writes.
pub(in crate::outbound::load) trait PackKey: Send + Sync {
    /// The same measurement kit type as the load adapter.
    type Instruments: instrumentation::Instruments;

    /// Hash the build identity and every input affecting compilation of this group.
    #[must_use = "use the computed key to address and verify the pack"]
    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &LoadGroup<'_>,
    ) -> PackGroupKey;
}

/// Typed discriminator byte fed into the canonical key hasher.
#[derive(Clone, Copy)]
struct KeyTag(u8);

/// Borrowed UTF-8 slice fed into the canonical key hasher.
#[derive(Clone, Copy)]
struct KeyText<'a>(&'a str);

/// Hash a [`Count`] length as an 8-byte little-endian integer.
fn hash_len(hasher: &mut blake3::Hasher, len: Count) {
    let encoded = u64::try_from(usize::from(len)).unwrap_or(u64::MAX);
    let _hasher = hasher.update(&encoded.to_le_bytes());
}

/// Hash a length-prefixed UTF-8 string slice.
fn hash_str(hasher: &mut blake3::Hasher, text: KeyText<'_>) {
    hash_len(hasher, Count::from(text.0.len()));
    let _hasher = hasher.update(text.0.as_bytes());
}

/// Hash a single-byte discriminator tag.
fn hash_tag(hasher: &mut blake3::Hasher, tag: KeyTag) {
    let _hasher = hasher.update(&[tag.0]);
}

/// Hash a [`CellKind`] discriminator.
fn hash_cell_kind(hasher: &mut blake3::Hasher, kind: CellKind) {
    let tag = match kind {
        CellKind::Node => 0_u8,
        CellKind::Symbol => 1_u8,
        CellKind::File => 2_u8,
        CellKind::Span => 3_u8,
        CellKind::Number => 4_u8,
        CellKind::Flag => 5_u8,
    };
    hash_tag(hasher, KeyTag(tag));
}

/// Hash every column name and cell kind of `shape`.
fn hash_shape(hasher: &mut blake3::Hasher, shape: &Shape) {
    let cols = Shape::as_ref(shape);
    hash_len(hasher, Count::from(cols.len()));
    for col in cols {
        hash_str(hasher, KeyText(col.name.as_ref()));
        hash_cell_kind(hasher, col.kind);
    }
}

/// Recursively hash a [`PlanConstant`] preserving exact numeric bits and map entry order.
fn hash_constant(hasher: &mut blake3::Hasher, value: &PlanConstant) {
    match value {
        PlanConstant::Text(lit) => {
            hash_tag(hasher, KeyTag(0_u8));
            hash_str(hasher, KeyText(lit.as_ref()));
        }
        PlanConstant::Number(PlanNumber::Whole(whole)) => {
            hash_tag(hasher, KeyTag(1_u8));
            let _hasher = hasher.update(&i64::from(*whole).to_le_bytes());
        }
        PlanConstant::Number(PlanNumber::Fraction(frac)) => {
            hash_tag(hasher, KeyTag(2_u8));
            let _hasher = hasher.update(&u64::from(*frac).to_le_bytes());
        }
        PlanConstant::List(items) => {
            hash_tag(hasher, KeyTag(3_u8));
            hash_len(hasher, Count::from(items.len()));
            for item in items {
                hash_constant(hasher, item);
            }
        }
        PlanConstant::Map(entries) => {
            hash_tag(hasher, KeyTag(4_u8));
            hash_len(hasher, Count::from(entries.len()));
            for entry in entries {
                hash_str(hasher, KeyText(entry.key.as_ref()));
                hash_constant(hasher, &entry.value);
            }
        }
        PlanConstant::Absent => hash_tag(hasher, KeyTag(5_u8)),
    }
}

/// Hash one [`Parameter`].
fn hash_parameter(hasher: &mut blake3::Hasher, param: &Parameter) {
    hash_str(hasher, KeyText(param.name.as_ref()));
    hash_constant(hasher, &param.value);
}

/// Hash one [`ContextObservation`].
fn hash_observation(hasher: &mut blake3::Hasher, obs: &ContextObservation) {
    let obs_name: &str = ryo_ryoql::check::service::observation_name_text(&obs.name).into();
    hash_str(hasher, KeyText(obs_name));
    hash_len(hasher, Count::from(obs.columns.len()));
    for col in &obs.columns {
        hash_str(hasher, KeyText(col.as_ref()));
    }
    hash_len(hasher, Count::from(obs.producers.len()));
    for producer in &obs.producers {
        let _hasher = hasher.update(&u32::from(producer.rule).to_le_bytes());
        let output: &str =
            ryo_ryoql::check::service::observation_name_text(&producer.output).into();
        hash_str(hasher, KeyText(output));
    }
}

/// Hash one [`ContextTable`].
fn hash_table(hasher: &mut blake3::Hasher, table: &ContextTable) {
    hash_str(hasher, KeyText(table.relation.as_ref()));
    hash_len(hasher, Count::from(table.columns.len()));
    for col in &table.columns {
        hash_str(hasher, KeyText(col.as_ref()));
    }
    hash_len(hasher, Count::from(table.entries.len()));
    for entry in &table.entries {
        hash_len(hasher, Count::from(entry.0.len()));
        for value in &entry.0 {
            hash_str(hasher, KeyText(value.as_ref()));
        }
    }
}

/// Hash every field of one [`LoadRule`].
fn hash_rule(hasher: &mut blake3::Hasher, rule: &LoadRule<'_>) {
    let rule_name = rule.rule.to_string();
    hash_str(hasher, KeyText(rule_name.as_str()));
    let role_tag = match rule.role {
        RuleRole::Emits => 0_u8,
        RuleRole::Observed => 1_u8,
    };
    hash_tag(hasher, KeyTag(role_tag));
    match rule.text {
        RuleText::Missing => hash_tag(hasher, KeyTag(0_u8)),
        RuleText::Written(query_text) => {
            hash_tag(hasher, KeyTag(1_u8));
            let text: &str = ryo_ryoql::ryo_ql_syntax::service::query_text_text(query_text).into();
            hash_str(hasher, KeyText(text));
        }
    }
    hash_len(hasher, Count::from(rule.parameters.len()));
    for param in rule.parameters {
        hash_parameter(hasher, param);
    }
    hash_len(hasher, Count::from(rule.observes.len()));
    for obs in rule.observes {
        hash_observation(hasher, obs);
    }
    let _hasher = hasher.update(&u32::from(rule.ordinal).to_le_bytes());
    hash_len(hasher, Count::from(rule.tables.len()));
    for table in rule.tables {
        hash_table(hasher, table);
    }
}

/// Hash every module document and rule in one [`LoadPack`].
fn hash_pack(hasher: &mut blake3::Hasher, pack: &LoadPack<'_>) {
    let sources: Vec<_> = ryo_ryoql::ryo_ql_syntax::service::sources(pack.modules).collect();
    hash_len(hasher, Count::from(sources.len()));
    for source in sources {
        let id: &str = ryo_ryoql::ryo_ql_syntax::service::query_source_id_text(source.id).into();
        let name: &str =
            ryo_ryoql::ryo_ql_syntax::service::query_source_id_text(source.name).into();
        let text: &str = source.text.into();
        hash_str(hasher, KeyText(id));
        hash_str(hasher, KeyText(name));
        hash_str(hasher, KeyText(text));
    }
    hash_len(hasher, Count::from(pack.rules.len()));
    for rule in pack.rules {
        hash_rule(hasher, rule);
    }
}

/// Hash one [`HostedRelation`].
fn hash_hosted(hasher: &mut blake3::Hasher, rel: &HostedRelation) {
    hash_str(hasher, KeyText(rel.name.as_ref()));
    hash_len(hasher, Count::from(rel.columns.len()));
    for col in &rel.columns {
        hash_str(hasher, KeyText(col.name.as_ref()));
        let kind_tag = match col.kind {
            HostKind::File => 0_u8,
            HostKind::Number => 1_u8,
            HostKind::Text => 2_u8,
        };
        hash_tag(hasher, KeyTag(kind_tag));
    }
}

/// Computes persisted cache addresses with the recorder chosen by the load adapter's caller.
#[derive(Debug)]
pub(in crate::outbound::load) struct PackKeyService<C, V, I> {
    /// Relation numbering used by the loader.
    catalog: C,
    /// Closed catalog defining the original persistent identities.
    canonical: V,
    /// Only non-v1 catalogs require an additional address discriminator.
    numbering: Option<blake3::Hash>,
    /// Shared load instrumentation.
    instruments: I,
}

impl<
    C: PackRelations,
    V: ryo_relations::catalog::interface::Catalog,
    I: instrumentation::Instruments,
> PackKeyService<C, V, I>
{
    /// Bind the selected relation catalog and recorder when the cache is configured.
    /// The v1 order enumerates every variant of the closed `Relation` enum, even for
    /// groups with no supplies. Extra lookup slots can only alias existing variants.
    /// The decoder rejects aliases by checking the ordinal in both directions.
    #[must_use = "supply the keys to the cached programs adapter"]
    pub(in crate::outbound::load) fn new(catalog: C, canonical: V, instruments: I) -> Self {
        let mut hash = blake3::Hasher::new();
        let mut original = true;
        for (index, relation) in canonical.all().iter().enumerate() {
            let ordinal = catalog.ordinal(*relation);
            original &=
                usize::from(ordinal) == index && catalog.relation_at(ordinal) == Some(*relation);
            hash_len(&mut hash, ordinal);
        }
        let numbering = if original {
            None
        } else {
            Some(hash.finalize())
        };
        Self {
            catalog,
            canonical,
            numbering,
            instruments,
        }
    }

    /// Hash one [`LinkedLanguage`] (vocabulary, relation supplies, and declared shapes).
    fn hash_language(&self, hasher: &mut blake3::Hasher, lang: &LinkedLanguage) {
        hash_str(hasher, KeyText(lang.vocabulary.language.as_ref()));
        hash_len(hasher, Count::from(lang.vocabulary.kinds.len()));
        for kind in &lang.vocabulary.kinds {
            hash_str(hasher, KeyText(kind.as_ref()));
        }
        hash_len(hasher, Count::from(lang.vocabulary.fields.len()));
        for field in &lang.vocabulary.fields {
            hash_str(hasher, KeyText(field.as_ref()));
        }
        hash_len(hasher, Count::from(lang.vocabulary.fixed.len()));
        for fixed in &lang.vocabulary.fixed {
            hash_str(hasher, KeyText(fixed.as_ref()));
        }
        hash_len(hasher, Count::from(lang.supplies.len()));
        for supply in &lang.supplies {
            let rel_num = u64::try_from(usize::from(self.catalog.ordinal(supply.relation)))
                .unwrap_or(u64::MAX);
            let _hasher = hasher.update(&rel_num.to_le_bytes());
            // Custom catalogs can alias ordinals even when a plan never serializes
            // the affected relation. Keep the declared identity in the address too.
            // Canonical numbering is injective and retains the original v1 bytes.
            if self.numbering.is_some() {
                hash_len(hasher, self.canonical.ordinal(supply.relation));
            }
            let supply_tag = match supply.supply {
                Supply::Embedded => 0_u8,
                Supply::Filled => 1_u8,
                Supply::Tree => 2_u8,
                Supply::Unavailable => 3_u8,
            };
            hash_tag(hasher, KeyTag(supply_tag));
        }
        hash_len(hasher, Count::from(lang.declares.len()));
        for decl in &lang.declares {
            hash_str(hasher, KeyText(decl.name.as_ref()));
            hash_shape(hasher, &decl.shape);
        }
    }
}

impl<
    C: PackRelations + Send + Sync,
    V: ryo_relations::catalog::interface::Catalog + Send + Sync,
    I: instrumentation::Instruments,
> PackKey for PackKeyService<C, V, I>
{
    type Instruments = I;

    fn compute_group_key(
        &self,
        version: PackVersion,
        build: &PackBuildIdentity,
        group: &LoadGroup<'_>,
    ) -> PackGroupKey {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::compute_group_key)).into(),
            || {
                let mut hasher = blake3::Hasher::new();
                if version.frame.0 == V1_FRAME
                    && version.payload.0 == V1_PAYLOAD
                    && self.numbering.is_none()
                {
                    let _header = hasher.update(&V1_FRAME);
                } else {
                    let _version = hasher
                        .update(VERSIONED_KEY_PREFIX)
                        .update(&version.frame.0)
                        .update(&version.payload.0);
                    if let Some(numbering) = self.numbering {
                        let _catalog = hasher.update(&[1]).update(numbering.as_bytes());
                    } else {
                        let _canonical = hasher.update(&[0]);
                    }
                }
                hash_str(&mut hasher, KeyText(build.as_ref()));
                hash_len(&mut hasher, Count::from(group.packs.len()));
                for pack in group.packs {
                    hash_pack(&mut hasher, pack);
                }
                hash_len(&mut hasher, Count::from(group.hosted.len()));
                for rel in group.hosted {
                    hash_hosted(&mut hasher, rel);
                }
                hash_len(&mut hasher, Count::from(group.languages.len()));
                for lang in group.languages {
                    self.hash_language(&mut hasher, lang);
                }
                PackGroupKey(*hasher.finalize().as_bytes())
            },
        )
    }
}
