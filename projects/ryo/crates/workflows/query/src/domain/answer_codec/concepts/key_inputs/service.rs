//! Deterministic length-prefixed hashing for rule parameters, observation bindings, module
//! catalogs, host relations, and project-context scope inputs.
use super::types::{ClosedInventoryKey, CorpusModeKey, ProjectKeyInputs, ProjectRepositoryKey};
use crate::domain::admit::types::{
    AdmittedRuleSpec, FlagState, HostCell, HostRelation, ObservationBinding, ParameterCell,
    ParameterValue, ProducerSelection, QueryApplicability,
};
use crate::domain::answer_codec::constants::ADMISSION_KEY_DOMAIN;
use crate::domain::answer_codec::service as answer_codec;
use crate::domain::answer_codec::types::{
    ContentDigest, DigestKey, EncodedPayload, EncodedSlice, KeyPoint, ScopeKeySeed,
    ScopeLanguageSeed, ScopeRuleSeed, SeedText,
};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::{
    GivenProjectInventory, ObservedEntryState, ProjectInventoryCompleteness, ProjectSearchScope,
};
use ryo_relations::description::types::{HostKind, HostedRelation};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{CatalogIdentity, QueryModuleCatalog};
use ryo_table::table::types::Count;

/// Appends a little-endian 64-bit length prefix to `buf`.
fn push_count(buf: &mut EncodedPayload, count: Count) {
    let raw = u64::try_from(usize::from(count)).unwrap_or(u64::MAX);
    buf.0.extend_from_slice(&raw.to_le_bytes());
}

/// Appends a length-prefixed byte slice to `buf`.
fn push_slice(buf: &mut EncodedPayload, bytes: EncodedSlice<'_>) {
    push_count(buf, Count::from(bytes.0.len()));
    buf.0.extend_from_slice(bytes.0);
}

/// Appends one [`FlagState`] discriminant byte to `buf`.
fn push_flag(buf: &mut EncodedPayload, flag: FlagState) {
    buf.0.push(match flag {
        FlagState::Lowered => 0_u8,
        FlagState::Raised => 1_u8,
    });
}

/// Appends one [`HostKind`] discriminant byte to `buf`.
fn push_host_kind(buf: &mut EncodedPayload, kind: HostKind) {
    buf.0.push(match kind {
        HostKind::File => 0_u8,
        HostKind::Number => 1_u8,
        HostKind::Text => 2_u8,
    });
}

/// Appends one [`ObservedEntryState`] discriminant byte to `buf`.
fn push_observed_state(buf: &mut EncodedPayload, state: ObservedEntryState) {
    buf.0.push(match state {
        ObservedEntryState::File => 0_u8,
        ObservedEntryState::Directory => 1_u8,
        ObservedEntryState::Other => 2_u8,
        ObservedEntryState::Missing => 3_u8,
        ObservedEntryState::Unknown => 4_u8,
    });
}

/// Appends one [`ParameterCell`] with deterministic tag and payload bytes to `buf`.
fn push_parameter_cell(buf: &mut EncodedPayload, cell: &ParameterCell) {
    match cell {
        ParameterCell::Flag(flag) => {
            buf.0.push(0_u8);
            push_flag(buf, *flag);
        }
        ParameterCell::Number(number) => {
            buf.0.push(1_u8);
            buf.0.extend_from_slice(&number.0.to_le_bytes());
        }
        ParameterCell::Text(text) => {
            buf.0.push(2_u8);
            push_slice(buf, EncodedSlice(text.as_ref().as_bytes()));
        }
    }
}

/// Appends one [`ParameterValue`] with deterministic tag and length-prefixed encoding to `buf`.
fn push_parameter_value(buf: &mut EncodedPayload, value: &ParameterValue) {
    match value {
        ParameterValue::Flag(flag) => {
            buf.0.push(0_u8);
            push_flag(buf, *flag);
        }
        ParameterValue::Number(number) => {
            buf.0.push(1_u8);
            buf.0.extend_from_slice(&number.0.to_le_bytes());
        }
        ParameterValue::Text(text) => {
            buf.0.push(2_u8);
            push_slice(buf, EncodedSlice(text.as_ref().as_bytes()));
        }
        ParameterValue::Numbers(numbers) => {
            buf.0.push(3_u8);
            push_count(buf, Count::from(numbers.0.len()));
            for number in &numbers.0 {
                buf.0.extend_from_slice(&number.0.to_le_bytes());
            }
        }
        ParameterValue::Texts(texts) => {
            buf.0.push(4_u8);
            push_count(buf, Count::from(texts.len()));
            for text in texts {
                push_slice(buf, EncodedSlice(text.as_ref().as_bytes()));
            }
        }
        ParameterValue::TextSets(sets) => {
            buf.0.push(5_u8);
            push_count(buf, Count::from(sets.len()));
            for set in sets {
                push_count(buf, Count::from(set.len()));
                for text in set {
                    push_slice(buf, EncodedSlice(text.as_ref().as_bytes()));
                }
            }
        }
        ParameterValue::Tables(tables) => {
            buf.0.push(6_u8);
            push_count(buf, Count::from(tables.len()));
            for table in tables {
                push_count(buf, Count::from(table.entries.len()));
                for (col_name, cell) in &table.entries {
                    push_slice(buf, EncodedSlice(col_name.as_ref().as_bytes()));
                    push_parameter_cell(buf, cell);
                }
            }
        }
    }
}

/// Appends one [`ObservationBinding`] with length-prefixed name, output, columns, and producers to `buf`.
fn push_observation_binding(buf: &mut EncodedPayload, binding: &ObservationBinding) {
    let ObservationBinding {
        name,
        output,
        columns,
        producers,
    } = binding;
    let obs_name = String::from(name.clone());
    push_slice(buf, EncodedSlice(obs_name.as_bytes()));
    let out_name = String::from(output.clone());
    push_slice(buf, EncodedSlice(out_name.as_bytes()));
    push_count(buf, Count::from(columns.len()));
    for col in columns {
        push_slice(buf, EncodedSlice(col.as_ref().as_bytes()));
    }
    match producers {
        ProducerSelection::All => buf.0.push(0_u8),
        ProducerSelection::Named(ids) => {
            buf.0.push(1_u8);
            push_count(buf, Count::from(ids.len()));
            for id in ids {
                let text = id.to_string();
                push_slice(buf, EncodedSlice(text.as_bytes()));
            }
        }
    }
}

/// Computes a deterministic length-prefixed digest over a [`QueryModuleCatalog`]'s sources.
#[must_use = "embed the module catalog digest into a ScopeRuleSeed"]
pub fn catalog_digest(catalog: &QueryModuleCatalog) -> ContentDigest {
    let mut buf = EncodedPayload::default();
    let sources: Vec<_> = ryo_ql_syntax::sources(catalog).collect();
    push_count(&mut buf, Count::from(sources.len()));
    for source in sources {
        let id_str: &str = ryo_ql_syntax::query_source_id_text(source.id).into();
        let text_str: &str = source.text.into();
        push_slice(&mut buf, EncodedSlice(id_str.as_bytes()));
        push_slice(&mut buf, EncodedSlice(text_str.as_bytes()));
    }
    answer_codec::digest_bytes(EncodedSlice(&buf.0))
}

/// Computes a deterministic length-prefixed digest over a rule's applicability, bound parameters,
/// observation bindings, and include/exclude globs.
fn rule_params_digest(spec: &AdmittedRuleSpec) -> ContentDigest {
    let mut buf = EncodedPayload::default();
    buf.0.push(match spec.applicability {
        QueryApplicability::Always => 0_u8,
        QueryApplicability::AcceptedSyntax => 1_u8,
    });
    push_count(&mut buf, Count::from(spec.parameters.len()));
    for (name, value) in &spec.parameters {
        push_slice(&mut buf, EncodedSlice(name.as_ref().as_bytes()));
        push_parameter_value(&mut buf, value);
    }
    push_count(&mut buf, Count::from(spec.observations.len()));
    for binding in &spec.observations {
        push_observation_binding(&mut buf, binding);
    }
    push_count(&mut buf, Count::from(spec.include_patterns.len()));
    for pat in &spec.include_patterns {
        push_slice(&mut buf, EncodedSlice(pat.as_ref().as_bytes()));
    }
    push_count(&mut buf, Count::from(spec.exclude_patterns.len()));
    for pat in &spec.exclude_patterns {
        push_slice(&mut buf, EncodedSlice(pat.as_ref().as_bytes()));
    }
    answer_codec::digest_bytes(EncodedSlice(&buf.0))
}

/// Computes a deterministic length-prefixed digest of one caller-supplied [`HostRelation`],
/// covering its name, ordered columns (name + kind), and every cell value.
#[must_use = "embed the hosted relation digest into ScopeKeySeed::hosted"]
pub fn host_relation_digest(relation: &HostRelation) -> ContentDigest {
    let HostRelation {
        name,
        columns,
        rows,
    } = relation;
    let mut buf = EncodedPayload::default();
    push_slice(&mut buf, EncodedSlice(name.as_ref().as_bytes()));
    push_count(&mut buf, Count::from(columns.len()));
    for col in columns {
        push_slice(&mut buf, EncodedSlice(col.name.as_ref().as_bytes()));
        push_host_kind(&mut buf, col.kind);
    }
    push_count(&mut buf, Count::from(rows.len()));
    for row in rows {
        push_count(&mut buf, Count::from(row.cells.len()));
        for cell in &row.cells {
            match cell {
                HostCell::File(path) => {
                    buf.0.push(0_u8);
                    push_slice(&mut buf, EncodedSlice(path.as_ref().as_bytes()));
                }
                HostCell::Number(number) => {
                    buf.0.push(1_u8);
                    buf.0.extend_from_slice(&number.0.to_le_bytes());
                }
                HostCell::Text(text) => {
                    buf.0.push(2_u8);
                    push_slice(&mut buf, EncodedSlice(text.as_ref().as_bytes()));
                }
            }
        }
    }
    answer_codec::digest_bytes(EncodedSlice(&buf.0))
}

/// Computes a deterministic length-prefixed digest of one schema-only [`HostedRelation`].
fn hosted_schema_digest(relation: &HostedRelation) -> ContentDigest {
    let mut buf = EncodedPayload::default();
    push_slice(&mut buf, EncodedSlice(relation.name.as_ref().as_bytes()));
    push_count(&mut buf, Count::from(relation.columns.len()));
    for col in &relation.columns {
        push_slice(&mut buf, EncodedSlice(col.name.as_ref().as_bytes()));
        push_host_kind(&mut buf, col.kind);
    }
    answer_codec::digest_bytes(EncodedSlice(&buf.0))
}

/// Computes a deterministic length-prefixed digest over project authority, given project
/// inventory, search scope, and corpus backing mode.
#[must_use = "embed the project context digest into ScopeKeySeed::project_digest"]
pub fn digest_project_inputs(inputs: &ProjectKeyInputs<'_>) -> ContentDigest {
    let ProjectKeyInputs {
        repository,
        inventory,
        given_project_inventory,
        project_search_scope,
        corpus_mode,
    } = inputs;
    let mut buf = EncodedPayload::default();

    match repository {
        ProjectRepositoryKey::FromCorpus => buf.0.push(0_u8),
        ProjectRepositoryKey::Given => buf.0.push(1_u8),
        ProjectRepositoryKey::Disk(raw_bytes) => {
            buf.0.push(2_u8);
            push_slice(&mut buf, EncodedSlice(raw_bytes.0.as_slice()));
        }
    }

    match inventory {
        ClosedInventoryKey::FromCorpus => buf.0.push(0_u8),
        ClosedInventoryKey::Listed(paths) => {
            buf.0.push(1_u8);
            push_count(&mut buf, Count::from(paths.len()));
            for path in *paths {
                push_slice(&mut buf, EncodedSlice(path.as_ref().as_bytes()));
            }
        }
    }

    let GivenProjectInventory {
        entries,
        completeness,
    } = given_project_inventory;
    buf.0.push(match completeness {
        ProjectInventoryCompleteness::Partial => 0_u8,
        ProjectInventoryCompleteness::CompleteWithinDeclaredScope => 1_u8,
    });
    push_count(&mut buf, Count::from(entries.len()));
    for entry in entries {
        push_slice(&mut buf, EncodedSlice(entry.path.as_ref().as_bytes()));
        push_observed_state(&mut buf, entry.state);
    }

    match project_search_scope {
        ProjectSearchScope::Undeclared => buf.0.push(0_u8),
        ProjectSearchScope::Declared(roots) => {
            buf.0.push(1_u8);
            push_count(&mut buf, Count::from(roots.len()));
            for root in roots {
                push_slice(&mut buf, EncodedSlice(root.as_ref().as_bytes()));
            }
        }
    }

    buf.0.push(match corpus_mode {
        CorpusModeKey::Given => 0_u8,
        CorpusModeKey::DiskWalked => 1_u8,
        CorpusModeKey::DiskListed => 2_u8,
    });

    answer_codec::digest_bytes(EncodedSlice(&buf.0))
}

/// Builds one [`ScopeRuleSeed`] from `spec` and its precomputed module catalog digest.
fn build_scope_rule(spec: &AdmittedRuleSpec, module_digest: ContentDigest) -> ScopeRuleSeed {
    let root_id: &str =
        ryo_ql_syntax::query_source_id_text(ryo_ql_syntax::root_id(&spec.query)).into();
    let root_text: &str = ryo_ql_syntax::root(&spec.query).into();
    ScopeRuleSeed {
        id: SeedText::from(spec.id.to_string()),
        root_id: SeedText::from(root_id),
        root_text: SeedText::from(root_text),
        module_digest,
        params_digest: rule_params_digest(spec),
    }
}

/// Builds ordered [`ScopeRuleSeed`] values from admitted rule specs, memoizing module catalog
/// digests per distinct [`CatalogIdentity`] and delegating cache misses to `digest_of`.
#[must_use = "store the derived rule seeds in ScopeKeySeed::rules"]
pub fn build_scope_rules_with<F>(specs: &[AdmittedRuleSpec], mut digest_of: F) -> Vec<ScopeRuleSeed>
where
    F: FnMut(&QueryModuleCatalog) -> ContentDigest,
{
    let mut seen: FxHashMap<CatalogIdentity, ContentDigest> = FxHashMap::default();
    specs
        .iter()
        .map(|spec| {
            let catalog = ryo_ql_syntax::modules(&spec.query);
            let id = ryo_ql_syntax::identity(catalog);
            let module_digest = *seen.entry(id).or_insert_with(|| digest_of(catalog));
            build_scope_rule(spec, module_digest)
        })
        .collect()
}

/// Builds ordered [`ScopeRuleSeed`] values from admitted rule specs, hashing each distinct module
/// catalog at most once.
#[must_use = "store the derived rule seeds in ScopeKeySeed::rules"]
pub fn build_scope_rules(specs: &[AdmittedRuleSpec]) -> Vec<ScopeRuleSeed> {
    build_scope_rules_with(specs, catalog_digest)
}

/// Computes a deterministic admission cache key from pre-built rule seeds, host schemas, and
/// language seeds without re-hashing module catalogs or rule parameters.
#[must_use = "look up or insert the loaded Programs under the returned DigestKey"]
pub fn group_admission_key_from_rules(
    rules: &[ScopeRuleSeed],
    hosted: &[HostedRelation],
    languages: &[ScopeLanguageSeed],
) -> DigestKey {
    let seed = ScopeKeySeed {
        languages: languages.to_vec(),
        hosted: hosted.iter().map(hosted_schema_digest).collect(),
        rules: rules.to_vec(),
        project_digest: answer_codec::digest_bytes(EncodedSlice(ADMISSION_KEY_DOMAIN)),
        ..ScopeKeySeed::default()
    };
    answer_codec::derive_scope_key(&seed)
}

/// Computes a deterministic admission cache key for one compatible group's rule pack.
#[must_use = "look up or insert the loaded Programs under the returned DigestKey"]
pub fn group_admission_key(
    specs: &[AdmittedRuleSpec],
    hosted: &[HostedRelation],
    languages: &[ScopeLanguageSeed],
) -> DigestKey {
    let rules = build_scope_rules(specs);
    group_admission_key_from_rules(&rules, hosted, languages)
}

/// Hash project authority, inventory and search inputs for scope admission.
pub(crate) struct ProjectHasher<I> {
    /// Recorder injected by the pipeline.
    instruments: I,
}
impl<I> ProjectHasher<I>
where
    I: Instruments,
{
    /// Bind the recorder at construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Hash project authority, inventory and search inputs for scope admission.
    pub(crate) fn digest_project_inputs(&self, inputs: &ProjectKeyInputs<'_>) -> ContentDigest {
        self.instruments
            .measure(KeyPoint::ProjectDigest.into(), || {
                digest_project_inputs(inputs)
            })
    }
}
