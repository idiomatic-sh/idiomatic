load("python/ruff/noqa-directives.star", "suppress")

SET_TYPES = [
    "builtins.set", "typing.Set", "typing_extensions.Set", "_typeshed.Set",
    "typing.MutableSet", "typing_extensions.MutableSet",
    "collections.abc.MutableSet", "_typeshed.MutableSet",
]
PURE_EMPTY_CONSTRUCTORS = [
    "builtins.list", "builtins.tuple", "builtins.set", "builtins.dict", "builtins.frozenset",
]
BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler",
    "match-case", "elif-else-clause",
]

def remove_if_base(decl_branch, check_unique = True, extra_conds = None):
    k2 = child(not_("keyword"))
    k1 = field("left")
    s1 = field("comparators", "name")
    s2 = field("value", "name")
    base = select.ast("if").has(
        field("test", "compare").has(child("name-token", text = "in"), k1, s1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1),
        field("body", "expr").has(
            field("value", "call").has(
                field("func", "attribute").has(s2.has(decl_branch), field("attr", "identifier", text = "remove")),
                child("call-arguments").has(k2.no(before(not_("keyword"))).first()).no(child("keyword")).first(),
            ),
        ).first(),
    ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1).has(s1.binding_id.is_(s2.binding_id), k2.field_index.is_(0), k1.expression_pure.is_(1), k1.expression_key.is_(k2.expression_key))
    if check_unique:
        base = base.has(s1.binding_state.is_("unique-declaration"), s1.binding_writes.is_(0))
    if extra_conds != None:
        base = base.has(*extra_conds)
    return base

def remove_if_empty_ctor(val_branch):
    k2 = child("call")
    cf2 = field("func", "name")
    cf1 = field("func", "name")
    s1 = field("comparators", "name")
    s2 = field("value", "name")
    return select.ast("if").has(
        field("test", "compare").has(
            child("name-token", text = "in"),
            field("left", "call").has(cf1).no(child("call-arguments").has(child())),
            s1.first(),
        ).no(child("name-token", text = "not")).count(field("comparators"), 1),
        field("body", "expr").has(
            field("value", "call").has(
                field("func", "attribute").has(
                    s2.has(declaration("name").has(parent("assign").has(val_branch))),
                    field("attr", "identifier", text = "remove"),
                ),
                child("call-arguments").has(k2.has(cf2).no(child("call-arguments").has(child()), before(not_("keyword"))).first()).no(child("keyword")).first(),
            ),
        ).first(),
    ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1).has(
        s1.binding_id.is_(s2.binding_id),
        s1.binding_state.is_("unique-declaration"),
        s1.binding_writes.is_(0),
        k2.field_index.is_(0),
        cf1.qualified_name.is_(PURE_EMPTY_CONSTRUCTORS),
        cf1.binding_state.is_("builtin"),
        cf1.qualified_name.is_(cf2.qualified_name),
    )

def set_val_branches():
    return [
        field("value", "set"),
        field("value", "set-comp"),
        field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.set")),
        field("value", "if-exp").has(field("body", ["set", "set-comp"]), field("orelse", ["set", "set-comp"])),
    ]

def arm12():
    sb = declaration("name")
    sv = field("elts", ["set", "set-comp"])
    return remove_if_base(
        sb.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list", "set"]).has(sv).first()))).first(),
        extra_conds = [sb.field_index.is_(sv.field_index)],
    )

def arm13():
    sb = declaration("name")
    inner_t = parent(["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    sv = field("elts", ["set", "set-comp"])
    return remove_if_base(
        sb.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(inner_v.has(sv)).first())))).first(),
        extra_conds = [inner_t.field_index.is_(inner_v.field_index), sb.field_index.is_(sv.field_index)],
    )

def arm18():
    stmt = contains("if")
    t2 = declaration("name")
    asg = parent("assign")
    return select.ast(BODY_OWNERS).has(
        stmt.has(field("test", "compare").has(field("comparators", "name").has(t2.has(asg)))),
        field("body", "ann-assign", start = gt(asg.start), scope_id = asg.scope_id).has(field("target", "name", static_name = t2.static_name)).no(field("value")).first(),
    ).emit(stmt)

QUERY = query(
    [remove_if_base(declaration("name").has(parent("assign").has(vb))) for vb in set_val_branches()]
    + [remove_if_base(declaration("name").has(parent("named-expr").has(vb))) for vb in set_val_branches()]
    + [
        remove_if_base(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = SET_TYPES)))),
        remove_if_base(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = SET_TYPES).first())))),
        remove_if_base(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = SET_TYPES)), check_unique = False),
        remove_if_base(declaration("arg").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = SET_TYPES).first())), check_unique = False),
        arm12(),
        arm13(),
    ]
    + [remove_if_empty_ctor(vb) for vb in set_val_branches()],
    unless = [
        arm18(),
        select.ast("if").has(field("test", "compare").has(field("left", ["subscript", "list-comp", "set-comp", "dict-comp", "generator-exp"]))),
        select.ast("if").has(field("test", "compare").has(field("left", "bin-op").has(field("left", not_("constant"))))),
        select.ast("if").has(field("test", "compare").has(field("left", "bin-op").has(field("right", not_("constant"))))),
        select.ast("if").has(field("test", "compare").has(field("left", not_("lambda")).has(contains(["subscript", "list-comp", "set-comp", "dict-comp", "generator-exp"], outside = "lambda")))),
        select.ast("if").has(field("test", "compare").has(field("left", "lambda").has(field("args", "arguments").has(contains(["subscript", "list-comp", "set-comp", "dict-comp", "generator-exp"]))))),
    ],
    suppress = suppress(["FURB132"]),
)
