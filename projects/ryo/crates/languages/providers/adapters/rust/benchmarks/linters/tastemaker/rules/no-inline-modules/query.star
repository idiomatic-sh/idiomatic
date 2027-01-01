QUERY = query(
    [
        select.glob(["src/**", "**/src/**"]).ast("module").has(child("item-list").no(child("trait"), child("macro-call"))),
        select.glob(["src/**", "**/src/**"]).ast("module").has(child("item-list").has(child(not_(["trait", "use", "macro-call", "attr"])))),
        select.glob(["src/**", "**/src/**"]).ast("module").has(child("item-list").has(child("trait"), child(["use", "macro-call"]))),
    ],
)
