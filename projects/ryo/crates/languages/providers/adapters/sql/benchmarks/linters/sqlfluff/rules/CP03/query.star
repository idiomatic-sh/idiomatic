load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0(branch):
    p = select.ast(["function-call", "cast-expr"])
    fn = child(["ident", "keyword"])
    base = p.has(fn).no(child("period")).has(fn.start.is_(p.start), fn.text.matches(r"[A-Za-z]"))
    u = count_matches(fn.text, r"^[^a-z]*$")
    l = count_matches(fn.text, r"^[^A-Z]*$")
    c = count_matches(fn.text, r"^[^A-Za-z]*[A-Z][^A-Z]*$")
    if branch == 0:
        return base.has(first_in_file(u).is_(gt(u))).emit(fn)
    elif branch == 1:
        return base.has(first_in_file(l).is_(gt(l))).emit(fn)
    elif branch == 2:
        return base.has(first_in_file(u).is_(0), first_in_file(l).is_(0), first_in_file(c).is_(gt(c))).emit(fn)
    else:
        return base.has(
            first_in_file(u).is_(0),
            first_in_file(l).is_(0),
            first_in_file(c).is_(0),
            (first_in_file(fn.start) + u).is_(first_in_file(fn.start)),
        ).emit(fn)

QUERY = query(
    [arm0(branch) for branch in range(4)],
    suppress = suppress(["CP03"]),
)
