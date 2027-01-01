load("python/ruff/noqa-directives.star", "suppress")

DC_DECS = [
    "dataclasses.dataclass",
    "attr.define",
    "attr.frozen",
    "attr.mutable",
    "attrs.define",
    "attrs.frozen",
    "attrs.mutable",
]
DC_BARE_DECS = [
    "dataclasses.dataclass",
    "attr.define",
    "attr.frozen",
    "attr.mutable",
    "attrs.define",
    "attrs.frozen",
    "attrs.mutable",
    "attr.attrs",
    "attr.attributes",
    "attrs.attrs",
    "attrs.attributes",
]
ATTR_S_DECS = ["attr.s", "attr.attrs", "attrs.s", "attrs.attrs"]
ATTR_ALL_DECS = [
    "attr.define",
    "attr.frozen",
    "attr.mutable",
    "attrs.define",
    "attrs.frozen",
    "attrs.mutable",
    "attr.s",
    "attr.attrs",
]
ATTR_FIELD_FNS = [
    "attr.ib",
    "attr.attrib",
    "attr.field",
    "attrs.field",
    "attr.Factory",
    "attrs.Factory",
    "attr.attr",
]
IMMUTABLE_BUILTINS = [
    "builtins.bool",
    "builtins.bytes",
    "builtins.complex",
    "builtins.float",
    "builtins.frozenset",
    "builtins.int",
    "builtins.range",
    "builtins.str",
    "builtins.tuple",
    "builtins.slice",
    "builtins.frozendict",
]
IMMUTABLE_SUB_BASES = [
    "builtins.str",
    "builtins.int",
    "builtins.float",
    "builtins.bytes",
    "builtins.tuple",
    "builtins.frozenset",
    "builtins.complex",
]
IMMUTABLE_ANN_SUB = [
    "typing.ClassVar",
    "typing_extensions.ClassVar",
    "builtins.frozenset",
    "builtins.tuple",
    "builtins.frozendict",
    "typing.Sequence",
    "typing.AbstractSet",
    "typing.FrozenSet",
    "typing.Mapping",
    "typing.Tuple",
    "typing.Literal",
    "typing.Final",
    "typing_extensions.Sequence",
    "typing_extensions.AbstractSet",
    "typing_extensions.FrozenSet",
    "typing_extensions.Mapping",
    "typing_extensions.Tuple",
    "typing_extensions.Literal",
    "typing_extensions.Final",
    "collections.abc.Sequence",
    "collections.abc.Set",
    "collections.abc.Mapping",
]
IMMUTABLE_CALLS = [
    "pathlib.Path",
    "datetime.date",
    "datetime.datetime",
    "datetime.time",
    "datetime.timedelta",
    "datetime.timezone",
    "datetime.tzinfo",
    "decimal.Decimal",
    "fractions.Fraction",
    "operator.attrgetter",
    "operator.itemgetter",
    "operator.methodcaller",
    "types.MappingProxyType",
    "re.compile",
    "builtins.bool",
    "builtins.bytes",
    "builtins.complex",
    "builtins.float",
    "builtins.frozenset",
    "builtins.int",
    "builtins.range",
    "builtins.str",
    "builtins.tuple",
    "builtins.slice",
    "builtins.frozendict",
]

def arm0():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = DC_BARE_DECS)), field("body", "ann-assign").has(c.first())).emit(c)

def arm1():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = DC_DECS))), field("body", "ann-assign").has(c.first())).emit(c)

def arm2():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = ATTR_S_DECS)).no(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "auto_attribs"))))), field("body", "ann-assign").has(c.first())).emit(c)

def arm3():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = ATTR_S_DECS), child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "auto_attribs"), field("value", "constant", text = ["True", "None"]).first())))), field("body", "ann-assign").has(c.first())).emit(c)

def arm4():
    c = field("value", "call")
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__get__"))))).first()).emit(c)

def arm5():
    c = field("value", "call")
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = ["dataclasses.dataclass", "attr.define", "attrs.define", "attr.s", "attr.attrs"]), child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "frozen"), field("value", "constant", text = "True").first()))))))).first()).emit(c)

def arm6():
    c = field("value", "call")
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("class-def").has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ["attr.frozen", "attrs.frozen"]))))).first()).emit(c)

def arm7():
    c = field("value", "call")
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("class-def").has(child("call-arguments").has(child(["name", "attribute"], qualified_name = IMMUTABLE_SUB_BASES))))).first()).emit(c)

def arm8():
    c = field("value", "call")
    targ = child(["name", "attribute"])
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["typing.NewType", "typing_extensions.NewType"]), child("call-arguments").has(targ)).first())))).first()).has(targ.field_index.is_(1), targ.qualified_name.is_(IMMUTABLE_BUILTINS)).emit(c)

def arm9():
    c = field("value", "call")
    targ = field("value", ["name", "attribute"])
    return select.ast("ann-assign").has(c.has(field("func", "name").has(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["typing.NewType", "typing_extensions.NewType"]), child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "tp"), targ.first()))).first())))).first()).has(targ.qualified_name.is_(IMMUTABLE_BUILTINS)).emit(c)

def arm10(branch):
    ann = field("annotation", ["name", "attribute"])
    c = field("value", "call")
    base = select.ast("ann-assign").has(ann, c.first())
    if branch == 0:
        return base.has(ann.qualified_name.is_(IMMUTABLE_BUILTINS)).emit(c)
    else:
        return base.has(ann.qualified_name.is_(IMMUTABLE_ANN_SUB)).emit(c)

def arm11():
    c = field("value", "call")
    return select.ast("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = IMMUTABLE_ANN_SUB).first()), c.first()).emit(c)

def arm12():
    ann = field("value", "name", binding_state = "unbound", static_name = "ClassVar")
    c = field("value", "call")
    return select.ast("module").has(
        field("body", "if").has(
            field("test", ["name", "attribute"], qualified_name = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]),
            field("body", "import-from").has(field("module", "identifier", text = ["typing", "typing_extensions"]), field("names", "alias").has(field("name", "identifier", text = "ClassVar")).no(field("asname"))),
        ).first(),
        contains("ann-assign").has(field("annotation", "subscript").has(ann.first()), c.first()),
    ).emit(c)

def arm13():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = "dataclasses.dataclass")), field("body", "ann-assign").has(c.has(field("func", ["name", "attribute"], qualified_name = "dataclasses.field")).first())).emit(c)

def arm14():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = "dataclasses.dataclass"))), field("body", "ann-assign").has(c.has(field("func", ["name", "attribute"], qualified_name = "dataclasses.field")).first())).emit(c)

def arm15():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ATTR_ALL_DECS)), field("body", "ann-assign").has(c.has(field("func", ["name", "attribute"], qualified_name = ATTR_FIELD_FNS)).first())).emit(c)

def arm16():
    c = field("value", "call")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = ATTR_ALL_DECS))), field("body", "ann-assign").has(c.has(field("func", ["name", "attribute"], qualified_name = ATTR_FIELD_FNS)).first())).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [arm4(), arm5(), arm6(), arm7(), arm8(), arm9()] + [arm10(branch) for branch in range(2)] + [arm11(), arm12(), select.ast("call").has(field("func", ["name", "attribute"], qualified_name = IMMUTABLE_CALLS)), arm13(), arm14(), arm15(), arm16()],
    suppress = suppress(["RUF009"]),
)
