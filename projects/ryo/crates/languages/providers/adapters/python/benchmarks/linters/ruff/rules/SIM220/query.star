load("python/ruff/noqa-directives.star", "suppress")

PURE_CTORS = ["list", "tuple", "set", "dict", "frozenset"]
SAFE_BINOP_SIDES = ["constant", "joined-str", "list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp"]
DEF_OUT = ["function-def", "async-function-def", "class-def"]

def arm0():
    b = select.ast("bool-op")
    p = field("values", "name")
    u = field("values", "unary-op")
    n = field("operand", "name")
    return b.has(child("name-token", text = "and"), p, u.has(child("name-token", text = "not"), n)).no(contains(["named-expr", "subscript"])).has(p.static_name.is_(n.static_name)).keyed(u)

def unless_impure(inner):
    u = field("values", "unary-op")
    return select.ast("bool-op").has(u, inner).keyed(u)

def unless_shadowed_or_decl(use_decl, branch):
    b = select.ast("bool-op")
    u = field("values", "unary-op")
    lam = ancestor("lambda", start = gt(b.start))
    if branch == 0:
        s = parent(["assign", "delete"], start = lt(b.start))
        link = declaration("name").has(s) if use_decl else shadowed("name").has(s)
        return b.has(u, contains("call").has(lam, field("func", "name", static_name = PURE_CTORS).has(link)).first()).keyed(u)
    s = parent(["assign", "delete"], scope_id = 0)
    link = declaration("name").has(s) if use_decl else shadowed("name").has(s)
    return b.has(u, contains("call").has(lam, field("func", "name", static_name = PURE_CTORS).has(link)).first()).has(b.scope_id.is_(gt(0))).keyed(u)

def arm3():
    b = select.ast("bool-op")
    u = field("values", "unary-op")
    lam = ancestor("lambda", start = gt(b.start))
    return b.has(u, contains("call").has(lam, field("func", "name", static_name = PURE_CTORS).has(shadowed("arg"))).first()).keyed(u)

def arm4():
    b = select.ast("bool-op")
    u = field("values", "unary-op")
    lam = ancestor("lambda", start = gt(b.start))
    return b.has(u, contains("call").has(lam, field("func", "name", static_name = PURE_CTORS).has(declaration("arg").has(ancestor(["function-def", "async-function-def"], outside = "lambda")))).first()).keyed(u)

def arm_class_shadow(nm):
    b = ancestor("bool-op")
    u = field("values", "unary-op")
    a = field("body", "assign", start = lt(b.start)).has(field("targets", "name", static_name = nm)).first()
    return select.ast("call").has(
        field("func", "name", static_name = nm),
        ancestor("lambda").has(
            b.has(
                u,
                nearest("class-def", outside = ["function-def", "async-function-def"]).has(a),
            ),
        ),
    ).emit(b).keyed(u)

QUERY = query(
    arm0(),
    unless = [
        unless_impure(contains("call").has(child("call-arguments").has(child()))),
        unless_impure(contains("call").has(field("func", not_("name")))),
        unless_impure(contains("call").has(field("func", "name", static_name = not_(PURE_CTORS)))),
        unless_impure(contains("call", outside = "lambda").has(field("func", "name", binding_state = not_("builtin")))),
        unless_impure(contains("bin-op").has(field("left", not_(SAFE_BINOP_SIDES)))),
        unless_impure(contains("bin-op").has(field("right", not_(SAFE_BINOP_SIDES)))),
        unless_shadowed_or_decl(False, 0),
        unless_shadowed_or_decl(False, 1),
        unless_shadowed_or_decl(True, 0),
        unless_shadowed_or_decl(True, 1),
        arm3(),
        arm4(),
    ] + [arm_class_shadow(nm) for nm in PURE_CTORS],
    suppress = suppress(["SIM220"]),
)
