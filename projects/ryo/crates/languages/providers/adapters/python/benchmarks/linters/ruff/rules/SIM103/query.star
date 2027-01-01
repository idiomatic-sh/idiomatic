load("python/ruff/noqa-directives.star", "suppress")

TC_QNS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]
SYS_TC_QNS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING", "sys.platform", "sys.version_info"]

def no_tc_test(s):
    return s.no(
        field("test", "name", qualified_name = TC_QNS),
        field("test", "name", static_name = "TYPE_CHECKING"),
        field("test", "attribute", qualified_name = SYS_TC_QNS),
        field("test").has(contains(["name", "attribute"], qualified_name = SYS_TC_QNS)),
    )

def arm0(branch):
    root = select.ast("if")
    kw = child("name-token", text = "if")
    b1 = field("value", "constant", text = "True" if branch == 0 else "False")
    b2 = field("value", "constant", text = "False" if branch == 0 else "True")
    r2 = field("body", "return").has(b2.first()).no(after(), before())
    return no_tc_test(
        root.count(field("body"), 1).has(
            kw.first(),
            field("body", "return").has(b1.first()).first(),
            field("orelse", "elif-else-clause", starts_with = "else").no(after("elif-else-clause")).has(r2),
        ),
    ).has(kw.start.is_(root.start)).emit(kw).span(kw, r2)

def arm1(branch):
    e1 = field("orelse", "elif-else-clause", starts_with = "elif")
    e2 = field("orelse", "elif-else-clause", starts_with = "else", start = gt(e1.start))
    r1 = field("body", "return")
    b1 = field("value", "constant", text = "True" if branch == 0 else "False")
    r2 = field("body", "return")
    b2 = field("value", "constant", text = "False" if branch == 0 else "True")
    return no_tc_test(
        select.ast("if").has(
            e1.count(field("body"), 1).has(r1.has(b1.first()).first()),
            e2.count(field("body"), 1).has(r2.has(b2.first()).first()).first(),
        ),
    ).has(e2.field_index.is_(e1.field_index + 1)).emit(e1).span(e1, r2)

def arm_seq(owners, fld, branch, extra_between = None):
    root = field(fld, "if")
    kw = child("name-token", text = "if")
    b1 = field("value", "constant", text = "True" if branch == 0 else "False")
    b2 = field("value", "constant", text = "False" if branch == 0 else "True")
    r2 = field(fld, "return", start = gt(root.start)).has(b2.first())
    s = select.ast(owners).has(
        no_tc_test(
            root.count(field("body"), 1).no(field("orelse")).has(
                kw.first(),
                field("body", "return").has(b1.first()).first(),
            ),
        ),
        r2.first(),
    )
    conds = [kw.start.is_(root.start), r2.field_index.is_(root.field_index + 1)]
    if extra_between != None:
        conds.append(between(root, r2).matches(not_(extra_between)))
    return s.has(*conds).emit(kw).span(kw, r2)

def arm5(branch):
    root = field("body", "if")
    kw = child("name-token", text = "if")
    b1 = field("value", "constant", text = "True" if branch == 0 else "False")
    b2 = field("value", "constant", text = "False" if branch == 0 else "True")
    r2 = field("body", "return", start = gt(root.start)).has(b2.first())
    return select.ast("elif-else-clause").has(
        no_tc_test(
            root.count(field("body"), 1).no(field("orelse")).has(
                kw.first(),
                field("body", "return").has(b1.first()).first(),
            ),
        ),
        r2.first(),
    ).has(kw.start.is_(root.start), r2.field_index.is_(root.field_index + 1), between(root, r2).matches(r"^\s*$")).emit(kw).span(kw, r2)

BODY_OWNERS = ["function-def", "async-function-def", "class-def", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "except-handler", "match-case"]
ORELSE_OWNERS = ["for", "async-for", "while", "try", "try-star"]

QUERY = query(
    [arm0(b) for b in range(2)]
    + [arm1(b) for b in range(2)]
    + [arm_seq(BODY_OWNERS, "body", b, r"(?m)^[ \t]*(?:else|finally)\s*:") for b in range(2)]
    + [arm_seq(ORELSE_OWNERS, "orelse", b, r"(?m)^[ \t]*finally\s*:") for b in range(2)]
    + [arm_seq(["try", "try-star"], "finalbody", b) for b in range(2)]
    + [arm5(b) for b in range(2)],
    suppress = suppress(["SIM103"]),
)
