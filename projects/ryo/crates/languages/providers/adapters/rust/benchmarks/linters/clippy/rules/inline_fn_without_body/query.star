def arm0():
    n = child("attr")
    return select.ast("trait").has(child("assoc-item-list").has(child("fn").has(n).no(child("block-expr")))).has(n.decoration_target.is_("inline")).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::inline_fn_without_body,clippy::correctness,clippy::all"),
)
