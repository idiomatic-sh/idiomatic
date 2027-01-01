load("go/revive/revive-directives.star", "suppress")

def arm0():
    last_non_err = child("parameter-declaration").no(field("type", "type-identifier", text = "error")).last()
    err_p = child("parameter-declaration").has(field("type", "type-identifier", text = "error"))
    return select.ast(["function-declaration", "method-declaration"]).has(
        field("result", "parameter-list").has(last_non_err, err_p)
    ).has(err_p.start.is_(lt(last_non_err.start)))

QUERY = query(
    arm0(),
    suppress = suppress(["error-return"]),
)
