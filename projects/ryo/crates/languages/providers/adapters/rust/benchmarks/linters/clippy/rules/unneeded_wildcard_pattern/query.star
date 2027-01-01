def arm0():
    rest = child("rest-pat").has(prior("comma").has(prior("wildcard-pat"))).first()
    start = child("wildcard-pat").no(prior("comma").has(prior("wildcard-pat")))
    return select.ast(["tuple-pat", "tuple-struct-pat"]).has(
        rest,
        start,
    ).has(
        start.start.is_(lt(rest.start)),
        maximum(series_start(start)).is_(start.start),
    ).emit(rest).span(start.start, rest.start)

def arm1():
    rest = child("rest-pat").first()
    limit = before(not_("wildcard-pat")).first()
    end = child("wildcard-pat")
    return select.ast(["tuple-pat", "tuple-struct-pat"]).has(
        rest.has(limit),
        child("wildcard-pat").has(prior("comma").has(prior("rest-pat"))).first(),
        end,
    ).has(
        end.start.is_(gt(rest.start)),
        end.start.is_(lt(limit.start)),
        maximum(series_start(end)).is_(end.start),
    ).emit(rest).span(rest.end, end.end)

def arm2():
    rest = select.ast("rest-pat")
    end = before("wildcard-pat")
    return rest.has(parent(["tuple-pat", "tuple-struct-pat"]), end.last()).no(before(not_("wildcard-pat"))).span(rest.end, end.end)

def arm3():
    rest = child("rest-pat").has(prior("comma").has(prior("record-pat-field").has(child("wildcard-pat")))).first()
    start = child("record-pat-field").has(child("wildcard-pat")).no(prior("comma").has(prior("record-pat-field").has(child("wildcard-pat"))))
    return select.ast("record-pat-field-list").has(
        rest,
        start,
    ).has(
        start.start.is_(lt(rest.start)),
        maximum(series_start(start)).is_(start.start),
    ).emit(rest).span(start.start, rest.start)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress_scoped("clippy::unneeded_wildcard_pattern,clippy::complexity,clippy::all"),
)
