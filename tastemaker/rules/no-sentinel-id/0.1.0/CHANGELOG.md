# no-sentinel-id

## 0.1.0

Reject integer MAX and MIN sentinels at identifier construction and checked defaults. Include Self, qualified factories, record literals, blocks and lazy defaults. Exclude direct range endpoints and test declarations. A separately stored upper limit such as a reverse iterator cursor is indistinguishable from a sentinel here and stays checked. Follow imported integer extrema, including bare MAX and MIN, within their declaring module and block.
