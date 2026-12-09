//! Unit tests for `prepare_request_readiness`: withheld empty, all syntax-rejected, and absent file.

use super::schema::filesystem_file_name;
use super::service::{CutPresence, prepare_request_readiness};
use super::types::ReadinessVerdict;
use crate::cross_file::concepts::joined::types::{
    FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::constants::{MSG_ABSENT_FILE, MSG_WITHHELD_SKIPPED};
use crate::cross_file::types::{PartialPlace, RequestFile};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{FilePath, SourcePath};
use ryo_operators::{PreparedProgram, RuleOrdinal, StepScope};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry,
    RuleCoverage,
};
use ryo_relations::{CatalogService, FileId, RelationName};
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::sync::RwLock;

type TestStore = Store<ColumnPoolService<Off>, Off>;

fn dummy_programs(rule: RuleOrdinal) -> ryo_programs::Programs {
    let entry = LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Needed,
                layout: LayoutUse::Unproved,
            },
            coverage: Vec::new(),
        }),
    };
    ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        vec![entry],
    )
}

fn empty_joined() -> JoinedHandovers<TestStore> {
    JoinedHandovers {
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}

#[test]
fn withheld_empty_listed_and_syntax_rejected_and_absent_file_cases() {
    let rule = RuleOrdinal::from(0_u32);
    let progs = dummy_programs(rule);
    let cov = RuleCoverage {
        emit: StepScope::CrossFile,
        frontiers: Box::new([]),
        reads: Box::from([RelationName::from(
            <&str>::from(filesystem_file_name()).to_owned(),
        )]),
        negative_file: Box::new([]),
        negative_project: Box::new([]),
    };
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let mut joined = empty_joined();

    // 1. Empty listed files over nonempty inventory with frontier -> Withheld, empty skipped, 2 partials.
    let v1 = prepare_request_readiness(
        &CatalogService,
        &progs,
        rule,
        &cov,
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(0_u32),
        &[],
        &inv,
        CutPresence::Split,
        None,
        &joined,
    )
    .expect("ok");
    match v1 {
        ReadinessVerdict::Withheld { partial, skipped } => {
            assert_eq!(skipped.len(), 0_usize);
            assert_eq!(partial.len(), 2_usize);
            assert_eq!(partial[0].read.cause.as_ref(), MSG_WITHHELD_SKIPPED);
        }
        ReadinessVerdict::Ready { .. } => panic!("expected Withheld"),
    }

    // 2. All listed files syntax-rejected -> Withheld with sorted skipped + diagnostics.
    joined.insert_frontier(
        FrontierSlotKey {
            file: FileId::from(0_u32),
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        },
        OwnedCutFrontier::SyntaxRejected,
    );
    let files = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
    }];
    let v2 = prepare_request_readiness(
        &CatalogService,
        &progs,
        rule,
        &cov,
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(0_u32),
        &files,
        &inv,
        CutPresence::Split,
        None,
        &joined,
    )
    .expect("ok");
    match v2 {
        ReadinessVerdict::Withheld { partial, skipped } => {
            assert_eq!(skipped, vec![FilePath::from("a.txt".to_owned())]);
            assert_eq!(partial.len(), 1_usize);
            assert_eq!(partial[0].read.cause.as_ref(), MSG_WITHHELD_SKIPPED);
        }
        ReadinessVerdict::Ready { .. } => panic!("expected Withheld"),
    }

    // 3. Uncut rule reading filesystem.file adds absent-file partial once.
    let v3 = prepare_request_readiness(
        &CatalogService,
        &progs,
        rule,
        &cov,
        BindingPlace(Count::from(0_usize)),
        RequestPlace::from(0_u32),
        &files,
        &inv,
        CutPresence::Uncut,
        None,
        &joined,
    )
    .expect("ok");
    match v3 {
        ReadinessVerdict::Ready { partial, .. } => {
            assert_eq!(partial.len(), 1_usize);
            assert_eq!(
                partial[0].at,
                PartialPlace::File(FilePath::from("a.txt".to_owned()))
            );
            assert_eq!(partial[0].read.cause.as_ref(), MSG_ABSENT_FILE);
        }
        ReadinessVerdict::Withheld { .. } => panic!("expected Ready"),
    }
}
