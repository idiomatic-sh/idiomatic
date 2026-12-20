# no-public-options

## 0.4.0

Extend 0.3.0 to all struct fields, variant payloads and free or inherent inputs, including nested and renamed standard options. Keep public results and public trait declarations covered. The internal-crates parameter is retired because private storage and inputs now count across crates.

Exclude private trait declarations, trait implementations, private returns, locals, serde-derived wire data and test-only declarations. The scenario placement illustrates test, fixture, benchmark and dedicated sparse storage exclusions. A vector alone does not establish sparse storage.
