//! Restore the original source IDs, files, and declared schema for the RyoQL replay.
use ryo_replay::{Capture, ReplayError};
use ryo_ryoql::check::types::{NamedRelationSchema, QueryRequest};
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::ModuleText;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Locate the multi-corpus replay subject directory.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/check")
}
/// Locate the authenticated Django input set used by the paired growth bench.
pub(crate) fn manifest() -> PathBuf {
    Capture::manifest(&subject_dir().join("django"))
}
/// Borrow the UTF-8 bytes of one verified artifact.
pub(crate) fn text<'a>(capture: &'a Capture, name: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(name)?).map_err(|error| ReplayError::new(error.to_string()))
}
/// Corpus-specific refusal mutations and probe words authenticated with the capture.
pub(crate) struct Mutations {
    /// Required scalar argument substring removed from the first root in binding replay.
    pub binding_needle: String,
    /// Fragment basename whose output columns are duplicated in checking replay.
    pub checking_fragment: String,
    /// Original fragment output column list replaced in checking replay.
    pub checking_from: String,
    /// Mutated duplicate output column list injected in checking replay.
    pub checking_to: String,
    /// Four filter words probed in conditions replay.
    pub conditions_words: [String; 4],
    /// Relation name replaced with an unregistered source in validation replay.
    pub validation_relation: String,
}
/// Load corpus-specific mutation parameters, falling back to the frozen Django defaults.
pub(crate) fn mutations(capture: &Capture) -> Result<Mutations, ReplayError> {
    let Ok(raw) = text(capture, "controls/mutations.capture") else {
        return Ok(Mutations {
            binding_needle: String::from(", code=\"LOG009\""),
            checking_fragment: String::from("noqa-line-map"),
            checking_from: String::from("id: node, file: file"),
            checking_to: String::from("id: node, id: file"),
            conditions_words: [
                String::from("f-string-part"),
                String::from("indent"),
                String::from("whitespace"),
                String::from("no-such-kind"),
            ],
            validation_relation: String::from("filesystem.read-failure"),
        });
    };
    let mut entries = BTreeMap::new();
    for line in raw.lines().filter(|line| !line.trim().is_empty()) {
        let (key, value) = line
            .split_once('\t')
            .ok_or_else(|| ReplayError::new("invalid mutation row"))?;
        let _previous = entries.insert(key, value);
    }
    let field = |key: &str| {
        entries
            .get(key)
            .copied()
            .map(str::to_owned)
            .ok_or_else(|| ReplayError::new(format!("missing mutation field {key}")))
    };
    let words: Vec<String> = field("conditions_words")?
        .split(',')
        .map(str::to_owned)
        .collect();
    let conditions_words: [String; 4] = words.try_into().map_err(|actual: Vec<String>| {
        ReplayError::new(format!(
            "conditions_words must have four entries, got {}",
            actual.len()
        ))
    })?;
    Ok(Mutations {
        binding_needle: field("binding_needle")?,
        checking_fragment: field("checking_fragment")?,
        checking_from: field("checking_from")?,
        checking_to: field("checking_to")?,
        conditions_words,
        validation_relation: field("validation_relation")?,
    })
}
/// Load one module catalog from a manifest-listed fragment inventory file, or `-` for empty.
fn catalog_from(capture: &Capture, list_path: &str) -> Result<QueryModuleCatalog, ReplayError> {
    if list_path == "-" {
        return QueryModuleCatalog::try_from(Vec::from([]))
            .map_err(|error| ReplayError::new(error.to_string()));
    }
    let inventory = text(capture, list_path)?;
    let fragments = inventory
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|row| {
            let (id, path) = row
                .split_once('\t')
                .ok_or_else(|| ReplayError::new("missing captured document identity or path"))?;
            let body = text(capture, path)?;
            QueryModuleSource::try_from(ModuleText {
                id: id.into(),
                text: body.into(),
            })
            .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    QueryModuleCatalog::try_from(Vec::from(fragments))
        .map_err(|error| ReplayError::new(error.to_string()))
}
/// Rebuild the two original document bundles and any declared named schema.
pub(crate) fn documents(capture: &Capture) -> Result<Vec<QueryRequest>, ReplayError> {
    let named = match text(capture, "named-schema.capture") {
        Ok(raw) if !raw.trim().is_empty() => {
            let shape = raw
                .lines()
                .map(|line| {
                    let (name, kind) = line
                        .split_once('\t')
                        .ok_or_else(|| ReplayError::new("missing column kind"))?;
                    let kind = match kind {
                        "Node" => CellKind::Node,
                        "Symbol" => CellKind::Symbol,
                        "Number" => CellKind::Number,
                        "File" => CellKind::File,
                        "Span" => CellKind::Span,
                        other => {
                            return Err(ReplayError::new(format!(
                                "unexpected captured column kind {other}"
                            )));
                        }
                    };
                    Ok(ShapeColumn {
                        name: name.to_owned().into(),
                        kind,
                    })
                })
                .collect::<Result<Vec<_>, ReplayError>>()?;
            let relation = NamedRelationSchema {
                name: "indent-region".to_owned().into(),
                columns: shape,
            };
            vec![relation]
        }
        _ => Vec::new(),
    };
    let roots: Vec<(String, String, String)> = match text(capture, "roots.list") {
        Ok(raw) => raw
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let mut parts = line.split('\t');
                let id = parts
                    .next()
                    .ok_or_else(|| ReplayError::new("missing root identity"))?;
                let file = parts
                    .next()
                    .ok_or_else(|| ReplayError::new("missing root path"))?;
                let frags = parts
                    .next()
                    .ok_or_else(|| ReplayError::new("missing root fragments entry"))?;
                Ok((id.to_owned(), file.to_owned(), frags.to_owned()))
            })
            .collect::<Result<Vec<_>, ReplayError>>()?,
        Err(_) => vec![
            (
                String::from("LOG009"),
                String::from("rule.ryoql"),
                String::from("fragments.list"),
            ),
            (
                String::from("E902"),
                String::from("controls/E902.ryoql"),
                String::from("-"),
            ),
        ],
    };
    roots
        .into_iter()
        .map(|(id, file, frags)| {
            let modules = catalog_from(capture, &frags)?;
            Ok(QueryRequest {
                text: RyoQlQuery::try_from(QueryBundle {
                    id: id.as_str().into(),
                    text: text(capture, &file)?.into(),
                    catalog: &modules,
                })
                .map_err(|error| ReplayError::new(error.to_string()))?,
                named: named.clone(),
                hosted: Vec::new(),
                observations: Vec::new(),
            })
        })
        .collect()
}
/// Restore and authenticate the complete captured workload before the timed region.
pub(crate) fn fixtures() -> Result<Vec<QueryRequest>, ReplayError> {
    documents(&Capture::load(&manifest())?)
}

/// Restore the one-call control used to isolate work repeated by the full rule pack.
pub(crate) fn invocation(capture: &Capture) -> Result<QueryRequest, ReplayError> {
    let catalog = catalog_from(capture, "controls/module.list")?;
    let source = text(capture, "controls/invoke.ryoql")?;
    let text = RyoQlQuery::try_from(QueryBundle {
        id: "invoke".into(),
        text: source.into(),
        catalog: &catalog,
    })
    .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(QueryRequest {
        text,
        named: Vec::new(),
        observations: Vec::new(),
        hosted: Vec::new(),
    })
}
