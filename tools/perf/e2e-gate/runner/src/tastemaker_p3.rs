//! Canonical P3 Tastemaker multi-language, parameterized, 2-stage (`match`/`extract` + `compare`)
//! execution adapter delegating compilation and execution strictly through the public `ryo` SDK.

use crate::{
    Cli, NativeBatch, PackRequest, ensure_unique_paths, load_request_json, load_starlark_libraries,
    python_target, structural,
};
use cpu_time::ProcessTime;
use instrumentation::{Instruments, point_literal};
use ryo_binding_starlark::rules::{
    Client as _, Entry, Error as StarlarkError, ModulePath, ParamKey, ParamNumber, ParamText,
    ParamValue, Request, Source,
};
use ryo_sdk::query::{
    ByteSpan, Cache, CacheOutcome, Client as _, DiskFile, Error as SdkError, FileBytes, FileMeta,
    FilePath, FileReadability, Files, Instrumented, ModulePath as SdkModulePath, Program as _,
    RuleId, Settings, SourceFile, Span, StreamItem, Workers,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Instant;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Exported Tastemaker rule entry inside a pack JSON file.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ExportedRule {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) category: String,
    pub(crate) query: String,
    #[serde(default)]
    pub(crate) language: Option<String>,
    #[serde(default)]
    pub(crate) languages: Vec<String>,
    #[serde(default)]
    pub(crate) parameters: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub(crate) include: Vec<String>,
    #[serde(default)]
    pub(crate) exclude: Vec<String>,
}

/// Per-rule metadata attached to a `PackRequest` for canonical P3 Tastemaker execution.
#[derive(Clone, Debug)]
pub(crate) struct TastemakerRuleSpec {
    pub(crate) languages: Vec<String>,
    pub(crate) parameters: BTreeMap<String, serde_json::Value>,
    pub(crate) include: Vec<String>,
    pub(crate) exclude: Vec<String>,
}

/// Complete Tastemaker pack metadata attached to `PackRequest`.
#[derive(Clone, Debug, Default)]
pub(crate) struct TastemakerPackMeta {
    pub(crate) rule_specs: BTreeMap<String, TastemakerRuleSpec>,
}

fn is_legacy_relational_query(query: &str) -> bool {
    let mut rest = query;
    loop {
        rest = rest.trim_start();
        if let Some(after_hash) = rest.strip_prefix('#') {
            rest = after_hash.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        if let Some(after_slash) = rest.strip_prefix("//") {
            rest = after_slash.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        break;
    }
    rest.strip_prefix("let")
        .and_then(|after_let| after_let.chars().next())
        .is_some_and(|ch| ch.is_ascii_whitespace())
}

fn json_value_to_param_value(
    rule_id: &str,
    name: &str,
    val: &serde_json::Value,
) -> Result<ParamValue, String> {
    enum Step<'a> {
        Visit(&'a serde_json::Value),
        BuildList(usize),
        BuildMap(Vec<ParamKey>),
    }
    let mut work: Vec<Step<'_>> = vec![Step::Visit(val)];
    let mut out: Vec<ParamValue> = Vec::with_capacity(4);
    let mut err_buf = String::new();
    while let Some(step) = work.pop() {
        match step {
            Step::Visit(node) => match node {
                serde_json::Value::String(s) => {
                    out.push(ParamValue::Text(ParamText::from(s.as_str())));
                }
                serde_json::Value::Number(n) => {
                    let Some(i) = n.as_i64() else {
                        err_buf.clear();
                        if write!(
                            &mut err_buf,
                            "{rule_id}: parameter `{name}` must be an integer, got `{n}`"
                        )
                        .is_err()
                        {
                            unreachable!("writing to String cannot fail");
                        }
                        return Err(err_buf);
                    };
                    out.push(ParamValue::Number(ParamNumber(i)));
                }
                serde_json::Value::Bool(b) => {
                    out.push(if *b {
                        ParamValue::True
                    } else {
                        ParamValue::False
                    });
                }
                serde_json::Value::Array(items) => {
                    work.push(Step::BuildList(items.len()));
                    work.extend(items.iter().rev().map(Step::Visit));
                }
                serde_json::Value::Object(entries) => {
                    let keys: Vec<ParamKey> =
                        entries.keys().map(|k| ParamKey::from(k.as_str())).collect();
                    work.push(Step::BuildMap(keys));
                    work.extend(entries.values().rev().map(Step::Visit));
                }
                other => {
                    err_buf.clear();
                    if write!(
                        &mut err_buf,
                        "{rule_id}: unsupported parameter `{name}` value type: `{other}`"
                    )
                    .is_err()
                    {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            },
            Step::BuildList(len) => {
                let split = out.len().saturating_sub(len);
                let children = out.split_off(split);
                out.push(ParamValue::List(children));
            }
            Step::BuildMap(keys) => {
                let split = out.len().saturating_sub(keys.len());
                let values = out.split_off(split);
                let map: BTreeMap<ParamKey, ParamValue> = keys.into_iter().zip(values).collect();
                out.push(ParamValue::Map(map));
            }
        }
    }
    out.pop()
        .ok_or_else(|| String::from("internal error converting parameter value"))
}

/// Convert JSON `"parameters"` map into typed `BTreeMap<ParamKey, ParamValue>` (fail closed on unsupported types).
fn json_params_to_binding_params(
    rule_id: &str,
    params: &BTreeMap<String, serde_json::Value>,
) -> Result<BTreeMap<ParamKey, ParamValue>, String> {
    params
        .iter()
        .map(|(name, val)| {
            let value = json_value_to_param_value(rule_id, name, val)?;
            Ok((ParamKey::from(name.as_str()), value))
        })
        .collect()
}

/// Match a normalized repository-relative POSIX path against a glob pattern supporting `**`, `*`, `?`.
pub(crate) fn glob_matches(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim_start_matches("./");
    if pat == "**" || pat == "**/*" {
        return true;
    }
    let pat_segs: Vec<&str> = pat.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let (mut pi, mut ti) = (0_usize, 0_usize);
    let mut globstar_pi: Option<usize> = None;
    let mut globstar_ti = 0_usize;
    let mut in_seg = false;
    let mut seg_pat = "";
    let mut seg_txt = "";
    let mut seg_star_pat: Option<&str> = None;
    let mut seg_star_txt = "";

    while ti < path_segs.len() || in_seg {
        if !in_seg {
            if pi < pat_segs.len() && pat_segs[pi] == "**" {
                globstar_pi = Some(pi);
                pi += 1;
                globstar_ti = ti;
                continue;
            }
            if pi < pat_segs.len() {
                in_seg = true;
                seg_pat = pat_segs[pi];
                seg_txt = path_segs[ti];
                seg_star_pat = None;
                seg_star_txt = "";
                continue;
            }
            let Some(sp) = globstar_pi else {
                return false;
            };
            pi = sp + 1;
            globstar_ti += 1;
            ti = globstar_ti;
            continue;
        }

        if let Some(tc) = seg_txt.chars().next() {
            let mut p_chars = seg_pat.chars();
            match p_chars.next() {
                Some('*') => {
                    seg_star_pat = Some(p_chars.as_str());
                    seg_pat = p_chars.as_str();
                    seg_star_txt = seg_txt;
                }
                Some(pc) if pc == '?' || pc == tc => {
                    seg_pat = p_chars.as_str();
                    seg_txt = &seg_txt[tc.len_utf8()..];
                }
                _ => {
                    if let Some(sp) = seg_star_pat
                        && let Some(sc) = seg_star_txt.chars().next()
                    {
                        seg_star_txt = &seg_star_txt[sc.len_utf8()..];
                        seg_txt = seg_star_txt;
                        seg_pat = sp;
                    } else {
                        in_seg = false;
                        let Some(sp) = globstar_pi else {
                            return false;
                        };
                        pi = sp + 1;
                        globstar_ti += 1;
                        ti = globstar_ti;
                    }
                }
            }
        } else if seg_pat.trim_start_matches('*').is_empty() {
            in_seg = false;
            pi += 1;
            ti += 1;
        } else {
            in_seg = false;
            let Some(sp) = globstar_pi else {
                return false;
            };
            pi = sp + 1;
            globstar_ti += 1;
            ti = globstar_ti;
        }
    }
    while pi < pat_segs.len() && pat_segs[pi] == "**" {
        pi += 1;
    }
    pi == pat_segs.len()
}

/// Check whether `path` satisfies a rule's `include` and `exclude` glob filters.
pub(crate) fn path_allowed_by_globs(path: &str, include: &[String], exclude: &[String]) -> bool {
    if !include.is_empty() {
        let mut matched = false;
        for pat in include {
            if glob_matches(pat, path) {
                matched = true;
                break;
            }
        }
        if !matched {
            return false;
        }
    }
    for pat in exclude {
        if glob_matches(pat, path) {
            return false;
        }
    }
    true
}

/// Supported target language identifiers for P3 Tastemaker rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
enum TmLang {
    Rust = 0,
    Typescript = 1,
    Python = 2,
    Go = 3,
    Toml = 4,
    Json = 5,
    Html = 6,
    Css = 7,
    Markdown = 8,
    Yaml = 9,
    Sql = 10,
    Bash = 11,
    Haskell = 12,
    Elixir = 13,
}

impl TmLang {
    const ALL: [Self; 14] = [
        Self::Rust,
        Self::Typescript,
        Self::Python,
        Self::Go,
        Self::Toml,
        Self::Json,
        Self::Html,
        Self::Css,
        Self::Markdown,
        Self::Yaml,
        Self::Sql,
        Self::Bash,
        Self::Haskell,
        Self::Elixir,
    ];

    fn parse(name: &str) -> Option<Self> {
        match name {
            "rust" | "rs" => Some(Self::Rust),
            "typescript" | "ts" | "javascript" | "js" => Some(Self::Typescript),
            "python" | "py" => Some(Self::Python),
            "go" => Some(Self::Go),
            "toml" => Some(Self::Toml),
            "json" => Some(Self::Json),
            "html" => Some(Self::Html),
            "css" => Some(Self::Css),
            "markdown" | "md" => Some(Self::Markdown),
            "yaml" | "yml" => Some(Self::Yaml),
            "sql" => Some(Self::Sql),
            "bash" | "sh" => Some(Self::Bash),
            "haskell" | "hs" => Some(Self::Haskell),
            "elixir" | "ex" => Some(Self::Elixir),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Typescript => "typescript",
            Self::Python => "python",
            Self::Go => "go",
            Self::Toml => "toml",
            Self::Json => "json",
            Self::Html => "html",
            Self::Css => "css",
            Self::Markdown => "markdown",
            Self::Yaml => "yaml",
            Self::Sql => "sql",
            Self::Bash => "bash",
            Self::Haskell => "haskell",
            Self::Elixir => "elixir",
        }
    }

    fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            "rs" => Some(Self::Rust),
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(Self::Typescript),
            "py" | "pyi" => Some(Self::Python),
            "go" => Some(Self::Go),
            "toml" => Some(Self::Toml),
            "json" | "jsonc" => Some(Self::Json),
            "html" | "htm" => Some(Self::Html),
            "css" => Some(Self::Css),
            "md" | "markdown" => Some(Self::Markdown),
            "yaml" | "yml" => Some(Self::Yaml),
            "sql" => Some(Self::Sql),
            "sh" | "bash" => Some(Self::Bash),
            "hs" => Some(Self::Haskell),
            "ex" | "exs" => Some(Self::Elixir),
            _ => None,
        }
    }

    fn from_path(rel: &str) -> Option<Self> {
        Path::new(rel)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_extension)
    }

    fn bit(self) -> u16 {
        1_u16 << (self as u8)
    }
}

fn rule_lang_mask(spec: Option<&TastemakerRuleSpec>) -> Result<u16, &str> {
    let Some(spec) = spec else {
        return Ok(TmLang::Rust.bit());
    };
    if spec.languages.is_empty() {
        return Ok(TmLang::Rust.bit());
    }
    let mut mask = 0_u16;
    for lang_name in &spec.languages {
        let Some(lang) = TmLang::parse(lang_name) else {
            return Err(lang_name.as_str());
        };
        mask |= lang.bit();
    }
    Ok(mask)
}

fn measure_file_bytes(root: &Path, rel: &str, beside: Option<&str>) -> Result<u64, String> {
    if let Some(edited) = beside {
        return u64::try_from(edited.len()).map_err(|_| {
            let mut msg = String::new();
            if write!(&mut msg, "{rel}: byte length exceeds u64::MAX").is_err() {
                unreachable!("writing to String cannot fail");
            }
            msg
        });
    }
    let full = root.join(rel);
    let meta = fs::metadata(&full).map_err(|err| {
        let mut msg = String::new();
        if write!(&mut msg, "{rel}: {err}").is_err() {
            unreachable!("writing to String cannot fail");
        }
        msg
    })?;
    if meta.len() > MAX_FILE_BYTES {
        let mut msg = String::new();
        if write!(&mut msg, "{rel}: exceeds {MAX_FILE_BYTES} bytes").is_err() {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    Ok(meta.len())
}

/// Check whether a Tastemaker request needs multi-language / parameterized / include-exclude
/// orchestration via `run_tastemaker_p3`, OR can run directly on the single-language Rust
/// `ryo_sdk` path (which natively executes both single-file and cross-file Rust rules).
pub(crate) fn requires_p3_multi_stage(
    _cli: &Cli,
    request: &PackRequest,
    _pack: &Path,
) -> Result<bool, String> {
    let mut err_buf = String::new();
    for (rule_id, query) in &request.rules {
        if is_legacy_relational_query(query) {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{rule_id}: legacy pre-P3 relational RyoQL (`let ... = select ...`) is unsupported on the canonical P3 engine; lift the rule to P3 structural (`match ...; emit ...`) or 2-stage (`extract ...; compare ...; emit ...`) RyoQL"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
    }
    if let Some(meta) = request.tastemaker_meta.as_ref() {
        if meta.rule_specs.values().any(|spec| {
            !spec.parameters.is_empty() || !spec.include.is_empty() || !spec.exclude.is_empty()
        }) {
            return Ok(true);
        }
        if meta
            .rule_specs
            .values()
            .flat_map(|spec| spec.languages.iter())
            .any(|lang| !matches!(lang.as_str(), "rust" | "rs"))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn rule_entry_path(rule_name: &str) -> ModulePath {
    let mut path = String::with_capacity("rules/".len() + rule_name.len() + "/query.star".len());
    path.push_str("rules/");
    path.push_str(rule_name);
    path.push_str("/query.star");
    ModulePath(path)
}

enum P3LangError {
    StarlarkLoad { lang: TmLang, err: StarlarkError },
    Compile { lang: TmLang, err: SdkError },
    Execute { lang: TmLang, err: SdkError },
    UnknownRule(RuleId),
    UnknownFile(FilePath),
    RuleIndexOverflow,
    MissingDone(TmLang),
    HitCollector(String),
}

impl fmt::Display for P3LangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StarlarkLoad { lang, err } => write!(f, "load starlark {}: {err}", lang.as_str()),
            Self::Compile { lang, err } => write!(f, "compile {}: {err}", lang.as_str()),
            Self::Execute { lang, err } => write!(f, "execute {}: {err}", lang.as_str()),
            Self::UnknownRule(rule) => write!(f, "result referenced unknown rule `{}`", rule.0),
            Self::UnknownFile(file) => {
                write!(f, "result referenced file `{}` outside corpus", file.0)
            }
            Self::RuleIndexOverflow => f.write_str("rule index exceeds u32::MAX"),
            Self::MissingDone(lang) => {
                write!(f, "execute {}: stream ended without Done", lang.as_str())
            }
            Self::HitCollector(msg) => f.write_str(msg),
        }
    }
}

struct PreparedLangBatch<K> {
    lang: TmLang,
    target_files: Files,
    starlark_request: Request,
    provider_kit: K,
    sdk_kit: K,
}

struct P3PackExecutor<'a, K: Instruments> {
    cache_dir: Option<&'a Path>,
    rule_specs: &'a [Option<&'a TastemakerRuleSpec>],
    rule_index_by_name: BTreeMap<&'a str, usize>,
    file_index_by_path: BTreeMap<&'a str, u32>,
    workers: Workers,
    py_ver: ryo_python::settings::TargetVersion,
    kit: K,
    hits: structural::StreamHitCollector,
    all_evaluated: BTreeSet<std::sync::Arc<str>>,
    all_replayed: BTreeSet<std::sync::Arc<str>>,
    all_unreadable: BTreeSet<std::sync::Arc<str>>,
    all_rejected: BTreeSet<std::sync::Arc<str>>,
    loaded_caches: usize,
    created_caches: usize,
}

impl<K: Instruments> P3PackExecutor<'_, K> {
    fn run_language(&mut self, batch: PreparedLangBatch<K>) -> Result<(), P3LangError> {
        let PreparedLangBatch {
            lang,
            target_files,
            starlark_request,
            provider_kit,
            sdk_kit,
        } = batch;
        let loaded_rules = self
            .kit
            .measure_with_counts(const { point_literal(b"bind.run") }, &[], || {
                ryo_binding_starlark::factory::new().load(starlark_request)
            })
            .map_err(|err| P3LangError::StarlarkLoad { lang, err })?;

        let cache = match self.cache_dir {
            Some(dir) => Cache::Directory(dir.to_path_buf()),
            None => Cache::Off,
        };

        macro_rules! run_sdk {
            ($provider_expr:expr) => {{
                let provider = $provider_expr;
                let client = ryo_sdk::factory::new(
                    Settings {
                        workers: self.workers,
                        cache,
                    },
                    Instrumented {
                        languages: &provider,
                        instruments: sdk_kit,
                    },
                );
                let program = self
                    .kit
                    .measure_with_counts(
                        const {
                            point_literal(
                                b"ryo_operators::direct_match::concepts::compiler::compile",
                            )
                        },
                        &[],
                        || client.compile(loaded_rules),
                    )
                    .map_err(|err| P3LangError::Compile { lang, err })?;
                let stream = program
                    .query_stream(target_files)
                    .map_err(|err| P3LangError::Execute { lang, err })?;
                let mut done_report = None;
                for item in stream {
                    match item {
                        Ok(StreamItem::Result(result)) => {
                            let Some(&global_rule) =
                                self.rule_index_by_name.get(result.rule.0.as_ref())
                            else {
                                return Err(P3LangError::UnknownRule(result.rule));
                            };
                            let hit_file = result.file.0.as_ref();
                            if let Some(spec) = self.rule_specs[global_rule]
                                && !path_allowed_by_globs(hit_file, &spec.include, &spec.exclude)
                            {
                                continue;
                            }
                            let Some(&file_idx) = self.file_index_by_path.get(hit_file) else {
                                return Err(P3LangError::UnknownFile(result.file));
                            };
                            let (s, e) = match result.span {
                                Span::Range(ByteSpan { start, end }) => (start.0, end.0),
                                Span::File => (0_u32, 0_u32),
                            };
                            let rule_u32 = u32::try_from(global_rule)
                                .map_err(|_| P3LangError::RuleIndexOverflow)?;
                            self.hits
                                .push_hit(file_idx, rule_u32, s, e)
                                .map_err(P3LangError::HitCollector)?;
                        }
                        Ok(StreamItem::Done(done)) => {
                            done_report = Some(done);
                        }
                        Err(err) => return Err(P3LangError::Execute { lang, err }),
                    }
                }
                done_report.ok_or(P3LangError::MissingDone(lang))?
            }};
        }

        let done = match lang {
            TmLang::Rust => run_sdk!(ryo_rust::factory::new(provider_kit)),
            TmLang::Typescript => run_sdk!(ryo_typescript::factory::new(provider_kit)),
            TmLang::Python => run_sdk!(ryo_python::factory::new(
                provider_kit,
                ryo_python::settings::Settings::new(self.py_ver),
            )),
            TmLang::Go => run_sdk!(ryo_go::factory::new(provider_kit)),
            TmLang::Toml => run_sdk!(ryo_toml::factory::new(provider_kit)),
            TmLang::Json => run_sdk!(ryo_json::factory::new(provider_kit)),
            TmLang::Html => run_sdk!(ryo_html::factory::new(provider_kit)),
            TmLang::Css => run_sdk!(ryo_css::factory::new(provider_kit)),
            TmLang::Markdown => run_sdk!(ryo_markdown::factory::new(provider_kit)),
            TmLang::Yaml => run_sdk!(ryo_yaml::factory::new(provider_kit)),
            TmLang::Sql => run_sdk!(ryo_sql::factory::new(provider_kit)),
            TmLang::Bash => run_sdk!(ryo_bash::factory::new(
                provider_kit,
                ryo_bash::settings::Settings::latest(),
            )),
            TmLang::Haskell => run_sdk!(ryo_haskell::factory::new(
                provider_kit,
                ryo_haskell::settings::Settings::latest(),
            )),
            TmLang::Elixir => run_sdk!(ryo_elixir::factory::new(provider_kit)),
        };

        match done.stats.cache {
            CacheOutcome::Loaded => self.loaded_caches += 1,
            CacheOutcome::Created => self.created_caches += 1,
            CacheOutcome::Disabled => {}
        }
        for path in done.stats.evaluated_files {
            self.all_evaluated.insert(path.0);
        }
        for path in done.stats.replayed_files {
            self.all_replayed.insert(path.0);
        }
        for path in done.stats.unreadable_files {
            self.all_unreadable.insert(path.0);
        }
        for rej in done.rejected_files {
            self.all_rejected.insert(rej.path.0);
        }
        Ok(())
    }
}

/// Execute a full P3 Tastemaker pack via the public `ryo` SDK (`Client::compile` + `Program::query`),
/// supporting single-file rules, parameterized rules, Stage-1 `extract` + Stage-2 `compare`,
/// `include`/`exclude` globs, and multi-language corpora.
pub(crate) fn run_tastemaker_p3<K: Instruments>(
    cli: &Cli,
    py_target: &str,
    request: &PackRequest,
    pack: &Path,
    kit: K,
) -> Result<NativeBatch, String> {
    ensure_unique_paths(request.files.iter().map(String::as_str))?;
    if cli.workers == 0 {
        return Err("workers must be positive".into());
    }
    let workers_count = cli.workers.min(request.files.len().max(1));
    let workers = Workers(NonZeroUsize::new(workers_count).expect("workers >= 1"));
    let overrides = load_request_json(cli.request_json.as_deref())?;
    let query_modules = overrides.as_ref().and_then(|r| r.query_modules.as_ref());
    let libraries = load_starlark_libraries(pack, query_modules, Some("rust/tastemaker"))?;
    let mut err_buf = String::new();

    let start = Instant::now();
    let cpu = ProcessTime::now();

    let rule_names: Vec<String> = request.rules.keys().cloned().collect();
    let rule_queries: Vec<&str> = request.rules.values().map(String::as_str).collect();
    let meta = request.tastemaker_meta.as_ref();
    let rule_specs: Vec<Option<&TastemakerRuleSpec>> = rule_names
        .iter()
        .map(|name| meta.and_then(|m| m.rule_specs.get(name)))
        .collect();

    let mut rule_lang_masks: Vec<u16> = Vec::with_capacity(rule_names.len());
    let mut active_langs_mask = 0_u16;
    for (idx, name) in rule_names.iter().enumerate() {
        if is_legacy_relational_query(rule_queries[idx]) {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{name}: legacy pre-P3 relational RyoQL (`let ... = select ...`) is unsupported on the canonical P3 engine; lift the rule to P3 structural (`match ...; emit ...`) or 2-stage (`extract ...; compare ...; emit ...`) RyoQL"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let mask = match rule_lang_mask(rule_specs[idx]) {
            Ok(m) => m,
            Err(other) => {
                err_buf.clear();
                if write!(
                    &mut err_buf,
                    "unsupported tastemaker rule language `{other}`"
                )
                .is_err()
                {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        active_langs_mask |= mask;
        rule_lang_masks.push(mask);
    }

    let mut rule_params: Vec<Option<BTreeMap<ParamKey, ParamValue>>> = rule_names
        .iter()
        .zip(rule_specs.iter())
        .map(|(name, spec)| match spec {
            Some(s) => json_params_to_binding_params(name, &s.parameters).map(Some),
            None => Ok(None),
        })
        .collect::<Result<Vec<_>, String>>()?;

    let py_ver = python_target(py_target)?;

    let beside_by_path: BTreeMap<&str, &str> = request
        .beside
        .iter()
        .map(|(p, body)| (p.as_str(), body.as_str()))
        .collect();
    let source_bytes = request.files.iter().try_fold(0_u64, |acc, rel| {
        let len = measure_file_bytes(
            &request.root,
            rel,
            beside_by_path.get(rel.as_str()).copied(),
        )?;
        Ok::<u64, String>(acc.saturating_add(len))
    })?;
    let mut beside_sources: BTreeMap<&str, SourceFile> = request
        .beside
        .iter()
        .map(|(rel, body)| {
            let executable = structural::disk_file_executable(&request.root.join(rel));
            (
                rel.as_str(),
                SourceFile {
                    path: FilePath::from(rel.as_str()),
                    bytes: FileBytes::from(body.as_bytes()),
                    meta: FileMeta {
                        executable,
                        readable: FileReadability::Readable,
                        module: SdkModulePath::from(""),
                    },
                },
            )
        })
        .collect();
    let file_index_by_path: BTreeMap<&str, u32> = request
        .files
        .iter()
        .enumerate()
        .map(|(idx, rel)| {
            let idx_u32 = u32::try_from(idx).expect("file count exceeds u32::MAX");
            (rel.as_str(), idx_u32)
        })
        .collect();
    let rule_index_by_name: BTreeMap<&str, usize> = rule_names
        .iter()
        .enumerate()
        .map(|(idx, name)| (name.as_str(), idx))
        .collect();

    let mut lang_disk_files: [Vec<DiskFile>; 14] = std::array::from_fn(|_| Vec::new());
    let mut lang_overrides: [Vec<SourceFile>; 14] = std::array::from_fn(|_| Vec::new());
    for rel in &request.files {
        let Some(lang) = TmLang::from_path(rel) else {
            continue;
        };
        if (active_langs_mask & lang.bit()) == 0 {
            continue;
        }
        let slot = lang as usize;
        if let Some(source) = beside_sources.remove(rel.as_str()) {
            lang_overrides[slot].push(source);
        } else {
            lang_disk_files[slot].push(DiskFile {
                path: FilePath::from(rel.as_str()),
                module: SdkModulePath::from(""),
            });
        }
    }

    let non_empty_langs: Vec<(TmLang, Vec<DiskFile>, Vec<SourceFile>)> = TmLang::ALL
        .into_iter()
        .zip(lang_disk_files)
        .zip(lang_overrides)
        .filter_map(|((lang, files), overrides)| {
            ((active_langs_mask & lang.bit()) != 0 && (!files.is_empty() || !overrides.is_empty()))
                .then_some((lang, files, overrides))
        })
        .collect();
    let non_empty_langs_mask = non_empty_langs
        .iter()
        .fold(0_u16, |acc, (lang, _, _)| acc | lang.bit());
    let mut rule_param_uses: Vec<u8> = rule_lang_masks
        .iter()
        .map(|&mask| (mask & non_empty_langs_mask).count_ones() as u8)
        .collect();
    let batch_count = non_empty_langs.len();
    let mut shared_libraries = Some(libraries);
    let mut executor = P3PackExecutor {
        cache_dir: cli.cache_dir.as_deref(),
        rule_specs: &rule_specs,
        rule_index_by_name,
        file_index_by_path,
        workers,
        py_ver,
        kit: kit.clone(),
        hits: structural::StreamHitCollector::new(crate::HIT_RAM_SPILL_THRESHOLD),
        all_evaluated: BTreeSet::new(),
        all_replayed: BTreeSet::new(),
        all_unreadable: BTreeSet::new(),
        all_rejected: BTreeSet::new(),
        loaded_caches: 0,
        created_caches: 0,
    };

    let mut run_err = None;
    let mut batches =
        non_empty_langs
            .into_iter()
            .enumerate()
            .map(|(batch_idx, (lang, files, overrides))| {
                let lang_bit = lang.bit();
                let entries: Vec<Entry> = rule_lang_masks
                    .iter()
                    .enumerate()
                    .filter_map(|(global_idx, &mask)| {
                        if (mask & lang_bit) == 0 {
                            return None;
                        }
                        let rule_name = rule_names[global_idx].as_str();
                        let remaining = rule_param_uses[global_idx].saturating_sub(1);
                        rule_param_uses[global_idx] = remaining;
                        let params = if remaining == 0 {
                            rule_params[global_idx].take().unwrap_or_default()
                        } else {
                            rule_params[global_idx].clone().unwrap_or_default()
                        };
                        Some(Entry {
                            id: RuleId::from(rule_name),
                            path: rule_entry_path(rule_name),
                            source: Source::from(rule_queries[global_idx]),
                            params,
                        })
                    })
                    .collect();
                let batch_libs = if batch_idx + 1 == batch_count {
                    shared_libraries.take().unwrap_or_default()
                } else {
                    shared_libraries
                        .as_ref()
                        .map(|libs| {
                            libs.iter()
                                .map(|(k, v)| {
                                    (ModulePath::from(k.0.as_str()), Source::from(v.0.as_str()))
                                })
                                .collect()
                        })
                        .unwrap_or_default()
                };
                PreparedLangBatch {
                    lang,
                    target_files: Files::Disk {
                        root: request.root.clone(),
                        files,
                        overrides,
                    },
                    starlark_request: Request {
                        entries,
                        libraries: batch_libs,
                    },
                    provider_kit: kit.clone(),
                    sdk_kit: kit.clone(),
                }
            });
    for batch in &mut batches {
        if let Err(err) = executor.run_language(batch) {
            run_err = Some(err);
            break;
        }
    }
    if let Some(err) = run_err {
        return Err(err.to_string());
    }
    let warm_cache_loaded = executor.loaded_caches;
    let warm_cache_created = executor.created_caches;

    let chunks = executor.hits.finish()?;
    let all_evaluated = executor.all_evaluated;
    let all_replayed = executor.all_replayed;
    let all_unreadable = executor.all_unreadable;
    let all_rejected = executor.all_rejected;

    let live_paths: Vec<String> = all_evaluated
        .into_iter()
        .map(|path| String::from(path.as_ref()))
        .collect();
    let replayed_paths: Vec<String> = all_replayed
        .into_iter()
        .filter(|path| {
            live_paths
                .binary_search_by(|s| s.as_str().cmp(path.as_ref()))
                .is_err()
        })
        .map(|path| String::from(path.as_ref()))
        .collect();
    let mut processed_paths: Vec<String> = live_paths
        .iter()
        .chain(replayed_paths.iter())
        .map(|path| String::from(path.as_str()))
        .collect();
    processed_paths.sort_unstable();
    let refused_files: Vec<String> = all_rejected
        .into_iter()
        .map(|path| String::from(path.as_ref()))
        .collect();
    let refused = refused_files.len();
    let live_refused = refused_files
        .iter()
        .filter(|path| live_paths.binary_search(path).is_ok())
        .count();
    let files_processed = live_paths.len();
    let cache_replayed = replayed_paths.len();
    let skipped = request.files.len().saturating_sub(processed_paths.len());
    let unread = all_unreadable.len();
    let unread_samples: Vec<String> = all_unreadable
        .into_iter()
        .take(16)
        .map(|path| String::from(path.as_ref()))
        .collect();

    Ok(NativeBatch {
        rules: rule_names,
        files: request.files.clone(),
        processed_paths,
        live_paths,
        replayed_paths,
        chunks,
        workers: workers_count,
        files_processed,
        cache_replayed,
        skipped,
        source_bytes,
        unread,
        unread_samples,
        refused,
        live_refused,
        refused_files,
        warm_cache_loaded,
        warm_cache_created,
        wall_ms: start.elapsed().as_secs_f64() * 1000.0,
        cpu_ms: cpu.elapsed().as_secs_f64() * 1000.0,
    })
}
