load("python/ruff/noqa-directives.star", "suppress")

ENUM_BASES = [
    "enum.Enum",
    "enum.Flag",
    "enum.IntEnum",
    "enum.IntFlag",
    "enum.StrEnum",
    "enum.ReprEnum",
    "enum.CheckEnum",
]
DATACLASS_DECS = [
    "dataclasses.dataclass",
    "attr.define",
    "attr.frozen",
    "attr.mutable",
    "attrs.define",
    "attrs.frozen",
    "attrs.mutable",
    "attr.s",
    "attr.attributes",
    "attr.attrs",
]

def dc_decorator(kind):
    d = field("decorator-list", "decorator")
    if kind == "call":
        return d, d.has(child("call").has(field("func", ["name", "attribute"], qualified_name = "dataclasses.dataclass")))
    return d, d.has(child(kind, qualified_name = "dataclasses.dataclass"))

def direct_enum_args():
    return child("call-arguments").has(
        child(["name", "attribute"], through = ("subscript", "value"), qualified_name = ENUM_BASES).no(parent("subscript").has(parent("subscript"))).first(),
    ).first()

def enum_chain(depth):
    inner = direct_enum_args()
    for _ in range(depth):
        ref = child("name", through = ("subscript", "value"))
        inner = child("call-arguments").has(
            ref.has(declaration("class-def").has(inner)).no(declaration("class-def", scope_id = ref.scope_id, start = gt(ref.start))).first(),
        ).first()
    return inner

def arm_chain(depth, dec_kind):
    d, d_b = dc_decorator(dec_kind)
    return select.ast("class-def").has(enum_chain(depth), d_b).emit(d)

def attr_enum_base(wrap_subclass):
    aname = field("attr", "identifier")
    inner_cls = field("body", "class-def")
    bname = field("name", "identifier", text = aname.text)
    attr_node = child("attribute", through = ("subscript", "value")).has(
        aname,
        field("value", "name").has(
            declaration("class-def").has(
                inner_cls.has(direct_enum_args(), bname).first(),
            ).no(
                field("body", "assign", start = gt(inner_cls.start)).has(field("targets", "name", static_name = aname.text)),
                field("body", "delete", start = gt(inner_cls.start)).has(field("targets", "name", static_name = aname.text)),
            ),
        ).first(),
    ).first()
    args = child("call-arguments").has(attr_node).first()
    if wrap_subclass:
        return child("call-arguments").has(
            child("name", through = ("subscript", "value")).has(declaration("class-def").has(args)).first(),
        ).first()
    return args

def arm_attr(wrap_subclass, dec_kind):
    d, d_b = dc_decorator(dec_kind)
    return select.ast("class-def").has(d_b, attr_enum_base(wrap_subclass)).emit(d)

def arm_deep_attr(dec_kind):
    d, d_b = dc_decorator(dec_kind)
    aname = field("attr", "identifier")
    ai = field("attr", "identifier")
    am = field("attr", "identifier")
    return select.ast("class-def").has(
        d_b,
        child("call-arguments").has(
            child("attribute", through = ("subscript", "value")).has(
                aname,
                field("value", "attribute").has(
                    ai,
                    field("value", "attribute").has(
                        am,
                        field("value", "name").has(
                            declaration("class-def").has(
                                field("body", "class-def").has(
                                    field("name", "identifier", text = am.text),
                                    field("body", "class-def").has(
                                        field("name", "identifier", text = ai.text),
                                        field("body", "class-def").has(direct_enum_args(), field("name", "identifier", text = aname.text)).first(),
                                    ).first(),
                                ).first(),
                            ),
                        ),
                    ),
                ),
            ).first(),
        ).first(),
    ).emit(d)

def arm_unless(dec_kind):
    d2 = field("decorator-list", "decorator")
    d1 = field("decorator-list", "decorator", start = lt(d2.start))
    if dec_kind == "call":
        d1_b = d1.has(child("call").has(field("func", ["name", "attribute"], qualified_name = DATACLASS_DECS))).first()
    else:
        d1_b = d1.has(child(dec_kind, qualified_name = DATACLASS_DECS)).first()
    return select.ast("class-def").has(d2, d1_b).emit(d2)

DEC_KINDS = ["name", "attribute", "call"]

QUERY = query(
    [arm_chain(depth, dk) for depth in range(6) for dk in DEC_KINDS]
    + [arm_attr(False, dk) for dk in DEC_KINDS]
    + [arm_attr(True, dk) for dk in DEC_KINDS]
    + [arm_deep_attr(dk) for dk in DEC_KINDS],
    unless = [arm_unless(dk) for dk in DEC_KINDS],
    suppress = suppress(["RUF049"]),
)
