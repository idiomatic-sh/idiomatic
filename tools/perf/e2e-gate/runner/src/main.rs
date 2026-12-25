#[cfg(feature = "jemalloc")]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

mod floor;
mod gate;
mod torture;

use cpu_time::ProcessTime;
use exclusive::ExclusiveProfiler;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName, outcome_literal,
    point_literal,
};
use ruff_python_ast::PythonVersion;
use ryo::query::report::{
    ReportDelivery, ReportEntryServicePort, RoundTally, SessionReportBytes, TallyDelivery,
};
use ryo::query::{
    CacheAdapter, CaseSource, Cell, ClosedInventory, ColumnName, Corpus, CorpusListing,
    ExecutablePermission, FilePath, FlagState, GivenProjectInventory, Glob, GlobSchema, HostCell,
    HostColumnName, HostKind, HostRelation, HostRelationName, HostRow, HostText, HostedColumn,
    LanguageName, LanguageRegistrations, Linter, LinterCache, NamedQuery, ObservationBinding,
    ObservationName, ParameterCell, ParameterName, ParameterNumber, ParameterNumbers,
    ParameterTable, ParameterText, ParameterValue, PathList, ProducerSelection,
    ProjectAuthorityInputs, ProjectSearchScope, ProviderWiring, QueryApplicability,
    QueryBundleSchema, QueryCatalogSchema, QueryModuleCatalog, QueryModuleSchema,
    QueryModuleSource, QueryReport, QueryRequest, QueryView, ReportAdapter, RepositorySource,
    RuleId, RyoQlQuery, Slot, SourceLanguage, SourceText, WorkerFactories, WorkerNames, WorkerPool,
    Workers,
};
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::{
    builders, decoded, diagnostics, element_reads, expansion_marks, files, flow, keys, names,
    project_context, shapes, source_trees, symbol_table, targets,
};
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectDependencies, ProjectEntries,
    SourcePath,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::{
    Coverage, FileRelation, FillDemand, LanguageConnection, ProjectUse, Recognition, RenderSupport,
    VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::{
    BaseRoles, ExpansionRoles, FlowRoles, ReaderRoles, TargetRoles, TextRoles,
};
use ryo_language::{
    Count, Expansions, FileId, InternServicePort, KindBits, NameText, Relation, TermsServicePort,
    TextCarriage, TokenDemand, TreesServicePort, UnknownName,
};
use ryo_python::settings::{PythonTargetVersion, Settings};
use ryo_query::inbound::use_cases::query::types::SessionReportSelection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone, Default)]
struct PackHitInstruments {
    profiler: Option<ExclusiveProfiler>,
    hits: Arc<AtomicUsize>,
    misses: Arc<AtomicUsize>,
}

impl PackHitInstruments {
    fn counts(&self) -> (usize, usize) {
        (
            self.hits.load(Ordering::Relaxed),
            self.misses.load(Ordering::Relaxed),
        )
    }
}

impl Instruments for PackHitInstruments {
    type Start = Option<exclusive::Start>;

    fn enter(&self, point: PointName) -> Self::Start {
        self.profiler.as_ref().map(|profiler| profiler.enter(point))
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let (Some(profiler), Some(token)) = (&self.profiler, start) {
            profiler.leave(token, counts);
        }
    }

    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        match &self.profiler {
            Some(profiler) => profiler.measure_with_counts(point, counts, operation),
            None => operation(),
        }
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure_leaf_with_counts(point, &[], operation)
    }

    fn measure_leaf_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        match &self.profiler {
            Some(profiler) => profiler.measure_leaf_with_counts(point, counts, operation),
            None => operation(),
        }
    }

    #[inline]
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        if point == const { point_literal(b"load.group") } {
            if outcome == const { outcome_literal(b"hit") } {
                self.hits.fetch_add(1, Ordering::Relaxed);
            } else if outcome == const { outcome_literal(b"miss") } {
                self.misses.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

#[derive(Clone, Default)]
struct TallyCollector {
    rounds: Arc<Mutex<Vec<RoundTally>>>,
}

impl ReportEntryServicePort for TallyCollector {
    fn report(&self, tally: &RoundTally) -> ReportDelivery {
        if let Ok(mut guard) = self.rounds.lock() {
            guard.push(tally.clone());
        }
        ReportDelivery::Forwarded
    }

    fn render_lines(&self) -> SessionReportBytes {
        SessionReportBytes::default()
    }

    fn session_report_selection(&self) -> SessionReportSelection {
        SessionReportSelection::Off
    }

    fn tally_delivery(&self) -> TallyDelivery {
        TallyDelivery::Deliver
    }
}

#[derive(Deserialize, Default)]
struct PackManifest {
    #[serde(rename = "query-modules", default)]
    query_modules: BTreeMap<String, PathBuf>,
    #[serde(rename = "rule-observations", default)]
    rule_observations: BTreeMap<String, Vec<ObsJson>>,
}

#[derive(Deserialize)]
struct BenchRequestJson {
    #[serde(default)]
    selected_rules: Vec<String>,
    #[serde(default)]
    rule_applicability: BTreeMap<String, String>,
    #[serde(default)]
    rule_observations: BTreeMap<String, Vec<ObsJson>>,
    #[serde(default)]
    rule_context: Option<RuleContextJson>,
    #[serde(default)]
    project_search_roots: Option<Vec<String>>,
    #[serde(default)]
    parser_configuration: Option<String>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    query_modules: Option<BTreeMap<String, PathBuf>>,
}

#[derive(Deserialize)]
struct RuleContextJson {
    configuration: RuleConfigJson,
    tables: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RuleConfigJson {
    #[serde(default)]
    disabled_rules: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    external_prefixes: Vec<String>,
}

#[derive(Clone, Deserialize)]
struct ObsJson {
    name: String,
    columns: Vec<ObsColJson>,
    producers: Vec<ObsProducerJson>,
}

#[derive(Clone, Deserialize)]
struct ObsColJson {
    name: String,
    #[serde(rename = "kind")]
    _kind: String,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum ObsProducerJson {
    Output {
        rule: String,
        output: String,
    },
    NoQuery {
        #[serde(rename = "rule")]
        _rule: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum SerializedParam {
    Flag(bool),
    Number(i64),
    Text(String),
    Numbers(Vec<i64>),
    Texts(Vec<String>),
    TextSets(Vec<Vec<String>>),
    Tables(Vec<Vec<(String, String)>>),
}

#[derive(Deserialize)]
struct ExportedRule {
    id: String,
    category: String,
    query: String,
    parameters: BTreeMap<String, SerializedParam>,
    include: Vec<String>,
    exclude: Vec<String>,
}

#[derive(Deserialize)]
struct ExportedPlacedRow {
    path: String,
    entry: String,
    package: String,
    template: String,
    version: String,
    spec: String,
}

#[derive(Deserialize)]
struct ExportedBesideFile {
    path: String,
    text: String,
}

#[derive(Deserialize)]
struct ExportedPack {
    corpus_files: Vec<String>,
    placed: Vec<ExportedPlacedRow>,
    beside: Vec<ExportedBesideFile>,
    rules: Vec<ExportedRule>,
}

#[derive(Serialize, Ord, PartialOrd, Eq, PartialEq)]
struct CanonicalFinding {
    rule: String,
    file: String,
    start: u32,
    end: u32,
}

#[derive(Serialize, Default)]
struct PassSummary {
    #[serde(flatten)]
    stages: BTreeMap<&'static str, f64>,
    pass_name: String,
    effective_workers: usize,
    rules_loaded: usize,
    files_listed: usize,
    wall_ms: f64,
    cpu_ms: f64,
    rows_emitted: usize,
    canonical_findings: usize,
    canonical_dedup_findings: usize,
    sha256_unsorted: String,
    sha256_all: String,
    sha256_dedup: String,
    unknowns: usize,
    unread: usize,
    skipped: usize,
    refused_error: Option<String>,
    tally_reads: usize,
    tally_files: usize,
    tally_evaluated: usize,
    tally_productive: usize,
    tally_skipped: usize,
    tally_refused_files: usize,
    tally_refused: usize,
    tally_step_runs: usize,
    tally_nodes_made: usize,
    tally_literal_positions: usize,
    tally_certified: usize,
    tally_bound_proofs: usize,
    tally_requirement_programs: usize,
    tally_bulk_screen_files: usize,
    unknown_samples: Vec<String>,
    unread_samples: Vec<String>,
    skipped_by_reason: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edited_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    incremental_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ryopack_hits: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ryopack_misses: Option<usize>,
    proc_wall_s: f64,
    proc_cpu_s: f64,
    peak_rss_mb: f64,
}

#[derive(Serialize)]
struct Workload<'a> {
    files: Vec<&'a str>,
    rules: Vec<String>,
}

impl<'a> Workload<'a> {
    fn from_request(request: &'a QueryRequest) -> Result<Self, String> {
        let Corpus::Disk(CorpusListing::Listed(paths)) = &request.corpus else {
            return Err("workload inventory requires an explicit disk listing".into());
        };
        Ok(Self {
            files: paths.0.iter().map(AsRef::as_ref).collect(),
            rules: request.rules.keys().map(ToString::to_string).collect(),
        })
    }
}

struct Cli {
    profile_stages: bool,
    profile_ryoql: bool,
    profile_self_time: Option<PathBuf>,
    print_workload: bool,
    mode: String,
    repo_root: PathBuf,
    subdir: Option<PathBuf>,
    files_list: Option<PathBuf>,
    request_json: Option<PathBuf>,
    python_pack: Option<PathBuf>,
    rust_pack: Option<PathBuf>,
    typescript_pack: Option<PathBuf>,
    tastemaker_pack: Option<PathBuf>,
    subset: String,
    workers: usize,
    cache_dir: Option<PathBuf>,
    warm_second_pass: bool,
    incremental_edit_one_file: bool,
    incremental_file: Option<String>,
    incremental_scope: String,
    include_ruf100: bool,
    exclude_rules: BTreeSet<String>,
    source_language: String,
    py_target: String,
    dump_unsorted_jsonl: Option<PathBuf>,
    dump_jsonl: Option<PathBuf>,
    dump_dedup_jsonl: Option<PathBuf>,
}

const DEFAULT_PY_TARGET: &str = "3.10";

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut profile_stages = false;
    let mut profile_ryoql = false;
    let mut profile_self_time = None;
    let mut print_workload = false;
    let mut mode = String::new();
    let mut repo_root = PathBuf::new();
    let mut subdir = None;
    let mut files_list = None;
    let mut request_json = None;
    let mut python_pack = None;
    let mut rust_pack = None;
    let mut typescript_pack = None;
    let mut tastemaker_pack = None;
    let mut subset = String::from("placed");
    let mut workers = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let mut cache_dir = None;
    let mut warm_second_pass = false;
    let mut incremental_edit_one_file = false;
    let mut incremental_file = None;
    let mut incremental_scope = String::from("file");
    let mut incremental_scope_set = false;
    let mut include_ruf100 = false;
    let mut exclude_rules = BTreeSet::new();
    let mut source_language = String::from("recognized");
    let mut py_target = String::from(DEFAULT_PY_TARGET);
    let mut dump_unsorted_jsonl = None;
    let mut dump_jsonl = None;
    let mut dump_dedup_jsonl = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = |idx: &mut usize| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--profile-stages" => profile_stages = true,
            "--profile-ryoql" => profile_ryoql = true,
            "--profile-self-time" => profile_self_time = Some(PathBuf::from(next(&mut i)?)),
            "--print-workload" => print_workload = true,
            "--mode" => mode = next(&mut i)?,
            "--repo-root" => repo_root = PathBuf::from(next(&mut i)?),
            "--subdir" => subdir = Some(PathBuf::from(next(&mut i)?)),
            "--files-list" => files_list = Some(PathBuf::from(next(&mut i)?)),
            "--request-json" => request_json = Some(PathBuf::from(next(&mut i)?)),
            "--python-pack" => python_pack = Some(PathBuf::from(next(&mut i)?)),
            "--rust-pack" => rust_pack = Some(PathBuf::from(next(&mut i)?)),
            "--typescript-pack" => typescript_pack = Some(PathBuf::from(next(&mut i)?)),
            "--tastemaker-pack" => tastemaker_pack = Some(PathBuf::from(next(&mut i)?)),
            "--subset" => subset = next(&mut i)?,
            "--workers" => {
                let raw = next(&mut i)?;
                workers = if raw == "auto" {
                    std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
                } else {
                    raw.parse().map_err(|e| format!("bad workers {raw}: {e}"))?
                };
            }
            "--cache-dir" => cache_dir = Some(PathBuf::from(next(&mut i)?)),
            "--warm-second-pass" => warm_second_pass = true,
            "--incremental-edit-one-file" => incremental_edit_one_file = true,
            "--incremental-file" => incremental_file = Some(next(&mut i)?),
            "--incremental-scope" => {
                incremental_scope = next(&mut i)?;
                incremental_scope_set = true;
            }
            "--include-ruf100" => include_ruf100 = true,
            "--exclude-rules" => {
                for item in next(&mut i)?.split(',') {
                    let s = item.trim();
                    if !s.is_empty() {
                        exclude_rules.insert(s.to_owned());
                    }
                }
            }
            "--source-language" => source_language = next(&mut i)?,
            "--py-target" => py_target = next(&mut i)?,
            "--dump-unsorted-jsonl" | "--dump-findings" => {
                dump_unsorted_jsonl = Some(PathBuf::from(next(&mut i)?))
            }
            "--dump-jsonl" => dump_jsonl = Some(PathBuf::from(next(&mut i)?)),
            "--dump-dedup-jsonl" => dump_dedup_jsonl = Some(PathBuf::from(next(&mut i)?)),
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }
    if print_workload && (profile_stages || profile_self_time.is_some()) {
        return Err(
            "--print-workload conflicts with --profile-stages and --profile-self-time".into(),
        );
    }
    if let Some(ref self_time_path) = profile_self_time {
        for (flag, other) in [
            ("--dump-jsonl", dump_jsonl.as_ref()),
            ("--dump-unsorted-jsonl", dump_unsorted_jsonl.as_ref()),
            ("--dump-dedup-jsonl", dump_dedup_jsonl.as_ref()),
        ] {
            if other == Some(self_time_path) {
                return Err(format!("--profile-self-time cannot match {flag}"));
            }
        }
    }
    if mode.is_empty() {
        return Err(
            "missing --mode (python|rust|typescript|mixed-single|mixed-batch|tastemaker)".into(),
        );
    }
    if repo_root.as_os_str().is_empty() {
        return Err("missing --repo-root".into());
    }
    if incremental_scope != "file" && incremental_scope != "full" {
        return Err(format!(
            "invalid --incremental-scope `{incremental_scope}` (expected `file` or `full`)"
        ));
    }
    if !incremental_edit_one_file && (incremental_file.is_some() || incremental_scope_set) {
        return Err(
            "--incremental-file and --incremental-scope require --incremental-edit-one-file".into(),
        );
    }
    Ok(Cli {
        profile_stages,
        profile_ryoql,
        profile_self_time,
        print_workload,
        mode,
        repo_root,
        subdir,
        files_list,
        request_json,
        python_pack,
        rust_pack,
        typescript_pack,
        tastemaker_pack,
        subset,
        workers,
        cache_dir,
        warm_second_pass,
        incremental_edit_one_file,
        incremental_file,
        incremental_scope,
        include_ruf100,
        exclude_rules,
        source_language,
        py_target,
        dump_unsorted_jsonl,
        dump_jsonl,
        dump_dedup_jsonl,
    })
}

fn rule_id(name: &str) -> Result<RuleId, String> {
    RuleId::try_from(name).map_err(|e| format!("invalid RuleId `{name}`: {e}"))
}

fn glob_of(pattern: &str) -> Result<Glob, String> {
    Glob::try_from(GlobSchema::from(pattern.to_owned()))
        .map_err(|e| format!("invalid glob `{pattern}`: {e}"))
}

fn module_paths(
    pack: &Path,
    override_modules: Option<&BTreeMap<String, PathBuf>>,
    fallback_prefix: Option<&str>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut map: BTreeMap<String, PathBuf> = BTreeMap::new();
    let manifest_path = pack.join("benchmark.toml");
    if manifest_path.is_file() {
        let text = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
        let manifest: PackManifest =
            toml::from_str(&text).map_err(|e| format!("parse {}: {e}", manifest_path.display()))?;
        map.extend(manifest.query_modules);
    }
    if let Some(prefix) = fallback_prefix {
        let frag_dir = pack.join("fragments");
        if frag_dir.is_dir() {
            for entry in fs::read_dir(&frag_dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("ryoql")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    let key = format!("{prefix}/{stem}");
                    map.entry(key)
                        .or_insert_with(|| PathBuf::from("fragments").join(entry.file_name()));
                }
            }
        }
    }
    if let Some(ov) = override_modules {
        for (k, v) in ov {
            if pack.join(v).is_file() {
                map.insert(k.clone(), v.clone());
            }
        }
    }
    Ok(map)
}

fn load_module_catalog(
    pack: &Path,
    override_modules: Option<&BTreeMap<String, PathBuf>>,
    fallback_prefix: Option<&str>,
) -> Result<QueryModuleCatalog, String> {
    let map = module_paths(pack, override_modules, fallback_prefix)?;
    let mut sources = Vec::with_capacity(map.len());
    for (name, rel) in map {
        let full = pack.join(&rel);
        if !full.is_file() {
            continue;
        }
        let body = fs::read_to_string(&full)
            .map_err(|e| format!("read module {}: {e}", full.display()))?;
        let src = QueryModuleSource::try_from(QueryModuleSchema {
            id: QueryView::from(name.as_str()),
            text: QueryView::from(body.as_str()),
        })
        .map_err(|e| format!("module `{name}`: {e}"))?;
        sources.push(src);
    }
    QueryModuleCatalog::try_from(QueryCatalogSchema(sources)).map_err(|e| format!("catalog: {e}"))
}

fn load_pack_observations(pack: &Path) -> Result<BTreeMap<String, Vec<ObsJson>>, String> {
    let manifest_path = pack.join("benchmark.toml");
    if !manifest_path.is_file() {
        return Ok(BTreeMap::new());
    }
    let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    let manifest: PackManifest =
        toml::from_str(&text).map_err(|e| format!("parse {}: {e}", manifest_path.display()))?;
    Ok(manifest.rule_observations)
}

fn discover_rule_names(pack: &Path) -> Result<Vec<String>, String> {
    let rules_dir = pack.join("rules");
    let mut names = Vec::new();
    for entry in
        fs::read_dir(&rules_dir).map_err(|e| format!("read {}: {e}", rules_dir.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.path().is_dir() && entry.path().join("query.ryoql").is_file() {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn build_hosted_tables(
    ctx: Option<&RuleContextJson>,
    selected_rules: &[String],
) -> Result<Vec<HostRelation>, String> {
    let mut relations = Vec::new();
    let (tables, external_prefixes, disabled_rules) = match ctx {
        Some(c) => (
            c.tables.clone(),
            c.configuration.external_prefixes.clone(),
            c.configuration.disabled_rules.clone(),
        ),
        None => {
            let mut default_tables = BTreeMap::new();
            default_tables.insert("selected".into(), "config.selected".into());
            default_tables.insert("disabled".into(), "config.disabled".into());
            default_tables.insert("external".into(), "config.external".into());
            (default_tables, Vec::new(), BTreeMap::new())
        }
    };
    for (role, table_name) in tables {
        match role.as_str() {
            "selected" => {
                relations.push(HostRelation {
                    name: HostRelationName::from(table_name),
                    columns: vec![HostedColumn {
                        name: HostColumnName::from(String::from("code")),
                        kind: HostKind::Text,
                    }],
                    rows: selected_rules
                        .iter()
                        .map(|r| HostRow {
                            cells: vec![HostCell::Text(HostText::from(r.as_str()))],
                        })
                        .collect(),
                });
            }
            "external" => {
                relations.push(HostRelation {
                    name: HostRelationName::from(table_name),
                    columns: vec![HostedColumn {
                        name: HostColumnName::from(String::from("prefix")),
                        kind: HostKind::Text,
                    }],
                    rows: external_prefixes
                        .iter()
                        .map(|p| HostRow {
                            cells: vec![HostCell::Text(HostText::from(p.as_str()))],
                        })
                        .collect(),
                });
            }
            "disabled" => {
                let mut rows = Vec::new();
                for (path, codes) in &disabled_rules {
                    for code in codes {
                        rows.push(HostRow {
                            cells: vec![
                                HostCell::File(FilePath::from(path.clone())),
                                HostCell::Text(HostText::from(code.as_str())),
                            ],
                        });
                    }
                }
                relations.push(HostRelation {
                    name: HostRelationName::from(table_name),
                    columns: vec![
                        HostedColumn {
                            name: HostColumnName::from(String::from("file")),
                            kind: HostKind::File,
                        },
                        HostedColumn {
                            name: HostColumnName::from(String::from("code")),
                            kind: HostKind::Text,
                        },
                    ],
                    rows,
                });
            }
            other => return Err(format!("unknown host table role: {other}")),
        }
    }
    Ok(relations)
}

struct RuleLoadSpec<'a> {
    pack: &'a Path,
    catalog: &'a QueryModuleCatalog,
    rule_names: &'a [String],
    applicability: &'a BTreeMap<String, String>,
    observations: &'a BTreeMap<String, Vec<ObsJson>>,
    default_applicability: QueryApplicability,
    include_globs: &'a [Glob],
    id_prefix: Option<&'a str>,
}

fn load_rules_into_map(
    spec: &RuleLoadSpec<'_>,
    out: &mut BTreeMap<RuleId, NamedQuery>,
) -> Result<usize, String> {
    let selected_set: BTreeSet<&str> = spec.rule_names.iter().map(String::as_str).collect();
    let mut count = 0usize;
    for name in spec.rule_names {
        let query_path = spec.pack.join("rules").join(name).join("query.ryoql");
        let text = fs::read_to_string(&query_path)
            .map_err(|e| format!("read {}: {e}", query_path.display()))?;
        let doc_id = format!("rules/{name}");
        let query: RyoQlQuery = RyoQlQuery::try_from(QueryBundleSchema {
            id: QueryView::from(doc_id.as_str()),
            text: QueryView::from(text.as_str()),
            catalog: spec.catalog,
        })
        .map_err(|e| format!("bundle {name}: {e}"))?;
        let app = match spec.applicability.get(name).map(String::as_str) {
            Some("accepted-syntax") => QueryApplicability::AcceptedSyntax,
            Some("always") => QueryApplicability::Always,
            None => spec.default_applicability,
            Some(other) => return Err(format!("unknown applicability {other} for {name}")),
        };
        let mut obs_bindings = Vec::new();
        if let Some(obs_list) = spec.observations.get(name) {
            for obs in obs_list {
                let mut prod_ids = Vec::new();
                let mut prod_output = obs.name.clone();
                for p in &obs.producers {
                    if let ObsProducerJson::Output { rule, output } = p
                        && selected_set.contains(rule.as_str())
                    {
                        prod_output = output.clone();
                        let pid = match spec.id_prefix {
                            Some(pref) => format!("{pref}{rule}"),
                            None => rule.clone(),
                        };
                        prod_ids.push(rule_id(&pid)?);
                    }
                }
                obs_bindings.push(ObservationBinding {
                    name: ObservationName::from(obs.name.clone()),
                    output: ObservationName::from(prod_output),
                    columns: obs
                        .columns
                        .iter()
                        .map(|c| ColumnName::from(c.name.clone()))
                        .collect(),
                    producers: ProducerSelection::Named(prod_ids),
                });
            }
        }
        let full_id = match spec.id_prefix {
            Some(pref) => format!("{pref}{name}"),
            None => name.clone(),
        };
        out.insert(
            rule_id(&full_id)?,
            NamedQuery {
                query,
                applicability: app,
                parameters: BTreeMap::new(),
                include: spec.include_globs.to_vec(),
                exclude: Vec::new(),
                observations: obs_bindings,
            },
        );
        count += 1;
    }
    Ok(count)
}

fn load_files_list(root: &Path, list_path: &Path) -> Result<Vec<FilePath>, String> {
    let raw = fs::read_to_string(list_path)
        .map_err(|e| format!("read files list {}: {e}", list_path.display()))?;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = Path::new(trimmed);
        let rel = if p.is_absolute() {
            p.strip_prefix(root)
                .map_err(|_| format!("path {trimmed} not under {}", root.display()))?
        } else {
            p
        };
        out.push(FilePath::from(rel.to_string_lossy().into_owned()));
    }
    Ok(out)
}

fn walk_matching_files(
    root: &Path,
    subdir: Option<&Path>,
    exts: &[&str],
) -> Result<Vec<FilePath>, String> {
    let walk_root = match subdir {
        Some(rel) => root.join(rel),
        None => root.to_path_buf(),
    };
    if !walk_root.is_dir() {
        return Err(format!(
            "walk root is not a directory: {}",
            walk_root.display()
        ));
    }
    let mut out = Vec::new();
    let mut stack = vec![walk_root];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = entry.file_name();
            let fname_str = fname.to_string_lossy();
            if fname_str == ".git"
                || fname_str == "target"
                || fname_str == ".ryo_cache"
                || fname_str == ".ruff_cache"
                || fname_str == "node_modules"
            {
                continue;
            }
            let ft = match entry.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file()
                && let Some(ext) = path.extension().and_then(|s| s.to_str())
                && exts.contains(&ext)
                && let Ok(rel) = path.strip_prefix(root)
            {
                out.push(FilePath::from(rel.to_string_lossy().into_owned()));
            }
        }
    }
    out.sort();
    Ok(out)
}

macro_rules! define_runner_languages {
    ($($lang:ident),+ $(,)?) => {
        enum RunnerVisitSessionReader<$($lang),+> {
            $($lang($lang),)+
        }

        impl<$($lang: VisitServicePort),+> VisitServicePort
            for RunnerVisitSessionReader<$($lang),+>
        {
            fn visit(
                &mut self,
                visit: VisitRequest<'_>,
                symbols: &mut Symbols,
            ) -> Result<(), WalkError> {
                match self {
                    $(Self::$lang(inner) => inner.visit(visit, symbols),)+
                }
            }
        }

        enum RunnerReader<$($lang),+> {
            $($lang($lang),)+
        }

        impl<'a, C, $($lang),+> From<(&'a mut RunnerReader<$($lang),+>, &'a mut C)>
            for RunnerVisitSessionReader<$($lang::Session<'a, C>),+>
        where
            C: NumberedConsumerServicePort + 'a,
            $($lang: NumberedReaderServicePort + 'a,)+
        {
            fn from((reader, consumer): (&'a mut RunnerReader<$($lang),+>, &'a mut C)) -> Self {
                match reader {
                    $(RunnerReader::$lang(inner) => {
                        Self::$lang($lang::Session::from((inner, consumer)))
                    })+
                }
            }
        }

        impl<$($lang: NumberedReaderServicePort),+> NumberedReaderServicePort
            for RunnerReader<$($lang),+>
        {
            fn release_tree(&mut self) {
                match self {
                    $(Self::$lang(inner) => inner.release_tree(),)+
                }
            }

            type Session<'a, C>
                = RunnerVisitSessionReader<$($lang::Session<'a, C>),+>
            where
                Self: 'a,
                C: NumberedConsumerServicePort + 'a;
        }

        enum RunnerWalkService<$($lang),+> {
            $($lang(Arc<$lang>),)+
        }

        impl<$($lang: WalkEngineServicePort),+> WalkEngineServicePort
            for RunnerWalkService<$($lang),+>
        {
            fn capabilities(&self) -> OptionalCapabilities {
                match self {
                    $(Self::$lang(inner) => inner.capabilities(),)+
                }
            }

            fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
                match self {
                    $(Self::$lang(inner) => inner.configuration_identity(),)+
                }
            }

            fn coverage(&self, relation: Relation) -> Coverage {
                match self {
                    $(Self::$lang(inner) => inner.coverage(relation),)+
                }
            }

            fn fill_demand(&self, relation: Relation) -> FillDemand {
                match self {
                    $(Self::$lang(inner) => inner.fill_demand(relation),)+
                }
            }

            fn node_id_demand(&self) -> TokenDemand {
                match self {
                    $(Self::$lang(inner) => inner.node_id_demand(),)+
                }
            }

            fn includes_expansions(&self, relation: Relation) -> Expansions {
                match self {
                    $(Self::$lang(inner) => inner.includes_expansions(relation),)+
                }
            }

            fn kind_count(&self) -> Count {
                match self {
                    $(Self::$lang(inner) => inner.kind_count(),)+
                }
            }

            fn named_declarations(&self) -> &'static [FileRelation] {
                match self {
                    $(Self::$lang(inner) => inner.named_declarations(),)+
                }
            }

            type Reader<'a>
                = RunnerReader<$($lang::Reader<'a>),+>
            where
                Self: 'a;

            fn open(&self) -> Self::Reader<'_> {
                match self {
                    $(Self::$lang(inner) => RunnerReader::$lang(inner.open()),)+
                }
            }

            fn projections(&self) -> &'static [Relation] {
                match self {
                    $(Self::$lang(inner) => inner.projections(),)+
                }
            }

            fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
                match self {
                    $(Self::$lang(inner) => inner.recognizes(path),)+
                }
            }

            fn render_support(&self) -> RenderSupport {
                match self {
                    $(Self::$lang(inner) => inner.render_support(),)+
                }
            }

            fn skips(&self) -> &'static [SkippedDirectory] {
                match self {
                    $(Self::$lang(inner) => inner.skips(),)+
                }
            }

            fn source_words(&self) -> SourceWords {
                match self {
                    $(Self::$lang(inner) => inner.source_words(),)+
                }
            }

            fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
                match self {
                    $(Self::$lang(inner) => inner.classify_source_words(texts, out),)+
                }
            }

            fn spells(&self, kind: KindBits) -> TextCarriage {
                match self {
                    $(Self::$lang(inner) => inner.spells(kind),)+
                }
            }

            fn unknown_reasons(&self) -> &'static [UnknownName] {
                match self {
                    $(Self::$lang(inner) => inner.unknown_reasons(),)+
                }
            }

            fn uses_project(&self) -> ProjectUse {
                match self {
                    $(Self::$lang(inner) => inner.uses_project(),)+
                }
            }

            fn vocabulary(&self) -> WalkVocabulary {
                match self {
                    $(Self::$lang(inner) => inner.vocabulary(),)+
                }
            }
        }

        enum RunnerProjectService<$($lang),+> {
            $($lang(Arc<$lang>),)+
        }

        impl<$($lang: LinkedServicePort),+> LinkedServicePort
            for RunnerProjectService<$($lang),+>
        {
            fn coverage(&self, relation: Relation) -> Coverage {
                match self {
                    $(Self::$lang(inner) => inner.coverage(relation),)+
                }
            }

            fn per_file_support(&self) -> PerFileSupport {
                match self {
                    $(Self::$lang(inner) => inner.per_file_support(),)+
                }
            }

            fn per_file_relations(&self) -> &'static [Relation] {
                match self {
                    $(Self::$lang(inner) => inner.per_file_relations(),)+
                }
            }

            fn file_entries(
                &self,
                request: &ProjectRequest<'_>,
                file: FileId,
                bytes: &Bytes,
                entries: &mut ProjectEntries,
            ) {
                match self {
                    $(Self::$lang(inner) => inner.file_entries(request, file, bytes, entries),)+
                }
            }

            fn file_rows(
                &self,
                request: &ProjectRequest<'_>,
                file: FileId,
                bytes: &Bytes,
                observed: &ObservedEntries,
                symbols: &mut Symbols,
                rows: &mut ProjectFileRows,
            ) -> Result<Resolved, ProjectError> {
                match self {
                    $(Self::$lang(inner) => {
                        inner.file_rows(request, file, bytes, observed, symbols, rows)
                    })+
                }
            }

            fn manifest_names(&self) -> &'static [ManifestName] {
                match self {
                    $(Self::$lang(inner) => inner.manifest_names(),)+
                }
            }

            fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
                match self {
                    $(Self::$lang(inner) => inner.primary_role(path),)+
                }
            }

            fn project(
                &self,
                request: &ProjectRequest<'_>,
                symbols: &mut Symbols,
                out: &mut ProjectFileRows,
            ) -> Result<Resolved, ProjectError> {
                match self {
                    $(Self::$lang(inner) => inner.project(request, symbols, out),)+
                }
            }

            fn project_entries(&self, request: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
                match self {
                    $(Self::$lang(inner) => inner.project_entries(request, entries),)+
                }
            }
        }
    };
}

define_runner_languages!(
    Css, Go, Html, Json, Markdown, Python, Rust, Toml, Typescript
);

fn pack_connection<W, P, RW, RP>(
    linked: &LanguageConnection<W, P>,
    wrap_walk: fn(Arc<W>) -> RW,
    wrap_project: fn(Arc<P>) -> RP,
) -> LanguageConnection<RW, RP>
where
    RW: WalkEngineServicePort + 'static,
    RP: LinkedServicePort + 'static,
{
    let reg = linked.as_ref();
    ryo_language::connection::factory::new(
        wrap_walk(Arc::clone(&reg.walk)),
        wrap_project(Arc::clone(&reg.project)),
        InstrumentsOff,
    )
    .connect(reg.identity.name.clone(), reg.identity.build.clone())
}

fn default_source_trees<I, T>(observer: I, terms: T) -> impl SourceTreesServicePort
where
    I: Instruments,
    T: TermsServicePort + Clone + Send + Sync + 'static,
{
    let syms = symbol_table::factory::new(terms, observer.clone());
    let reads = element_reads::factory::new(observer.clone());
    let builder = builders::factory::new(observer.clone(), reads, syms);
    source_trees::factory::new(observer, builder, |_, _, _| {})
}

fn python_target(py_target: &str) -> Result<(PythonTargetVersion, PythonVersion), String> {
    Ok(match py_target {
        "3.7" => (PythonTargetVersion::Py37, PythonVersion::PY37),
        "3.8" => (PythonTargetVersion::Py38, PythonVersion::PY38),
        "3.9" => (PythonTargetVersion::Py39, PythonVersion::PY39),
        "3.10" | "python-target=3.10" => (PythonTargetVersion::Py310, PythonVersion::PY310),
        "3.11" => (PythonTargetVersion::Py311, PythonVersion::PY311),
        "3.12" => (PythonTargetVersion::Py312, PythonVersion::PY312),
        "3.13" => (PythonTargetVersion::Py313, PythonVersion::PY313),
        "latest" => (PythonTargetVersion::Latest, PythonVersion::latest()),
        other => return Err(format!("unsupported py-target: {other}")),
    })
}

type RunnerRegistrations<K, Trees, Names, Symbols, Walk, Project> = LanguageRegistrations<
    ProviderWiring<K, WorkerFactories<Trees, WorkerNames<Names, Symbols>>>,
    LanguageConnection<Walk, Project>,
>;

fn build_registrations<K: Instruments>(
    py_target: &str,
    kit: K,
) -> Result<
    RunnerRegistrations<
        K,
        impl TreesServicePort,
        impl InternServicePort<Instruments = K>,
        impl ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort
        + Clone
        + Send
        + Sync
        + 'static,
        impl WalkEngineServicePort + 'static,
        impl LinkedServicePort + 'static,
    >,
    String,
> {
    let (tv, _) = python_target(py_target)?;
    let (regs, _) = LanguageRegistrations::instrumented(kit)
        .with_connections(move |wiring| -> Result<_, FixedNamesError> {
            let kit = wiring.kit().clone();
            let words = wiring.dictionaries().clone();
            let lookup = TreesServicePort::lookup(wiring.trees()).clone();
            let registrar = wiring.registrar();
            let cel = wiring.cells();
            let terms = wiring.terms();
            let cat = || wiring.catalog();
            let des = || wiring.description();
            let keys = keys::factory::new(kit.clone());

            macro_rules! bind_roles {
                (|$observer:ident: $kit_ty:ty, $ww:ident, $cc:ident, $tt:ident| ($source:expr, $diag:expr, $rel:expr)) => {{
                    let reg_words = words.clone();
                    let worker_words = words.clone();
                    let worker_lookup = lookup.clone();
                    let worker_cells = cel.clone();
                    let worker_terms = terms.clone();
                    let project_kit = kit.clone();
                    let selected = ryo_language::factory::new(
                        kit.clone(),
                        move || ProjectDependencies {
                            files: files::factory::new(project_kit.clone()),
                            context: project_context::factory::new(project_kit.clone()),
                        },
                        move |$observer: $kit_ty| {
                            let $ww = worker_words.clone();
                            let $cc = worker_cells.clone();
                            let $tt = worker_terms.clone();
                            TextRoles {
                                dictionaries: worker_words.clone(),
                                lookup: worker_lookup.clone(),
                                cells: worker_cells.clone(),
                                source: $source,
                                diagnostics: $diag,
                                relations: $rel,
                            }
                        },
                    );
                    (reg_words, selected)
                }};
            }

            let (w_css, s_css) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt.clone()),
                diagnostics::factory::new(observer.clone(), ww, cc),
                TargetRoles {
                    targets: targets::factory::new(observer),
                    unknown_symbol: move |reason| TermsServicePort::unknown_symbol(&tt, reason),
                }
            ));
            let linked_css = ryo_css::factory::new(s_css, w_css, cel.clone(), cat(), des(), &registrar)?;

            let (w_go, s_go) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt.clone()),
                diagnostics::factory::new(observer, ww, cc),
                tt
            ));
            let linked_go = ryo_go::factory::new(s_go, w_go, cel.clone(), cat(), des(), &registrar)?;

            let (w_htm, s_htm) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt),
                diagnostics::factory::new(observer.clone(), ww, cc),
                BaseRoles {
                    links: targets::factory::new(observer.clone()),
                    base: targets::factory::new(observer),
                }
            ));
            let linked_html = ryo_html::factory::new(s_htm, w_htm, cel.clone(), cat(), des(), &registrar)?;

            let (w_jso, s_jso) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt),
                diagnostics::factory::new(observer.clone(), ww, cc),
                decoded::factory::new(observer)
            ));
            let linked_json = ryo_json::factory::new(s_jso, w_jso, cel.clone(), cat(), des(), &registrar)?;

            let (w_mar, s_mar) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt),
                diagnostics::factory::new(observer.clone(), ww, cc),
                targets::factory::new(observer)
            ));
            let linked_markdown =
                ryo_markdown::factory::new(s_mar, w_mar, cel.clone(), cat(), des(), &registrar)?;

            let py_settings = Settings::new(tv);
            let (w_pyt, s_pyt) = bind_roles!(|observer: K, ww, cc, tt| (
                ReaderRoles {
                    terms: tt,
                    selector: ryo_language::walk::factory::new(observer.clone()),
                },
                diagnostics::factory::new(observer, ww, cc),
                py_settings
            ));
            let linked_python =
                ryo_python::factory::new(s_pyt, w_pyt, cel.clone(), cat(), des(), &registrar)?;

            let rust_keys = keys.clone();
            let (w_rus, s_rus) = bind_roles!(|observer: K, _ww, _cc, tt| (
                (),
                (),
                {
                    let reads = element_reads::factory::new(observer.clone());
                    let syms = symbol_table::factory::new(tt, observer.clone());
                    ExpansionRoles {
                        elements: reads.clone(),
                        decoded: decoded::factory::new(observer.clone()),
                        symbols: syms.clone(),
                        names: names::factory::new(syms.clone(), observer.clone()),
                        builders: builders::factory::new(observer.clone(), reads.clone(), syms),
                        expansion_marks: expansion_marks::factory::new(observer.clone(), reads),
                        shapes: shapes::factory::new(observer, rust_keys.clone()),
                        index: rust_keys.clone(),
                    }
                }
            ));
            let linked_rust =
                ryo_rust::factory::new(s_rus, w_rus, cel.clone(), cat(), des(), &registrar)?;

            let (w_tom, s_tom) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt),
                diagnostics::factory::new(observer, ww, cc),
                ()
            ));
            let linked_toml =
                ryo_toml::factory::new(s_tom, w_tom, cel.clone(), cat(), des(), &registrar)?;

            let ts_keys = keys;
            let (w_typ, s_typ) = bind_roles!(|observer: K, ww, cc, tt| (
                default_source_trees(observer.clone(), tt.clone()),
                diagnostics::factory::new(observer.clone(), ww, cc),
                FlowRoles {
                    terms: tt.clone(),
                    flow_words: flow::factory::new(observer.clone()),
                    keys: ts_keys.clone(),
                    flow_source: default_source_trees(observer.clone(), tt),
                    decoded: decoded::factory::new(observer),
                }
            ));
            let linked_typescript =
                ryo_typescript::factory::new(s_typ, w_typ, cel, cat(), des(), &registrar)?;

            Ok(vec![
                pack_connection(&linked_css, RunnerWalkService::Css, RunnerProjectService::Css),
                pack_connection(&linked_go, RunnerWalkService::Go, RunnerProjectService::Go),
                pack_connection(&linked_html, RunnerWalkService::Html, RunnerProjectService::Html),
                pack_connection(&linked_json, RunnerWalkService::Json, RunnerProjectService::Json),
                pack_connection(
                    &linked_markdown,
                    RunnerWalkService::Markdown,
                    RunnerProjectService::Markdown,
                ),
                pack_connection(
                    &linked_python,
                    RunnerWalkService::Python,
                    RunnerProjectService::Python,
                ),
                pack_connection(&linked_rust, RunnerWalkService::Rust, RunnerProjectService::Rust),
                pack_connection(&linked_toml, RunnerWalkService::Toml, RunnerProjectService::Toml),
                pack_connection(
                    &linked_typescript,
                    RunnerWalkService::Typescript,
                    RunnerProjectService::Typescript,
                ),
            ])
        })
        .map_err(|e| format!("language register: {e}"))?;
    Ok(regs)
}

fn build_worker_pool<K: Instruments>(workers: usize, kit: K) -> Result<WorkerPool<K>, String> {
    let nz = NonZeroUsize::new(workers).ok_or("workers must be >= 1")?;
    Ok(WorkerPool::with_workers(Workers(nz), kit))
}

struct PassMeta<'a> {
    pass_name: &'a str,
    rules_loaded: usize,
    files_listed: usize,
    dump_unsorted_jsonl: Option<&'a Path>,
    dump_jsonl: Option<&'a Path>,
    dump_dedup_jsonl: Option<&'a Path>,
}

struct PassTiming {
    effective_workers: usize,
    wall_ms: f64,
    cpu_ms: f64,
}

/// The digest covers exactly the bytes of the optional JSONL dump, including each LF.
struct FindingStream {
    hasher: Sha256,
    dump: Option<BufWriter<fs::File>>,
}

impl FindingStream {
    fn new(path: Option<&Path>) -> Result<Self, String> {
        let dump = path
            .map(|path| {
                fs::File::create(path)
                    .map(BufWriter::new)
                    .map_err(|err| format!("failed to create {}: {err}", path.display()))
            })
            .transpose()?;
        Ok(Self {
            hasher: Sha256::new(),
            dump,
        })
    }

    fn push(&mut self, line: &[u8]) -> Result<(), String> {
        for bytes in [line, b"\n"] {
            self.hasher.update(bytes);
            if let Some(writer) = &mut self.dump {
                writer.write_all(bytes).map_err(|err| err.to_string())?;
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<String, String> {
        if let Some(writer) = &mut self.dump {
            writer.flush().map_err(|err| err.to_string())?;
        }
        Ok(format!("{:x}", self.hasher.finalize()))
    }
}

fn finish_findings(
    meta: &PassMeta<'_>,
    publication: FindingStream,
    mut canonical_lines: Vec<Vec<u8>>,
    summary: &mut PassSummary,
) -> Result<(), String> {
    summary.sha256_unsorted = publication.finish()?;
    canonical_lines.sort_unstable();
    summary.canonical_findings = canonical_lines.len();
    let mut all = FindingStream::new(meta.dump_jsonl)?;
    for line in &canonical_lines {
        all.push(line)?;
    }
    summary.sha256_all = all.finish()?;

    canonical_lines.dedup();
    summary.canonical_dedup_findings = canonical_lines.len();
    let mut dedup = FindingStream::new(meta.dump_dedup_jsonl)?;
    for line in &canonical_lines {
        dedup.push(line)?;
    }
    summary.sha256_dedup = dedup.finish()?;

    Ok(())
}

#[derive(Default)]
struct NativeBatch {
    findings: Vec<CanonicalFinding>,
    workers: usize,
    files: usize,
    refused: usize,
    wall_ms: f64,
    cpu_ms: f64,
}

fn summarize_report(
    native: NativeBatch,
    meta: &PassMeta<'_>,
    timing: PassTiming,
    answers: Vec<Result<QueryReport, ryo::query::QueryError>>,
    rounds: &[RoundTally],
) -> Result<PassSummary, String> {
    let mut publication = FindingStream::new(meta.dump_unsorted_jsonl)?;
    let mut rows_emitted = 0usize;
    let mut canonical_lines: Vec<Vec<u8>> = Vec::new();
    let mut unknowns = 0usize;
    let mut unread = 0usize;
    let mut skipped = 0usize;
    let mut unknown_samples = Vec::new();
    let mut unread_samples = Vec::new();
    let mut skipped_by_reason: BTreeMap<String, usize> = BTreeMap::new();
    let mut refused_error = None;

    for ans in answers {
        match ans {
            Ok(report) => {
                rows_emitted += report.rows.len();
                for mut row in report.rows {
                    // File IDs depend on scheduling. Retain the path and node position
                    // in the single encoding shared by all three streams.
                    if let Slot::Value(Cell::Node(node)) = &mut row.subject {
                        node.id = (u64::from(node.id) & u64::from(u32::MAX)).into();
                    }
                    let file = match &row.subject {
                        Slot::Value(Cell::File(fp)) => fp.as_ref().to_owned(),
                        other => format!("{other:?}"),
                    };
                    let (start, end) = match row
                        .columns
                        .iter()
                        .find(|c| c.name.as_ref() == "span")
                        .map(|c| &c.value)
                    {
                        Some(Slot::Value(Cell::Span(sp))) => {
                            (u32::from(sp.start), u32::from(sp.end))
                        }
                        _ => (0, 0),
                    };
                    let finding = CanonicalFinding {
                        rule: row.rule.to_string(),
                        file,
                        start,
                        end,
                    };
                    let line = serde_json::to_vec(&finding).map_err(|e| e.to_string())?;
                    publication.push(&line)?;
                    canonical_lines.push(line);
                }
                unknowns += report.unknowns.len();
                for u in report.unknowns.iter().take(10) {
                    if unknown_samples.len() < 10 {
                        unknown_samples.push(format!(
                            "{}: {} -> {:?}",
                            u.rule,
                            u.path.as_ref(),
                            u.explanation
                        ));
                    }
                }
                unread += report.unread.len();
                for u in report.unread.iter().take(10) {
                    if unread_samples.len() < 10 {
                        unread_samples.push(format!("{}: {}", u.path.as_ref(), u.reason));
                    }
                }
                skipped += report.skipped.len();
                for s in &report.skipped {
                    let key = format!("{:?}", s.reason);
                    *skipped_by_reason.entry(key).or_default() += 1;
                }
            }
            Err(err) => {
                let msg = format!("{err:?}");
                refused_error = Some(match refused_error {
                    Some(prev) => format!("{prev} | {msg}"),
                    None => msg,
                });
            }
        }
    }

    let productive = native
        .findings
        .iter()
        .map(|hit| &hit.file)
        .collect::<BTreeSet<_>>()
        .len();
    rows_emitted += native.findings.len();
    for finding in native.findings {
        let line = serde_json::to_vec(&finding).map_err(|e| e.to_string())?;
        publication.push(&line)?;
        canonical_lines.push(line);
    }
    let mut summary = PassSummary::default();
    finish_findings(meta, publication, canonical_lines, &mut summary)?;
    let mut tally_reads = native.files;
    let mut tally_files = native.files;
    let mut tally_evaluated = native.files - native.refused;
    let mut tally_productive = productive;
    let mut tally_skipped = 0usize;
    let mut tally_refused_files = native.refused;
    let mut tally_refused = native.refused;
    let mut tally_step_runs = 0usize;
    let mut tally_nodes_made = 0usize;
    let mut tally_literal_positions = 0usize;
    let mut tally_certified = 0usize;
    let mut tally_bound_proofs = 0usize;
    let mut tally_requirement_programs = 0usize;
    let mut tally_bulk_screen_files = 0usize;
    for t in rounds {
        tally_reads += usize::from(t.reads);
        tally_files += usize::from(t.files);
        tally_evaluated += usize::from(t.evaluated);
        tally_productive += usize::from(t.productive);
        tally_skipped += usize::from(t.skipped);
        tally_refused_files += usize::from(t.refused_files);
        tally_refused += usize::from(t.refused);
        tally_step_runs += usize::from(t.step_runs);
        tally_nodes_made += usize::from(t.nodes_made);
        tally_literal_positions += usize::from(t.literal_positions);
        tally_certified += usize::from(t.certified);
        tally_bound_proofs += usize::from(t.bound_proofs);
        tally_requirement_programs += usize::from(t.requirement_programs);
        tally_bulk_screen_files += usize::from(t.bulk_screen_files);
    }

    Ok(PassSummary {
        stages: BTreeMap::new(),
        pass_name: meta.pass_name.to_owned(),
        effective_workers: timing.effective_workers.max(native.workers),
        rules_loaded: meta.rules_loaded,
        files_listed: meta.files_listed,
        wall_ms: timing.wall_ms + native.wall_ms,
        cpu_ms: timing.cpu_ms + native.cpu_ms,
        rows_emitted,
        canonical_findings: summary.canonical_findings,
        canonical_dedup_findings: summary.canonical_dedup_findings,
        sha256_unsorted: summary.sha256_unsorted,
        sha256_all: summary.sha256_all,
        sha256_dedup: summary.sha256_dedup,
        unknowns,
        unread,
        skipped,
        refused_error,
        tally_reads,
        tally_files,
        tally_evaluated,
        tally_productive,
        tally_skipped,
        tally_refused_files,
        tally_refused,
        tally_step_runs,
        tally_nodes_made,
        tally_literal_positions,
        tally_certified,
        tally_bound_proofs,
        tally_requirement_programs,
        tally_bulk_screen_files,
        unknown_samples,
        unread_samples,
        skipped_by_reason,
        edited_file: None,
        incremental_scope: None,
        ryopack_hits: None,
        ryopack_misses: None,
        proc_wall_s: 0.0,
        proc_cpu_s: 0.0,
        peak_rss_mb: 0.0,
    })
}

trait ResetProfile {
    fn reset_profile(&self) -> Result<(), String> {
        Ok(())
    }
}

impl ResetProfile for PackHitInstruments {
    fn reset_profile(&self) -> Result<(), String> {
        if let Some(profiler) = &self.profiler {
            profiler.reset().map_err(|err| err.to_string())?;
        }
        Ok(())
    }
}

fn run_once<K: Instruments + ResetProfile>(
    native: NativeBatch,
    meta: &PassMeta<'_>,
    py_target: &str,
    workers: usize,
    cache_dir: Option<&Path>,
    requests: Vec<QueryRequest>,
    kit: K,
) -> Result<PassSummary, String> {
    if requests.is_empty() {
        return summarize_report(
            native,
            meta,
            PassTiming {
                effective_workers: 0,
                wall_ms: 0.,
                cpu_ms: 0.,
            },
            Vec::new(),
            &[],
        );
    }
    let regs = build_registrations(py_target, kit.clone())?;
    let pool = build_worker_pool(workers, kit.clone())?;
    let effective_workers = usize::try_from(pool.workers().0).unwrap_or(1);
    let collector = TallyCollector::default();
    if native.workers == 0 {
        kit.reset_profile()?;
    }

    let t0 = Instant::now();
    let c0 = ProcessTime::now();
    let linter = Linter::instrumented(
        regs,
        pool,
        CacheAdapter::for_run(
            cache_dir.map_or(LinterCache::Off, |dir| {
                LinterCache::At(dir.to_path_buf().into())
            }),
            kit,
        ),
        ReportAdapter::custom(collector.clone()),
    );
    let answers = linter.lint(requests);
    let cpu_ms = c0.elapsed().as_secs_f64() * 1000.0;
    let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let rounds = collector
        .rounds
        .lock()
        .map_err(|_| "lock poisoned")?
        .clone();
    summarize_report(
        native,
        meta,
        PassTiming {
            effective_workers,
            wall_ms,
            cpu_ms,
        },
        answers,
        &rounds,
    )
}

fn build_python_request(
    cli: &Cli,
    include_globs: &[Glob],
) -> Result<(QueryRequest, usize, usize, String), String> {
    let pack = cli.python_pack.as_deref().ok_or("missing --python-pack")?;
    let req_json: Option<BenchRequestJson> = match &cli.request_json {
        Some(path) => {
            let raw =
                fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            Some(serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?)
        }
        None => None,
    };

    let py_target = req_json
        .as_ref()
        .and_then(|r| r.parser_configuration.clone())
        .unwrap_or_else(|| cli.py_target.clone());

    let catalog = load_module_catalog(
        pack,
        req_json.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("python/ruff"),
    )?;

    let mut rule_names = match &req_json {
        Some(r) if !r.selected_rules.is_empty() => r.selected_rules.clone(),
        _ => discover_rule_names(pack)?,
    };
    if !cli.include_ruf100 {
        rule_names.retain(|r| r != "RUF100");
    }
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let applicability = req_json
        .as_ref()
        .map(|r| r.rule_applicability.clone())
        .unwrap_or_default();
    let observations = if cli.include_ruf100 {
        match req_json.as_ref().map(|r| &r.rule_observations) {
            Some(obs) if !obs.is_empty() => obs.clone(),
            _ => load_pack_observations(pack)?,
        }
    } else {
        BTreeMap::new()
    };

    let mut rules = BTreeMap::new();
    let rules_loaded = load_rules_into_map(
        &RuleLoadSpec {
            pack,
            catalog: &catalog,
            rule_names: &rule_names,
            applicability: &applicability,
            observations: &observations,
            default_applicability: QueryApplicability::AcceptedSyntax,
            include_globs,
            id_prefix: None,
        },
        &mut rules,
    )?;

    let hosted = build_hosted_tables(
        req_json.as_ref().and_then(|r| r.rule_context.as_ref()),
        &rule_names,
    )?;

    let mut files: Vec<FilePath> = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files.iter().map(|f| FilePath::from(f.clone())).collect()
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), &["py", "pyi"])?
    };
    if matches!(cli.mode.as_str(), "mixed-single" | "mixed-batch") {
        files.retain(|file| {
            matches!(
                Path::new(file.as_ref())
                    .extension()
                    .and_then(|ext| ext.to_str()),
                Some("py" | "pyi")
            )
        });
    }
    let files_count = files.len();

    let search_scope = match req_json
        .as_ref()
        .and_then(|r| r.project_search_roots.as_ref())
    {
        Some(roots) => {
            ProjectSearchScope::Declared(roots.iter().map(|s| FilePath::from(s.clone())).collect())
        }
        None => ProjectSearchScope::Declared(vec![
            FilePath::from(String::new()),
            FilePath::from(String::from("src")),
        ]),
    };

    let source_language = match cli.source_language.as_str() {
        "python" => SourceLanguage::Named(LanguageName::from(String::from("python"))),
        _ => SourceLanguage::Recognized,
    };

    let request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language,
        root: cli.repo_root.clone(),
        project_search_scope: search_scope,
        rules,
        files: Vec::new(),
        hosted,
        corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(files))),
        beside: Vec::new(),
    };
    Ok((request, rules_loaded, files_count, py_target))
}

fn build_rust_request(
    cli: &Cli,
    include_globs: &[Glob],
) -> Result<(QueryRequest, usize, usize), String> {
    let pack = cli.rust_pack.as_deref().ok_or("missing --rust-pack")?;
    let req_json: Option<BenchRequestJson> = match &cli.request_json {
        Some(path) => {
            let raw =
                fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            Some(serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?)
        }
        None => None,
    };

    let catalog = load_module_catalog(
        pack,
        req_json.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("rust/clippy"),
    )?;

    let mut rule_names = match &req_json {
        Some(r) if !r.selected_rules.is_empty() => r.selected_rules.clone(),
        _ => discover_rule_names(pack)?,
    };
    rule_names.retain(|rule| !cli.exclude_rules.contains(rule));

    let applicability = req_json
        .as_ref()
        .map(|r| r.rule_applicability.clone())
        .unwrap_or_default();

    let mut rules = BTreeMap::new();
    let rules_loaded = load_rules_into_map(
        &RuleLoadSpec {
            pack,
            catalog: &catalog,
            rule_names: &rule_names,
            applicability: &applicability,
            observations: &BTreeMap::new(),
            default_applicability: QueryApplicability::Always,
            include_globs,
            id_prefix: None,
        },
        &mut rules,
    )?;

    let mut files: Vec<FilePath> = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files.iter().map(|f| FilePath::from(f.clone())).collect()
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), &["rs"])?
    };
    if matches!(cli.mode.as_str(), "mixed-single" | "mixed-batch") {
        files.retain(|file| {
            matches!(
                Path::new(file.as_ref())
                    .extension()
                    .and_then(|ext| ext.to_str()),
                Some("rs")
            )
        });
    }
    let files_count = files.len();

    let source_language = match cli.source_language.as_str() {
        "rust" => SourceLanguage::Named(LanguageName::from(String::from("rust"))),
        _ => SourceLanguage::Recognized,
    };

    let request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language,
        root: cli.repo_root.clone(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(files))),
        beside: Vec::new(),
    };
    Ok((request, rules_loaded, files_count))
}

fn build_typescript_request(
    cli: &Cli,
    include_globs: &[Glob],
) -> Result<(QueryRequest, usize, usize), String> {
    let pack = cli
        .typescript_pack
        .as_deref()
        .ok_or("missing --typescript-pack")?;
    let req_json: Option<BenchRequestJson> = match &cli.request_json {
        Some(path) => {
            let raw =
                fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
            Some(serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?)
        }
        None => None,
    };

    let catalog = load_module_catalog(
        pack,
        req_json.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("typescript/oxlint"),
    )?;

    let mut rule_names = match &req_json {
        Some(r) if !r.selected_rules.is_empty() => r.selected_rules.clone(),
        _ => discover_rule_names(pack)?,
    };
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let applicability = req_json
        .as_ref()
        .map(|r| r.rule_applicability.clone())
        .unwrap_or_default();

    let mut rules = BTreeMap::new();
    let rules_loaded = load_rules_into_map(
        &RuleLoadSpec {
            pack,
            catalog: &catalog,
            rule_names: &rule_names,
            applicability: &applicability,
            observations: &BTreeMap::new(),
            default_applicability: QueryApplicability::AcceptedSyntax,
            include_globs,
            id_prefix: None,
        },
        &mut rules,
    )?;

    let files: Vec<FilePath> = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files.iter().map(|f| FilePath::from(f.clone())).collect()
    } else {
        walk_matching_files(
            &cli.repo_root,
            cli.subdir.as_deref(),
            &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        )?
    };
    let files_count = files.len();

    let source_language = match cli.source_language.as_str() {
        "typescript" => SourceLanguage::Named(LanguageName::from(String::from("typescript"))),
        _ => SourceLanguage::Recognized,
    };

    let request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language,
        root: cli.repo_root.clone(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(files))),
        beside: Vec::new(),
    };
    Ok((request, rules_loaded, files_count))
}

fn convert_param(p: &SerializedParam) -> ParameterValue {
    match p {
        SerializedParam::Flag(true) => ParameterValue::Flag(FlagState::Raised),
        SerializedParam::Flag(false) => ParameterValue::Flag(FlagState::Lowered),
        SerializedParam::Number(n) => ParameterValue::Number(ParameterNumber::from(*n)),
        SerializedParam::Text(t) => ParameterValue::Text(ParameterText::from(t.as_str())),
        SerializedParam::Numbers(ns) => ParameterValue::Numbers(ParameterNumbers(
            ns.iter().copied().map(ParameterNumber::from).collect(),
        )),
        SerializedParam::Texts(ts) => {
            ParameterValue::Texts(ts.iter().map(|s| ParameterText::from(s.as_str())).collect())
        }
        SerializedParam::TextSets(sets) => ParameterValue::TextSets(
            sets.iter()
                .map(|s| s.iter().map(|x| ParameterText::from(x.as_str())).collect())
                .collect(),
        ),
        SerializedParam::Tables(tables) => ParameterValue::Tables(
            tables
                .iter()
                .map(|rows| {
                    let mut entries = BTreeMap::new();
                    for (k, v) in rows {
                        entries.insert(
                            ColumnName::from(k.clone()),
                            ParameterCell::Text(ParameterText::from(v.as_str())),
                        );
                    }
                    ParameterTable { entries }
                })
                .collect(),
        ),
    }
}

fn build_hosted_placed(rows: &[ExportedPlacedRow]) -> HostRelation {
    let cols = [
        ("path", HostKind::File),
        ("entry", HostKind::Text),
        ("package", HostKind::Text),
        ("template", HostKind::Text),
        ("version", HostKind::Text),
        ("spec", HostKind::Text),
    ];
    HostRelation {
        name: HostRelationName::from(String::from("tastemaker.placed")),
        columns: cols
            .iter()
            .map(|(name, kind)| HostedColumn {
                name: HostColumnName::from((*name).to_owned()),
                kind: *kind,
            })
            .collect(),
        rows: rows
            .iter()
            .map(|r| HostRow {
                cells: vec![
                    HostCell::File(FilePath::from(r.path.clone())),
                    HostCell::Text(HostText::from(r.entry.as_str())),
                    HostCell::Text(HostText::from(r.package.as_str())),
                    HostCell::Text(HostText::from(r.template.as_str())),
                    HostCell::Text(HostText::from(r.version.as_str())),
                    HostCell::Text(HostText::from(r.spec.as_str())),
                ],
            })
            .collect(),
    }
}

fn build_tastemaker_request(cli: &Cli) -> Result<(QueryRequest, usize, usize), String> {
    let pack_path = cli
        .tastemaker_pack
        .as_deref()
        .ok_or("missing --tastemaker-pack")?;
    let raw =
        fs::read_to_string(pack_path).map_err(|e| format!("read {}: {e}", pack_path.display()))?;
    let pack: ExportedPack =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", pack_path.display()))?;

    let mut glob_cache: BTreeMap<String, Glob> = BTreeMap::new();
    let mut rules = BTreeMap::new();
    for r in &pack.rules {
        let keep_subset = match cli.subset.as_str() {
            "all" => true,
            "placed" => r.category == "rule",
            "placed-and-cond" => r.category == "rule" || r.category == "condition",
            "no-contracts" => r.category != "builtin_contracts",
            other => return Err(format!("unknown --subset: {other}")),
        };
        if !keep_subset || cli.exclude_rules.contains(&r.id) {
            continue;
        }
        let id = rule_id(&r.id)?;
        let query = RyoQlQuery::try_from(r.query.as_str())
            .map_err(|e| format!("RyoQlQuery `{}`: {e}", r.id))?;
        let mut parse_globs = |list: &[String]| -> Result<Vec<Glob>, String> {
            list.iter()
                .map(|g| {
                    if let Some(existing) = glob_cache.get(g) {
                        return Ok(existing.clone());
                    }
                    let parsed = glob_of(g)?;
                    glob_cache.insert(g.clone(), parsed.clone());
                    Ok(parsed)
                })
                .collect()
        };
        let include = parse_globs(&r.include)?;
        let exclude = parse_globs(&r.exclude)?;
        let parameters = r
            .parameters
            .iter()
            .map(|(k, v)| (ParameterName::from(k.clone()), convert_param(v)))
            .collect();
        rules.insert(
            id,
            NamedQuery {
                observations: Vec::new(),
                query,
                applicability: QueryApplicability::Always,
                parameters,
                include,
                exclude,
            },
        );
    }

    let rules_loaded = rules.len();
    let beside: Vec<CaseSource> = if cli.subset == "all" {
        pack.beside
            .iter()
            .map(|b| CaseSource {
                path: FilePath::from(b.path.clone()),
                text: SourceText::from(b.text.clone()),
                executable: ExecutablePermission::Unknown,
            })
            .collect()
    } else {
        Vec::new()
    };
    let files: Vec<FilePath> = pack
        .corpus_files
        .iter()
        .map(|f| FilePath::from(f.clone()))
        .collect();
    let files_count = files.len();

    let request = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: cli.repo_root.clone(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: vec![build_hosted_placed(&pack.placed)],
        corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(files))),
        beside,
    };
    Ok((request, rules_loaded, files_count))
}

fn incremental_comment_for(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension().and_then(|s| s.to_str())?;
    match ext {
        "py" | "pyi" => Some("# ryo-incremental-edit"),
        "rs" | "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" | "go" => {
            Some("// ryo-incremental-edit")
        }
        _ => None,
    }
}

fn append_harmless_comment(original: &str, comment: &str) -> String {
    let mut edited = String::with_capacity(original.len() + comment.len() + 4);
    edited.push_str(original);
    if original.ends_with("\r\n") {
        edited.push_str(comment);
        edited.push_str("\r\n");
    } else if original.ends_with('\n') || original.is_empty() {
        edited.push_str(comment);
        edited.push('\n');
    } else if original.contains("\r\n") {
        edited.push_str("\r\n");
        edited.push_str(comment);
    } else {
        edited.push('\n');
        edited.push_str(comment);
    }
    edited
}

fn escape_glob_literal(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        if matches!(ch, '*' | '?' | '[' | ']' | '{' | '}' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn file_executable_permission(path: &Path) -> ExecutablePermission {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match fs::metadata(path) {
            Ok(meta) if meta.permissions().mode() & 0o111 != 0 => {
                ExecutablePermission::PosixExecutable
            }
            Ok(_) => ExecutablePermission::PosixNotExecutable,
            Err(_) => ExecutablePermission::Unknown,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        ExecutablePermission::Unknown
    }
}

fn pick_incremental_target_file(
    root: &Path,
    paths: &[FilePath],
    explicit: Option<&str>,
) -> Result<(String, String, &'static str), String> {
    if let Some(rel) = explicit {
        let comment = incremental_comment_for(rel)
            .ok_or_else(|| format!("unsupported extension for --incremental-file `{rel}`"))?;
        if !paths.iter().any(|p| p.as_ref() == rel) {
            return Err(format!(
                "--incremental-file `{rel}` is not in corpus file list"
            ));
        }
        let full = root.join(rel);
        let original = fs::read_to_string(&full)
            .map_err(|e| format!("read --incremental-file {}: {e}", full.display()))?;
        return Ok((rel.to_owned(), original, comment));
    }

    let mut fallback: Option<(String, String, &'static str)> = None;
    for candidate in paths {
        let rel = candidate.as_ref();
        let Some(comment) = incremental_comment_for(rel) else {
            continue;
        };
        let full = root.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(original) = fs::read_to_string(&full) else {
            continue;
        };
        if meta.len() >= 1 && meta.len() <= 16_384 {
            return Ok((rel.to_owned(), original, comment));
        }
        if fallback.is_none() {
            fallback = Some((rel.to_owned(), original, comment));
        }
    }
    fallback.ok_or_else(|| {
        format!(
            "no readable UTF-8 source file found under {} for --incremental-edit-one-file",
            root.display()
        )
    })
}

fn apply_incremental_edit(
    cli: &Cli,
    requests: &mut [QueryRequest],
) -> Result<(String, String), String> {
    if requests.len() > 1 {
        return Err(
            "--incremental-edit-one-file is not supported for multi-request batches".into(),
        );
    }
    for req in requests.iter_mut() {
        let listed_paths = match &req.corpus {
            Corpus::Disk(CorpusListing::Listed(paths)) => &paths.0,
            _ => continue,
        };
        if listed_paths.is_empty() {
            continue;
        }
        let (rel, original, comment) =
            pick_incremental_target_file(&req.root, listed_paths, cli.incremental_file.as_deref())?;
        let edited = append_harmless_comment(&original, comment);
        let full = req.root.join(&rel);
        let executable = file_executable_permission(&full);
        req.beside.retain(|entry| entry.path.as_ref() != rel);
        req.beside.push(CaseSource {
            path: FilePath::from(rel.clone()),
            text: SourceText::from(edited),
            executable,
        });
        if cli.incremental_scope == "file" {
            req.files = vec![glob_of(&escape_glob_literal(&rel))?];
        }
        return Ok((rel, cli.incremental_scope.clone()));
    }
    Err("no disk corpus request available for --incremental-edit-one-file".into())
}

fn run_cli_pass(
    meta: &PassMeta<'_>,
    cli: &Cli,
    py_target: &str,
    requests: Vec<QueryRequest>,
    tsv: Option<&mut Vec<u8>>,
    write_header: bool,
) -> Result<PassSummary, String> {
    let profile = cli.profile_stages || tsv.is_some();
    let cache = cli.cache_dir.as_deref();
    let kit = PackHitInstruments {
        profiler: profile.then(ExclusiveProfiler::default),
        ..PackHitInstruments::default()
    };
    let mut requests = requests;
    let native = if matches!(
        cli.mode.as_str(),
        "rust" | "typescript" | "mixed-single" | "mixed-batch"
    ) || (cli.mode == "python" && cli.subset == "structural")
    {
        let request = requests.pop().ok_or("missing native request")?;
        if let Some(observer) = &kit.profiler {
            structural::run(cli, &request, observer.clone())?
        } else {
            structural::run(cli, &request, InstrumentsOff)?
        }
    } else {
        NativeBatch::default()
    };
    let mut summary = run_once(
        native,
        meta,
        py_target,
        cli.workers,
        cache,
        requests,
        kit.clone(),
    )?;
    if cli.incremental_edit_one_file {
        let (hits, misses) = kit.counts();
        summary.ryopack_hits = Some(hits);
        summary.ryopack_misses = Some(misses);
    }
    if let Some(profiler) = kit.profiler {
        let report = profiler.snapshot().map_err(|err| err.to_string())?;
        for (point, calls) in report.hot_points() {
            eprintln!(
                "warning: {point} recorded {calls} calls, above 1,000,000. Check for inner-loop spans."
            );
        }
        if cli.profile_stages {
            for (&stage, total) in &report.stages {
                summary
                    .stages
                    .insert(stage, total.self_wall_ns as f64 / 1_000_000.0);
            }
        }
        if let Some(out) = tsv {
            let corpus = format!("{}:{}", cli.repo_root.display(), meta.pass_name);
            report
                .write_tsv(out, &corpus, write_header)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(summary)
}

fn main() -> Result<(), String> {
    let proc_start = Instant::now();
    let proc_cpu_start = ProcessTime::now();
    if std::env::args().nth(1).as_deref() == Some("gate") {
        let gate_args: Vec<String> = std::env::args().skip(2).collect();
        return gate::run_gate(gate_args);
    }
    if std::env::args().nth(1).as_deref() == Some("floor") {
        return floor::run(std::env::args().skip(2));
    }
    let cli = parse_cli(&std::env::args().skip(1).collect::<Vec<_>>())
        .map_err(|e| format!("CLI error: {e}"))?;
    let (mut requests, rules_loaded, files_listed, py_target) = match cli.mode.as_str() {
        "python" => {
            let (req, r, f, tgt) = build_python_request(&cli, &[])?;
            (vec![req], r, f, tgt)
        }
        "rust" => {
            let (req, r, f) = build_rust_request(&cli, &[])?;
            (vec![req], r, f, cli.py_target.clone())
        }
        "typescript" => {
            let (req, r, f) = build_typescript_request(&cli, &[])?;
            (vec![req], r, f, cli.py_target.clone())
        }
        "mixed-single" | "mixed-batch" => {
            let (py_req, pr, pf, tgt) = build_python_request(&cli, &[])?;
            let (rs_req, rr, rf) = build_rust_request(&cli, &[])?;
            (vec![py_req, rs_req], pr + rr, pf + rf, tgt)
        }
        "tastemaker" => {
            let (req, r, f) = build_tastemaker_request(&cli)?;
            (vec![req], r, f, cli.py_target.clone())
        }
        other => return Err(format!("unknown mode {other}")),
    };

    if cli.print_workload {
        if cli.incremental_edit_one_file {
            return Err("--print-workload requires an unedited corpus".into());
        }
        let workloads = requests
            .iter()
            .map(Workload::from_request)
            .collect::<Result<Vec<_>, _>>()?;
        serde_json::to_writer(std::io::stdout().lock(), &workloads)
            .map_err(|error| error.to_string())?;
        println!();
        return Ok(());
    }

    let incremental_info = if cli.incremental_edit_one_file {
        Some(apply_incremental_edit(&cli, &mut requests)?)
    } else {
        None
    };

    let pass1_name = if let Some((_, ref scope)) = incremental_info {
        if scope == "file" {
            "inc-1f"
        } else {
            "inc-full"
        }
    } else if cli.cache_dir.is_some() && !cli.warm_second_pass {
        "single"
    } else {
        "cold"
    };

    let pass1_meta = PassMeta {
        pass_name: pass1_name,
        rules_loaded,
        files_listed,
        dump_unsorted_jsonl: cli.dump_unsorted_jsonl.as_deref(),
        dump_jsonl: cli.dump_jsonl.as_deref(),
        dump_dedup_jsonl: cli.dump_dedup_jsonl.as_deref(),
    };
    let mut tsv_buf: Option<Vec<u8>> = cli.profile_self_time.as_ref().map(|_| Vec::new());
    let mut pass1 = run_cli_pass(
        &pass1_meta,
        &cli,
        &py_target,
        requests.clone(),
        tsv_buf.as_mut(),
        true,
    )?;
    if let Some((ref edited_file, ref scope)) = incremental_info {
        pass1.edited_file = Some(edited_file.clone());
        pass1.incremental_scope = Some(scope.clone());
    }
    pass1.proc_wall_s = proc_start.elapsed().as_secs_f64();
    pass1.proc_cpu_s = proc_cpu_start.elapsed().as_secs_f64();
    pass1.peak_rss_mb = gate::current_peak_rss_mb();
    println!(
        "{}",
        serde_json::to_string(&pass1).map_err(|error| error.to_string())?
    );

    if cli.warm_second_pass {
        let pass2_meta = PassMeta {
            pass_name: "warm",
            rules_loaded,
            files_listed,
            dump_unsorted_jsonl: None,
            dump_jsonl: None,
            dump_dedup_jsonl: None,
        };
        let mut pass2 = run_cli_pass(
            &pass2_meta,
            &cli,
            &py_target,
            requests,
            tsv_buf.as_mut(),
            false,
        )?;
        if let Some((edited_file, scope)) = incremental_info {
            pass2.edited_file = Some(edited_file);
            pass2.incremental_scope = Some(scope);
        }
        pass2.proc_wall_s = proc_start.elapsed().as_secs_f64();
        pass2.proc_cpu_s = proc_cpu_start.elapsed().as_secs_f64();
        pass2.peak_rss_mb = gate::current_peak_rss_mb();
        println!(
            "{}",
            serde_json::to_string(&pass2).map_err(|error| error.to_string())?
        );
    }
    if let (Some(path), Some(bytes)) = (cli.profile_self_time.as_ref(), tsv_buf) {
        fs::write(path, bytes).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use instrumentation::recording::{Recorder, ThreadSnapshot};
    use ryo::query::{
        ByteSpan, CellNode, EmittedColumn, EmittedRow, MemoryBudget, NodeFile, Place, RowKey,
        RowLimit, RunRequest, Runner,
    };

    #[test]
    fn print_workload_rejects_profile_requests() {
        for flags in [
            vec!["--profile-stages"],
            vec!["--profile-self-time", "report.tsv"],
        ] {
            let args = ["--print-workload"]
                .into_iter()
                .chain(flags)
                .map(String::from)
                .collect::<Vec<_>>();
            assert!(parse_cli(&args).is_err_and(|error| error.contains("--print-workload")));
        }
    }

    #[test]
    fn self_time_rejects_overlapping_dump_destinations() {
        for flag in [
            "--dump-jsonl",
            "--dump-unsorted-jsonl",
            "--dump-dedup-jsonl",
        ] {
            let args = [
                "--mode",
                "rust",
                "--repo-root",
                ".",
                "--profile-self-time",
                "out.dat",
                flag,
                "out.dat",
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
            assert!(parse_cli(&args).is_err_and(|error| error.contains("--profile-self-time")));
        }
    }

    #[test]
    fn pack_hit_counted_measurement_closes_on_unwind() {
        let profiler = ExclusiveProfiler::default();
        let kit = PackHitInstruments {
            profiler: Some(profiler.clone()),
            ..PackHitInstruments::default()
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kit.measure_with_counts("guarded".into(), &[], || panic!("operation failed"));
        }));
        assert!(result.is_err());
        assert_eq!(profiler.snapshot().unwrap().points["guarded"].calls, 1);
    }

    /// Single test-only `Instruments` enum so unit tests exercise both silent (`Off`) and
    /// `Recorder` instrumentation without duplicating full 9-language debuginfo instantiations.
    #[derive(Clone)]
    enum TestKit {
        Off,
        Record(Recorder),
    }

    enum TestStart {
        Off,
        Record(<Recorder as Instruments>::Start),
    }

    impl Instruments for TestKit {
        type Start = TestStart;

        fn enter(&self, point: PointName) -> Self::Start {
            match self {
                Self::Off => TestStart::Off,
                Self::Record(recorder) => TestStart::Record(recorder.enter(point)),
            }
        }

        fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
            if let (Self::Record(recorder), TestStart::Record(token)) = (self, start) {
                recorder.leave(token, counts);
            }
        }

        fn outcome(&self, point: PointName, outcome: OutcomeName) {
            if let Self::Record(recorder) = self {
                recorder.outcome(point, outcome);
            }
        }
    }

    impl ResetProfile for TestKit {}

    fn emitted_row(rule: &str, subject: Cell) -> EmittedRow {
        EmittedRow {
            rule: rule_id(rule).expect("rule"),
            subject: Slot::Value(subject),
            key: RowKey(vec![]),
            place: Place::Missing,
            columns: vec![EmittedColumn {
                name: ColumnName::from("span".to_owned()),
                value: Slot::Value(Cell::Span(ByteSpan {
                    start: 17.into(),
                    end: 23.into(),
                })),
            }],
        }
    }

    fn summarize_rows(reports: Vec<Vec<EmittedRow>>, dir: &Path) -> PassSummary {
        summarize_report(
            NativeBatch::default(),
            &PassMeta {
                pass_name: "publication",
                rules_loaded: 2,
                files_listed: 1,
                dump_unsorted_jsonl: Some(&dir.join("publication")),
                dump_jsonl: Some(&dir.join("sorted")),
                dump_dedup_jsonl: Some(&dir.join("dedup")),
            },
            PassTiming {
                effective_workers: 1,
                wall_ms: 0.0,
                cpu_ms: 0.0,
            },
            reports
                .into_iter()
                .map(|rows| {
                    Ok(QueryReport {
                        rows,
                        ..QueryReport::default()
                    })
                })
                .collect(),
            &[],
        )
        .expect("summarize reports")
    }

    #[test]
    fn publication_follows_sdk_reports_and_rows_before_sort_and_dedup() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let file = Cell::File(FilePath::from("lib.rs".to_owned()));
        let a = emitted_row("a", file.clone());
        let b = emitted_row("b", file);
        let summary = summarize_rows(vec![vec![b.clone(), a], vec![b]], tmp.path());
        let a = r#"{"rule":"a","file":"lib.rs","start":17,"end":23}"#;
        let b = r#"{"rule":"b","file":"lib.rs","start":17,"end":23}"#;
        for (name, digest, expected) in [
            (
                "publication",
                summary.sha256_unsorted,
                format!("{b}\n{a}\n{b}\n"),
            ),
            ("sorted", summary.sha256_all, format!("{a}\n{b}\n{b}\n")),
            ("dedup", summary.sha256_dedup, format!("{a}\n{b}\n")),
        ] {
            assert_eq!(
                fs::read_to_string(tmp.path().join(name)).expect("dump"),
                expected
            );
            assert_eq!(digest, format!("{:x}", Sha256::digest(expected.as_bytes())));
        }
    }

    #[test]
    fn every_row_preserves_cross_file_node_publication_order() {
        let root = tempfile::tempdir().expect("JSON corpus");
        for path in ["c.json", "a.json", "b.json"] {
            fs::write(root.path().join(path), "[1]").expect("write JSON");
        }
        // Read both sides of the join so it cannot become an existence check.
        // Each file has one number at the same span, so all three matches for
        // each left-hand node are identical, including the right-hand span.
        let query = r#"let numbers = select id, kind, span from "syntax-tree" where kind = "number";
let matches = select l.id as id, r.span as span from numbers as l join numbers as r on l.kind = r.kind;
emit matches subject "id" key("id");"#;
        let run = |workers| {
            let recorder = Recorder::default();
            let kit = TestKit::Record(recorder.clone());
            let runner = Runner::instrumented(
                build_registrations("3.10", kit.clone()).expect("registrations"),
                build_worker_pool(workers, kit).expect("pool"),
                MemoryBudget::Unbounded,
            );
            let report = runner
                .run(RunRequest {
                    root: root.path().to_owned(),
                    queries: vec![RyoQlQuery::try_from(query).expect("query")],
                    limit: RowLimit::from(100_usize),
                })
                .expect("run");
            // Cross-file publication uses NodeOrigin::InCell. Lint would keep only
            // one of the three rows per key, whereas Runner::run keeps every row.
            assert!(recorded_count(&recorder, "cross_file.evaluate.publish") > 0);
            assert!(report.unread.is_empty());
            assert_eq!(report.rows.len(), 9);
            let paths = ["a.json", "b.json", "c.json"];
            let mut file_ids = BTreeSet::new();
            let mut findings = Vec::new();
            for (path, copies) in paths.iter().zip(report.rows.as_chunks::<3>().0) {
                assert_eq!(copies[0], copies[1]);
                assert_eq!(copies[1], copies[2]);
                for row in copies {
                    let [
                        Slot::Value(Cell::Node(node)),
                        span @ Slot::Value(Cell::Span(_)),
                        ..,
                    ] = row.cells.as_slice()
                    else {
                        panic!("expected node and span in {row:?}");
                    };
                    assert_eq!(
                        node.file,
                        NodeFile::Known(FilePath::from((*path).to_owned()))
                    );
                    file_ids.insert(u64::from(node.id) >> 32);
                    findings.push(EmittedRow {
                        rule: rule_id("numbers").unwrap(),
                        subject: row.cells[0].clone(),
                        key: RowKey(vec![row.cells[0].clone()]),
                        place: Place::Missing,
                        columns: vec![EmittedColumn {
                            name: ColumnName::from("span".to_owned()),
                            value: span.clone(),
                        }],
                    });
                }
            }
            assert_eq!(file_ids.len(), 3);
            let dumps = tempfile::tempdir().unwrap();
            let summary = summarize_rows(vec![findings], dumps.path());
            assert_eq!(summary.canonical_findings, 9);
            assert_eq!(summary.canonical_dedup_findings, 3);
            let publication = fs::read_to_string(dumps.path().join("publication")).unwrap();
            // Identical trees give the number the same local position in each file.
            for (i, line) in publication.lines().enumerate() {
                let finding: serde_json::Value = serde_json::from_str(line).unwrap();
                let subject = Slot::Value(Cell::Node(CellNode {
                    id: 3_u64.into(),
                    file: NodeFile::Known(FilePath::from(paths[i / 3].to_owned())),
                }));
                assert_eq!(finding["file"], format!("{subject:?}"));
            }
            (publication, summary.sha256_unsorted, summary.sha256_all)
        };
        assert_eq!(run(1), run(10));
    }

    #[test]
    fn publication_masks_only_node_file_id_bits() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let digest = |id: u64, path: &str| {
            let node = Cell::Node(CellNode {
                id: id.into(),
                file: NodeFile::Known(FilePath::from(path.to_owned())),
            });
            let summary = summarize_rows(vec![vec![emitted_row("a", node)]], tmp.path());
            assert_eq!(summary.sha256_unsorted, summary.sha256_all);
            summary.sha256_unsorted
        };
        let original = digest(0x1234_5678_ffff_0001, "lib.rs");
        assert_eq!(original, digest(0xabcd_ef01_ffff_0001, "lib.rs"));
        assert_ne!(original, digest(0x1234_5678_7fff_0001, "lib.rs"));
        assert_ne!(original, digest(0x1234_5678_ffff_0001, "main.rs"));
    }

    #[test]
    fn append_harmless_comment_preserves_eol_and_empty() {
        assert_eq!(
            append_harmless_comment("fn main() {}\n", "// ryo-incremental-edit"),
            "fn main() {}\n// ryo-incremental-edit\n"
        );
        assert_eq!(
            append_harmless_comment("fn main() {}\r\n", "// ryo-incremental-edit"),
            "fn main() {}\r\n// ryo-incremental-edit\r\n"
        );
        assert_eq!(
            append_harmless_comment("fn main() {}", "// ryo-incremental-edit"),
            "fn main() {}\n// ryo-incremental-edit"
        );
        assert_eq!(
            append_harmless_comment("a = 1\r\nb = 2", "# ryo-incremental-edit"),
            "a = 1\r\nb = 2\r\n# ryo-incremental-edit"
        );
        assert_eq!(
            append_harmless_comment("", "# ryo-incremental-edit"),
            "# ryo-incremental-edit\n"
        );
    }

    #[test]
    fn incremental_comment_for_recognizes_source_extensions() {
        assert_eq!(
            incremental_comment_for("pkg/mod.py"),
            Some("# ryo-incremental-edit")
        );
        assert_eq!(
            incremental_comment_for("src/lib.rs"),
            Some("// ryo-incremental-edit")
        );
        assert_eq!(
            incremental_comment_for("src/app.tsx"),
            Some("// ryo-incremental-edit")
        );
        assert_eq!(incremental_comment_for("Cargo.lock"), None);
    }

    #[test]
    fn escape_glob_literal_matches_exact_metacharacter_path() {
        let plain = "src/compiler/checker.ts";
        assert_eq!(escape_glob_literal(plain), plain);

        let tricky = "src/a[1]{x}*?!.py";
        let escaped = escape_glob_literal(tricky);
        let glob = glob_of(&escaped).expect("escaped literal must parse as Glob");

        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(root.path().join("src")).expect("create src dir");
        fs::write(root.path().join("src/a1xfoo!.py"), "x = 1\n").expect("write decoy");
        fs::write(root.path().join(tricky), "x = 2\n").expect("write tricky");

        let request = QueryRequest {
            project_inputs: ProjectAuthorityInputs {
                repository: RepositorySource::FromCorpus,
                inventory: ClosedInventory::FromCorpus,
            },
            given_project_inventory: GivenProjectInventory::default(),
            source_language: SourceLanguage::Recognized,
            root: root.path().to_owned(),
            project_search_scope: ProjectSearchScope::Undeclared,
            rules: BTreeMap::from([(
                RuleId::try_from("match-file").expect("rule id"),
                NamedQuery {
                    query: RyoQlQuery::try_from(
                        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
                    )
                    .expect("query"),
                    applicability: QueryApplicability::Always,
                    parameters: BTreeMap::new(),
                    include: Vec::new(),
                    exclude: Vec::new(),
                    observations: Vec::new(),
                },
            )]),
            files: vec![glob],
            hosted: Vec::new(),
            corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(vec![
                FilePath::from("src/a1xfoo!.py".to_owned()),
                FilePath::from(tricky.to_owned()),
            ]))),
            beside: Vec::new(),
        };
        let summary = run_once(
            NativeBatch::default(),
            &PassMeta {
                pass_name: "match-file",
                rules_loaded: 1,
                files_listed: 2,
                dump_unsorted_jsonl: None,
                dump_jsonl: None,
                dump_dedup_jsonl: None,
            },
            "3.10",
            1,
            None,
            vec![request],
            TestKit::Off,
        )
        .expect("run glob match query");
        assert_eq!(summary.refused_error, None);
        assert_eq!(summary.rows_emitted, 1);
        let expected_line = format!(
            "{}\n",
            serde_json::to_string(&CanonicalFinding {
                rule: "match-file".to_owned(),
                file: tricky.to_owned(),
                start: 0,
                end: 0,
            })
            .expect("serialize expected finding")
        );
        let expected_digest = format!("{:x}", Sha256::digest(expected_line.as_bytes()));
        assert_eq!(summary.sha256_all, expected_digest);
    }

    #[test]
    fn every_supported_target_builds_tree_backed_registrations() {
        for target in [
            "3.7",
            "3.8",
            "3.9",
            "3.10",
            "python-target=3.10",
            "3.11",
            "3.12",
            "3.13",
            "latest",
        ] {
            let _registrations = super::build_registrations(target, TestKit::Off)
                .unwrap_or_else(|error| panic!("{target} registration failed: {error}"));
        }
        assert!(super::build_registrations("unknown", TestKit::Off).is_err());
    }

    fn recorded_count(kit: &Recorder, point: &str) -> usize {
        let snapshot = kit
            .snapshot()
            .expect("every worker closed its own instrumentation spans");
        snapshot
            .threads
            .values()
            .map(|thread| {
                thread
                    .points
                    .get(point)
                    .map_or(0_usize, |entry| usize::try_from(entry.calls).unwrap_or(0))
            })
            .sum()
    }

    fn build_disk_query_request(
        root: &Path,
        files: &[&str],
        rule: &str,
        query: &str,
    ) -> QueryRequest {
        QueryRequest {
            project_inputs: ProjectAuthorityInputs {
                repository: RepositorySource::FromCorpus,
                inventory: ClosedInventory::FromCorpus,
            },
            given_project_inventory: GivenProjectInventory::default(),
            source_language: SourceLanguage::Recognized,
            root: root.to_owned(),
            project_search_scope: ProjectSearchScope::Undeclared,
            rules: BTreeMap::from([(
                RuleId::try_from(rule).expect("rule id"),
                NamedQuery {
                    query: RyoQlQuery::try_from(query).expect("query"),
                    applicability: QueryApplicability::Always,
                    parameters: BTreeMap::new(),
                    include: Vec::new(),
                    exclude: Vec::new(),
                    observations: Vec::new(),
                },
            )]),
            files: Vec::new(),
            hosted: Vec::new(),
            corpus: Corpus::Disk(CorpusListing::Listed(PathList::from(
                files
                    .iter()
                    .map(|file| FilePath::from(String::from(*file)))
                    .collect::<Vec<_>>(),
            ))),
            beside: Vec::new(),
        }
    }

    fn disk_query_cached(
        root: &Path,
        files: &[&str],
        rule: &str,
        query: &str,
        cache_dir: &Path,
        kit: TestKit,
    ) -> PassSummary {
        let request = build_disk_query_request(root, files, rule, query);
        let summary = run_once(
            NativeBatch::default(),
            &PassMeta {
                pass_name: rule,
                rules_loaded: 1,
                files_listed: files.len(),
                dump_unsorted_jsonl: None,
                dump_jsonl: None,
                dump_dedup_jsonl: None,
            },
            "3.10",
            2,
            Some(cache_dir),
            vec![request],
            kit,
        )
        .expect("run disk query");
        assert_eq!(summary.refused_error, None);
        assert_eq!(
            (summary.unknowns, summary.unread, summary.skipped),
            (0, 0, 0)
        );
        summary
    }

    fn list_runner_manifest(cache_dir: Option<&Path>) -> (PassSummary, Recorder) {
        let kit = Recorder::default();
        // Cargo can reuse this test binary after the previous scratch manifest has gone.
        let root = std::env::current_dir().expect("Cargo runs tests in the package directory");
        let files = &["Cargo.toml"];
        let request = build_disk_query_request(
            &root,
            files,
            "list-files",
            "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
        );
        let meta = PassMeta {
            pass_name: "list-files",
            rules_loaded: 1,
            files_listed: files.len(),
            dump_unsorted_jsonl: None,
            dump_jsonl: None,
            dump_dedup_jsonl: None,
        };
        let summary = run_once(
            NativeBatch::default(),
            &meta,
            "3.10",
            2,
            cache_dir,
            vec![request],
            TestKit::Record(kit.clone()),
        )
        .expect("run list_runner_manifest");
        assert_eq!(summary.refused_error, None);
        assert_eq!(
            (summary.unknowns, summary.unread, summary.skipped),
            (0, 0, 0)
        );
        assert_eq!(summary.rows_emitted, 1);
        (summary, kit)
    }

    // Each scheduled slot opens one scratch space, then takes zero or more shards
    // from the shared queue. In this fixture each shard contains one JSON file.
    fn syntax_worker_jobs(worker: &ThreadSnapshot) -> Result<u64, &'static str> {
        let calls = |name| worker.points.get(name).map_or(0, |point| point.calls);
        let jobs = calls("scheduler.job");
        if jobs != calls("execute.open") {
            return Err("each scheduler job must open scan scratch");
        }
        let walks = calls("language.walk");
        if walks > 0 && jobs == 0 {
            return Err("walk outside a scheduler job");
        }
        if let Some(shards) = worker.points.get("query.query.job")
            && shards.counts.get("rows_in") != Some(&shards.calls)
        {
            return Err("expected one file per shard");
        }
        if calls("query.query.job") != walks {
            return Err("expected one walk per scanned file");
        }
        Ok(jobs)
    }

    #[test]
    fn one_worker_can_drain_both_shards_while_another_opens_only_scratch() {
        let mut idle = ThreadSnapshot::default();
        for name in ["scheduler.job", "execute.open"] {
            idle.points.entry(name).or_default().calls = 1;
        }
        let mut busy = idle.clone();
        let shards = busy.points.entry("query.query.job").or_default();
        shards.calls = 2;
        shards.counts.insert("rows_in", 2);
        busy.points.entry("language.walk").or_default().calls = 2;
        assert_eq!(syntax_worker_jobs(&idle), Ok(1));
        assert_eq!(syntax_worker_jobs(&busy), Ok(1));

        for name in [
            "scheduler.job",
            "execute.open",
            "query.query.job",
            "language.walk",
        ] {
            let mut incomplete = busy.clone();
            incomplete.points.remove(name);
            assert!(syntax_worker_jobs(&incomplete).is_err(), "{name}");
        }
        busy.points
            .get_mut("query.query.job")
            .expect("two registered file shards")
            .counts
            .clear();
        assert!(syntax_worker_jobs(&busy).is_err());
    }

    #[test]
    fn syntax_workers_report_to_the_supplied_recorder_without_changing_the_answer() {
        use instrumentation::recording::Recorder;
        let root = tempfile::tempdir().expect("syntax corpus");
        let recorded = tempfile::tempdir().expect("recorded cache");
        let disabled = tempfile::tempdir().expect("unrecorded cache");
        let query = r#"let s = select file, span from "syntax-tree" where kind = "number";
emit s subject "file" key("span");"#;
        let files = &["one.json", "two.json"];
        fs::write(root.path().join(files[0]), "[1]").expect("first file");
        fs::write(root.path().join(files[1]), "[2]").expect("second file");

        let first = "{\"rule\":\"json-syntax\",\"file\":\"one.json\",\"start\":1,\"end\":2}\n";
        let added = "{\"rule\":\"json-syntax\",\"file\":\"one.json\",\"start\":3,\"end\":4}\n";
        let second = "{\"rule\":\"json-syntax\",\"file\":\"two.json\",\"start\":1,\"end\":2}\n";
        for phase in ["cold", "warm", "edit"] {
            let expected = if phase == "edit" {
                fs::write(root.path().join(files[0]), "[1,3]").expect("edit one file");
                [first, added, second].concat()
            } else {
                [first, second].concat()
            };
            let kit = Recorder::default();
            let plain = disk_query_cached(
                root.path(),
                files,
                "json-syntax",
                query,
                disabled.path(),
                TestKit::Off,
            );
            let measured = disk_query_cached(
                root.path(),
                files,
                "json-syntax",
                query,
                recorded.path(),
                TestKit::Record(kit.clone()),
            );
            let digest = format!("{:x}", Sha256::digest(expected.as_bytes()));
            for answer in [&plain, &measured] {
                assert_eq!(answer.rows_emitted, expected.lines().count(), "{phase}");
                assert_eq!(answer.sha256_all, digest, "{phase}");
                assert_eq!(answer.sha256_dedup, digest, "{phase}");
            }

            let snapshot = kit.snapshot().expect("every worker closed its own spans");
            let caller = std::thread::current().id();
            let root_points = &snapshot.threads[&caller].points;
            assert_eq!(root_points["sdk.linter.lint"].counts["rows_out"], 1);
            assert_eq!(root_points["scheduler.on_owner"].outcomes["ran"], 1);
            let mut bytes = 0;
            let mut walks = 0;
            let mut reads = 0;
            let mut jobs = 0;
            let mut scheduled = 0;
            let mut routed = 0;
            // The SDK caps the two requested workers at host parallelism.
            let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(2) as u64);
            for (thread, worker) in &snapshot.threads {
                let points = &worker.points;
                if let Some(cache) = points.get("cache.read") {
                    let outcome = if phase == "cold" { "empty" } else { "loaded" };
                    reads += cache.outcomes[outcome];
                }
                let calls = points.get("language.walk").map_or(0, |walk| walk.calls);
                let worker_jobs = syntax_worker_jobs(worker)
                    .unwrap_or_else(|reason| panic!("{phase} {thread:?} {reason}"));
                if worker_jobs > 0 {
                    assert_ne!(*thread, caller, "{phase}");
                }
                jobs += worker_jobs;
                if let Some(route) = points.get("query.query.route") {
                    routed += route.counts["rows_out"];
                }
                if let Some(spread) = points.get("scheduler.spread") {
                    assert_eq!(spread.counts["workers_out"], workers, "{phase}");
                    assert_eq!(spread.outcomes["ran"], spread.calls, "{phase}");
                    scheduled += spread.counts["jobs_in"];
                }
                for point in [
                    "json.walk.syntax",
                    concat!(
                        "ryo_json::outbound::syntax::adapters::jsonc_parser::adapter::",
                        "SyntaxJsoncParserAdapter.read"
                    ),
                    "language.source.prefix",
                    "tree.write.present",
                    "language.token_words",
                    "language.fill.syntax_tree",
                    "execute.scan.fill",
                ] {
                    let observed = points.get(point).map_or(0, |span| span.calls);
                    assert_eq!(observed, calls, "{phase} {thread:?} {point}");
                }
                if calls == 0 {
                    continue;
                }
                assert_ne!(*thread, caller, "{phase}");
                assert_eq!(points["language.walk"].outcomes["walked"], calls);
                assert!(points["symbols.intern"].calls > 0);
                walks += calls;
                bytes += points["language.source.prefix"].counts["bytes"];
            }
            assert_eq!(reads, 1, "{phase}");
            assert_eq!(jobs, scheduled, "{phase}");
            assert_eq!(routed, walks, "{phase}");
            assert_eq!(scheduled, workers.min(routed), "{phase}");
            match phase {
                "cold" => assert_eq!((walks, bytes), (2, 6)),
                "warm" => assert_eq!((walks, bytes), (0, 0)),
                // The edited file must be read. The unchanged file may be reused.
                _ => assert!(matches!((walks, bytes), (1, 5) | (2, 8))),
            }
        }
    }

    #[test]
    fn run_once_reports_scheduler_and_discard_cache_on_the_supplied_kit() {
        let (_, kit) = list_runner_manifest(None);
        assert!(recorded_count(&kit, "scheduler.on_owner") > 0);
        assert_eq!(recorded_count(&kit, "cache.read"), 1);
        assert_eq!(recorded_count(&kit, "cache.keep"), 0);
    }

    #[test]
    fn run_once_reports_cold_and_warm_file_cache_operations_on_each_pass_kit() {
        let dir = std::env::temp_dir().join(format!("ryo-gate-cache-{}", std::process::id()));
        fs::create_dir(&dir).expect("fresh cache directory");
        let (cold, first) = list_runner_manifest(Some(&dir));
        let (warm, second) = list_runner_manifest(Some(&dir));
        fs::remove_dir_all(&dir).expect("remove test cache");
        assert_eq!(cold.sha256_all, warm.sha256_all);
        assert_eq!(recorded_count(&first, "cache.read"), 1);
        assert_eq!(recorded_count(&first, "cache.keep"), 1);
        assert_eq!(recorded_count(&second, "cache.read"), 1);
        assert_eq!(recorded_count(&second, "cache.read.decode"), 1);
        assert_eq!(recorded_count(&second, "cache.keep"), 0);
    }
}

/// Exercise parser through publication with a registered production provider.
mod structural {
    use super::*;
    use ryo_engine::direct_match::{
        self,
        concepts::compiler::interface::CompilerServicePort as _,
        interface::DirectMatchServicePort,
    };
    use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
    use ryo_language::walk::concepts::{
        policy::interface::PolicyServicePort,
        syntax_tree_provider::interface::SyntaxTreeProviderServicePort,
    };
    use ryo_plan::pattern_plan::{self, interface::PatternPlanServicePort as _};
    use ryo_relations::description::types::{
        FieldWord, FixedName, KindVocabulary, KindWord, LanguageName,
    };
    use ryo_ryoql::{pattern, query_tokens};

    macro_rules! stream_registration {
        ($register:ident, $adapter:ident, |$observer:ident, $words:ident, $cells:ident, $terms:ident| ($source:expr, $diagnostics:expr, $relations:expr)) => {
            fn $register<K: Instruments>(kit: K) -> Result<(
                Arc<impl NumberedServicePort<Worker: SyntaxTreeProviderServicePort + PolicyServicePort>>,
                LanguageName,
            ), String> {
                let mut selected_walk = None;
                LanguageRegistrations::instrumented(kit)
                    .with_connections(|wiring| -> Result<_, FixedNamesError> {
                        let kit = wiring.kit().clone();
                        let $words = wiring.dictionaries().clone();
                        let lookup = TreesServicePort::lookup(wiring.trees()).clone();
                        let $cells = wiring.cells();
                        let $terms = wiring.terms();
                        let selected = ryo_language::factory::new(
                            kit.clone(),
                            move || ProjectDependencies {
                                files: files::factory::new(kit.clone()),
                                context: project_context::factory::new(kit.clone()),
                            },
                            move |$observer: K| TextRoles {
                                dictionaries: $words.clone(),
                                lookup: lookup.clone(),
                                cells: $cells.clone(),
                                source: $source,
                                diagnostics: $diagnostics,
                                relations: $relations,
                            },
                        );
                        let connection = $adapter::factory::new(
                            selected,
                            wiring.dictionaries().clone(),
                            wiring.cells(),
                            wiring.catalog(),
                            wiring.description(),
                            &wiring.registrar(),
                        )?;
                        selected_walk = Some((
                            connection.as_ref().walk.clone(),
                            connection.as_ref().identity.name.clone(),
                        ));
                        Ok(vec![connection])
                    })
                    .map_err(|error| format!("register {} {error:?}", stringify!($adapter)))?;
                selected_walk.ok_or_else(|| format!("{} registration missing", stringify!($adapter)))
            }
        };
    }

    stream_registration!(register_rust, ryo_rust, |observer, words, cells, terms| (
        (),
        (),
        {
            let reads = element_reads::factory::new(observer.clone());
            let syms = symbol_table::factory::new(terms.clone(), observer.clone());
            let index = keys::factory::new(observer.clone());
            ExpansionRoles {
                elements: reads.clone(),
                decoded: decoded::factory::new(observer.clone()),
                symbols: syms.clone(),
                names: names::factory::new(syms.clone(), observer.clone()),
                builders: builders::factory::new(observer.clone(), reads.clone(), syms),
                expansion_marks: expansion_marks::factory::new(observer.clone(), reads),
                shapes: shapes::factory::new(observer.clone(), index.clone()),
                index,
            }
        }
    ));

    stream_registration!(
        register_typescript,
        ryo_typescript,
        |observer, words, cells, terms| (
            default_source_trees(observer.clone(), terms.clone()),
            diagnostics::factory::new(observer.clone(), words.clone(), cells.clone()),
            FlowRoles {
                terms: terms.clone(),
                flow_words: flow::factory::new(observer.clone()),
                keys: keys::factory::new(observer.clone()),
                flow_source: default_source_trees(observer.clone(), terms.clone()),
                decoded: decoded::factory::new(observer),
            }
        )
    );

    fn register_python<K: Instruments>(
        kit: K,
        target: PythonTargetVersion,
    ) -> Result<
        (
            Arc<impl NumberedServicePort<Worker: SyntaxTreeProviderServicePort + PolicyServicePort>>,
            LanguageName,
        ),
        String,
    > {
        let mut selected_walk = None;
        let py_settings = Settings::new(target);
        LanguageRegistrations::instrumented(kit)
            .with_connections(|wiring| -> Result<_, FixedNamesError> {
                let kit = wiring.kit().clone();
                let words = wiring.dictionaries().clone();
                let lookup = TreesServicePort::lookup(wiring.trees()).clone();
                let cells = wiring.cells();
                let terms = wiring.terms();
                let selected = ryo_language::factory::new(
                    kit.clone(),
                    move || ProjectDependencies {
                        files: files::factory::new(kit.clone()),
                        context: project_context::factory::new(kit.clone()),
                    },
                    move |observer: K| TextRoles {
                        dictionaries: words.clone(),
                        lookup: lookup.clone(),
                        cells: cells.clone(),
                        source: ReaderRoles {
                            terms: terms.clone(),
                            selector: ryo_language::walk::factory::new(observer.clone()),
                        },
                        diagnostics: diagnostics::factory::new(observer, words.clone(), cells.clone()),
                        relations: py_settings,
                    },
                );
                let connection = ryo_python::factory::new(
                    selected,
                    wiring.dictionaries().clone(),
                    wiring.cells(),
                    wiring.catalog(),
                    wiring.description(),
                    &wiring.registrar(),
                )?;
                selected_walk = Some((
                    connection.as_ref().walk.clone(),
                    connection.as_ref().identity.name.clone(),
                ));
                Ok(vec![connection])
            })
            .map_err(|error| format!("register ryo_python {error:?}"))?;
        selected_walk.ok_or_else(|| "ryo_python registration missing".to_owned())
    }

    fn vocabulary(
        worker: &impl SyntaxTreeProviderServicePort,
        language: LanguageName,
    ) -> KindVocabulary {
        let grammar = worker.grammar();
        KindVocabulary {
            grammar: grammar.grammar,
            roots: grammar
                .roots
                .iter()
                .map(|root| KindWord::from(<&str>::from(*root).to_owned()))
                .collect(),
            language,
            kinds: grammar
                .kinds
                .0
                .iter()
                .map(|kind| KindWord::from(<&str>::from(*kind).to_owned()))
                .collect(),
            fields: grammar
                .fields
                .0
                .iter()
                .map(|field| FieldWord::from(<&str>::from(*field).to_owned()))
                .collect(),
            fixed: grammar
                .fixed
                .0
                .iter()
                .map(|word| FixedName::from(<&str>::from(*word).to_owned()))
                .collect(),
        }
    }

    pub(super) fn run<K: Instruments>(
        cli: &Cli,
        request: &QueryRequest,
        kit: K,
    ) -> Result<NativeBatch, String> {
        match cli.mode.as_str() {
            "typescript" => run_pack(
                cli,
                request,
                kit.clone(),
                register_typescript(kit)?,
                cli.typescript_pack
                    .as_deref()
                    .ok_or("missing --typescript-pack")?,
                "typescript/oxlint",
            ),
            "python" => run_pack(
                cli,
                request,
                kit.clone(),
                register_python(kit, python_target(&cli.py_target)?.0)?,
                cli.python_pack
                    .as_deref()
                    .ok_or("missing --python-pack")?,
                "python/ruff",
            ),
            "rust" | "mixed-single" | "mixed-batch" => run_pack(
                cli,
                request,
                kit.clone(),
                register_rust(kit)?,
                cli.rust_pack.as_deref().ok_or("missing --rust-pack")?,
                "rust/clippy",
            ),
            mode => Err(format!("unknown structural mode {mode}")),
        }
    }

    fn run_pack<
        K: Instruments,
        W: NumberedServicePort<Worker: SyntaxTreeProviderServicePort + PolicyServicePort>,
    >(
        cli: &Cli,
        request: &QueryRequest,
        kit: K,
        (walk, language): (Arc<W>, LanguageName),
        pack: &Path,
        prefix: &str,
    ) -> Result<NativeBatch, String> {
        let Corpus::Disk(CorpusListing::Listed(paths)) = &request.corpus else {
            return Err("structural execution requires listed inputs".into());
        };
        let mut paths: Vec<_> = paths.0.iter().map(AsRef::as_ref).collect();
        if !request.files.is_empty() {
            paths.retain(|path| {
                request
                    .beside
                    .iter()
                    .any(|source| source.path.as_ref() == *path)
            });
        }
        if cli.workers == 0 {
            return Err("workers must be positive".into());
        }
        let workers = cli.workers.min(paths.len().max(1));
        let overrides = cli
            .request_json
            .as_ref()
            .map(|path| -> Result<BenchRequestJson, String> {
                serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())
            })
            .transpose()?;
        let mut library = pattern::types::PatternLibrary::default();
        for (name, path) in module_paths(
            pack,
            overrides.as_ref().and_then(|r| r.query_modules.as_ref()),
            Some(prefix),
        )? {
            let file = pack.join(path);
            library.0.insert(
                name.into(),
                fs::read_to_string(&file)
                    .map_err(|err| format!("{} {err}", file.display()))?
                    .into(),
            );
        }
        let start = Instant::now();
        let cpu = ProcessTime::now();
        let worker = walk.try_worker().map_err(|e| format!("{e:?}"))?;
        let vocab = vocabulary(&worker, language);
        let planner = pattern_plan::factory::new(
            pattern::factory::new(
                query_tokens::factory::new(kit.clone()),
                library,
                kit.clone(),
            ),
            kit.clone(),
        );
        let mut owners = Vec::new();
        let mut plans = Vec::new();
        for (rule, query) in &request.rules {
            let text = <&str>::from(query.query.root_text());
            plans.push(
                planner
                    .lower(text.into(), &vocab, worker.grammar().node_kinds)
                    .map_err(|err| format!("{rule}: {err:?}"))?,
            );
            owners.push(rule.to_string());
        }
        let program = direct_match::concepts::compiler::factory::new(kit.clone())
            .compile(&vocab.grammar, &plans)
            .map_err(|err| format!("compile {err:?}"))?;
        let profile_ryoql = cli.profile_ryoql;
        let execute = |next: &AtomicUsize|
         -> Result<
            (
                Vec<(usize, Vec<CanonicalFinding>)>,
                usize,
                Option<ryo_engine::direct_match::schema::ExecutionProfile>,
                Vec<(String, f64, usize, usize, usize)>,
            ),
            String,
        > {
            let worker = walk.try_worker().map_err(|e| format!("{e:?}"))?;
            let mut executor = direct_match::factory::new(
                &worker,
                &worker,
                direct_match::concepts::matcher::factory::new(kit.clone()),
                direct_match::concepts::evaluator::factory::new(
                    kit.clone(),
                    direct_match::concepts::flow_reachability::factory::new(kit.clone()),
                ),
                kit.clone(),
            );
            let mut run_prof = profile_ryoql
                .then(|| ryo_engine::direct_match::schema::ExecutionProfile::from(&program));
            let mut file_stats: Vec<(String, f64, usize, usize, usize)> = Vec::new();
            let mut chunks = Vec::new();
            let mut refused = 0;
            const CHUNK: usize = 8;
            loop {
                let lo = next.fetch_add(CHUNK, Ordering::Relaxed);
                if lo >= paths.len() {
                    break;
                }
                let hi = (lo + CHUNK).min(paths.len());
                let mut chunk_findings = Vec::new();
                for &file in &paths[lo..hi] {
                    let disk;
                    let bytes = if let Some(edited) = request
                        .beside
                        .iter()
                        .find(|source| source.path.as_ref() == file)
                    {
                        edited.text.0.as_bytes()
                    } else {
                        disk =
                            fs::read(request.root.join(file)).map_err(|e| format!("{file}: {e}"))?;
                        &disk
                    };
                    let raw = if let Some(prof) = run_prof.as_mut() {
                        let t0 = Instant::now();
                        let n0 = prof.nodes_visited.0;
                        let d0 = prof.anchor_dispatches.0;
                        let h0 = prof.structural_hits.0;
                        let res =
                            executor.execute_profiled(&program, file.into(), bytes.into(), prof);
                        let dt_ms = t0.elapsed().as_secs_f64() * 1_000.0;
                        file_stats.push((
                            file.to_owned(),
                            dt_ms,
                            prof.nodes_visited.0 - n0,
                            prof.anchor_dispatches.0 - d0,
                            prof.structural_hits.0 - h0,
                        ));
                        res
                    } else {
                        executor.execute(&program, file.into(), bytes.into())
                    };
                    let hits = match raw {
                        Ok(hits) => hits,
                        Err(ryo_language::connection::errors::WalkError::Rejected) => {
                            refused += 1;
                            continue;
                        }
                        Err(error) => return Err(format!("{file}: {error:?}")),
                    };
                    for hit in hits {
                        chunk_findings.push(CanonicalFinding {
                            rule: owners[hit.rule.0].clone(),
                            file: file.to_owned(),
                            start: hit.start.0,
                            end: hit.end.0,
                        });
                    }
                }
                if !chunk_findings.is_empty() {
                    chunks.push((lo, chunk_findings));
                }
            }
            Ok((chunks, refused, run_prof, file_stats))
        };
        let next = AtomicUsize::new(0);
        let mut total_prof = profile_ryoql
            .then(|| ryo_engine::direct_match::schema::ExecutionProfile::from(&program));
        let mut all_file_stats: Vec<(String, f64, usize, usize, usize)> = Vec::new();
        let (findings, refused) = if workers == 1 {
            let (chunks, refused, prof, stats) = execute(&next)?;
            if let (Some(total), Some(part)) = (total_prof.as_mut(), prof.as_ref()) {
                *total += part;
            }
            all_file_stats = stats;
            let mut rows = Vec::new();
            for (_lo, hits) in chunks {
                rows.extend(hits);
            }
            (rows, refused)
        } else {
            std::thread::scope(|scope| -> Result<_, String> {
                let jobs: Vec<_> = (0..workers)
                    .map(|_| {
                        let task = &execute;
                        let cursor = &next;
                        scope.spawn(move || task(cursor))
                    })
                    .collect();
                let mut all_chunks = Vec::new();
                let mut refused = 0;
                for job in jobs {
                    let (chunks, count, prof, stats) = job.join().map_err(|_| "worker panic")??;
                    all_chunks.extend(chunks);
                    refused += count;
                    if let (Some(total), Some(part)) = (total_prof.as_mut(), prof.as_ref()) {
                        *total += part;
                    }
                    all_file_stats.extend(stats);
                }
                all_chunks.sort_by_key(|(lo, _)| *lo);
                let mut rows = Vec::new();
                for (_lo, hits) in all_chunks {
                    rows.extend(hits);
                }
                Ok((rows, refused))
            })?
        };
        if let Some(total_prof) = total_prof.as_ref() {
            let sp = &program.profile;
            eprintln!(
                "[RYOQL EXPLAIN] rules={} clauses={} screened={} unscreened={} token_roots={} keyed_sibs={} unkeyed_sibs={} descendants={} ancestors={} cfg={} max_anchor_fanout={} pushed_facts={} unpushed_facts={}",
                sp.rules.0,
                sp.clauses.0,
                sp.screened_clauses.0,
                sp.unscreened_clauses.0,
                sp.token_root_clauses.0,
                sp.keyed_sibling_edges.0,
                sp.unkeyed_sibling_edges.0,
                sp.descendant_edges.0,
                sp.ancestor_edges.0,
                sp.cfg_needing_clauses.0,
                sp.max_anchor_fanout.0,
                sp.pushed_fact_predicates.0,
                sp.unpushed_fact_predicates.0
            );
            let fanout_summary: Vec<String> = sp
                .high_fanout_kinds
                .iter()
                .map(|f| {
                    let name = vocab
                        .kinds
                        .get(usize::from(u16::from(f.kind)))
                        .map_or("?", |k| k.as_ref());
                    format!("{name}:{}", f.clauses.0)
                })
                .collect();
            eprintln!("[RYOQL EXPLAIN] high_fanout_kinds: {:?}", fanout_summary);
            let names = |idxs: &[ryo_engine::direct_match::schema::RuleOrdinal]| -> Vec<&str> {
                idxs.iter().map(|i| owners[i.0].as_str()).collect()
            };
            eprintln!(
                "[RYOQL EXPLAIN] unscreened_rules({}): {:?}",
                sp.unscreened_rules.len(),
                names(&sp.unscreened_rules)
            );
            eprintln!(
                "[RYOQL EXPLAIN] token_root_rules({}): {:?}",
                sp.token_root_rules.len(),
                names(&sp.token_root_rules)
            );
            eprintln!(
                "[RYOQL EXPLAIN] unkeyed_sib_rules({}): {:?}",
                sp.unkeyed_sibling_rules.len(),
                names(&sp.unkeyed_sibling_rules)
            );
            eprintln!(
                "[RYOQL EXPLAIN] descendant_rules({}): {:?}",
                sp.descendant_rules.len(),
                names(&sp.descendant_rules)
            );
            eprintln!(
                "[RYOQL EXPLAIN] cfg_rules({}): {:?}",
                sp.cfg_rules.len(),
                names(&sp.cfg_rules)
            );
            eprintln!(
                "[RYOQL EXEC] files_seen={} screened_out={} parsed={} nodes={} dispatches={} hits={} emitted={}",
                total_prof.files_seen.0,
                total_prof.files_screened_out.0,
                total_prof.files_parsed.0,
                total_prof.nodes_visited.0,
                total_prof.anchor_dispatches.0,
                total_prof.structural_hits.0,
                total_prof.emitted_hits.0
            );
            let mut ranked: Vec<(usize, usize, usize, usize)> = (0..owners.len())
                .map(|i| {
                    (
                        i,
                        total_prof.per_rule_dispatches[i].0,
                        total_prof.per_rule_hits[i].0,
                        total_prof.per_rule_emitted[i].0,
                    )
                })
                .collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            eprintln!("[RYOQL TOP RULES BY DISPATCHES]");
            for (i, d, h, e) in ranked.into_iter().take(15) {
                let rp = sp.rule_profiles[i];
                eprintln!(
                    "  {:52} dispatches={:8} hits={:7} emitted={:5} clauses={:2} unkeyed_sib={} desc={} anc={} sem={} cfg={}",
                    owners[i],
                    d,
                    h,
                    e,
                    rp.clauses.0,
                    rp.unkeyed_sibling_edges.0,
                    rp.descendant_edges.0,
                    rp.ancestor_edges.0,
                    rp.semantic_conditions.0,
                    rp.flow_conditions.0
                );
            }
            let w = total_prof.walk;
            let dfs_ns = w.total_walk_ns.saturating_sub(w.visitor_ns);
            eprintln!(
                "[RYOQL WALK DECOMPOSITION] total={:.1}ms  dfs={:.1}ms  preload={:.1}ms  hot_gate={:.1}ms  match_root={:.1}ms  token_roots={:.1}ms",
                w.total_walk_ns as f64 / 1e6,
                dfs_ns as f64 / 1e6,
                w.preload_ns as f64 / 1e6,
                w.hot_gate_ns as f64 / 1e6,
                w.match_root_ns as f64 / 1e6,
                w.token_root_ns as f64 / 1e6,
            );
            eprintln!(
                "[RYOQL MATCHER DECOMPOSITION] local={:.1}ms  child={:.1}ms  desc={:.1}ms  anc={:.1}ms  sib={:.1}ms  keyed_sib={:.1}ms",
                w.matcher.local_ns as f64 / 1e6,
                w.matcher.child_ns as f64 / 1e6,
                w.matcher.desc_ns as f64 / 1e6,
                w.matcher.anc_ns as f64 / 1e6,
                w.matcher.sib_ns as f64 / 1e6,
                w.matcher.keyed_sib_ns as f64 / 1e6,
            );
            let mut rule_time_ranked: Vec<(usize, u64, usize, usize)> = (0..owners.len())
                .map(|i| {
                    (
                        i,
                        total_prof.per_rule_ns.get(i).copied().unwrap_or(0),
                        total_prof.per_rule_dispatches.get(i).map_or(0, |c| c.0),
                        total_prof.per_rule_hits.get(i).map_or(0, |c| c.0),
                    )
                })
                .filter(|(_, ns, _, _)| *ns > 0)
                .collect();
            rule_time_ranked.sort_by(|a, b| b.1.cmp(&a.1));
            eprintln!("[RYOQL TOP RULES BY TIME]");
            for (i, ns, d, h) in rule_time_ranked.into_iter().take(15) {
                eprintln!(
                    "  {:52} time={:7.1}ms  dispatches={:8} hits={:7}",
                    owners[i],
                    ns as f64 / 1e6,
                    d,
                    h
                );
            }
            let mut clause_time_ranked: Vec<(usize, u64, usize, usize)> = (0..sp.clause_owners.len())
                .map(|ci| {
                    (
                        ci,
                        total_prof.per_clause_ns.get(ci).copied().unwrap_or(0),
                        total_prof.per_clause_dispatches.get(ci).map_or(0, |c| c.0),
                        total_prof.per_clause_hits.get(ci).map_or(0, |c| c.0),
                    )
                })
                .filter(|(_, ns, _, _)| *ns > 0)
                .collect();
            clause_time_ranked.sort_by(|a, b| b.1.cmp(&a.1));
            eprintln!("[RYOQL TOP CLAUSES BY TIME]");
            for (ci, ns, d, h) in clause_time_ranked.into_iter().take(15) {
                let co = sp.clause_owners[ci];
                eprintln!(
                    "  {:46} clause#{:<2} time={:7.1}ms  dispatches={:8} hits={:7}",
                    owners[co.rule.0],
                    co.clause_in_rule.0,
                    ns as f64 / 1e6,
                    d,
                    h
                );
            }
            let mut clause_ranked: Vec<(usize, usize, usize)> = (0..sp.clause_owners.len())
                .map(|ci| {
                    (
                        ci,
                        total_prof.per_clause_hits.get(ci).map_or(0, |c| c.0),
                        total_prof.per_clause_dispatches.get(ci).map_or(0, |c| c.0),
                    )
                })
                .filter(|(_, h, d)| *h > 0 || *d > 0)
                .collect();
            clause_ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
            eprintln!("[RYOQL TOP CLAUSES BY HITS]");
            for (ci, h, d) in clause_ranked.into_iter().take(15) {
                let co = sp.clause_owners[ci];
                eprintln!(
                    "  {:46} clause#{:<2} hits={:8} dispatches={:8}",
                    owners[co.rule.0], co.clause_in_rule.0, h, d
                );
            }
            all_file_stats.sort_by(|a, b| b.1.total_cmp(&a.1));
            eprintln!("[RYOQL TOP FILES BY WALL_MS]");
            for (path, ms, nodes, d, h) in all_file_stats.iter().take(10) {
                eprintln!(
                    "  {:8.2}ms  nodes={:7} dispatches={:8} hits={:7}  {}",
                    ms, nodes, d, h, path
                );
            }
            all_file_stats.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| b.1.total_cmp(&a.1)));
            eprintln!("[RYOQL TOP FILES BY HITS]");
            for (path, ms, nodes, d, h) in all_file_stats.iter().take(10) {
                eprintln!(
                    "  hits={:8} {:8.2}ms  nodes={:7} dispatches={:8}  {}",
                    h, ms, nodes, d, path
                );
            }
        }
        Ok(NativeBatch {
            workers,
            files: paths.len(),
            refused,
            findings,
            wall_ms: start.elapsed().as_secs_f64() * 1000.,
            cpu_ms: cpu.elapsed().as_secs_f64() * 1000.,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use ryo_language::SyntaxProperty;
        use ryo_language::author::types::ByteSlice;
        use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
        use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
        use ryo_language::walk::concepts::syntax_stream::schema::{
            Disposition, SuppressionRequest,
        };
        use std::cell::Cell;

        #[test]
        fn json_text_root_forbids_direct_and_expanded_ancestor_scans() {
            let kit = ExclusiveProfiler::default();
            let planner = pattern_plan::factory::new(
                pattern::factory::new(
                    query_tokens::factory::new(kit.clone()),
                    Default::default(),
                    kit.clone(),
                ),
                kit,
            );
            let vocabulary = KindVocabulary {
                grammar: Vec::new(),
                language: LanguageName::from("json".to_owned()),
                roots: vec![KindWord::from("json-text".to_owned())],
                kinds: ["json-text", "member"]
                    .map(|name| KindWord::from(name.to_owned()))
                    .to_vec(),
                fields: vec![],
                fixed: vec![],
            };
            for query in [
                r#"match x: member { ancestor "json-text" { contains member } }; emit x;"#,
                r#"pattern scope = "json-text" { contains member }; match x: member { ancestor @scope }; emit x;"#,
                r#"pattern scope = "json-text"; match x: member { ancestor @scope { contains member } }; emit x;"#,
            ] {
                assert!(
                    matches!(
                        planner.lower(query.into(), &vocabulary, 2_usize.into()),
                        Err(pattern_plan::types::PatternFault::Element)
                    ),
                    "{query}"
                );
            }
        }

        fn probe_tree_expr_fact<W: SyntaxTreeProviderServicePort>(
            worker: &W,
            file: &str,
            source: &str,
            property: SyntaxProperty,
        ) -> SyntaxValue {
            use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
            use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeSessionServicePort as _;
            use ryo_language::walk::concepts::tree_consumer::interface::{
                TreeConsumerServicePort, TreeWalkServicePort,
            };
            struct Probe {
                property: SyntaxProperty,
                target_start: u32,
                target_end: u32,
                value: SyntaxValue,
            }
            struct ProbeWalk<'a, T>(&'a mut Probe, &'a T);
            impl TreeConsumerServicePort for Probe {
                fn finish_unreported(&mut self) {}
                type Walk<'a, T: SyntaxTreeServicePort + 'a>
                    = ProbeWalk<'a, T>
                where
                    Self: 'a;
            }
            impl<'a, T: SyntaxTreeServicePort> From<(&'a mut Probe, &'a T)> for ProbeWalk<'a, T> {
                fn from((probe, tree): (&'a mut Probe, &'a T)) -> Self {
                    Self(probe, tree)
                }
            }
            impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ProbeWalk<'_, T> {
                fn run(&mut self) -> Result<(), WalkError> {
                    let Self(probe, tree) = self;
                    let mut stack = vec![tree.root()];
                    let mut children = Vec::new();
                    while let Some(node) = stack.pop() {
                        let facts = tree.node(node);
                        let start = u32::from(facts.span.start);
                        let end = u32::from(facts.span.end);
                        if start == probe.target_start && end == probe.target_end {
                            let val = tree.fact(node, probe.property)?;
                            if val != SyntaxValue::Absent {
                                probe.value = val;
                                return Ok(());
                            }
                        }
                        if start <= probe.target_start && probe.target_end <= end {
                            children.clear();
                            tree.children(node, &mut children);
                            for child in children.iter().rev().copied() {
                                stack.push(child);
                            }
                        }
                    }
                    Ok(())
                }
            }
            let prefix = "const _e = ";
            let suffix = ";";
            let wrapped = format!("{prefix}{source}{suffix}");
            let mut probe = Probe {
                property,
                target_start: u32::try_from(prefix.len()).unwrap(),
                target_end: u32::try_from(prefix.len() + source.len()).unwrap(),
                value: SyntaxValue::Absent,
            };
            let mut storage = worker.storage();
            let _ = W::Session::from((worker, &mut probe, &mut storage)).open_tree(
                file.into(),
                wrapped.as_bytes().into(),
                TokenDemand::NodesOnly,
                ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Active,
            );
            probe.value
        }

        #[test]
        fn typescript_expression_keys() {
            let (walk, _) = register_typescript(ExclusiveProfiler::default()).unwrap();
            let worker = walk.try_worker().unwrap();
            let key = |source: &str| {
                let value =
                    probe_tree_expr_fact(&worker, "case.ts", source, SyntaxProperty::ExpressionKey);
                assert!(matches!(value, SyntaxValue::Expression(_)), "{source}");
                value
            };
            assert_eq!(key("<T>x"), key("<T> x"));
            for (left, right) in [
                ("{get x(){}}", "{x(){}}"),
                ("{set x(v){}}", "{x(v){}}"),
                ("{get x(){}}", "{set x(v){}}"),
                ("{x(){}}", "{x:function(){}}"),
                ("{[x](){}}", "{x(){}}"),
                ("x=>x", "x=>{x}"),
                ("function*(){yield x}", "function*(){yield* x}"),
                (
                    "function(){return import.meta}",
                    "function(){return new.target}",
                ),
                ("class {get x(){}}", "class {x(){}}"),
                ("class {set x(v){}}", "class {x(v){}}"),
                ("class {get x(){}}", "class {set x(v){}}"),
                ("class {static x(){}}", "class {x(){}}"),
                ("class {[x](){}}", "class {x(){}}"),
                ("class {static x}", "class {x}"),
                ("class {[x]}", "class {x}"),
                ("class {static accessor x}", "class {accessor x}"),
                ("class {accessor [x]}", "class {accessor x}"),
            ] {
                assert_ne!(key(left), key(right), "{left} and {right}");
            }
        }

        #[test]
        fn typescript_stream_contract() {
            let kit = ExclusiveProfiler::default();
            let (walk, language) = register_typescript(kit.clone()).unwrap();
            let worker = walk.try_worker().unwrap();
            let vocab = vocabulary(&worker, language);
            let planner = pattern_plan::factory::new(
                pattern::factory::new(
                    query_tokens::factory::new(kit.clone()),
                    Default::default(),
                    kit.clone(),
                ),
                kit.clone(),
            );
            let compiler = direct_match::concepts::compiler::factory::new(kit.clone());
            let mut executor = direct_match::factory::new(
                &worker,
                &worker,
                direct_match::concepts::matcher::factory::new(kit.clone()),
                direct_match::concepts::evaluator::factory::new(
                    kit.clone(),
                    direct_match::concepts::flow_reachability::factory::new(kit.clone()),
                ),
                kit.clone(),
            );
            let mut run = |rule: &str, path: &str, source: &str| {
                let plan = planner
                    .lower(rule.into(), &vocab, worker.grammar().node_kinds)
                    .expect(rule);
                let pack = compiler.compile(&vocab.grammar, &[plan]).expect(rule);
                executor
                    .execute(&pack, path.into(), source.as_bytes().into())
                    .map(|hits| {
                        hits.into_iter()
                            .map(|hit| source[hit.start.0 as usize..hit.end.0 as usize].to_owned())
                            .collect::<Vec<_>>()
                    })
            };
            let calls = |suffix: &str| {
                kit.snapshot()
                    .unwrap()
                    .points
                    .iter()
                    .filter(|(point, _)| point.contains("oxc_tree") && point.ends_with(suffix))
                    .map(|(_, metric)| metric.calls)
                    .sum::<u64>()
            };
            let counts = || [calls(".semantic"), calls(".cfg"), calls(".comments")];
            let baseline = kit.snapshot().unwrap();
            let key = |file: &str, source: &str| {
                probe_tree_expr_fact(&worker, file, source, SyntaxProperty::ExpressionKey)
            };
            assert!(matches!(key("case.ts", "<T>x"), SyntaxValue::Expression(_)));
            assert_eq!(key("case.tsx", "<T>x"), SyntaxValue::Absent);
            assert!(matches!(
                key("case.tsx", "<T />"),
                SyntaxValue::Expression(_)
            ));
            assert_eq!(key("case.ts", "<T />"), SyntaxValue::Absent);
            let guarded_pattern = r#"match n: literal where n.file matches "^used" and n.pattern_status = "valid"; emit n;"#;
            assert!(
                run(guarded_pattern, "other.js", "/hello/;")
                    .unwrap()
                    .is_empty()
            );
            assert!(
                run(guarded_pattern, "used.js", "hello();")
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(counts(), [0, 0, 0]);
            let decoded = r#"match n: "member-expression" { property: p: literal } where p.string_decoded = "name"; emit n;"#;
            assert_eq!(
                run(
                    decoded,
                    "used.js",
                    r#"a[0]; a[1n]; a[false]; a[null]; a["name"];"#
                )
                .unwrap(),
                [r#"a["name"]"#]
            );
            let numeric = "match n: literal where n.numeric_value = 15; emit n;";
            assert_eq!(
                run(numeric, "used.js", "[0xf,15n];").unwrap(),
                ["0xf", "15n"]
            );
            assert_eq!(counts(), [0, 0, 0]);
            let guarded = r#"match n: identifier where n.file matches "^used" and n.binding_reads = 1 and n.flow_reachable = 1; emit n suppress comments(one,"(?P<same>here)","(?P<name>.+)");"#;
            for (path, src) in [
                ("used.ts", "42; // here"),
                ("other.ts", "let x=0; x; // here"),
            ] {
                assert!(run(guarded, path, src).unwrap().is_empty());
                assert_eq!(counts(), [0, 0, 0]);
            }
            assert_eq!(
                run(guarded, "used.ts", "let x=0; x; // unrelated").unwrap(),
                ["x", "x"]
            );
            assert_eq!(counts(), [0, 1, 1]);
            let mut check = |rule: &str, source: &str, expected: &[&str]| {
                assert_eq!(
                    run(rule, "used.ts", source).expect(rule),
                    expected,
                    "{rule} in {source}"
                );
            };
            check(
                r#"match n: identifier where n.binding_id = 4 and n.binding_kind = "let" and n.binding_state = "unique-declaration" and n.binding_access = "read" and n.binding_reads = 1 and n.binding_writes = 1 and n.scope_id = 0; emit n;"#,
                "let x=0; x=1; x;",
                &["x"],
            );
            assert_eq!(counts(), [1, 1, 1]);
            check(
                r#"match x: literal where x.numeric_radix = 16 and x.numeric_value = 15 and x.numeric_width = 64; emit x;"#,
                "[0xf,15,0x10];",
                &["0xf"],
            );
            check(
                r#"match x: literal where x.string_decoded = "hello" and x.string_escaped = 1; emit x;"#,
                r#"['hello','h\x65llo'];"#,
                &[r#"'h\x65llo'"#],
            );
            check(
                r#"match x: "template-literal" where x.string_decoded = "hello"; emit x;"#,
                "`hello`;",
                &["`hello`"],
            );
            assert_eq!(counts(), [1, 1, 1]);
            check(
                r#"match x: "binary-expression" {left: a: _, right: b: _} where a.expression_key = b.expression_key and x.op = "punctuator"; emit x;"#,
                "x===x; x===y; f(1)===f(0x1);",
                &["x===x", "f(1)===f(0x1)"],
            );
            check(
                r#"match x: token "identifier-token" where x.text = "test"; emit x;"#,
                "test(1);",
                &["test"],
            );
            check(
                "match c: token block { next token punctuator }; emit c;",
                "f(/*c*/)",
                &["/*c*/"],
            );
            check(
                r#"match x: literal where x.pattern_status = "valid" and x.pattern_flags = "gi"; emit x;"#,
                "/[ab]/gi;",
                &["/[ab]/gi"],
            );
            check(
                r#"match x: literal where x.pattern_character matches " U[+]0061$"; emit x;"#,
                "/[ab]/gi;",
                &["a"],
            );
            check(
                r#"match x: literal where x.pattern_class = "populated"; emit x;"#,
                "/[ab]/gi;",
                &["[ab]"],
            );
            check(
                r#"match x: identifier where x.binding_access = "declaration" and x.binding_reads = 1; emit x;"#,
                "const n: number = 1; function f(x: number){return x + n;}",
                &["n: number", "x: number"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = repeated("expression-statement"/"logical-expression"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ super(1) && super(2); } }",
                &["super(2)"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = present("expression-statement"/"conditional-expression"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ x ? super(1) : super(2); } }",
                &["super(1)", "super(2)"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = repeated("expression-statement"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ try { super(1); throw e; } catch { super(2); } } }",
                &["super(2)"],
            );
            let unreachable =
                r#"match x: "expression-statement" where x.flow_reachable = 0; emit x;"#;
            check(unreachable, "function f(){return; dead();}", &["dead();"]);
            check(
                unreachable,
                "do { f(); } while (true); dead();",
                &["dead();"],
            );
            check(unreachable, "do { f(); } while (false); alive();", &[]);
            check(
                unreachable,
                "do { if(x) break; } while (true); alive();",
                &[],
            );
            check(unreachable, "for (;;) {} dead();", &["dead();"]);
            check(
                r#"match x: identifier where x.binding_kind = "parameter" and x.binding_access = "declaration" and x.scope_id = 1; emit x;"#,
                "function f(x?){return x;}",
                &["x?"],
            );
            check(unreachable, "while(true){} dead();", &["dead();"]);
            check(unreachable, "while(true){if(x) break;} alive();", &[]);
            check(
                unreachable,
                "function f(){while(true){} dead();} alive();",
                &["dead();"],
            );
            check(unreachable, "if(x){while(true){}} alive();", &[]);
            check(
                r#"match x: "return-statement" where x.flow_implicit_return = 0; emit x;"#,
                "function f(){return 1;}",
                &["return 1;"],
            );
            check(
                r#"match x: "expression-statement" where x.flow_implicit_return = 1; emit x;"#,
                "function f(){use();}",
                &["use();"],
            );
            let directives = r#"match n: identifier; emit n suppress comments("one", "^ *(?:(?P<same>here)|(?P<next>next)|(?P<disable>off)|(?P<enable>on))(?: +(?P<list>.*?))?$", "(?:^|,) *(?P<name>[a-z]+) *");"#;
            check(
                directives,
                "\u{feff}// next one\r\na;\r\nb; // here one\r\n/* off one */ c;\nd; /* on one */ e;\nf; // here two",
                &["e", "f"],
            );
            for (point, metric) in &kit.snapshot().unwrap().points {
                if point.contains("symbols.intern")
                    || point.contains("encode-row")
                    || point.contains("encode_row")
                    || point.contains("NumberedFieldsService")
                    || point.contains("SyntaxOxcParserAdapter.read")
                {
                    assert_eq!(
                        metric.calls,
                        baseline.points.get(point).map_or(0, |prior| prior.calls),
                        "{point}"
                    );
                }
            }
            for (path, source) in [("used-bad.js", "let = ;"), ("used-bad.ts", "let a: = 1;")] {
                assert_eq!(
                    run(guarded, path, source),
                    Err(ryo_language::connection::errors::WalkError::Rejected)
                );
            }
        }

        struct Filter<'a>(&'a Cell<usize>);
        impl PolicyServicePort for Filter<'_> {
            type Facts = usize;
            fn prepare(
                &self,
                source: ByteSlice<'_>,
                _annotations: &[ScopedAnnotation],
                facts: &mut usize,
            ) {
                self.0.set(self.0.get() + 1);
                *facts = <&[u8]>::from(source).len();
            }
            fn decide(&self, size: &usize, request: SuppressionRequest<'_>) -> Disposition {
                assert_eq!(request.kind, ryo_language::SuppressionKind::Attributes);
                assert!(u32::from(request.span.end) as usize <= *size);
                if <&str>::from(request.argument) == "omit" {
                    Disposition::Suppress
                } else {
                    Disposition::Publish
                }
            }
        }

        #[test]
        fn registered_stream_to_structural_publication() {
            let kit = ExclusiveProfiler::default();
            let (walk, language) = register_rust(kit.clone()).unwrap();
            let worker = walk.try_worker().unwrap();
            let vocab = vocabulary(&worker, language);
            check_cases(&worker, &vocab, kit, "rust", "clippy", 70, 1015);
            verify(worker, vocab);
        }

        fn verify(
            worker: impl SyntaxTreeProviderServicePort + PolicyServicePort,
            vocab: KindVocabulary,
        ) {
            let kit = InstrumentsOff;
            let grammar = worker.grammar();

            let planner = pattern_plan::factory::new(
                pattern::factory::new(query_tokens::factory::new(kit), Default::default(), kit),
                kit,
            );
            let plans=[
            r#"match n: "fn" { "param-list": "param-list" {count(params: param) > 1} }; emit n suppress attributes(keep);"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(keep);"#,
            r#"match n: token "ident" where n.text = "add"; emit n;"#,
            r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(omit);"#,
        ].map(|source|planner.lower(source.into(),&vocab,grammar.node_kinds).expect(source));
            let pack = direct_match::concepts::compiler::factory::new(kit)
                .compile(&vocab.grammar, &plans)
                .expect("valid pack");
            let calls = Cell::new(0);
            let filter = Filter(&calls);
            let mut executor = direct_match::factory::new(
                &worker,
                &filter,
                direct_match::concepts::matcher::factory::new(kit),
                direct_match::concepts::evaluator::factory::new(
                    kit,
                    direct_match::concepts::flow_reachability::factory::new(kit),
                ),
                kit,
            );
            assert!(
                executor
                    .execute(&pack, "src/lib.rs".into(), b"fn f() {}".as_slice().into())
                    .expect("valid source")
                    .is_empty()
            );
            assert_eq!(calls.get(), 0);
            let text = "fn add(a:i32,b:i32)->i32{a+b}";
            let output = executor
                .execute(&pack, "src/lib.rs".into(), text.as_bytes().into())
                .expect("valid source");
            let spans: Vec<_> = output
                .iter()
                .map(|hit| (hit.rule.0, &text[hit.start.0 as usize..hit.end.0 as usize]))
                .collect();
            assert_eq!(spans, [(0, text), (1, "a+b"), (2, "add")]);
            assert_eq!(calls.get(), 1);

            let malformed = executor.execute(
                &pack,
                "src/lib.rs".into(),
                b"fn broken(a:i32,b:i32){a+b".as_slice().into(),
            );
            assert!(matches!(
                malformed,
                Err(ryo_language::connection::errors::WalkError::Rejected)
            ));
            assert_eq!(calls.get(), 1);

            let mut native = direct_match::factory::new(
                &worker,
                &worker,
                direct_match::concepts::matcher::factory::new(kit),
                direct_match::concepts::evaluator::factory::new(
                    kit,
                    direct_match::concepts::flow_reachability::factory::new(kit),
                ),
                kit,
            );
            let lower = |source: &str| {
                planner
                    .lower(source.into(), &vocab, grammar.node_kinds)
                    .expect(source)
            };
            let compiler = direct_match::concepts::compiler::factory::new(kit);
            for rule in [
                r#"match x: "fn" {next "fn"}; emit x;"#,
                r#"match x: "fn" {prev "fn"}; emit x;"#,
            ] {
                let alone = compiler.compile(&vocab.grammar, &[lower(rule)]).unwrap();
                let mixed = compiler
                    .compile(
                        &vocab.grammar,
                        &[lower(rule), lower(r#"match y: token ident; emit y;"#)],
                    )
                    .unwrap();
                let source = b"fn a(){}fn b(){} fn c(){}".as_slice();
                let single = native
                    .execute(&alone, "src/lib.rs".into(), source.into())
                    .unwrap();
                assert_eq!(single.len(), 1);
                let packed = native
                    .execute(&mixed, "src/lib.rs".into(), source.into())
                    .unwrap();
                assert!(packed.iter().any(|hit| hit.rule.0 == 1));
                assert_eq!(
                    single,
                    packed
                        .into_iter()
                        .filter(|hit| hit.rule.0 == 0)
                        .collect::<Vec<_>>()
                );
            }
            let facts=compiler.compile(&vocab.grammar, &[
        lower(r#"match x: literal where x.numeric_radix = 16 and x.numeric_value = 15 and x.numeric_width = 8; emit x suppress attributes("tool::sample");"#),
        lower(r#"match x: literal where x.string_decoded = "hello"; emit x;"#),
        lower(r#"match x: attr where x.decoration_target = "allow"; emit x;"#),
        lower(r#"match x: "bin-expr" {lhs: a: _, rhs: b: _} where a.expression_key = b.expression_key and a.expression_pure = 1; emit x;"#),
    ]).unwrap();
            let source = r###"#![allow(tool::sample)]
    fn a(){let x=0xf_u8;}
    #[warn(tool::sample)]
    fn b(){let x=0xf_u8;let t="#[allow(tool::sample)]";let s=r"hello"; x=(x);}
    // #[allow(tool::sample)]
    "###;
            let hits = native
                .execute(&facts, "src/lib.rs".into(), source.as_bytes().into())
                .unwrap();
            assert_eq!(
                hits.iter()
                    .map(|hit| &source[hit.start.0 as usize..hit.end.0 as usize])
                    .collect::<Vec<_>>(),
                ["0xf_u8", r#"r"hello""#, "#![allow(tool::sample)]", "x=(x)"]
            );
            assert_eq!(hits[0].start.0 as usize, source.rfind("0xf_u8").unwrap());
        }

        #[derive(Deserialize)]
        struct Cases {
            cases: Vec<Example>,
        }

        #[derive(Deserialize)]
        struct Example {
            #[serde(default)]
            comparison: String,
            name: String,
            files: BTreeMap<String, String>,
            expected: Vec<Expected>,
        }

        #[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
        struct Expected {
            #[serde(default)]
            rule: String,
            file: String,
            start: u32,
            end: u32,
        }

        #[test]
        fn oxlint_pack_cases() {
            let kit = ExclusiveProfiler::default();
            let (walk, language) = register_typescript(kit.clone()).unwrap();
            let worker = walk.try_worker().unwrap();
            let vocab = vocabulary(&worker, language);
            check_cases(&worker, &vocab, kit, "typescript", "oxlint", 96, 2720);
        }

        struct TestPack<E> {
            pack: PathBuf,
            rules: Vec<String>,
            owners: Vec<String>,
            failures: Vec<String>,
            program: ryo_engine::direct_match::schema::DirectProgram,
            executor: E,
        }

        fn compile_cases<'a, W: SyntaxTreeProviderServicePort + PolicyServicePort>(
            worker: &'a W,
            vocab: &KindVocabulary,
            kit: ExclusiveProfiler,
            language: &str,
            linter: &str,
        ) -> TestPack<impl DirectMatchServicePort + 'a> {
            let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../projects/ryo/crates/languages/adapters")
                .join(language)
                .join("benchmarks/linters")
                .join(linter);
            let rules = discover_rule_names(&pack).unwrap();
            let mut library = pattern::types::PatternLibrary::default();
            for entry in fs::read_dir(pack.join("fragments")).unwrap() {
                let file = entry.unwrap().path();
                let key = format!(
                    "{language}/{linter}/{}",
                    file.file_stem().unwrap().to_str().unwrap()
                );
                library
                    .0
                    .insert(key.into(), fs::read_to_string(&file).unwrap().into());
            }
            let planner = pattern_plan::factory::new(
                pattern::factory::new(
                    query_tokens::factory::new(kit.clone()),
                    library,
                    kit.clone(),
                ),
                kit.clone(),
            );
            let grammar = worker.grammar();
            let mut plans = Vec::new();
            let mut owners = Vec::new();
            let mut failures = Vec::new();
            for name in &rules {
                let query =
                    fs::read_to_string(pack.join("rules").join(name).join("query.ryoql")).unwrap();
                match planner.lower(query.as_str().into(), vocab, grammar.node_kinds) {
                    Ok(plan) => {
                        owners.push(name.clone());
                        plans.push(plan);
                    }
                    Err(error) => failures.push(format!("{name}: {error:?}")),
                }
            }
            let program = direct_match::concepts::compiler::factory::new(kit.clone())
                .compile(&vocab.grammar, &plans)
                .expect("valid pack");
            let executor = direct_match::factory::new(
                worker,
                worker,
                direct_match::concepts::matcher::factory::new(kit.clone()),
                direct_match::concepts::evaluator::factory::new(
                    kit.clone(),
                    direct_match::concepts::flow_reachability::factory::new(kit.clone()),
                ),
                kit.clone(),
            );
            TestPack {
                pack,
                rules,
                owners,
                failures,
                program,
                executor,
            }
        }

        #[test]
        fn oxlint_regressions() {
            let kit = ExclusiveProfiler::default();
            let (walk, language) = register_typescript(kit.clone()).unwrap();
            let worker = walk.try_worker().unwrap();
            let vocab = vocabulary(&worker, language);
            let TestPack {
                rules,
                owners,
                failures,
                program,
                mut executor,
                ..
            } = compile_cases(&worker, &vocab, kit, "typescript", "oxlint");
            assert_eq!(owners.len(), rules.len(), "{failures:?}");
            for (rule, source, expected) in [
                (
                    "eslint.no-constant-binary-expression",
                    "true && false && x",
                    2,
                ),
                (
                    "eslint.no-constant-binary-expression",
                    "true && !false && '5' === '5'",
                    2,
                ),
                (
                    "eslint.no-constant-binary-expression",
                    "true && unknown && x",
                    1,
                ),
                (
                    "oxc.number-arg-out-of-range",
                    "buf.toString('utf8', 1.5)",
                    0,
                ),
                (
                    "oxc.number-arg-out-of-range",
                    "value.toPrecision(3, 0.5)",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export function f(v) { if (cond) { v = v; } }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; if (cond) { n = n; }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); run(() => { ++n; });",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, get a() {}, set a(v) {} };",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, set a(v) {}, get a() {} };",
                    0,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, a: 1, set a(v) {} };",
                    2,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { set a(v) {}, a: 1, get a() {} };",
                    2,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, get a() {}, get a() {} };",
                    2,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { a: 1, b: 2, a: 3 };",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, get a() {}, c: 2, set a(v) {} };",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, set a(v) {}, c: 2, get a() {} };",
                    0,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, a: 1, c: 2, set a(v) {} };",
                    2,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); log(n);",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); log(n++);",
                    0,
                ),
                (
                    "oxc.only-used-in-recursion",
                    "function f(x,y,z) { return x ? f(x-1,y,z+1) : z; }",
                    1,
                ),
                (
                    "oxc.only-used-in-recursion",
                    "function f(x,y,z) { return x ? f(x-1,z,y) : z; }",
                    0,
                ),
                (
                    "typescript.no-duplicate-enum-values",
                    "enum A { X = 1, Y = 2, Z = 2, W = 1 }",
                    2,
                ),
                (
                    "eslint.no-new-native-nonconstructor",
                    "function f(Symbol){return new Symbol()} foo(Symbol);",
                    0,
                ),
                (
                    "eslint.no-import-assign",
                    r#"import * as ns from "n"; delete ns.y; if (x) { ns.w = 1; }"#,
                    2,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ do { super() } while (x); } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ if (a) { super() } else { super(); super() } } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){const t = super();} }",
                    0,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ try { super(); throw e; } catch { super(); } } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ let a = super(), b = super(), c = super(); } }",
                    2,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor() { try { return; } finally { super(this.a); } } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ super(a ? this.x : 1); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ super(a ? () => this.x : 1); } }",
                    0,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch {} finally {} this.x; super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch { this.x } finally {} super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch {} finally { this.x } super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { throw e; } catch { this.x; } super(); } }",
                    1,
                ),
                ("eslint.no-control-regex", r#"RegExp("\\0")"#, 1),
                ("eslint.no-control-regex", r#"RegExp("\\01")"#, 0),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return 1; } catch { return 2; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { if (a) { return 1; } return 2; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a && b; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a ? 1 : 2; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { try { return a ? 1 : 2; } finally { c(); } } catch { return 3; } finally { d(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { if (a) { return 1; } } catch { return 3; } finally { c(); } } }",
                    1,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a && b; } catch { f(); } finally { c(); } } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { try { throw e; } finally { this.x; } } catch {} super(); } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ try { super(); } finally { return; } } }",
                    0,
                ),
                ("eslint.no-unused-vars", "let n = 0; n++; n = n + 1;", 1),
                (
                    "eslint.no-unused-vars",
                    "export let n=0; while(cond){run(()=>{n++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export let {n}=obj; while(cond){run(()=>{n++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export let { x = () => { while (cond) { let n = 0; run(() => { n++; }); } } } = obj;",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "export function fn(){} while(cond){run(()=>{fn++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export class C{} while(cond){run(()=>{C++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while(cond){run((n, used)=>{n++; log(used);});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while(cond){use({set value(n){n++;}});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; run(() => { n++; }); }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { run((n) => { n++; }); run(() => { let m = 0; m++; }); }",
                    2,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { run((n) => { while (more) { n++; } }); }",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; run(() => { n++; }); log(n); }",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; n++; n++; }",
                    0,
                ),
                ("eslint.no-invalid-regexp", r#"new RegExp("a+")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("(a)")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("a{1,2}")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("^foo.*")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("a**b")"#, 1),
                ("eslint.no-useless-backreference", r"/x(a\1)/", 1),
                ("eslint.no-empty-character-class", "/[a[]]/", 0),
                ("eslint.no-empty-character-class", r"/\[][]/", 1),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){super();} foo(){} }",
                    0,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){super();} foo(){this.x;} }",
                    0,
                ),
            ] {
                let file = if rule.starts_with("typescript.") {
                    "case.ts"
                } else {
                    "case.js"
                };
                let hits = executor
                    .execute(&program, file.into(), source.as_bytes().into())
                    .unwrap_or_else(|error| panic!("{rule} {source}: {error:?}"));
                assert_eq!(
                    hits.iter().filter(|hit| owners[hit.rule.0] == rule).count(),
                    expected,
                    "{rule} {source}"
                );
            }
        }

        fn check_cases(
            worker: &(impl SyntaxTreeProviderServicePort + PolicyServicePort),
            vocab: &KindVocabulary,
            kit: ExclusiveProfiler,
            language: &str,
            linter: &str,
            expected_rules: usize,
            expected_cases: usize,
        ) {
            let TestPack {
                pack,
                rules,
                owners,
                mut failures,
                program,
                mut executor,
            } = compile_cases(worker, vocab, kit.clone(), language, linter);
            assert_eq!(rules.len(), expected_rules);

            // Registration may intern grammar names. Capture a baseline after compilation.
            let before = kit.snapshot().unwrap();
            assert_eq!(before.stages["compile_ms"].calls, 1);

            let empty_file = if linter == "clippy" {
                "empty.rs"
            } else {
                "empty.ts"
            };
            let _empty_hits = executor
                .execute(&program, empty_file.into(), b"".as_slice().into())
                .unwrap();
            let empty = kit.snapshot().unwrap();
            if linter == "oxlint" {
                for (point, metric) in &empty.points {
                    if [".semantic", ".cfg", ".comments"]
                        .iter()
                        .any(|suffix| point.ends_with(suffix))
                    {
                        assert_eq!(
                            metric.calls,
                            before.points.get(point).map_or(0, |metric| metric.calls),
                            "{point} ran on an empty file"
                        );
                    }
                }
            }
            let mut total = 0;
            let mut passed = 0;
            for name in &rules {
                let tests: Cases = toml::from_str(
                    &fs::read_to_string(pack.join("rules").join(name).join("cases.toml")).unwrap(),
                )
                .unwrap();
                'cases: for mut case in tests.cases {
                    total += 1;
                    if !owners.contains(name) {
                        continue;
                    }
                    let mut actual = Vec::new();
                    for (file, source) in case.files {
                        let mut diagnostics = Vec::new();
                        let result = executor.execute_diagnosed(
                            &program,
                            file.as_str().into(),
                            source.as_bytes().into(),
                            &mut diagnostics,
                        );
                        match result {
                            Ok(hits) => {
                                for hit in hits {
                                    if owners[hit.rule.0] == *name {
                                        actual.push(Expected {
                                            rule: String::new(),
                                            file: file.clone(),
                                            start: hit.start.0,
                                            end: hit.end.0,
                                        });
                                    }
                                }
                            }
                            Err(ryo_language::connection::errors::WalkError::Rejected)
                                if case.comparison == "full"
                                    && case.expected.iter().any(|item| {
                                        item.rule == "invalid-syntax" && item.file == file
                                    })
                                    && !diagnostics.is_empty() => {}
                            Err(err) => {
                                failures.push(format!("{name}/{}: {err:?}", case.name));
                                continue 'cases;
                            }
                        }
                        if case.comparison != "full" && !diagnostics.is_empty() {
                            failures.push(format!(
                                "{name}/{}: unexpected diagnostics {diagnostics:?}",
                                case.name
                            ));
                            continue 'cases;
                        }
                        if case.comparison == "full" {
                            actual.extend(diagnostics.into_iter().map(|span| Expected {
                                rule: "invalid-syntax".to_owned(),
                                file: file.clone(),
                                start: span.start.into(),
                                end: span.end.into(),
                            }));
                        }
                    }
                    actual.sort();
                    case.expected.sort();
                    if actual == case.expected {
                        passed += 1;
                    } else {
                        failures.push(format!(
                            "{name}/{}: {actual:?} expected {:?}",
                            case.name, case.expected
                        ));
                    }
                }
            }
            for failure in &failures {
                eprintln!("{failure}");
            }
            eprintln!("{passed}/{total} cases passed");
            assert_eq!(owners.len(), expected_rules);
            assert_eq!((passed, total), (expected_cases, expected_cases));
            assert!(failures.is_empty());
            if linter == "clippy" {
                for (rule, text, expected) in [
                    (
                        "manual_range_patterns",
                        "fn f(x:i32){match x { (1) | (2) | (3) => (), _ => () }}",
                        vec!["(1) | (2) | (3)"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 0.1f32 as f64 } else { 0.1 as f64 }}",
                        vec![],
                    ),
                    (
                        "self_assignment",
                        "fn f(){obj\x0B.field = obj.field;}",
                        vec!["obj\x0B.field = obj.field"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x + 0.1f32 < 1.0 && x + 0.1 > 2.0;}",
                        vec!["x + 0.1f32 < 1.0 && x + 0.1 > 2.0"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 0.1f32 } else { 0.1 }}",
                        vec!["{ 0.1f32 }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 1u8 } else { 1u16 }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { stringify!(1u8) } else { stringify!(1u16) }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { stringify!(1) } else { stringify!(0x1) }}",
                        vec![],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x <= 0.1 && x >= 0.1f32;}",
                        vec![],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x < 0.1f32 && x >= 0.1;}",
                        vec!["x < 0.1f32 && x >= 0.1"],
                    ),
                    (
                        "four_forward_slashes",
                        "fn f() {} //// trailing\nfn g() {}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// detached\n\n//// attached\nfn g() {}",
                        vec!["//// detached\n\n//// attached\n"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x >= 0.1f32 && x <= 0.1;}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// hi\n#[allow(clippy::four_forward_slashes)]\nfn a(){}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// hi\n\n//// hi\nfn a(){}",
                        vec!["//// hi\n\n//// hi\n"],
                    ),
                    ("four_forward_slashes", "//// macro\ncall!();", vec![]),
                    (
                        "empty_line_after_outer_attr",
                        "#[must_use]\n\n#[repr(C)]\n#[derive(Clone)]\nstruct S;",
                        vec!["#[must_use]\n"],
                    ),
                    (
                        "single_element_loop",
                        r#"fn f(){ for x in [1] { let _ = "break"; /*continue*/ use_it(x); } }"#,
                        vec![r#"for x in [1] { let _ = "break"; /*continue*/ use_it(x); }"#],
                    ),
                    (
                        "empty_loop",
                        "#[doc = \"panic_handler\"] fn f(){loop {}}",
                        vec!["loop {}"],
                    ),
                    (
                        "too_many_arguments",
                        "#[doc = \"fn wrong()\"] pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8) {}",
                        vec!["pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8)"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f64){let _=x < 2.0 && x > 1f64;}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { // note\n 1 } else { // note\n 1 }}",
                        vec!["{ // note\n 1 }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { // one\n 1 } else { // two\n 1 }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { -x // one\n } else { -x // two\n }}",
                        vec!["{ -x // one\n }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 1 } else if b && let Some(_) = o { 1 }}",
                        vec![],
                    ),
                    (
                        "empty_line_after_doc_comments",
                        "/// Docs\n\nmod m {\n#[test]\nfn t(){}\n}",
                        vec!["/// Docs\n"],
                    ),
                    (
                        "empty_line_after_outer_attr",
                        "#[cold]\n\nmod m {\n#[derive(Clone)]\nstruct S;\n}",
                        vec!["#[cold]\n"],
                    ),
                    (
                        "four_forward_slashes",
                        "// ordinary\nfn f(){\n//// body\n}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// a\n\nfn a(){}\n    //// b\n    //// c\n\nfn b(){}",
                        vec!["//// a\n\n", "    //// b\n    //// c\n\n"],
                    ),
                ] {
                    let hits = executor
                        .execute(&program, "src/lib.rs".into(), text.as_bytes().into())
                        .unwrap();
                    let actual = hits
                        .iter()
                        .filter(|hit| owners[hit.rule.0] == rule)
                        .map(|hit| &text[hit.start.0 as usize..hit.end.0 as usize])
                        .collect::<Vec<_>>();
                    assert_eq!(actual, expected, "{rule} {text}");
                }
            }
            let after = kit.snapshot().unwrap();
            assert!(after.stages["match_ms"].calls > 0);
            assert!(after.stages["walk_ms"].calls > 0);
            assert_eq!(
                after.stages["compile_ms"].calls,
                before.stages["compile_ms"].calls
            );
            for (point, metric) in &after.points {
                if point.contains("symbols.intern")
                    || point.contains("encode-row")
                    || point.contains("encode_row")
                    || point.contains("NumberedFieldsService")
                    || point.starts_with("operators.")
                    || point.starts_with("execute.rule.")
                {
                    assert_eq!(
                        metric.calls,
                        before.points.get(point).map_or(0, |total| total.calls),
                        "{point} called during matching"
                    );
                }
            }
        }
        #[test]
        fn typescript_cli_streams_only_listed_files_and_keeps_refusals_local() {
            let root = tempfile::tempdir().unwrap();
            let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../projects/ryo/crates/languages/adapters/typescript/benchmarks/linters/oxlint");
            fs::write(root.path().join("bad.ts"), "let a: = 1;").unwrap();
            fs::write(root.path().join("good.ts"), "debugger; z = z;").unwrap();
            fs::write(root.path().join("other.ts"), "debugger;").unwrap();
            let list = root.path().join("files.txt");
            let dump = root.path().join("findings.jsonl");
            let cli = parse_cli(&[
                "--mode".into(),
                "typescript".into(),
                "--repo-root".into(),
                root.path().display().to_string(),
                "--typescript-pack".into(),
                pack.display().to_string(),
                "--files-list".into(),
                list.display().to_string(),
                "--exclude-rules".into(),
                "eslint.no-self-assign".into(),
                "--workers".into(),
                "1".into(),
                "--dump-findings".into(),
                dump.display().to_string(),
                "--profile-stages".into(),
            ])
            .unwrap();
            let run = |inventory: &str| {
                fs::write(&list, inventory).unwrap();
                let (request, rules_loaded, files_listed) =
                    build_typescript_request(&cli, &[]).unwrap();
                assert_eq!(rules_loaded, 95);
                let meta = PassMeta {
                    pass_name: "cold",
                    rules_loaded,
                    files_listed,
                    dump_unsorted_jsonl: cli.dump_unsorted_jsonl.as_deref(),
                    dump_jsonl: None,
                    dump_dedup_jsonl: None,
                };
                let mut tsv = Vec::new();
                let report = run_cli_pass(
                    &meta,
                    &cli,
                    &cli.py_target,
                    vec![request],
                    Some(&mut tsv),
                    true,
                )
                .unwrap();
                let points = std::str::from_utf8(&tsv)
                    .unwrap()
                    .lines()
                    .skip(1)
                    .filter_map(|line| {
                        let fields: Vec<_> = line.split('\t').collect();
                        (fields[1] == "point")
                            .then(|| (fields[2].to_owned(), fields[5].parse::<u64>().unwrap()))
                    })
                    .collect::<BTreeMap<_, _>>();
                (report, points)
            };
            let (_, setup) = run("");
            let (report, points) = run("bad.ts\ngood.ts\n");
            assert_eq!((report.tally_files, report.tally_evaluated), (2, 1));
            assert_eq!((report.tally_refused_files, report.tally_refused), (1, 1));
            assert_eq!(report.refused_error, None);
            assert_eq!(
                fs::read_to_string(dump).unwrap().trim(),
                r#"{"rule":"eslint.no-debugger","file":"good.ts","start":0,"end":9}"#
            );
            assert_eq!(points["ryo_engine::direct_match::concepts::compiler::service"], 1);
            assert!(points["ryo_engine::direct_match::service"] > 0);
            for (name, calls) in points {
                if name.contains("symbols.intern")
                    || name.contains("NumberedFieldsService")
                    || name.contains("encode-row")
                    || name.contains("encode_row")
                    || name.starts_with("operators.")
                    || name.starts_with("execute.rule.")
                    || name.contains("SyntaxOxcParserAdapter.read")
                {
                    assert_eq!(calls, setup.get(&name).copied().unwrap_or(0), "{name}");
                }
            }
        }

        #[test]
        fn syntax_refusals_are_file_local_in_native_and_mixed_passes() {
            let root = tempfile::tempdir().unwrap();
            let adapters = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../projects/ryo/crates/languages/adapters");
            fs::write(root.path().join("a.rs"), "fn broken(").unwrap();
            fs::write(root.path().join("b.rs"), "fn f(){x=x;}").unwrap();
            fs::write(root.path().join("c.py"), "x = 1\n").unwrap();
            let inventory = root.path().join("files.txt");
            fs::write(&inventory, "a.rs\nb.rs\nc.py\n").unwrap();
            for mode in ["rust", "mixed-single", "mixed-batch"] {
                let mut cli = parse_cli(&[
                    "--mode".into(),
                    mode.into(),
                    "--repo-root".into(),
                    root.path().display().to_string(),
                    "--rust-pack".into(),
                    adapters
                        .join("rust/benchmarks/linters/clippy")
                        .display()
                        .to_string(),
                    "--python-pack".into(),
                    adapters
                        .join("python/benchmarks/linters/ruff")
                        .display()
                        .to_string(),
                    "--workers".into(),
                    if mode == "mixed-batch" { "2" } else { "1" }.into(),
                ])
                .unwrap();
                if mode != "rust" {
                    cli.files_list = Some(inventory.clone());
                }
                cli.exclude_rules.insert("empty_loop".to_owned());
                let (rust, mut rules, mut files) = build_rust_request(&cli, &[]).unwrap();
                assert_eq!((rules, files), (69, 2));
                assert!(!rust.rules.keys().any(|id| id.to_string() == "empty_loop"));
                let mut requests = Vec::new();
                if mode != "rust" {
                    let (python, count, paths, _) = build_python_request(&cli, &[]).unwrap();
                    assert_eq!(paths, 1);
                    rules += count;
                    files += paths;
                    requests.push(python);
                }
                requests.push(rust);
                let dump = root.path().join("findings.jsonl");
                let meta = PassMeta {
                    pass_name: mode,
                    rules_loaded: rules,
                    files_listed: files,
                    dump_jsonl: Some(&dump),
                    dump_unsorted_jsonl: None,
                    dump_dedup_jsonl: None,
                };
                let report =
                    run_cli_pass(&meta, &cli, &cli.py_target, requests, None, false).unwrap();
                assert_eq!(report.refused_error, None, "{mode}");
                assert_eq!(
                    (report.tally_refused_files, report.tally_refused),
                    (1, 1),
                    "{mode}"
                );
                assert!(
                    fs::read_to_string(dump)
                        .unwrap()
                        .contains("self_assignment"),
                    "{mode}"
                );
            }
        }
    }
}
