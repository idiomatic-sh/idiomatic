load("python/ruff/noqa-directives.star", "suppress")

CMP_TAGS = ["eqequal", "notequal", "less", "lessequal", "greater", "greaterequal"]
COMP_KINDS = ["tuple", "list", "dict", "bin-op", "unary-op"]
ALLOWED_CONST = ["constant", "tuple", "list", "dict", "bin-op", "unary-op"]
ALLOWED_WITH_NAME = ALLOWED_CONST + ["name", "attribute"]

def arm0():
    l = field("left", COMP_KINDS)
    return select.ast("compare", tag = CMP_TAGS).has(l, field("comparators", not_("constant"))).count(field("comparators"), 1).has(l.op.is_(not_("name-token")))

def arm1():
    l = field("left", ["name", "attribute"])
    return select.ast("compare", tag = CMP_TAGS).has(l, field("comparators", not_("constant"))).count(field("comparators"), 1).has(l.static_name.matches(not_(r"[a-z]")), l.static_name.matches(not_(r"\p{Ll}")), l.static_name.matches(r"\p{Lu}|\p{Lt}"))

def unless_left_bad_kind():
    return select.ast("compare").has(field("left", COMP_KINDS).has(contains(not_(ALLOWED_WITH_NAME)))).count(field("comparators"), 1)

def unless_left_not_op():
    return select.ast("compare").has(field("left", COMP_KINDS).has(contains("unary-op", tag = "name-token"))).count(field("comparators"), 1)

def unless_left_no_upper():
    bad = contains(["name", "attribute"])
    return select.ast("compare").has(field("left", COMP_KINDS).has(bad.has(bad.static_name.matches(not_(r"\p{Lu}|\p{Lt}"))).no(parent("attribute")))).count(field("comparators"), 1)

def unless_left_has_lower():
    bad = contains(["name", "attribute"])
    return select.ast("compare").has(field("left", COMP_KINDS).has(bad.has(bad.static_name.matches(r"\p{Ll}")).no(parent("attribute")))).count(field("comparators"), 1)

def arm2():
    r = field("comparators", ["name", "attribute"])
    return select.ast("compare").has(field("left", ["name", "attribute"]), r).count(field("comparators"), 1).has(r.static_name.matches(r"\p{Lu}|\p{Lt}"), r.static_name.matches(not_(r"\p{Ll}")))

def arm3():
    r = field("comparators", ["name", "attribute"])
    return select.ast("compare").has(field("left", COMP_KINDS).has(contains(["name", "attribute"])), r).count(field("comparators"), 1).has(r.static_name.matches(r"\p{Lu}|\p{Lt}"), r.static_name.matches(not_(r"\p{Ll}")))

QUERY = query(
    [
        select.ast("compare", tag = CMP_TAGS).has(field("left", "constant"), field("comparators", not_("constant"))).count(field("comparators"), 1),
        arm0(),
        arm1(),
    ],
    unless = [
        unless_left_bad_kind(),
        unless_left_not_op(),
        unless_left_no_upper(),
        unless_left_has_lower(),
        select.ast("compare").has(field("comparators", ["tuple", "list", "dict", "bin-op"]).no(contains(not_(ALLOWED_CONST)))).count(field("comparators"), 1),
        select.ast("compare").has(field("comparators", "unary-op", tag = ["plus", "minus", "tilde"]).no(contains(not_(ALLOWED_CONST)))).count(field("comparators"), 1),
        arm2(),
        arm3(),
        select.ast("compare").has(field("left", ["name", "attribute"]), field("comparators", COMP_KINDS).no(contains(not_(ALLOWED_WITH_NAME)))).count(field("comparators"), 1),
        select.ast("compare").has(field("left", COMP_KINDS).has(contains(["name", "attribute"])), field("comparators", COMP_KINDS).no(contains(not_(ALLOWED_WITH_NAME)))).count(field("comparators"), 1),
    ],
    suppress = suppress(["SIM300"]),
)
