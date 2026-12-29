/** The open servers and the requests without an answer, by the numbers that the program knows. */
const servers = new Map();
const answers = new Map();
let count = 0;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export function openServer(hostname, port, maxRequestBodySize) {
	const requests = [];
	const opened = { requests, wake: undefined, server: undefined };
	const receive = async (request, server) => {
		const body = new Uint8Array(await request.arrayBuffer());
		// Only the time that a client takes to write is limited.
		server.timeout(request, 0);
		const number = ++count;
		const { pathname, search } = new URL(request.url);
		requests.push({
			number,
			method: request.method,
			address: pathname + search,
			headers: lines(request.headers),
			body,
		});
		opened.wake?.();
		return new Promise((resolve) => answers.set(number, resolve));
	};
	try {
		opened.server = Bun.serve({
			hostname,
			port,
			maxRequestBodySize,
			idleTimeout: 60,
			fetch: receive,
			error: () => new Response("the request was refused", { status: 400 }),
		});
	} catch (error) {
		return { server: 0, port: 0, message: error.message };
	}
	servers.set(++count, opened);
	return { server: count, port: opened.server.port, message: "" };
}

export async function nextRequest(number, signal) {
	const opened = servers.get(number);
	while (opened.requests.length === 0) {
		await new Promise((resolve) => {
			opened.wake = resolve;
			signal.addEventListener("abort", resolve);
		});
		if (signal.aborted) return;
	}
	return opened.requests.shift();
}

export function answerRequest(number, status, headers, body) {
	const answer = answers.get(number);
	answers.delete(number);
	answer(new Response(isEmpty(status) ? null : body, { status, headers: written(headers) }));
}

const isEmpty = (status) => status < 200 || status === 204 || status === 304;

/** The handlers that run still answer. The requests that nobody took have no other answer. */
export function closeServer(number) {
	const { server, requests } = servers.get(number);
	servers.delete(number);
	server.stop();
	for (const request of requests) answerRequest(request.number, 503, [], new Uint8Array(0));
}

/** Bun reads each byte of a header as a character. The program reads UTF-8. */
function lines(headers) {
	const read = (value) => decoder.decode(Uint8Array.from(value, (byte) => byte.charCodeAt(0)));
	return Array.from(headers, ([name, value]) => [name, read(value)]);
}

function written(headers) {
	const write = (value) => String.fromCharCode(...encoder.encode(value));
	return headers.map(([name, value]) => [name, write(value)]);
}
