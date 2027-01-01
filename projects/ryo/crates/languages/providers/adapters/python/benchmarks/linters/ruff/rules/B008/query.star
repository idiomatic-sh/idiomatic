load("python/ruff/noqa-directives.star", "suppress")

IMMUTABLE_BUILTINS = [
    "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float",
    "builtins.frozenset", "builtins.int", "builtins.range", "builtins.str",
    "builtins.tuple", "builtins.slice",
]
IMMUTABLE_SCALARS = IMMUTABLE_BUILTINS + ["builtins.frozendict"]
IMMUTABLE_CALLS = [
    "pathlib.Path", "datetime.date", "datetime.datetime", "datetime.time",
    "datetime.timedelta", "datetime.timezone", "datetime.tzinfo",
    "decimal.Decimal", "fractions.Fraction", "operator.attrgetter",
    "operator.itemgetter", "operator.methodcaller", "types.MappingProxyType", "re.compile",
]
IMMUTABLE_CONTAINERS = [
    "builtins.frozenset", "builtins.tuple", "builtins.frozendict",
    "typing.Sequence", "typing.AbstractSet", "typing.FrozenSet", "typing.Mapping",
    "typing.Tuple", "typing.NamedTuple", "typing.Literal", "typing.Final",
    "typing_extensions.Sequence", "typing_extensions.AbstractSet", "typing_extensions.FrozenSet",
    "typing_extensions.Mapping", "typing_extensions.Tuple", "typing_extensions.NamedTuple",
    "typing_extensions.Literal", "typing_extensions.Final",
    "collections.abc.Sequence", "collections.abc.Set", "collections.abc.Mapping",
    "collections.Sequence", "collections.Set", "collections.Mapping",
]
MUTABLE_DEFAULTS = [
    "builtins.list", "builtins.set", "builtins.dict", "collections.Counter",
    "collections.deque", "collections.defaultdict", "collections.OrderedDict",
]
NEWTYPE_FNS = ["typing.NewType", "typing_extensions.NewType"]
NEWTYPE_SKIP = ["int", "str", "bytes", "bool", "float", "complex", "range", "slice", "frozenset", "frozendict"]
IMMUT_CONT_SHORT = ["Sequence", "AbstractSet", "FrozenSet", "Mapping", "Tuple", "NamedTuple", "Literal", "Final", "Set"]
BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler",
    "match-case", "elif-else-clause",
]

def arm_direct():
    c = child("call")
    return select.ast("parameter-with-default").has(
        parent("arguments").has(parent(["function-def", "async-function-def", "lambda"])),
        c.last(),
    ).emit(c)

def arm0():
    c = contains("call", outside = ["lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"])
    return select.ast("parameter-with-default").has(
        parent("arguments").has(parent(["function-def", "async-function-def", "lambda"])),
        child(not_(["arg", "constant", "name", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"])).has(c).last(),
    ).emit(c)

def arm1():
    return select.ast("call").has(
        ancestor("parameter-with-default"),
        field("func", "name", binding_state = "builtin", qualified_name = IMMUTABLE_BUILTINS).first(),
    )

def arm2():
    return select.ast("call").has(
        ancestor("parameter-with-default"),
        field("func", ["name", "attribute"], qualified_name = IMMUTABLE_CALLS).first(),
    )

def arm3():
    return select.ast("call").has(
        ancestor("parameter-with-default"),
        field("func", "subscript").has(field("value", "name", binding_state = "builtin", qualified_name = ["builtins.frozenset", "builtins.tuple"]).first()),
    )

def arm4():
    return select.ast("call").has(
        parent("parameter-with-default"),
        field("func", ["name", "attribute"], qualified_name = MUTABLE_DEFAULTS).first(),
    )

def newtype_assign_check(args_branch):
    lhs = field("targets", "name", binding_access = "declaration", static_name = not_(NEWTYPE_SKIP))
    asg = field("body", "assign").has(
        lhs,
        field("value", "call").has(field("func", ["name", "attribute"], qualified_name = NEWTYPE_FNS).first(), args_branch),
    ).no(ancestor(["if", "try", "except-handler"]))
    fn_name = contains("name", binding_id = lhs.binding_id, start = gt(lhs.start))
    c = parent("call").has(
        ancestor("parameter-with-default"),
        field("func", "name", start = fn_name.start),
    )
    return select.ast(BODY_OWNERS).has(
        asg,
        fn_name.has(c),
    ).no(
        field("body", "ann-assign", start = lt(asg.start)).has(field("target", "name", static_name = lhs.static_name)),
        field("body", "delete", start = lt(asg.start)).has(field("targets", "name", static_name = lhs.static_name)),
        field("body", "global", start = lt(asg.start)).has(field("names", "identifier", text = lhs.static_name)),
        field("body", "try", start = lt(asg.start)).has(field("handlers", "except-handler").has(field("name", "identifier", text = lhs.static_name))),
    ).emit(c)

def arm5():
    return newtype_assign_check(child("call-arguments").count(child(), 2).has(child("name", binding_state = "builtin", qualified_name = IMMUTABLE_BUILTINS).no(before())))

def arm6():
    return newtype_assign_check(child("call-arguments").count(child(), 2).has(child(["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS).no(before())))

def arm7():
    return newtype_assign_check(child("call-arguments").count(child(), 2).has(child("subscript").has(field("value", ["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS).first()).no(before())))

def arm8():
    return newtype_assign_check(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "tp"), field("value", "name", binding_state = "builtin", qualified_name = IMMUTABLE_BUILTINS))))

def arm9():
    return newtype_assign_check(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "tp"), field("value", ["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS))))

def arm10():
    return newtype_assign_check(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "tp"), field("value", "subscript").has(field("value", ["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS).first()))))

def arm11():
    c = contains("call")
    lhs = declaration("name", binding_access = "declaration")
    tp_arg = child("subscript")
    ann = field("value", "name", static_name = IMMUT_CONT_SHORT)
    return select.glob("**", path_suffixes = ".pyi").ast("module").has(
        c.has(
            field("func", "name").has(
                lhs.has(
                    parent("assign").has(
                        field("value", "call").has(
                            field("func", ["name", "attribute"], qualified_name = NEWTYPE_FNS).first(),
                            child("call-arguments").has(tp_arg.has(ann.first()).no(before()).first()).first(),
                        ).first(),
                    ).no(ancestor(["if", "try", "except-handler"])),
                ),
            ),
        ),
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = ann.static_name))).first(),
    ).has(tp_arg.field_index.is_(1), lhs.start.is_(lt(c.start))).emit(c)

def arm12():
    lhs = field("targets", "name", binding_access = "declaration")
    asg = contains("assign").has(
        lhs,
        ancestor("class-def"),
        field("value", "call").has(
            field("func", ["name", "attribute"], qualified_name = NEWTYPE_FNS).first(),
            child("call-arguments").count(child(), 2).has(
                child("name", static_name = ["int", "str", "bytes", "bool", "float", "complex", "range", "slice", "tuple", "frozenset"]).no(before()),
            ),
        ).first(),
    )
    fn_name = contains("name", binding_id = lhs.binding_id, start = gt(lhs.start))
    c = parent("call").has(
        ancestor("parameter-with-default"),
        field("func", "name", start = fn_name.start),
    )
    return select.glob("**", path_suffixes = ".pyi").ast("module").has(
        asg,
        fn_name.has(c),
    ).emit(c)

def unless_param(arg_branch, extra_conds = None):
    c = child("call")
    base = select.ast("parameter-with-default").has(c.last(), child("arg").has(arg_branch).first())
    return (base.has(*extra_conds) if extra_conds != None else base).emit(c)

def arm13():
    return unless_param(field("annotation", "name", binding_state = "builtin", qualified_name = IMMUTABLE_BUILTINS))

def arm14():
    return unless_param(field("annotation", ["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS))

def arm15():
    return unless_param(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = IMMUTABLE_CONTAINERS).first()))

def arm16():
    c = child("call")
    ann = field("value", "name", static_name = IMMUT_CONT_SHORT)
    return select.ast("module").has(
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = IMMUT_CONT_SHORT))).first(),
        contains("parameter-with-default").has(
            c.last(),
            child("arg").has(field("annotation", "subscript").has(ann.first())).first(),
        ),
        field("body", "import-from", start = gt(c.start)).has(field("names", "alias").has(field("name", "identifier", text = ann.static_name))).first(),
    ).no(field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "annotations")))).emit(c)

def arm17():
    c = child("call")
    mod_ref = field("value", "name", static_name = ["typing", "typing_extensions", "collections"])
    attr_n = field("attr", "identifier", text = IMMUT_CONT_SHORT)
    return select.ast("module").has(
        field("body", "import").has(field("names", "alias").has(field("name", "identifier", text = ["typing", "typing_extensions", "collections"]))).first(),
        contains("parameter-with-default").has(
            c.last(),
            child("arg").has(field("annotation", "subscript").has(field("value", "attribute").has(mod_ref.first(), attr_n).first())).first(),
        ),
        field("body", "import", start = gt(c.start)).has(field("names", "alias").has(field("name", "identifier", text = mod_ref.static_name))).first(),
    ).no(field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "annotations")))).emit(c)

def arm18(branch):
    b = field("annotation", "bin-op", op = "|")
    if branch == 0:
        l = field("left", "constant", text = "None")
        r = field("right", "constant", text = "None")
    elif branch == 1:
        l = field("left", "constant", text = "None")
        r = field("right", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
    elif branch == 2:
        l = field("left", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
        r = field("right", "constant", text = "None")
    else:
        l = field("left", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
        r = field("right", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
    return unless_param(b.has(l, r))

def arm19():
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = ["typing.Union", "typing_extensions.Union", "_typeshed.Union"]).first(),
            field("slice", "tuple").no(field("elts", not_("constant"), qualified_name = not_(IMMUTABLE_SCALARS))),
        ),
    )

def arm20():
    inner = field("slice", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = ["typing.Optional", "typing_extensions.Optional", "_typeshed.Optional"]).first(),
            inner,
        ),
    )

def arm21():
    first = field("elts", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = ["typing.Optional", "typing_extensions.Optional", "_typeshed.Optional"]).first(),
            field("slice", "subscript").has(
                field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
                field("slice", "tuple").has(first),
            ),
        ),
        [first.field_index.is_(0)],
    )

def arm22():
    first = field("elts", ["name", "attribute"], qualified_name = IMMUTABLE_SCALARS)
    return unless_param(
        field("annotation", "subscript").has(
            field("value", ["name", "attribute"], qualified_name = ["typing.Annotated", "typing_extensions.Annotated"]).first(),
            field("slice", "tuple").has(first),
        ),
        [first.field_index.is_(0)],
    )

QUERY = query(
    [
        arm_direct(),
        arm0(),
    ],
    unless = [arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12(), arm13(), arm14(), arm15(), arm16(), arm17()] + [arm18(b) for b in range(4)] + [arm19(), arm20(), arm21(), arm22()],
    suppress = suppress(["B008"]),
)
