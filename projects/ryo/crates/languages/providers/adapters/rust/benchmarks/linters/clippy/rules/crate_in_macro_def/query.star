def arm0():
    a = child("attr")
    end = contains("colon")
    start = prev("colon")
    c = prior("crate-kw")
    return select.ast(["macro-rules", "macro-def"]).has(a, end.has(start.has(c.no(prior("dollar")))).first()).has(start.end.is_(end.start), a.decoration_target.is_("macro_export")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::crate_in_macro_def,clippy::suspicious,clippy::all"),
)
