load("python/ruff/noqa-directives.star", "suppress")

METACLASS_BASES = ["builtins.type", "abc.ABCMeta", "enum.EnumMeta", "enum.EnumType"]
NON_SELF_DECS = [
    "builtins.staticmethod",
    "abc.abstractmethod",
    "abc.abstractclassmethod",
    "abc.abstractstaticmethod",
    "abc.abstractproperty",
    "typing.overload",
    "typing_extensions.overload",
]
NON_SELF_INSTANCE_DECS = NON_SELF_DECS + ["builtins.classmethod"]
CLASS_DUNDERS = ["__new__", "__init_subclass__", "__class_getitem__"]
FN_KINDS = ["function-def", "async-function-def"]
TYPEVAR_FUNCS = ["typing.TypeVar", "typing_extensions.TypeVar"]

def plain_meta_base():
    return child("call-arguments").has(child(["name", "attribute"], qualified_name = METACLASS_BASES))

def type_sub_base():
    return child("call-arguments").has(
        child("subscript").has(field("value", ["name", "attribute"], qualified_name = "builtins.type").first()),
    )

def direct_meta_base():
    return child("call-arguments").has(
        child(["name", "attribute"], through = ("subscript", "value"), qualified_name = METACLASS_BASES),
    )

def metaclass_base_checks():
    return [
        plain_meta_base(),
        type_sub_base(),
        child("call-arguments").has(
            child("name", through = ("subscript", "value")).has(declaration("class-def").has(direct_meta_base())),
        ),
        child("call-arguments").has(
            child("attribute", through = ("subscript", "value")).has(
                field("value", "name").has(declaration("class-def").has(field("body", "class-def").has(plain_meta_base()))).first(),
            ),
        ),
        child("call-arguments").has(
            child("attribute", through = ("subscript", "value")).has(
                field("value", "attribute").has(
                    field("value", "name").has(
                        declaration("class-def").has(field("body", "class-def").has(field("body", "class-def").has(plain_meta_base()))),
                    ).first(),
                ).first(),
            ),
        ),
        child("call-arguments").has(
            child("name", through = ("subscript", "value")).no(declaration()).has(
                ancestor("module").has(field("body", "class-def").has(plain_meta_base()).first()),
            ),
        ),
    ]

def first_param(ann_branch):
    pwd = child("parameter-with-default").first()
    return pwd.has(
        child("arg").has(ann_branch),
    ).no(after("parameter-with-default"), after("star"))

def typevar_decl(is_pep695, lhs = None):
    if is_pep695:
        return declaration("type-var").has(parent("type-params").has(parent(FN_KINDS)))
    d = lhs if lhs != None else declaration("name")
    return d.has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = TYPEVAR_FUNCS).first()).first()))

def param_annotation(is_cls, decl_branch, extra_inside = None):
    extra = [decl_branch] if extra_inside == None else [decl_branch] + extra_inside
    if is_cls:
        return field("annotation", "subscript", through = ("constant", "value")).has(
            field("value", "name", qualified_name = "builtins.type").first(),
            field("slice", "name", through = ("constant", "value")).has(*extra),
        )
    return field("annotation", "name", through = ("constant", "value")).has(*extra)

def make_fn_arm(method_kind, tv_mode, has_returns):
    is_cls = method_kind != "instance"
    lhs = declaration("name") if tv_mode in ["before_fn", "pyi"] else None
    fn = parent(FN_KINDS)
    mn = field("name", "identifier")
    ret = field("returns")
    fn_no = [field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = NON_SELF_INSTANCE_DECS if method_kind == "instance" else NON_SELF_DECS))]
    fn_has = [
        mn,
        ancestor("class-def", outside = FN_KINDS).no(*metaclass_base_checks()),
    ]
    if has_returns:
        fn_has.append(ret)
    else:
        fn_no.append(field("returns"))
    if tv_mode == "future_ann":
        fn_has.append(ancestor("module").has(field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "annotations"))).first()))

    args = field("args", "arguments")
    ann_extra = [
        ancestor("arguments").has(
            fn.has(*fn_has).no(*fn_no),
        ),
    ]
    ann = param_annotation(is_cls, typevar_decl(tv_mode == "pep695", lhs), ann_extra)

    if method_kind == "dunder":
        base = select.glob("**", path_suffixes = ".pyi").ast(FN_KINDS, static_name = CLASS_DUNDERS) if tv_mode == "pyi" else select.ast(FN_KINDS, static_name = CLASS_DUNDERS)
        if tv_mode == "pep695":
            root = base.has(field("type-params", "type-params").has(parent(FN_KINDS).has(args.has(first_param(ann)))))
        else:
            if has_returns:
                base = base.has(field("returns").first())
            root = base.has(args.has(first_param(ann)))
    elif method_kind == "classmethod":
        base = select.glob("**", path_suffixes = ".pyi").ast(["name", "attribute"], qualified_name = "builtins.classmethod") if tv_mode == "pyi" else select.ast(["name", "attribute"], qualified_name = "builtins.classmethod")
        fn_inner = field("type-params", "type-params").has(parent(FN_KINDS).has(args.has(first_param(ann)))) if tv_mode == "pep695" else args.has(first_param(ann))
        fn_p = parent(FN_KINDS).has(field("returns").first(), fn_inner) if (has_returns and tv_mode != "pep695") else parent(FN_KINDS).has(fn_inner)
        root = base.has(parent("decorator").has(fn_p))
    else:
        if tv_mode == "pep695":
            fn_entry = field("body", FN_KINDS).has(field("type-params", "type-params").has(parent(FN_KINDS).has(args.has(first_param(ann)))))
        else:
            body_fn = contains(FN_KINDS, outside = "class-def", static_name = not_(CLASS_DUNDERS))
            if has_returns:
                body_fn = body_fn.has(field("returns").first())
            fn_entry = body_fn.has(args.has(first_param(ann)))
        root = select.glob("**", path_suffixes = ".pyi").ast("class-def").has(fn_entry) if tv_mode == "pyi" else select.ast("class-def").has(fn_entry)

    conds = []
    if method_kind == "instance":
        conds.append(fn.static_name.is_(not_(CLASS_DUNDERS)))
    if tv_mode == "before_fn":
        conds.append(lhs.start.is_(lt(fn.start)))
    if len(conds) > 0:
        root = root.has(*conds)
    end_node = ret if has_returns else args
    return root.emit(mn).span(mn.end, end_node.end)

QUERY = query(
    [
        make_fn_arm(mk, tv, hr)
        for mk in ["instance", "classmethod", "dunder"]
        for tv in ["pep695", "before_fn", "pyi", "future_ann"]
        for hr in [True, False]
    ],
    suppress = suppress(["PYI019"]),
)
