load("python/ruff/noqa-directives.star", "suppress")

DICT_CTORS = [
    "builtins.dict",
    "collections.defaultdict",
    "collections.OrderedDict",
    "collections.Counter",
]
DICT_TYPES = [
    "builtins.dict",
    "typing.Dict",
    "typing.Mapping",
    "typing.MutableMapping",
    "typing.DefaultDict",
    "typing.OrderedDict",
    "typing.Counter",
    "typing_extensions.Dict",
    "typing_extensions.Mapping",
    "typing_extensions.MutableMapping",
    "collections.abc.Mapping",
    "collections.abc.MutableMapping",
    "collections.defaultdict",
    "collections.OrderedDict",
    "collections.Counter",
]
DICT_RET_TYPES = [
    "builtins.dict",
    "typing.Dict",
    "typing.Mapping",
    "typing.MutableMapping",
    "collections.abc.Mapping",
    "collections.abc.MutableMapping",
]
BUILTIN_TYPE_NAMES = [
    "dict",
    "list",
    "set",
    "tuple",
    "str",
    "bytes",
    "int",
    "float",
    "bool",
    "object",
    "type",
]
MUT_PARENTS = ["assign", "delete", "aug-assign", "ann-assign"]

def body_sub(d, k, no_mut = False):
    sub = contains("subscript").has(
        field("value", "name", static_name = d.static_name),
        field("slice", "name", static_name = k.static_name),
    )
    if no_mut:
        sub = sub.no(parent(MUT_PARENTS))
    return field("body").has(sub)

def for_decl(decl_branch, extra_conds = None):
    k = field("target", "name")
    d = field("iter", "name", binding_state = "unique-declaration", static_name = not_(BUILTIN_TYPE_NAMES))
    base = select.ast(["for", "async-for"]).has(
        k,
        d.has(decl_branch),
        body_sub(d, k),
    )
    if extra_conds != None:
        base = base.has(*extra_conds)
    return base.emit(k).span(k, d)

def arm0():
    k = field("target", "name")
    it = field("iter", "named-expr")
    d = field("target", "name")
    return select.ast(["for", "async-for"]).has(
        k,
        it.has(d, field("value", "dict")),
        body_sub(d, k),
    ).emit(k).span(k, it)

def arm1():
    lp = select.ast(["for", "async-for"])
    k = field("target", "name")
    d = field("iter", "name", binding_state = "unique-declaration", static_name = not_(BUILTIN_TYPE_NAMES))
    lpar = child("lpar")
    v = field("value", ["dict", "dict-comp"])
    return lp.has(
        k,
        d.has(declaration("name").has(parent("assign").has(v.first()))),
        lpar,
        body_sub(d, k),
    ).has(v.field_index.is_(0), lpar.start.is_(ge(lp.start)), lpar.end.is_(le(k.start))).emit(lpar).span(lpar, d)

def arm2():
    lp = select.ast(["for", "async-for"])
    k = field("target", "name")
    d = field("iter", "name")
    lpar = child("lpar")
    return lp.has(k, d, lpar).has(lpar.start.is_(ge(lp.start)), lpar.end.is_(le(k.start))).emit(k).span(k, d)

def arm3():
    v = field("value", ["dict", "dict-comp"])
    return for_decl(declaration("name").has(parent("assign").has(v.first())), [v.field_index.is_(0)])

def arm5():
    v = field("value", "call").has(field("func", ["name", "attribute"], qualified_name = DICT_CTORS))
    return for_decl(declaration("name").has(parent("assign").has(v.first())), [v.field_index.is_(0)])

def arm6():
    b = field("body", ["dict", "dict-comp"])
    o = field("orelse", ["dict", "dict-comp"])
    v = field("value", "if-exp").has(b.first(), o.first())
    return for_decl(declaration("name").has(parent("assign").has(v.first())), [v.field_index.is_(0), b.field_index.is_(0), o.field_index.is_(0)])

def arm7():
    v = field("value", ["dict", "dict-comp"])
    return for_decl(declaration("name").has(parent("named-expr").has(v.first())), [v.field_index.is_(0)])

def arm8():
    return for_decl(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES))))

def arm9():
    v = field("value", ["name", "attribute"], qualified_name = DICT_TYPES)
    return for_decl(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(v.first()))), [v.field_index.is_(0)])

def arm10():
    return for_decl(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES)))

def arm11():
    v = field("value", ["name", "attribute"], qualified_name = DICT_TYPES)
    return for_decl(declaration("arg").has(field("annotation", "subscript").has(v.first())), [v.field_index.is_(0)])

def arm12():
    return for_decl(declaration(["function-def", "async-function-def"]).has(field("returns", ["name", "attribute"], qualified_name = DICT_RET_TYPES)))

def arm13():
    k = field("target", "name")
    it = field("iter", "call")
    d = field("value", "name", binding_state = "unique-declaration")
    v = field("value", ["dict", "dict-comp"])
    return select.ast(["for", "async-for"]).has(
        k,
        it.has(field("func", "attribute").has(
            d.has(declaration("name").has(parent("assign").has(v.first()))),
            field("attr", "identifier", text = "keys"),
        )),
        body_sub(d, k),
    ).has(v.field_index.is_(0)).emit(k).span(k, it)

def arm14():
    k = field("target", "name")
    d = field("iter", "name", binding_state = "unique-declaration")
    lhs = declaration("name")
    val = field("value", ["tuple", "list", "set"])
    dv = field("elts", ["dict", "dict-comp"])
    return select.ast(["for", "async-for"]).has(
        k,
        d.has(lhs.has(parent(["tuple", "list"]).has(parent("assign").has(val.has(dv).first())))),
        body_sub(d, k, True),
    ).has(val.field_index.is_(0), lhs.field_index.is_(dv.field_index)).emit(k).span(k, d)

def arm15():
    k = field("target", "name")
    d = field("iter", "name", binding_state = "unique-declaration")
    lhs = declaration("name")
    inner_t = parent(["tuple", "list"])
    val = field("value", ["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    dv = field("elts", ["dict", "dict-comp"])
    return select.ast(["for", "async-for"]).has(
        k,
        d.has(lhs.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(val.has(inner_v.has(dv)).first()))))),
        body_sub(d, k, True),
    ).has(val.field_index.is_(0), inner_t.field_index.is_(inner_v.field_index), lhs.field_index.is_(dv.field_index)).emit(k).span(k, d)

def arm16():
    k = field("target", "name")
    d = field("iter", "name")
    kw = declaration("arg")
    kw2 = field("kwarg", "arg")
    return select.ast(["for", "async-for"]).has(
        k,
        d.has(kw.has(parent("arguments").has(kw2))),
        body_sub(d, k, True),
    ).has(kw.start.is_(kw2.start)).emit(k).span(k, d)

def arm17():
    k = field("target", "tuple")
    d = field("iter", "name", binding_state = "unique-declaration")
    v = field("value", ["dict", "dict-comp"])
    return select.ast(["for", "async-for"]).has(
        k,
        d.has(declaration("name").has(parent("assign").has(v.first()))),
        field("body").has(contains("subscript").has(
            field("value", "name", static_name = d.static_name),
            field("slice", "tuple", expression_key = k.expression_key),
        ).no(parent(MUT_PARENTS))),
    ).has(v.field_index.is_(0)).emit(k).span(k, d)

def arm18():
    k = field("target", "name")
    d = field("iter", "name")
    return select.ast(["for", "async-for"]).has(k, d).no(
        field("body").has(contains("subscript").no(parent(MUT_PARENTS))),
    ).emit(k).span(k, d)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm3(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
    ],
    unless = [
        arm2(),
        arm18(),
    ],
    suppress = suppress(["PLC0206"]),
)
