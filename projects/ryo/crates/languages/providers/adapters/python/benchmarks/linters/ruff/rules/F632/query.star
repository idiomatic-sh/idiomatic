load("python/ruff/noqa-directives.star", "suppress")

LIT_KINDS = ["list", "set", "dict", "list-comp", "set-comp", "dict-comp"]
NON_SINGLETON_CONST = not_(["None", "True", "False", "..."])
GAP_BEFORE = r"^(?:\s|\\|#[^\n]*|\(|\))*$"
GAP_AFTER = r"^(?:\s|\\|#[^\n]*|not|\(|\))*$"

def arm0():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    opnd = field("left", LIT_KINDS)
    return cmp.has(is_tok, opnd).has(between(opnd, is_tok).matches(GAP_BEFORE)).keyed(is_tok)

def arm1():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    c = field("left", "constant", text = NON_SINGLETON_CONST)
    return cmp.has(is_tok, c).has(between(c, is_tok).matches(GAP_BEFORE)).keyed(is_tok)

def arm2():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    opnd = field("left", "tuple")
    return cmp.has(is_tok, opnd.no(contains(not_(["constant", "tuple"])))).has(between(opnd, is_tok).matches(GAP_BEFORE)).keyed(is_tok)

def arm3():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    return cmp.has(is_tok.first(), field("comparators", LIT_KINDS).first()).count(field("comparators"), 1).keyed(is_tok)

def arm4():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    return cmp.has(is_tok.first(), field("comparators", "constant", text = NON_SINGLETON_CONST).first()).count(field("comparators"), 1).keyed(is_tok)

def arm5():
    cmp = select.ast("compare", tag = "name-token")
    is_tok = child("name-token", text = "is")
    return cmp.has(is_tok.first(), field("comparators", "tuple").no(contains(not_(["constant", "tuple"]))).first()).count(field("comparators"), 1).keyed(is_tok)

def chained_after_is(opnd_fn):
    is_tok = select.ast("name-token", text = "is")
    cmp = parent("compare")
    opnd = opnd_fn(is_tok)
    return is_tok.has(cmp.has(opnd.first()).count(field("comparators"), gt(1))).has(between(is_tok, opnd).matches(GAP_AFTER)).emit(cmp).keyed(is_tok)

def chained_before_is(opnd_fn):
    is_tok = select.ast("name-token", text = "is")
    cmp = parent("compare")
    opnd = opnd_fn(is_tok)
    return is_tok.has(cmp.has(opnd.last()).count(field("comparators"), gt(1))).has(between(opnd, is_tok).matches(GAP_BEFORE)).emit(cmp).keyed(is_tok)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        chained_after_is(lambda is_tok: field("comparators", LIT_KINDS, start = gt(is_tok.end))),
        chained_after_is(lambda is_tok: field("comparators", "constant", text = NON_SINGLETON_CONST, start = gt(is_tok.end))),
        chained_after_is(lambda is_tok: field("comparators", "tuple", start = gt(is_tok.end)).no(contains(not_(["constant", "tuple"])))),
        chained_before_is(lambda is_tok: field("comparators", LIT_KINDS, end = lt(is_tok.start))),
        chained_before_is(lambda is_tok: field("comparators", "constant", text = NON_SINGLETON_CONST, end = lt(is_tok.start))),
        chained_before_is(lambda is_tok: field("comparators", "tuple", end = lt(is_tok.start)).no(contains(not_(["constant", "tuple"])))),
    ],
    suppress = suppress(["F632"]),
)
