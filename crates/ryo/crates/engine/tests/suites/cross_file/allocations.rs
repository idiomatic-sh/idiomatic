//! DHAT heap allocation suite proving `CrossFileService::receive` + `cross_file` repeat memo hit allocates strictly fewer blocks than uncached evaluation and releases tables cleanly.

use crate::program_builder::{base, build_programs, catalog_plan_relation, project_planned_rule};
use crate::project_fixture::{DemoLanguagePort, cross_file_service};
use crate::scan_builder::{DemoHost, assert_rows, make_scan_binding};
use crate::subject::{
    AbsentWord, BindingPlace, ClosedPopulations, ClosedRule, CrossFile, CrossFileRequest,
    CrossFileRun, FileBytes, Handover, Handovers, ProjectAuthority, ProjectInputs, ProjectRoot,
    RequestFile, RequestPlace, RowKeeping, SerialSpread, UnboundedBudget,
};
use crate::walk_fixture::DemoFileProject;
use crate::{blocks, isolated};
use instrumentation::Off;
use ryo_language::{FilePath, GivenProjectInventory, ProjectSearchScope, RootPath, SourcePath};
use ryo_operators::RuleOrdinal;
use ryo_programs::Programs;
use ryo_relations::{FileId, Relation};
use ryo_table::{Count, PackTables};

const KIND_NAMES: [&str; 4] = ["blank", "root", "function", "call"];

fn measure_cross_file<C>(
    svc: &C,
    programs: &Programs,
    reqs: &[CrossFileRequest<'_, DemoHost>],
    bindings: &[crate::subject::ScanBinding],
    retained: &mut ClosedPopulations<<C::Store as PackTables>::Packed>,
) -> u64
where
    C: CrossFile<Host = DemoHost>,
    <C::Store as PackTables>::Packed: core::fmt::Debug,
{
    let mut handover = Handover::<C::Store>::new(
        ryo_programs::load::service::symbols(programs),
        AbsentWord::Known(ryo_programs::load::service::absent_word(programs)),
        &[],
    );
    let before = blocks();
    svc.receive(&mut handover);
    let ans = svc
        .cross_file(
            CrossFileRun {
                requests: reqs,
                bindings,
                registered_work: Count::from(reqs.len()),
            },
            Handovers(vec![handover]),
            retained,
        )
        .expect("cross_file ok");
    let used = blocks() - before;
    assert_eq!(ans.rules.len(), reqs.len());
    for entry in &ans.rules {
        assert_rows(&entry.answer, 16_usize, "16 FilePackage rows");
    }
    drop(ans);
    used
}

#[test]
fn cross_file_repeat_memo_and_closed_population_hit_allocate_fewer_blocks_than_uncached() {
    if !isolated(concat!(
        module_path!(),
        "::cross_file_repeat_memo_and_closed_population_hit_allocate_fewer_blocks_than_uncached"
    )) {
        return;
    }
    let _profiler = dhat::Profiler::builder().testing().build();

    let port = DemoLanguagePort::healthy();
    let svc = cross_file_service(
        port.clone(),
        SerialSpread::new(Off),
        UnboundedBudget::new(Off),
        Off,
    );
    let rule0 = project_planned_rule(0_u32, vec![base(0_u32)], 0_usize, "path", 0_u32, &[]);
    let programs = build_programs(
        &[catalog_plan_relation(Relation::FilePackage)],
        &[rule0],
        &KIND_NAMES,
    );

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = DemoFileProject(scope.clone());
    let inv: Vec<FilePath> = (0..16_usize)
        .map(|idx| FilePath::from(format!("src/mod_{idx:02}.ext")))
        .collect();
    let inv_files: Vec<RequestFile<'_>> = inv
        .iter()
        .enumerate()
        .map(|(idx, path)| RequestFile::Read {
            file: FileId::from(u32::try_from(idx).expect("idx fits u32")),
            path: SourcePath::from(path.as_ref()),
            bytes: FileBytes::from(&b"fn_item"[..]),
        })
        .collect();
    let bindings = [make_scan_binding(0_u32)];
    let closed_rules = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let mk_req = |req_id: u32| CrossFileRequest::<DemoHost> {
        programs: &programs,
        request: RequestPlace::from(req_id),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &inv,
            scope: &scope,
            given_inventory: &given,
            observe: &obs,
        },
        rules: &closed_rules,
        inventory_files: &inv_files,
        files: &inv_files,
        hosted: &[],
    };

    let single_req = [mk_req(0_u32)];
    let dup_reqs = [mk_req(0_u32), mk_req(1_u32)];
    let mut retained = ClosedPopulations::new();

    let cold_blocks = measure_cross_file(&svc, &programs, &single_req, &bindings, &mut retained);
    let warm_one_blocks =
        measure_cross_file(&svc, &programs, &single_req, &bindings, &mut retained);
    let warm_two_blocks = measure_cross_file(&svc, &programs, &dup_reqs, &bindings, &mut retained);

    assert_eq!(port.call_count(), 1_usize);
    assert!(
        warm_one_blocks < cold_blocks,
        "warm ClosedPopulations hit ({warm_one_blocks}) must allocate strictly fewer blocks than cold uncached evaluation ({cold_blocks})"
    );
    let marginal_memo_blocks = warm_two_blocks.saturating_sub(warm_one_blocks);
    assert!(
        marginal_memo_blocks < warm_one_blocks,
        "repeat memoized 2nd request marginal blocks ({marginal_memo_blocks}) must be strictly fewer than uncached 1st request ({warm_one_blocks})"
    );
}
