---
status: backlog
priority: P2
milestone: beta
area: Library
tags: [library, tests, network, requirements, blood]
ids: []
depends-on:
  - "[[Require services for files, HTTP and time]]"
  - "[[Advance time in a test without waiting]]"
---

# Test HTTP clients without a connection

[Server.handle](../../documentation/operations/http.md#testing-a-server) already answers a request in memory. Give an ordinary HTTP client the same opportunity. A test should be able to exercise both sides of an exchange and to control the moment a reply arrives.

## Acceptance

- Route requests to an in-process handler or a sequence of scripted outcomes. Record the method, URL, headers and body. Fail an unexpected request with the calls observed so far, without opening a socket.
- Compare a successful exchange and a redirect with the same cases against a loopback server on Bun and native. Keep an HTTP error status distinct from a [transport failure](../../packages/std/library/http/HttpError.fa).
- With virtual time, make the first request time out and the retry succeed. Check the attempt count and delays. Cancel a pending request and show that a late response cannot complete it.
- Document which parts of HTTP this exercises and which still need the [real network tests](../../conformance/level-7/http/).

[Blood · Testing and verification](https://github.com/anomalyco/blood/blob/dev/docs/guide/testing.md)
