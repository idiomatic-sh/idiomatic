load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def", "lambda"]
SUPER_OUT = ["class-def", "list-comp", "set-comp", "dict-comp", "generator-exp"]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler", "match-case", "elif-else-clause",
]

def super_func():
    return field("func", ["name", "attribute"], qualified_name = "builtins.super").first()

def first_param(p):
    pwd = child("parameter-with-default")
    return field("args", "arguments").has(
        pwd.has(p.first()).first(),
    ).no(child("arg", start = lt(pwd.start)), child("star", start = lt(pwd.start))).first()

def arm0():
    p = child("arg")
    ca = child("call-arguments")
    a1 = child("name", binding_state = "unique-declaration")
    a2 = child("name", start = gt(a1.start), binding_state = "unique-declaration")
    cls = nearest("class-def")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.first(), a2.first()).no(child("starred")).first(),
        nearest(FN_KINDS, outside = SUPER_OUT).has(first_param(p), cls),
    ).has(a1.field_index.is_(0), a2.field_index.is_(1), a1.binding_id.is_(cls.binding_id), a2.binding_id.is_(p.binding_id)).emit(ca)

def arm1():
    p = child("arg")
    ca = child("call-arguments")
    a1 = child("attribute")
    o1 = field("value", "name", binding_state = "unique-declaration")
    i1 = field("attr", "identifier")
    a2 = child("name", start = gt(a1.start), binding_state = "unique-declaration")
    cn = field("name", "identifier")
    outer_cls = nearest("class-def")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.has(o1, i1).first(), a2.first()).no(child("starred")).first(),
        nearest(FN_KINDS, outside = SUPER_OUT).has(first_param(p), nearest("class-def").has(cn, outer_cls)),
    ).has(a1.field_index.is_(0), a2.field_index.is_(1), o1.binding_id.is_(outer_cls.binding_id), i1.text.is_(cn.text), a2.binding_id.is_(p.binding_id)).emit(ca)

def arm2():
    p = child("arg")
    ca = child("call-arguments")
    a1 = child("attribute")
    o1 = field("value", "name")
    m1 = field("attr", "identifier")
    i1 = field("attr", "identifier")
    a2 = child("name", start = gt(a1.start), binding_state = "unique-declaration")
    cn = field("name", "identifier")
    mn = field("name", "identifier")
    outer_cls = nearest("class-def")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.has(field("value", "attribute").has(o1, m1), i1).first(), a2.first()).no(child("starred")).first(),
        nearest(FN_KINDS, outside = SUPER_OUT).has(first_param(p), nearest("class-def").has(cn, nearest("class-def").has(mn, outer_cls))),
    ).has(a1.field_index.is_(0), a2.field_index.is_(1), o1.binding_id.is_(outer_cls.binding_id), m1.text.is_(mn.text), i1.text.is_(cn.text), a2.binding_id.is_(p.binding_id)).emit(ca)

def arm3():
    p = child("arg")
    ca = child("call-arguments")
    a1 = child("name", static_name = "__class__", binding_state = "builtin")
    a2 = child("name", start = gt(a1.start), binding_state = "unique-declaration")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.first(), a2.first()).no(child("starred")).first(),
        nearest(FN_KINDS, outside = SUPER_OUT).has(first_param(p), nearest("class-def")),
    ).has(a1.field_index.is_(0), a2.field_index.is_(1), a2.binding_id.is_(p.binding_id)).emit(ca)

def unless_dataclass_slots():
    ca = child("call-arguments")
    return select.ast("call").has(
        super_func(),
        ca,
        nearest("class-def").has(
            field("decorator-list", "decorator").has(
                child("call").has(
                    field("func", ["name", "attribute"], qualified_name = "dataclasses.dataclass"),
                    child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "slots"), field("value", "constant", text = "True"))),
                ),
            ).first(),
        ),
    ).emit(ca)

def arm4():
    ca = child("call-arguments")
    a1 = child(["name", "attribute"])
    c = select.ast("call")
    return c.has(
        field("func", "attribute", qualified_name = "builtins.super").has(field("attr", "identifier", text = "super")).first(),
        ca.has(a1.first()).first(),
        nearest(FN_KINDS, outside = ["class-def", "list-comp", "set-comp", "dict-comp", "generator-exp"]).no(
            contains("name", outside = "class-def", static_name = "super", binding_access = "read"),
        ),
        nearest(FN_KINDS, outside = ["class-def", "list-comp", "set-comp", "dict-comp", "generator-exp"]).no(
            contains("name", outside = "class-def", static_name = "__class__", binding_access = "read", binding_state = "builtin"),
        ),
    ).has(a1.field_index.is_(0)).emit(ca)

def arm5():
    ca = child("call-arguments")
    a1 = child(["name", "attribute"])
    c = select.ast("call")
    return c.has(
        field("func", "attribute", qualified_name = "builtins.super").first(),
        ca.has(a1.first()).first(),
        nearest(FN_KINDS, outside = SUPER_OUT).has(
            contains("name", outside = SCOPE_OUT, scope_id = c.scope_id, static_name = "__class__", binding_access = ["declaration", "write", "read-write"]).first(),
        ),
    ).has(a1.field_index.is_(0)).emit(ca)

def arm6():
    ca = child("call-arguments")
    a1 = child("attribute")
    o1 = field("value", "name")
    i1 = field("attr", "identifier")
    cls = declaration("class-def")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.has(i1, o1.has(cls.has(
            parent(BODY_OWNERS).has(
                field("body", "assign", start = gt(cls.start)).has(
                    field("targets", "attribute").has(
                        field("value", "name", binding_id = cls.binding_id),
                        field("attr", "identifier", text = i1.text),
                    ),
                ).first(),
            ),
        ))).first()).first(),
    ).has(a1.field_index.is_(0)).emit(ca)

def arm7():
    ca = child("call-arguments")
    a1 = child("attribute")
    o1 = field("value", "name")
    m1 = field("attr", "identifier")
    cls = declaration("class-def")
    return select.ast("call").has(
        super_func(),
        ca.has(a1.has(field("value", "attribute").has(m1, o1.has(cls.has(
            parent(BODY_OWNERS).has(
                field("body", "assign", start = gt(cls.start)).has(
                    field("targets", "attribute").has(
                        field("value", "name", binding_id = cls.binding_id),
                        field("attr", "identifier", text = m1.text),
                    ),
                ).first(),
            ),
        ))), field("attr", "identifier")).first()).first(),
    ).has(a1.field_index.is_(0)).emit(ca)

def arm8():
    ca = child("call-arguments")
    a3 = child(not_("keyword"))
    return select.ast("call").has(super_func(), ca.has(a3)).has(a3.field_index.is_(2)).emit(ca)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    unless = [unless_dataclass_slots(), arm4(), arm5(), arm6(), arm7(), arm8()],
    suppress = suppress(["UP008"]),
)
