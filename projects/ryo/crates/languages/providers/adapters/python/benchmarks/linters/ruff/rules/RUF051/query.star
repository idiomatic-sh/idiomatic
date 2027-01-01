load("python/ruff/noqa-directives.star", "suppress")

DICT_TYPES = ["builtins.dict", "typing.Dict"]
BODY_OWNERS = [
    "module", "function-def", "async-function-def", "class-def", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler",
    "match-case", "elif-else-clause",
]

def del_if_base(decl_branch, check_db_before = True, check_unique = False, extra_conds = None):
    k2 = field("slice", ["name", "constant"])
    stmt = parent("if")
    k1 = field("left", ["name", "constant"])
    d1 = field("comparators", "name")
    d2 = field("value", "name")
    base = select.ast("delete").has(
        field("targets", "subscript").has(k2, d2.has(decl_branch)).first(),
        stmt.has(
            field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1),
        ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1),
    ).count(field("targets"), 1).has(d1.binding_id.is_(d2.binding_id), k1.expression_key.is_(k2.expression_key))
    if check_unique:
        base = base.has(d1.binding_writes.is_(0), d1.binding_state.is_("unique-declaration"))
    if check_db_before and extra_conds != None:
        base = base.has(*extra_conds)
    return base

def arm_val(val_branch):
    db = declaration("name")
    k2 = field("slice", ["name", "constant"])
    stmt = parent("if")
    k1 = field("left", ["name", "constant"])
    d1 = field("comparators", "name")
    d2 = field("value", "name")
    return select.ast("delete").has(
        field("targets", "subscript").has(k2, d2.has(db.has(parent(["assign", "named-expr"]).has(val_branch)))).first(),
        stmt.has(
            field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1),
        ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1),
    ).count(field("targets"), 1).has(d1.binding_id.is_(d2.binding_id), db.start.is_(lt(stmt.start)), k1.expression_key.is_(k2.expression_key))

def arm3():
    k2 = field("slice", ["name", "constant"])
    stmt = parent("if")
    k1 = field("left", ["name", "constant"])
    d1 = field("comparators", "name")
    d2 = field("value", "name")
    db = declaration("name")
    inner_t = parent(["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    dv = field("elts", ["dict", "dict-comp"])
    return select.ast("delete").has(
        field("targets", "subscript").has(
            k2,
            d2.has(db.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(inner_v.has(dv)).first())))).first()),
        ).first(),
        stmt.has(
            field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1),
        ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1),
    ).count(field("targets"), 1).has(inner_t.field_index.is_(inner_v.field_index), db.field_index.is_(dv.field_index), d1.binding_id.is_(d2.binding_id), db.start.is_(lt(stmt.start)), k1.expression_key.is_(k2.expression_key))

def arm_ann(ann_branch):
    db = declaration("name")
    k2 = field("slice", ["name", "constant"])
    stmt = parent("if")
    k1 = field("left", ["name", "constant"])
    d1 = field("comparators", "name")
    d2 = field("value", "name")
    return select.ast("delete").has(
        field("targets", "subscript").has(k2, d2.has(db.has(parent("ann-assign").has(ann_branch)))).first(),
        stmt.has(
            field("test", "compare").has(child("name-token", text = "in"), k1, d1.first()).no(child("name-token", text = "not")).count(field("comparators"), 1),
        ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1),
    ).count(field("targets"), 1).has(d1.binding_id.is_(d2.binding_id), d1.binding_writes.is_(0), d1.binding_state.is_("unique-declaration"), db.start.is_(lt(stmt.start)), k1.expression_key.is_(k2.expression_key))

def arm8():
    del_stmt = contains("delete")
    t2 = declaration("name")
    asg = parent("assign")
    stmt = parent("if")
    return select.ast(BODY_OWNERS).has(
        del_stmt.has(
            stmt,
            field("targets", "subscript").has(field("value", "name").has(t2.has(asg))).first(),
        ),
        field("body", "ann-assign", start = gt(asg.start), scope_id = asg.scope_id).has(field("target", "name", static_name = t2.static_name)).no(field("value")).first(),
    ).has(asg.start.is_(lt(stmt.start))).emit(del_stmt)

def arm9():
    del_stmt = contains("delete")
    t2 = declaration("name")
    asg = parent("assign")
    stmt = parent("if")
    return select.ast(BODY_OWNERS).has(
        del_stmt.has(
            stmt,
            field("targets", "subscript").has(field("value", "name").has(t2.has(asg))).first(),
        ),
        field("body", "delete", start = lt(asg.start), scope_id = asg.scope_id).has(field("targets", "name", static_name = t2.static_name)).first(),
    ).has(asg.start.is_(lt(stmt.start))).emit(del_stmt)

def arm10():
    d2 = field("value", "name")
    t2 = declaration("name")
    w2 = parent("assign")
    stmt = parent("if")
    return select.ast("delete").has(field("targets", "subscript").has(d2.has(t2.has(w2)).first()), stmt).has(d2.binding_id.is_(lt(t2.start)), w2.start.is_(lt(stmt.start)))

QUERY = query(
    [
        arm_val(field("value", "dict")),
        arm_val(field("value", "dict-comp")),
        arm_val(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.dict"))),
        arm3(),
        arm_ann(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES)),
        arm_ann(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = DICT_TYPES).first())),
        del_if_base(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = DICT_TYPES)), check_db_before = False),
        del_if_base(declaration("arg").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = DICT_TYPES).first())), check_db_before = False),
    ],
    unless = [arm8(), arm9(), arm10()],
    suppress = suppress(["RUF051"]),
)
