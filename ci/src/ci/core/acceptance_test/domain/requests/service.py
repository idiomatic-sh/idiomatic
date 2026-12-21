def owns_suite(selection: str, tool: bool) -> bool:
    return not tool and selection in ("cross-os", "cross-os,api", "32bit")
