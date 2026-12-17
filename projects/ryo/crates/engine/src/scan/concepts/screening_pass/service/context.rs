//! Derive both up-front and surviving-tail fill requests from the same group data.
use super::super::types::GroupScreenContext;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::PreparedGroup;
use crate::scan::concepts::upfront_fill::types::{GroupRuleEntry, UpfrontFillContext};
use crate::screen::types::Verdict;
use ryo_plan::lower::types::BindingNumber;
use ryo_table::table::types::Count;
/// Builds an [`UpfrontFillContext`] for either pre-checks upfront fills or post-checks tail fills.
pub(super) fn fill<'a>(
    catalog: &'a CatalogSnapshot,
    group: &'a PreparedGroup,
    entries: &'a [GroupRuleEntry],
    binding_nums: &'a [BindingNumber],
    verdicts: &'a [Verdict],
    ctx: &'a GroupScreenContext<'a>,
) -> UpfrontFillContext<'a> {
    UpfrontFillContext {
        catalog,
        group,
        entries,
        binding_nums,
        verdicts,
        language_name: ctx.language_name,
        source_bytes: Count::from(<&[u8]>::from(ctx.source_bytes).len()),
        file: ctx.file,
    }
}
