load("python/ruff/noqa-directives.star", "suppress")

SCOPES = ["function-def", "async-function-def", "class-def"]

def items_call(attr, check_no_args):
    c = field("iter", "call").has(attr.has(field("attr", "identifier", text = "items")))
    if check_no_args:
        c = c.no(contains(not_("keyword"), outside = "call").has(parent("call-arguments")))
    return c

def arm0():
    e1 = field("elts", "name")
    e2 = field("elts")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.first(), e2.last()).count(field("elts"), 2), items_call(attr, True)).has(e1.field_index.is_(0), e2.field_index.is_(1), e1.binding_reads.is_(0)).emit(attr)

def arm1():
    e1 = field("elts")
    e2 = field("elts", "name")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.first(), e2.last()).count(field("elts"), 2), items_call(attr, True)).has(e1.field_index.is_(0), e2.field_index.is_(1), e2.binding_reads.is_(0)).emit(attr)

def arm2():
    e1 = field("elts", "name")
    e2 = field("elts", "name")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.first(), e2.last()).count(field("elts"), 2), items_call(attr, False)).has(e1.field_index.is_(0), e2.field_index.is_(1), e1.binding_reads.is_(0), e2.binding_reads.is_(0)).emit(attr)

def arm3():
    e1 = field("elts", "tuple")
    e2 = field("elts")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.no(contains(not_(["name", "tuple"]))).first(), e2.last()).count(field("elts"), 2), items_call(attr, True)).has(e1.field_index.is_(0), e2.field_index.is_(1)).emit(attr)

def arm4():
    e1 = field("elts", "tuple")
    n = contains("name")
    e2 = field("elts", "name")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.has(n).first(), e2.last()).count(field("elts"), 2), items_call(attr, False)).has(e1.field_index.is_(0), e2.field_index.is_(1), n.binding_reads.is_(gt(0)), e2.binding_reads.is_(gt(0))).emit(attr)

def arm5():
    e1 = field("elts", "name")
    e2 = field("elts", "tuple")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.first(), e2.no(contains(not_(["name", "tuple"]))).last()).count(field("elts"), 2), items_call(attr, True)).has(e1.field_index.is_(0), e2.field_index.is_(1)).emit(attr)

def arm6():
    e1 = field("elts", "name")
    e2 = field("elts", "tuple")
    n = contains("name")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.first(), e2.has(n).last()).count(field("elts"), 2), items_call(attr, False)).has(e1.field_index.is_(0), e2.field_index.is_(1), n.binding_reads.is_(gt(0)), e1.binding_reads.is_(gt(0))).emit(attr)

def arm7():
    e1 = field("elts", "tuple")
    n1 = contains("name")
    e2 = field("elts", "tuple")
    n2 = contains("name")
    attr = field("func", "attribute")
    return select.ast(["for", "async-for"]).has(field("target", "tuple").has(e1.has(n1).first(), e2.has(n2).last()).count(field("elts"), 2), items_call(attr, False)).has(e1.field_index.is_(0), e2.field_index.is_(1), n1.binding_reads.is_(gt(0)), n2.binding_reads.is_(gt(0))).emit(attr)

def unless_rebound(check_first):
    e1 = field("elts", "name") if check_first else field("elts")
    e2 = field("elts") if check_first else field("elts", "name")
    unused = e1 if check_first else e2
    attr = field("func", "attribute")
    other = contains("name", outside = SCOPES, binding_id = unused.binding_id, binding_reads = gt(0))
    return select.ast(SCOPES + ["module"]).has(
        contains(["for", "async-for"], outside = SCOPES).has(
            field("target", "tuple").has(e1.first(), e2.last()).count(field("elts"), 2),
            items_call(attr, False),
        ),
        other,
    ).no(
        contains("name", outside = SCOPES, binding_id = unused.binding_id).has(parent("delete")),
    ).has(
        e1.field_index.is_(0),
        e2.field_index.is_(1),
        unused.binding_reads.is_(0),
    ).emit(attr)

QUERY = query(
    [arm0(), arm1(), arm3(), arm5()],
    unless = [arm2(), arm4(), arm6(), arm7(), unless_rebound(True), unless_rebound(False)],
    suppress = suppress(["PERF102"]),
)
