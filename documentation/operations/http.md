# HTTP

`std.http` sends requests and answers to them, with the same code on a server and in a page.

```fa
let answer = try await std.http.get("https://example.com/users/12")

if answer.isSuccess() {
	console.log(answer.readText())
}
```

## Sending a request

| Function | Request |
| --- | --- |
| `std.http.get(url, headers)` | reads an address. The headers can be omitted |
| `std.http.post(url, body, headers)` | sends a body |
| `std.http.send(url, method, headers, body, timeout)` | any other request. Only the address is required |

The method is one of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE` and `OPTIONS`, the ones that every platform knows. A `GET` or a `HEAD` has no body: the one that you give is not sent.

The body is a `String` or [`Bytes`](/values/bytes). To send a value as JSON, write its text with [`Json.stringify`](/operations/json):

```fa
use { HttpError } = std.http
use { Json, JsonError } = std.json

type Note = { text: String, isDone: Boolean = false }

async function add = (note: Note): Array<Note> throws HttpError | JsonError => {
	let answer = try await std.http.post("/notes", Json.stringify(note))
	try Json.parse(answer.body)
}
```

The three functions are [`async`](/advanced/concurrency). A page and a program on Bun must `await` them, since they have no other thread. A native program can also call them directly, and the call keeps the thread until the answer.

A redirection is followed, like in a browser: the request that follows a form reads the next page with `GET`, and the headers `authorization` and `cookie` are not sent to another server. After too many redirections, the request throws `HttpError.InvalidResponse`.

`timeout` is the longest silence of the server, in milliseconds. It is one minute if it is omitted. In a page and on Bun, the time that the request takes to leave counts too. Cancelling the [task](/advanced/concurrency#cancelling-a-task) of a request closes its connection.

In a page, an address can start with `/`: it is then on the server of the page. The browser applies its own rules to the other addresses, such as `CORS`.

:::caution
A native program can't use `https` yet: the request throws `HttpError.ConnectionFailed`.
:::

## Reading the answer

A `Response` holds the whole answer:

| Member | Value |
| --- | --- |
| `status` | the number of the status, like `200` |
| `headers` | a `Map<String, String>`. The names are in lower case |
| `body` | the content, as `Bytes` |
| `isSuccess()` | `true` for a status from 200 to 299 |
| `readText()` | the content, as a `String` |

**A status is never an error**: `404` gives a `Response`, like `200`. Without any answer, the function throws an `HttpError`:

| Error | Cause |
| --- | --- |
| `InvalidUrl` | the address does not start with `http://` or `https://`, or has no host |
| `ConnectionFailed` | the host is unknown, nobody answers there, or the connection ended before the answer |
| `InvalidResponse` | what the server wrote is not HTTP, or it redirects without end |
| `Timeout` | the server stayed silent for too long |

A header that comes several times has one value, where `, ` separates the parts. The headers are in the order of their names. In those that you send, a character that a line can't hold becomes a space, and a name that is not valid is not sent. The platform writes `host`, `content-length`, `transfer-encoding` and `connection` itself.

## Answering requests

A `Server` gives each request to the handler of its route, on Bun and in native code:

```fa
use { Response, Server, ServerError } = std.http

export async function = () throws ServerError => {
	mutable server = Server { port = 3000 }
	server.get("/", (_request) => Response.html("<h1>Hello</h1>"))
	server.get("/users/{{id}}", (request) => {
		let id = request.parameters.get("id") ?? ""
		Response.json({ id })
	})
	server.post("/notes", (request) => Response.text(request.readText(), status = 201))
	try await server.listen((port) => console.log("http://localhost:{port}"))
}
```

A `Server` has these fields:

| Field | Value |
| --- | --- |
| `port` | the port, `3000` if it is omitted. With `0`, the system chooses a free one |
| `host` | the address of the machine that receives the clients. All of them if it is omitted: write `127.0.0.1` to be reached from this machine only |
| `maximumBody` | how many bytes a request can hold: 16 MiB if it is omitted. A longer request receives the status 413 |

`get`, `post`, `put`, `patch` and `delete` add a route, and `on(method, pattern, handler)` adds one for `HEAD` or `OPTIONS`. A part of the pattern between braces, like `{id}`, stands for any part of the path that is not empty, and names it. In a string, [braces are doubled](/values/strings). **The first route that fits answers**, so a precise route stands before a general one.

A route for `GET` also answers to `HEAD`. A path without any route receives the status 404, and a path that has routes for other methods only receives 405.

`listen` answers until its task is cancelled. The handlers that run then still give their response, and the connections close. Write `await`: a native program that calls `listen` directly answers to one client after the other. Its optional function receives the port, once the server can be reached. The server throws a `ServerError` when it can't open the port, for example because another program uses it.

### A request

| Member | Value |
| --- | --- |
| `method` | the method, like `GET` |
| `path` | the path of the address, without what follows `?`. The names `.` and `..` are resolved, and `é` is written `%C3%A9` |
| `parameters` | the parts of the path that the pattern names |
| `query` | the values after `?`. A name that comes several times keeps its last value |
| `headers` | a `Map<String, String>`. The names are in lower case |
| `body` | the content, as `Bytes` |
| `readText()` | the content, as a `String` |

`parameters` and `query` are decoded: `%C3%A9` gives `é`.

### A response

`Response.text`, `Response.html` and `Response.json` make a response with its type of content, and take a `status`. `Response.notFound()` and `Response.badRequest(message)` are texts with their status. Write the object for anything else:

```fa
use { Response } = std.http

function redirection = (address: String): Response =>
	Response { status = 302, headers = [("location", address)] }
```

### Handlers

A handler has the type `async (request: Request) => Response`. It throws nothing, so each error becomes a response. Each request has its own task, and a handler that waits delays no other client. When the client leaves early, the handler still runs to its end.

The server keeps its handlers, and their type declares no change: a handler can read a value of the module, but can't change one (`EFF003`, `EFF004`). Values that the requests share belong in a file or a database. In memory, they are [shared values](/advanced/concurrency#shared-values), like a `Mutex` or an `AtomicInteger`, which any handler can use:

```fa
use { AtomicInteger } = std.concurrency
use { Response, Server } = std.http

let visits = AtomicInteger {}

mutable server = Server {}
server.get("/visits", (_request) => Response.text("{visits.increment()}"))
```

A page can't be a server: naming `std.http.Server` in a program for the target `web` is the error `MOD020`.

## Testing a server

`server.handle(request)` gives the response of a request, without any connection:

```fa
use { Request, Response, Server } = std.http

async function testServer = () => {
	mutable server = Server {}
	server.get("/health", (_request) => Response.text("ok"))
	let response = await server.handle(Request { path = "/health" })
	assert response.status == 200
}
```

:::implementation
## Implementation details

[The library](../../packages/std/library/http) is written in Fa. A native program speaks HTTP/1.1 itself, over the sockets of the runtime. Bun and the page use their own `fetch`, and the server of Bun is `Bun.serve`. See the [design record](../../design/platform.md).

The [programs](../../conformance/level-7/http) run on both targets with the same result. [Other tests](../../packages/driver/tests/server.rs) write the bytes of a client or of a server, and read what comes back.

What differs between the targets:

- Bun answers nothing to a client that sends a request before the answer to the previous one. The native server answers in order.
- After its end, the server of Bun keeps a connection that never sent anything, for one minute at most. The native server closes it.
- An answer that is not HTTP is `HttpError.InvalidResponse` in a native program, and can be `ConnectionFailed` elsewhere.
- A native program follows 20 redirections, and Bun more than 100.
- Bun refuses HTTP/1.0, which the native server accepts.
- The bodies of the messages 400 and 413, written before any handler, are those of each server.
:::
