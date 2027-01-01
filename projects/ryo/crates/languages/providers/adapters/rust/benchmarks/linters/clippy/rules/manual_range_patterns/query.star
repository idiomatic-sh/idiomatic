def arm0():
    a = child()
    return select.ast("or-pat").has(a, child(["literal-pat", "range-pat", "paren-pat"])).count(child(), gt(2)).has(maximum(series_diff(series_col(a, "range_start"), series_col(a, "range_end"))).is_(le(0)), maximum(series_diff(series_col(a, "range_start"), series_prior_max(series_col(a, "range_end"), series_col(a, "range_start")))).is_(le(1)))

def arm1():
    a = child()
    return select.ast("or-pat").has(a, child("range-pat")).count(child(), gt(1)).has(maximum(series_diff(series_col(a, "range_start"), series_col(a, "range_end"))).is_(le(0)), maximum(series_diff(series_col(a, "range_start"), series_prior_max(series_col(a, "range_end"), series_col(a, "range_start")))).is_(le(1)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::manual_range_patterns,clippy::complexity,clippy::all"),
)
