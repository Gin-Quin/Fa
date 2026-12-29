const encoder = new TextEncoder();
const decoder = new TextDecoder();

export async function sendRequest(method, url, headers, body, timeout, signal) {
	const silence = new AbortController();
	let timer;
	const listen = () => {
		clearTimeout(timer);
		timer = setTimeout(() => silence.abort(), Math.min(timeout, 2 ** 31 - 1));
	};
	try {
		listen();
		const answer = await fetch(url, {
			method,
			headers: headers.map(([name, value]) => [name, String.fromCharCode(...encoder.encode(value))]),
			body: body.length > 0 || !["GET", "HEAD"].includes(method) ? body : undefined,
			signal: AbortSignal.any([signal, silence.signal]),
		});
		const parts = [];
		const reader = answer.body?.getReader();
		for (let part; reader && !(part = await reader.read()).done; listen()) parts.push(part.value);
		return {
			status: answer.status,
			message: "",
			headers: Array.from(answer.headers, ([name, value]) => [name, read(value)]),
			body: new Uint8Array(await new Blob(parts).arrayBuffer()),
		};
	} catch (error) {
		const isInvalid = /HTTP|Redirect/i.test(error.code);
		const status = silence.signal.aborted ? -2 : isInvalid ? -1 : 0;
		return { status, message: error.message, headers: [], body: new Uint8Array(0) };
	} finally {
		clearTimeout(timer);
	}
}

/** The platform reads each byte of a header as a character. The program reads UTF-8. */
const read = (value) => decoder.decode(Uint8Array.from(value, (byte) => byte.charCodeAt(0)));
