//! Closed project population key construction, caching, and provider collection.

use super::schema::{
    ReceiptCheck, RelationWriter, drain_into_writers, observe_sorted_entries, open_relation_writer,
    pack_whole_table, receipt_matches, release_writers, repository_kind,
};
use super::types::{DigestState, ObservationFreshness, ProjectRowCollector};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::missing::interface::MissingContribution;
use crate::cross_file::concepts::population::types::{
    ClosedPopulationKey, ClosedPopulations, CollectedPopulation, OwnedAuthority,
};
use crate::cross_file::constants::{
    CROSS_FILE_POPULATION_ENTRIES, CROSS_FILE_POPULATION_FILES, CROSS_FILE_POPULATION_NUMBERS,
    CROSS_FILE_POPULATION_OBSERVE, CROSS_FILE_POPULATION_PROVIDER, MSG_RECEIPT_DIFFERS, ROWS_OUT,
};
use crate::cross_file::types::{ProjectInputs, ProjectRoot, RequestFile};
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashMap;
use ryo_language::{
    EntryObservation, FileNote, FilePath, FileProject, LanguagePort, ManifestFile, ObservedEntries,
    ProjectToRead, Refused, Symbols,
};
use ryo_relations::{Catalog, Relation};
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, TableWrite as _, Tables};
use std::collections::BTreeMap;

/// Verifies whether a cached population's recorded entry observations still match live state.
fn check_observation_freshness(
    observe: &dyn FileProject,
    observed: &[EntryObservation],
) -> ObservationFreshness {
    if observed.is_empty() {
        return ObservationFreshness::Fresh;
    }
    let paths: Vec<FilePath> = observed.iter().map(|item| item.path.clone()).collect();
    if observe.entries(&paths).as_slice() == observed {
        ObservationFreshness::Fresh
    } else {
        ObservationFreshness::Stale
    }
}

/// Builds the full cache key for closed project collection including root check and input digest.
#[must_use = "Pass ClosedPopulationKey to ClosedPopulations::find or ensure_closed_population."]
pub(crate) fn closed_population_key<S>(
    inputs: &ProjectInputs<'_>,
    inventory_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    wanted: &[Relation],
) -> ClosedPopulationKey
where
    S: Tables,
{
    let mut sorted_wanted = wanted.to_vec();
    sorted_wanted.sort_unstable();
    sorted_wanted.dedup();
    ClosedPopulationKey {
        root: inputs.root.clone(),
        authority: OwnedAuthority::from(inputs.authority),
        root_check: inputs.root_check.clone(),
        scope: inputs.scope.clone(),
        given_inventory: inputs.given_inventory.clone(),
        inventory: inputs.inventory.to_vec(),
        wanted: sorted_wanted,
        inputs_digest: DigestState::digest_inventory(inputs, inventory_files, joined),
    }
}

/// Collects a closed project population on a cache miss or stale hit and inserts only `Ok` results
/// into `retained` (refusals are never cached).
///
/// # Errors
///
/// Returns [`FileRefusal`] when closed collection fails; nothing is inserted into `retained`.
#[expect(
    clippy::too_many_arguments,
    reason = "Closed collection requires language, store, catalog, missing port, inputs, inventory files, handovers, wanted, retained, and instruments."
)]
pub(crate) fn ensure_closed_population<L, S, Cat, M, I>(
    language: &L,
    store: &mut S,
    catalog: &Cat,
    missing_port: &M,
    inputs: &ProjectInputs<'_>,
    inventory_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    wanted: &[Relation],
    retained: &mut ClosedPopulations<S::Packed>,
    instruments: &I,
) -> Result<ClosedPopulationKey, FileRefusal>
where
    L: LanguagePort,
    S: Tables,
    Cat: Catalog,
    M: MissingContribution,
    I: Instruments,
{
    let key = closed_population_key(inputs, inventory_files, joined, wanted);
    if let Some(cached) = retained.find(&key) {
        if check_observation_freshness(inputs.observe, &cached.observed)
            == ObservationFreshness::Fresh
        {
            return Ok(key);
        }
        retained.remove(&key);
    }
    let collected = collect_closed_once(
        language,
        store,
        catalog,
        missing_port,
        inputs,
        inventory_files,
        joined,
        &key.wanted,
        instruments,
    )?;
    retained.insert(key.clone(), collected);
    Ok(key)
}

/// Per-file notes, manifests, and missing-file refusals assembled for a closed project read.
struct InventoryInputs {
    /// Notes in inventory order.
    notes: Vec<FileNote>,
    /// Collected manifest texts.
    manifests: Vec<ManifestFile>,
    /// Refused files from unread or absent inventory slots.
    extra_refused: Vec<Refused>,
}

/// Collects per-file notes, manifests, and missing-file refusals for a closed project read.
fn collect_inventory_inputs<S, M, I>(
    missing_port: &M,
    inputs: &ProjectInputs<'_>,
    inventory_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    instruments: &I,
) -> InventoryInputs
where
    S: Tables,
    M: MissingContribution,
    I: Instruments,
{
    let files_start = instruments.enter(CROSS_FILE_POPULATION_FILES);
    let mut notes = Vec::with_capacity(inputs.inventory.len());
    let mut manifests = Vec::new();
    let mut extra_refused = Vec::new();
    for (idx, inv_path) in inputs.inventory.iter().enumerate() {
        match inventory_files.get(idx) {
            Some(RequestFile::Read { file, .. }) => {
                if let Some(entry) = joined.notes.get(file) {
                    notes.push(FileNote::Written {
                        language: entry.language,
                        notes: entry.bytes.clone(),
                    });
                } else {
                    notes.push(FileNote::Unwritten);
                }
                if let Some(text) = joined.manifests.get(file) {
                    manifests.push(ManifestFile {
                        path: inv_path.clone(),
                        text: text.clone(),
                    });
                }
            }
            Some(RequestFile::Unread { refused, .. }) => {
                notes.push(FileNote::Unwritten);
                extra_refused.push(refused.clone());
            }
            Some(RequestFile::Absent { .. }) | None => {
                notes.push(FileNote::Unwritten);
                let reason = missing_port.missing_contribution(inputs.root, inv_path);
                extra_refused.push(Refused {
                    path: inv_path.clone(),
                    reason,
                });
            }
        }
    }
    instruments.leave(
        files_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(inputs.inventory.len()).unwrap_or(u64::MAX)),
        }],
    );
    InventoryInputs {
        notes,
        manifests,
        extra_refused,
    }
}

/// Executes one closed project collection pass over the full inventory.
#[expect(
    clippy::too_many_arguments,
    reason = "Closed collection bridges language, store, catalog, missing port, inputs, inventory files, handovers, wanted, and instruments."
)]
fn collect_closed_once<L, S, Cat, M, I>(
    language: &L,
    store: &mut S,
    catalog: &Cat,
    missing_port: &M,
    inputs: &ProjectInputs<'_>,
    inventory_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    wanted: &[Relation],
    instruments: &I,
) -> Result<CollectedPopulation<S::Packed>, FileRefusal>
where
    L: LanguagePort,
    S: Tables,
    Cat: Catalog,
    M: MissingContribution,
    I: Instruments,
{
    if let ProjectRoot::Refused(msg) = &inputs.root_check {
        return Err(FileRefusal::Project(ProjectRefusal::from(
            msg.as_ref().to_owned(),
        )));
    }

    let inv_inputs =
        collect_inventory_inputs(missing_port, inputs, inventory_files, joined, instruments);

    let entries_start = instruments.enter(CROSS_FILE_POPULATION_ENTRIES);
    let probe = ProjectToRead {
        root: inputs.root,
        repository: repository_kind(inputs),
        search_scope: inputs.scope,
        given_inventory: inputs.given_inventory,
        observed_entries: &ObservedEntries::default(),
        manifests: &inv_inputs.manifests,
        files: inputs.inventory,
        notes: &inv_inputs.notes,
        wanted,
    };
    let mut entries = language.project_entries(&probe);
    instruments.leave(
        entries_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX)),
        }],
    );

    let observe_start = instruments.enter(CROSS_FILE_POPULATION_OBSERVE);
    let observed = observe_sorted_entries(inputs.observe, &mut entries);
    instruments.leave(observe_start, &[]);

    let numbers_start = instruments.enter(CROSS_FILE_POPULATION_NUMBERS);
    let mut writers: FxHashMap<Relation, RelationWriter<S::Writer>> = FxHashMap::default();
    for &rel in wanted {
        let _prev = writers.insert(rel, open_relation_writer(store, catalog, rel));
    }
    instruments.leave(
        numbers_start,
        &[MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(inputs.inventory.len()).unwrap_or(u64::MAX)),
        }],
    );

    let provider_start = instruments.enter(CROSS_FILE_POPULATION_PROVIDER);
    let read_req = ProjectToRead {
        observed_entries: &observed,
        ..probe
    };
    let mut symbols = Symbols::default();
    let mut collector = ProjectRowCollector::default();
    let answer = language.project(&read_req, &mut symbols, &mut collector);
    instruments.leave(provider_start, &[]);
    let answer = match answer {
        Ok(answer) => answer,
        Err(err) => {
            release_writers(store, &mut writers, wanted);
            return Err(FileRefusal::Project(ProjectRefusal::from(err.to_string())));
        }
    };

    if receipt_matches(&observed, &answer.observed_entries) == ReceiptCheck::Mismatched {
        release_writers(store, &mut writers, wanted);
        return Err(FileRefusal::Project(ProjectRefusal::from(
            MSG_RECEIPT_DIFFERS.to_owned(),
        )));
    }

    let mut all_paths = inputs.inventory.to_vec();
    all_paths.extend(answer.unlisted);

    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut partials = Vec::new();
    if let Err(err) = drain_into_writers::<S, Cat>(
        catalog,
        collector,
        &symbols,
        &all_paths,
        &mut words,
        &mut writers,
        &mut partials,
    ) {
        release_writers(store, &mut writers, wanted);
        return Err(err);
    }

    let packed_tables = pack_collected_writers(store, &mut writers, wanted)?;

    let mut refused: Vec<Refused> = answer
        .refused
        .into_iter()
        .map(|item| Refused {
            path: item.path,
            reason: item.reason,
        })
        .collect();
    refused.extend(inv_inputs.extra_refused);

    Ok(CollectedPopulation {
        tables: packed_tables,
        words: ryo_symbols::intern::service::freeze(words),
        paths: all_paths,
        partials,
        refused,
        consulted: answer.consulted,
        observed: observed.as_slice().to_vec(),
    })
}

/// Finishes and packs all collected relation writers, releasing every remaining writer on error.
fn pack_collected_writers<S>(
    store: &mut S,
    writers: &mut FxHashMap<Relation, RelationWriter<S::Writer>>,
    wanted: &[Relation],
) -> Result<BTreeMap<Relation, S::Packed>, FileRefusal>
where
    S: Tables,
{
    let mut packed_tables = BTreeMap::new();
    for &rel in wanted {
        if let Some(entry) = writers.remove(&rel) {
            let table = entry.writer.finish();
            let packed = match pack_whole_table(store, &table, Count::from(entry.kinds.len())) {
                Ok(packed) => packed,
                Err(err) => {
                    store.release(table);
                    release_writers(store, writers, wanted);
                    return Err(FileRefusal::Table(err));
                }
            };
            store.release(table);
            let _prev = packed_tables.insert(rel, packed);
        }
    }
    Ok(packed_tables)
}
