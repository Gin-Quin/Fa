---
status: backlog
priority: P3
milestone: beta
area: Library
tags: [library, network]
ids: []
depends-on: ["[[Read files and use the network]]"]
---

# Stream the bodies of HTTP

A [request or a response](../../documentation/operations/http.md) holds its whole body in memory. A server can't send a large file or events while they happen, and a client can't read an answer part by part.

Depends on a type for a sequence that waits, such as a channel.

Done when a server and a client exchange a body larger than their memory limit, on every target that has them.
