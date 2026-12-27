//! Helper checks for the `connection` benchmark suite.

use super::{
    Demand, Dictionary, FileFactsServicePort, Fill, KeyedFillDispatch, LanguagesServicePort,
    Position, Recognition, RenderContext, RenderOutcome, RenderRequest, SourcePath, TokenLink,
};

/// Replay both syntax-node requests against the same per-file source.
pub(super) fn count_renders(
    source: &mut impl FileFactsServicePort,
    context: &RenderContext,
    words: &mut Dictionary,
) -> u64 {
    let mut count = 0_u64;
    for node_idx in 0_u32..2_u32 {
        let render_req = RenderRequest {
            node: Position::from(node_idx),
            context,
        };
        let outcome = FileFactsServicePort::render(source, render_req, words);
        if matches!(outcome, Ok(RenderOutcome::Rendered(_))) {
            count += 1;
        }
    }
    count
}

/// Check the registry before it is consumed by the project port.
pub(super) fn check_registry(registry: &impl LanguagesServicePort) {
    let languages = LanguagesServicePort::connections(registry).len();
    assert_eq!(languages, 1, "one language was registered");
    let skipped = LanguagesServicePort::skipped(registry).ranges.is_empty();
    assert!(skipped, "no directory is skipped");
    let reads = LanguagesServicePort::reads(registry, SourcePath::from("Cargo.toml"));
    assert_eq!(
        reads,
        Recognition::Reads,
        "the linked language recognizes the manifest path"
    );
}

/// Exercise the whole-relation and keyed paths on the same bound reader.
pub(crate) fn keyed_links<T>(
    reader: &mut T,
    file: &mut T::File<'_>,
    words: &mut Dictionary,
    demand: &Demand,
) -> Fill
where
    T: KeyedFillDispatch<Relation = TokenLink>,
{
    match demand {
        Demand::Columns(_) | Demand::Exists => KeyedFillDispatch::fill_all(
            reader,
            ryo_language::connection::types::FillContext { file, words },
        ),
        Demand::Key { column, key } => KeyedFillDispatch::fill_by_key(
            reader,
            ryo_language::connection::types::FillContext { file, words },
            *column,
            *key,
        ),
    }
}
