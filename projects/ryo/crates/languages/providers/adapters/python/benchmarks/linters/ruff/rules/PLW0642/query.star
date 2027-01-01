load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
ASSIGN_KINDS = ["assign", "ann-assign", "aug-assign"]

def first_arg(p):
    pwd = child("parameter-with-default")
    return field("args", "arguments").has(
        pwd.has(p.first()).first(),
    ).no(child("arg", start = lt(pwd.start)), child("star", start = lt(pwd.start))).first()

def arm0():
    t = select.ast("name", static_name = "self", binding_access = ["write", "read-write"])
    p = child("arg", static_name = "self")
    return t.has(
        ancestor(ASSIGN_KINDS, outside = FN_KINDS + ["class-def"]),
        nearest(FN_KINDS, outside = "class-def").has(first_arg(p)),
    ).has(t.binding_id.is_(p.binding_id))

def arm1():
    t = select.ast("name", static_name = "cls", binding_access = ["write", "read-write"])
    fn = parent(FN_KINDS, static_name = "__new__")
    p = child("arg", static_name = "cls")
    return t.has(
        parent(ASSIGN_KINDS).has(fn.has(first_arg(p))),
    ).has(t.binding_id.is_(p.binding_id))

def arm2():
    t = select.ast("name", static_name = "cls", binding_access = ["write", "read-write"])
    p = child("arg", static_name = "cls")
    return t.has(
        parent(ASSIGN_KINDS).has(
            parent(FN_KINDS).has(
                field("decorator-list", "decorator").has(child(["name", "attribute"], static_name = "classmethod")),
                first_arg(p),
            ),
        ),
    ).has(t.binding_id.is_(p.binding_id))

def arm3():
    t = select.ast("name", static_name = "self", binding_access = ["write", "read-write"])
    return t.has(
        nearest(FN_KINDS, outside = "class-def").has(
            field("decorator-list", "decorator").has(child(["name", "attribute"], static_name = "staticmethod")),
        ),
    )

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = arm3(),
    suppress = suppress(["PLW0642"]),
)
