load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("elts", ["constant", "joined-str"])
    return select.ast(["list", "tuple", "set"]).has(s.count(contains(["string", "fstring-start"], outside = "formatted-value"), gt(1))).emit(s)

def arm1():
    s = select.ast(["constant", "joined-str"])
    lp = prior("lpar")
    return s.has(parent(["list", "set"]), lp).has(between(lp, s).matches(r"^(?:\s|\\|#[^\n]*)*$"))

def arm2():
    s = select.ast(["constant", "joined-str"])
    col = parent("tuple")
    lp = prior("lpar")
    return s.has(col, lp).has(lp.start.is_(gt(col.start)), between(lp, s).matches(r"^(?:\s|\\|#[^\n]*)*$"))

def arm3():
    col = select.ast("tuple")
    s = field("elts", ["constant", "joined-str"])
    lp = child("lpar").first()
    rp = child("rpar", start = ge(s.end)).first()
    return col.has(lp, s, rp).has(
        lp.start.is_(col.start),
        lp.end.is_(le(s.start)),
        between(lp, s).matches(r"^(?:\s|\\|#[^\n]*)*$"),
        rp.end.is_(lt(col.end)),
        between(s, rp).matches(r"^(?:\s|\\|#[^\n]*)*$"),
    ).emit(s)

QUERY = query(
    arm0(),
    unless = [arm1(), arm2(), arm3()],
    suppress = suppress(["ISC004"]),
)
