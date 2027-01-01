QUERY = query(
    [
        select.ast("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = ["thread_local", "lazy_static"]))))),
        select.ast("static"),
        select.ast("ident", text = ["OnceLock", "LazyLock", "OnceCell", "global_allocator"]),
    ],
)
