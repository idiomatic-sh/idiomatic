QUERY = query(
    select.ast("bin-expr").has(field("op", ["shl", "shr", "amp", "pipe", "caret"]), child("bin-expr").has(field("op", ["plus", "minus", "star", "slash", "percent"]))),
    suppress = suppress_scoped("clippy::precedence,clippy::complexity,clippy::all"),
)
