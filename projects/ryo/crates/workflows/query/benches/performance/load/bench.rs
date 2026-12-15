//! `query`'s `load` provider variant benchmark comparing `programs` and `programs_with_blake3_cache`.

use crate::outbound::corpus::memory::InnerOff;
use ryo_operators::RuleOrdinal;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_plan::lower::types::{RuleId, RuleRole, WrittenText};
use ryo_programs::{LoadRequest, LoadedRules, load::interface::LoadServicePort};
use ryo_query::outbound::load::factory::{programs, programs_with_blake3_cache};
use ryo_query::outbound::load::interface::LoadOutboundPort as _;
use ryo_query::outbound::load::types::{
    LoadGroup, LoadGroups, LoadPack, LoadRule, PackBuild, PackBuildIdentity, PackCacheDirectory,
    PackCacheLocation, PackCachePolicy,
};
use ryo_ryoql::RuleText;
use ryo_ryoql::ryo_ql_syntax::service::query_module_catalog_try_new;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};

/// Every load adapter variant built by `load::factory`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Uncached `programs` adapter.
    Programs,
    /// On-disk `.ryopack` cached `programs_with_blake3_cache` adapter.
    ProgramsWithCache,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 2] = [Self::Programs, Self::ProgramsWithCache];
}

/// Minimal in-memory `ryo_programs::load::interface::LoadServicePort` double returning an empty refusal-free `Programs`.
struct EmptyLoader;

impl LoadServicePort for EmptyLoader {
    fn load(&self, _request: LoadRequest<'_>) -> LoadedRules {
        LoadedRules {
            programs: ryo_programs::programs(
                FrozenDictionary::default(),
                TextId::from(0_u32),
                Vec::new(),
                Vec::new(),
            ),
            refused: Vec::new(),
        }
    }
}

/// Measures `LoadOutboundPort::load` across `programs` and `programs_with_blake3_cache` variants.
#[divan::bench(args = Variant::ALL)]
fn load_group(bencher: divan::Bencher<'_, '_>, variant: Variant) {
    let catalog = query_module_catalog_try_new(Vec::new()).expect("empty catalog");
    let rule_id = RuleId::try_from(WrittenText::from(String::from("bench-rule"))).expect("id");
    let rule_text = RuleText::Missing;
    let rules = [LoadRule {
        rule: &rule_id,
        role: RuleRole::Emits,
        text: &rule_text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let groups = [LoadGroup {
        packs: &packs,
        hosted: &[],
        languages: &[],
    }];

    match variant {
        Variant::Programs => {
            let adapter = programs(EmptyLoader, InnerOff);
            bencher.bench_local(|| adapter.load(LoadGroups { groups: &groups }).len());
        }
        Variant::ProgramsWithCache => {
            let dir = tempfile::tempdir().expect("temp pack cache dir");
            let adapter = programs_with_blake3_cache(
                EmptyLoader,
                ryo_relations::CatalogService,
                ryo_programs::ProgramSnapshotService::new(
                    ryo_operators::factory::new(InnerOff, {
                        use ryo_table::table::interface::TableServicePort as _;
                        use ryo_tree::trees::interface::TreesServicePort as _;
                        let tables = ryo_table::factory::new(
                            instrumentation::Off,
                            ryo_table::row_lookup::types::IndexSpare::default(),
                        );
                        ryo_tree::factory::new(instrumentation::Off, tables.row_lookup())
                            .lookup()
                            .clone()
                    })
                    .snapshots(),
                    ryo_symbols::factory::new(InnerOff),
                    InnerOff,
                ),
                PackCachePolicy::Enabled(PackCacheLocation {
                    directory: PackCacheDirectory::from(dir.path().to_path_buf()),
                    build: PackBuild::Explicit(PackBuildIdentity::from("bench-load-pack")),
                }),
                InnerOff,
            );
            let _warm = adapter.load(LoadGroups { groups: &groups });
            bencher.bench_local(|| adapter.load(LoadGroups { groups: &groups }).len());
        }
    }
}
