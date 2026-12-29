---
status: backlog
priority: P3
milestone: beta
area: Library
tags: [library, network]
ids: []
depends-on: ["[[Read files and use the network]]"]
---

# Send several headers of the same name

The headers of a [`Response`](../../documentation/operations/http.md) are a `Map`: a name has one value. A response that sets two cookies needs two headers `set-cookie`, since their values can't be joined.

Done when a server sets two cookies and a client reads both, on every target.
