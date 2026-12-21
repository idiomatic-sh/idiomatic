def owns_suite(selection: str, tool: bool) -> bool:
    return not tool and selection in (
        "pull-request",
        "diagnostics",
        "diagnostics-all",
        "feature-matrix",
        "resolution",
        "msrv",
    )
