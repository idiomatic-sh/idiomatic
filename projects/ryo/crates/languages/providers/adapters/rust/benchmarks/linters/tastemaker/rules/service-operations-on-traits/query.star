SERVICE_GLOBS = ["**/service.rs", "service.rs"]

def cfg_test_attr():
    return child("attr").has(child("cfg-meta").has(child("cfg-atom", text = "test")))

def match_free_fn():
    fn = child("fn")
    return select.glob(SERVICE_GLOBS).ast(["source-file", "item-list"]).has(
        fn.has(child("visibility").no(contains("self-kw"))).no(cfg_test_attr()),
    ).emit(fn)

def match_impl_fn():
    fn = child("fn")
    return select.glob(SERVICE_GLOBS).ast("impl").no(
        child("for-kw"),
        cfg_test_attr(),
    ).has(
        child("assoc-item-list").has(
            fn.has(child("visibility").no(contains("self-kw"))).no(cfg_test_attr()),
        ),
    ).emit(fn)

def unless_cfg_test_module():
    fn = contains("fn")
    return select.glob(SERVICE_GLOBS).ast("module").has(cfg_test_attr(), fn).emit(fn)

def unless_ctor_direct(branch):
    impl_ty = child("name-ref")
    ret_ty = child("name-ref")
    fn = child("fn")
    base = select.glob(SERVICE_GLOBS).ast("impl").no(child("for-kw")).has(
        field("self-ty", "path-type").has(child("path").has(child("path-segment").has(impl_ty.first()).first()).first()),
        child("assoc-item-list").first().has(
            fn.has(
                field("param-list", "param-list").no(child("self-param")),
                field("ret-type", "ret-type").has(child("path-type").has(child("path").has(child("path-segment").has(ret_ty.first()).first()).first()).first()),
            ),
        ),
    )
    if branch == 0:
        return base.has(ret_ty.text.is_("Self")).emit(fn)
    return base.has(ret_ty.text.is_(impl_ty.text)).emit(fn)

def unless_ctor_wrapped(branch):
    impl_ty = child("name-ref")
    ret_ty = child("name-ref")
    fn = child("fn")
    ta0 = child("type-arg")
    base = select.glob(SERVICE_GLOBS).ast("impl").no(child("for-kw")).has(
        field("self-ty", "path-type").has(child("path").has(child("path-segment").has(impl_ty.first()).first()).first()),
        child("assoc-item-list").first().has(
            fn.has(
                field("param-list", "param-list").no(child("self-param")),
                field("ret-type", "ret-type").has(
                    child("path-type").has(
                        child("path").has(
                            child("path-segment").has(
                                child("name-ref", text = ["Result", "Option"]).first(),
                                child("generic-arg-list").has(
                                    ta0.first(),
                                    child("type-arg", start = ta0.start).has(
                                        child("path-type").has(child("path").has(child("path-segment").has(ret_ty.first()).first()).first()).first(),
                                    ).first(),
                                ).first(),
                            ).first(),
                        ).first(),
                    ).first(),
                ),
            ),
        ),
    )
    if branch == 0:
        return base.has(ret_ty.text.is_("Self")).emit(fn)
    return base.has(ret_ty.text.is_(impl_ty.text)).emit(fn)

QUERY = query(
    [match_free_fn(), match_impl_fn()],
    unless = [unless_cfg_test_module()] + [unless_ctor_direct(b) for b in range(2)] + [unless_ctor_wrapped(b) for b in range(2)],
)
