//! Test factories for `pack_cache` domain codec and key-derivation proofs.
use super::catalog as support_catalog;
use crate::domain::pack_cache::concepts::call_args_codec::factory as call_args_codec_factory;
use crate::domain::pack_cache::concepts::call_codec::factory as call_codec_factory;
use crate::domain::pack_cache::concepts::frame_codec::factory as frame_codec_factory;
use crate::domain::pack_cache::concepts::frame_codec::interface::FrameCodecServicePort;
use crate::domain::pack_cache::concepts::operator_codec::factory as operator_codec_factory;
use crate::domain::pack_cache::concepts::pack_relations::interface::PackRelationsServicePort;
use crate::domain::pack_cache::concepts::pack_wire::factory as pack_wire_factory;
use crate::domain::pack_cache::concepts::prefix_codec::factory as prefix_codec_factory;
use crate::domain::pack_cache::concepts::prefix_pattern_codec::factory as prefix_pattern_codec_factory;
use crate::domain::pack_cache::concepts::prepared_codec::factory as prepared_codec_factory;
use crate::domain::pack_cache::concepts::program_codec::factory as program_codec_factory;
use crate::domain::pack_cache::concepts::program_codec::interface::ProgramCodecServicePort;
use crate::domain::pack_cache::concepts::step_codec::factory as step_codec_factory;
use crate::domain::pack_cache::types::{PackVersion, VersionLabel};
use instrumentation::{Instruments, Off};
use ryo_programs::load::types::{LoadedRules, ProgramParts, Programs};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{
    CatalogField, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent,
    Relation, RelationLookup, RowScope, SourceLookup, TreeCoverage, TreeReading,
};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::description::interface::DescriptionServicePort;
use ryo_relations::description::types::HostKind;
use ryo_relations::form::interface::FormServicePort;
use ryo_relations::row_writer::interface::RowWriterServicePort;
use ryo_relations::terms::interface::TermsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::types::{CellKind, Count};
use std::sync::Arc;

/// Published v1 format, pinned independently of the chosen encoder.
pub(crate) const V1: PackVersion = PackVersion {
    frame: VersionLabel(*b"RYPK\x01"),
    payload: VersionLabel(*b"PROG1"),
};

/// Builds a fresh symbol interner bound to `kit`.
pub(crate) fn dictionaries<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    support_catalog::dictionaries(kit)
}

/// Builds a fresh relation catalog service bound to `kit`.
pub(crate) fn catalog<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
    support_catalog::catalog(kit)
}

/// Cloneable `Arc`-backed [`CatalogServicePort`] wrapper for test codecs needing `Clone`.
pub(crate) struct SharedCatalog<C>(Arc<C>);

impl<C> Clone for SharedCatalog<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<C: CatalogServicePort + Send + Sync> CatalogServicePort for SharedCatalog<C> {
    fn cells(&self) -> impl CellsServicePort + Clone + Send + Sync + use<C> {
        self.0.cells()
    }
    fn row_writer(&self) -> impl RowWriterServicePort + Clone + Send + Sync + use<C> {
        self.0.row_writer()
    }
    fn form(&self) -> impl FormServicePort + Clone + Send + Sync + use<C> {
        self.0.form()
    }
    fn all(&self) -> &'static [Relation] {
        self.0.all()
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        self.0.name(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        self.0.relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        self.0.relation_of(column)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        self.0.columns(relation)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        self.0.column_named(relation, text)
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        self.0.column_name(column)
    }
    fn kinds(&self, relation: Relation) -> &'static [CellKind] {
        self.0.kinds(relation)
    }
    fn kind(&self, column: Column) -> CellKind {
        self.0.kind(column)
    }
    fn number_of(&self, relation: Relation) -> Count {
        self.0.number_of(relation)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        self.0.scope_of(relation)
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        self.0.fact_form(relation)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        self.0.key_columns(relation)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        self.0.is_key(column)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        self.0.effective_extent(extent, expansions)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        self.0.covers_own_tree_for(relation, expansions)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        self.0.tree_reading(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        self.0.host_cell_kind(kind)
    }
    fn resolve(&self, name: NameRef<'_>) -> SourceLookup {
        self.0.resolve(name)
    }
    fn declared_fields(&self, relation: Relation) -> &'static [Column] {
        self.0.declared_fields(relation)
    }
    fn field(&self, column: Column) -> CatalogField {
        self.0.field(column)
    }
    fn description(&self) -> impl DescriptionServicePort + Send + Sync + use<C> {
        self.0.description()
    }
    fn terms(&self) -> impl TermsServicePort + Send + Sync + use<C> {
        self.0.terms()
    }
}

/// Builds a cloneable [`SharedCatalog`] bound to `kit`.
pub(crate) fn shared_catalog<I>(kit: I) -> SharedCatalog<impl CatalogServicePort + Send + Sync>
where
    I: Instruments,
{
    SharedCatalog(Arc::new(catalog(kit)))
}

/// Builds a fresh cloneable [`ProgramSnapshotServicePort`] bound to `kit`.
pub(crate) fn snapshots_for<I>(
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    I: Instruments,
{
    super::snapshots::program_snapshots(kit)
}

/// Builds an empty [`LoadedRules`] backed by a valid frozen dictionary and reserved absent word.
#[must_use = "use the constructed empty LoadedRules in pack_cache tests"]
pub(crate) fn empty_loaded_rules() -> LoadedRules {
    let dictionary_service = dictionaries(Off);
    let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
    let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&b""[..]));
    let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&b""[..]));
    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: Programs::from(ProgramParts {
            symbols: frozen,
            absent,
            catalogs: Vec::new(),
            rules: Vec::new(),
        }),
        refused: Vec::new(),
    }
}

/// Compose the full binary [`ProgramCodecServicePort`] stack for `catalog`, `snapshots`, and `kit`.
pub(crate) fn program_codec<C, X, I>(
    cat: C,
    snapshots: X,
    kit: I,
) -> impl ProgramCodecServicePort<Instruments = I> + Clone
where
    C: PackRelationsServicePort + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    let wire = pack_wire_factory::new(kit.clone());
    let operators = operator_codec_factory::new(wire.clone(), cat, kit.clone());
    let arguments = call_args_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let calls = call_codec_factory::new(wire.clone(), operators.clone(), arguments, kit.clone());
    let steps = step_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let patterns = prefix_pattern_codec_factory::new(wire.clone(), operators.clone(), kit.clone());
    let prefixes =
        prefix_codec_factory::new(wire.clone(), operators.clone(), patterns, kit.clone());
    let plans = prepared_codec_factory::new(
        wire.clone(),
        operators.clone(),
        calls.clone(),
        steps,
        prefixes,
        kit.clone(),
    );
    program_codec_factory::new(wire, operators, calls, plans, snapshots, kit)
}

/// Compose the full [`FrameCodecServicePort`] stack for `cat`, `snapshots`, and `kit`.
pub(crate) fn frame_codec<C, X, I>(
    cat: C,
    snapshots: X,
    kit: I,
) -> impl FrameCodecServicePort<Instruments = I>
where
    C: PackRelationsServicePort + Clone,
    X: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone,
    I: Instruments,
{
    let payload = program_codec(cat, snapshots.clone(), kit.clone());
    frame_codec_factory::new(
        payload,
        move |snapshot| snapshots.restore_programs(snapshot),
        kit,
    )
}
