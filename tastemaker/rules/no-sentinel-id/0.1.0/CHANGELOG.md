# no-sentinel-id

## 0.1.0

Reject integer MAX and MIN sentinels at identifier construction and checked defaults. Include Self, qualified factories, record literals, blocks and lazy defaults. Exclude direct range endpoints and test declarations. A separately stored upper limit such as a reverse iterator cursor is indistinguishable from a sentinel here and stays checked. Resolve bare MAX and MIN and primitive aliases through the nearest visible import, including absolute std and core paths. A local float constant can hide an integer limit. Primitive type aliases and bare constants with the same name remain visible in their respective namespaces.
