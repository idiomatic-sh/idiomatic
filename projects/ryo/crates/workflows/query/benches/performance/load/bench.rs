//! `query`'s `load` provider variant benchmark comparing `programs` and `programs_with_blake3_cache`.
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_operators::RuleOrdinal;
use ryo_plan::lower::types::{RuleId, RuleRole, WrittenText};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::SnapshotParts;
use ryo_programs::{LoadRequest, LoadedRules};
use ryo_query::outbound::load::factory as load_factory;
use ryo_query::outbound::load::interface::LoadOutboundPort as _;
use ryo_query::outbound::load::types::{
    LoadGroup, LoadGroups, LoadPack, LoadRule, PackBuild, PackBuildIdentity, PackCacheDirectory,
    PackCacheLocation, PackCachePolicy,
};
use ryo_relations::CatalogService;
use ryo_ryoql::RuleText;
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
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
fn load_group(bencher: Bencher<'_, '_>, variant: Variant) {
    let catalog = ryo_ql_syntax::query_module_catalog_try_new(Vec::new()).expect("empty catalog");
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
            let adapter = load_factory::programs(EmptyLoader, InnerOff);
            bencher.bench_local(|| adapter.load(LoadGroups { groups: &groups }).len());
        }
        Variant::ProgramsWithCache => {
            let dir = tempfile::tempdir().expect("temp pack cache dir");
            let adapter = load_factory::programs_with_blake3_cache(
                EmptyLoader,
                CatalogService,
                ryo_programs::factory::new(SnapshotParts {
                    plan_codec: crate::fixtures::plan_snapshots(InnerOff),
                    dictionaries: ryo_symbols::factory::new(InnerOff),
                    instruments: InnerOff,
                })
                .snapshots(),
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
