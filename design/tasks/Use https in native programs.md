---
status: backlog
priority: P2
milestone: alpha
area: Library
tags: [library, network, native]
ids: []
depends-on: ["[[Read files and use the network]]"]
---

# Use https in native programs

A native program reaches `http` only: `std.http.send` throws `HttpError.ConnectionFailed` for an address in `https`. Bun and a page have it. See the [design of the network](../platform.md).

Choose between a library of the system, a library in C and one in Rust, for the size of a program and the updates of its security. The certificates are those of the machine.

Done when the same program reads a page in `https` on Bun and native, and both refuse a wrong certificate.
