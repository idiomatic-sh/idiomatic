//! Points-suite-specific builders (`tests/points/main.rs`).
use super::integration;
use ryo_language::author::types::{FilePath, RootPath};
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, DiskListing, MaxRows, QueryCorpus, QueryGlob, QueryLanguage,
    QueryProjectScope, QueryRule, RunRequest,
};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Seeded rules and local query prepared for the full-point sweep.
pub(crate) struct SeededPointsRepo {
    /// Local and cross-file valid rules.
    rules: BTreeMap<RuleId, QueryRule>,
    /// Parsed local line-count query reused in `rows` checks.
    local_q: RyoQlQuery,
    /// Single broken rule exercising `RefusalOutboundPort`.
    broken_rules: BTreeMap<RuleId, QueryRule>,
}

impl SeededPointsRepo {
    /// Builds a walked disk-corpus request for the valid seeded rules.
    pub(crate) fn valid_disk_request(&self, root: &Path) -> BatchQueryRequest {
        disk_request(root, self.rules.clone())
    }

    /// Builds a walked disk-corpus request for the broken rule.
    pub(crate) fn broken_disk_request(&self, root: &Path) -> BatchQueryRequest {
        disk_request(root, self.broken_rules.clone())
    }

    /// Builds a listed + glob-filtered disk-corpus request for the valid seeded rules.
    pub(crate) fn listed_glob_request(
        &self,
        root: &Path,
        paths: Vec<&str>,
        globs: Vec<String>,
    ) -> BatchQueryRequest {
        listed_glob_request(
            root,
            self.rules.clone(),
            paths.into_iter().map(file_path).collect(),
            globs,
        )
    }

    /// Builds a `rows` [`RunRequest`] executing the seeded local line-count query.
    pub(crate) fn local_rows_request(&self, root: &Path, limit: MaxRows) -> RunRequest {
        RunRequest {
            root: root.to_path_buf(),
            queries: vec![self.local_q.clone()],
            limit,
        }
    }
}

/// Seeds the temporary points repository and builds the standard local, cross, and broken rules.
pub(crate) fn seed_points_repo(repo_dir: &Path) -> Result<SeededPointsRepo, String> {
    fs::write(repo_dir.join("a.txt"), "hello world\n")
        .map_err(|err| format!("write a.txt: {err}"))?;
    fs::write(repo_dir.join("b.txt"), "second file\n")
        .map_err(|err| format!("write b.txt: {err}"))?;
    fs::write(repo_dir.join("c.txt"), "third file\n")
        .map_err(|err| format!("write c.txt: {err}"))?;
    let local_q = integration::make_query(
        "let rows = select lines from \"filesystem.line-count\";\nemit rows subject lines key(lines);",
    )
    .map_err(|err| format!("local query parses: {err:?}"))?;
    let cross_q = integration::make_query(
        "let files = select path from \"filesystem.file\";\nemit files subject path key(path);",
    )
    .map_err(|err| format!("cross query parses: {err:?}"))?;
    let broken_q = integration::make_query(
        "let bad = select x from \"unknown.relation\";\nemit bad subject x key(x);",
    )
    .map_err(|err| format!("broken query parses: {err:?}"))?;
    let local_id =
        integration::rule_id("r_local").map_err(|err| format!("valid rule id: {err:?}"))?;
    let cross_id =
        integration::rule_id("r_cross").map_err(|err| format!("valid rule id: {err:?}"))?;
    let bad_id = integration::rule_id("r_bad").map_err(|err| format!("valid rule id: {err:?}"))?;
    let mut rules = BTreeMap::new();
    let _p1 = rules.insert(local_id, integration::named_query(local_q.clone()));
    let _p2 = rules.insert(cross_id, integration::named_query(cross_q));
    let broken_rules = BTreeMap::from([(bad_id, integration::named_query(broken_q))]);
    Ok(SeededPointsRepo {
        rules,
        local_q,
        broken_rules,
    })
}

/// Builds a [`FilePath`] from `&str`.
pub(crate) fn file_path(path: &str) -> FilePath {
    FilePath::from(path.to_owned())
}

/// Builds a [`RootPath`] from a filesystem [`Path`].
pub(crate) fn root_path(path: &Path) -> RootPath {
    RootPath::from(path.to_string_lossy().into_owned())
}

/// Builds a walked disk-corpus [`BatchQueryRequest`] rooted at `root`.
fn disk_request(root: &Path, rules: BTreeMap<RuleId, QueryRule>) -> BatchQueryRequest {
    BatchQueryRequest {
        root: root.to_path_buf(),
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    }
}

/// Builds a listed disk-corpus [`BatchQueryRequest`] with a glob filter (exercising `corpus.stat`
/// and `path_globs.{parse,compile,select}`).
fn listed_glob_request(
    root: &Path,
    rules: BTreeMap<RuleId, QueryRule>,
    paths: Vec<FilePath>,
    globs: Vec<String>,
) -> BatchQueryRequest {
    BatchQueryRequest {
        root: root.to_path_buf(),
        corpus: QueryCorpus::Disk(DiskListing::Listed(paths)),
        overlay: Vec::new(),
        rules,
        file_globs: globs.into_iter().map(QueryGlob).collect(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope::default(),
    }
}
