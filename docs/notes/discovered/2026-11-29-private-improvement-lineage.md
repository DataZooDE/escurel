# Private experiment events must include their descendants

An improvement request and its evaluation receipt had explicit private labels,
but ordinary `escurel:run` results under the same root could still be delivered
by `list_events` and WebSocket subscriptions when general event ACL enforcement
was `off` or `log`. Filing a result against the public skill page also made its
ordinary page-derived ACL too broad.

The index now resolves the existing `root_event_id` when deciding whether an
event requires private ACL enforcement. Descendants of an
`escurel-skill-improvement` request inherit its captured requester boundary,
before ordinary label grants or target-page visibility. No additional event
metadata or independent permission model is needed. Runner bookkeeping and
administrator access retain their existing authority.

Recognize this regression by subscribing as another ordinary user or listing
system events by run ID in `off`/`log` modes: the private result body must never
appear, while the requester can still read it. The real HTTP and WebSocket
regressions are in `private_improvement_events.rs`.
