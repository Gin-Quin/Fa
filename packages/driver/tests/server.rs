//! What a server of `std.http` answers to the bytes of a client, on Bun and in native code.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use fa_codegen_native::{Linker, Options};
use fa_driver::{Project, Target};
use tempfile::TempDir;

const PROGRAM: &str = r#"use { Response, Server } = std.http

export async function = () => {
	mutable server = Server { port = 0, host = "127.0.0.1", maximumBody = 100 }
	server.get("/", (request) => Response.text(request.headers.get("x-kind") ?? "home"))
	server.post("/", (request) => Response.text("<{request.readText()}>"))
	server.get("/slow", (_request) => {
		await std.time.sleep(50)
		Response.text("slow")
	})
	server.get("/back", (request) => {
		let value = request.query.get("v") ?? ""
		Response { headers = [("x-back", value)], body = value.replace("\0", " ").toUtf8() }
	})
	server.get("/headers", (_request) => Response {
		headers = [("x-lines", "a\r\nx-other: b"), ("bad name", "c"), ("content-length", "7")]
	})
	await server.listen((port) => console.log(port)) catch error => console.error(error)
}
"#;

/// The command that runs a program, compiled for a target.
fn command(folder: &TempDir, program: &str, target: Target) -> Command {
	let entry = folder.path().join("main.fa");
	fs::write(&entry, program).unwrap();
	let compilation = Project::standalone(&entry)
		.unwrap()
		.compile(target, true)
		.unwrap();
	let program = (compilation.program.as_ref())
		.unwrap_or_else(|| panic!("{}", compilation.rendered_diagnostics()));
	let path = folder.path().join("program.mjs");
	if target == Target::Native {
		Linker::default()
			.build(program, Options::default(), &path)
			.unwrap();
		return Command::new(&path);
	}
	let script = fa_codegen_js::generate(program, fa_codegen_js::Style::Direct);
	fs::write(&path, script.unwrap()).unwrap();
	let mut command = Command::new(fa_driver::bun().expect("Bun"));
	command.arg(&path);
	command
}

/// A server that ends with its test.
struct Server {
	process: Child,
	port: u16,
	_folder: TempDir,
}

impl Drop for Server {
	fn drop(&mut self) {
		let _ = self.process.kill();
		let _ = self.process.wait();
	}
}

impl Server {
	fn start(target: Target) -> Self {
		Self::run(PROGRAM, target)
	}

	/// The server of a program that first prints its port.
	fn run(program: &str, target: Target) -> Self {
		let folder = tempfile::tempdir().unwrap();
		let mut command = command(&folder, program, target);
		let mut process = command.stdout(Stdio::piped()).spawn().unwrap();
		let mut port = String::new();
		BufReader::new(process.stdout.take().unwrap())
			.read_line(&mut port)
			.unwrap();
		Self {
			process,
			port: port.trim().parse().unwrap(),
			_folder: folder,
		}
	}

	fn connect(&self) -> TcpStream {
		let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
		stream
			.set_read_timeout(Some(Duration::from_secs(10)))
			.unwrap();
		stream
	}

	/// What the server writes until it closes the connection.
	fn answer(&self, parts: &[&str]) -> String {
		let mut stream = self.connect();
		for (index, part) in parts.iter().enumerate() {
			if index > 0 {
				std::thread::sleep(Duration::from_millis(20));
			}
			// A server that refuses a message can leave before its end.
			let _ = stream.write_all(part.as_bytes());
		}
		let mut answer = Vec::new();
		let _ = stream.read_to_end(&mut answer);
		String::from_utf8_lossy(&answer).into_owned()
	}
}

/// The status of an answer and its body.
fn summary(answer: &str) -> String {
	let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((answer, ""));
	let status = head.split(' ').nth(1).unwrap_or("none");
	format!("{status} {body}")
}

#[test]
fn a_server_reads_requests_of_each_form() {
	let end = "Host: a\r\nConnection: close\r\n\r\n";
	let chunked = "Transfer-Encoding: chunked\r\n";
	let cases: [(&[&str], &str); 10] = [
		(&["GET / HTTP/1.1\r\n", end], "200 home"),
		// A message can come in pieces, cut anywhere.
		(&["GET / HT", "TP/1.1\r\nX-K", "ind: hé\r\n", end], "200 hé"),
		(&["GET http://a/?x=1 HTTP/1.1\r\n", end], "200 home"),
		(&["GET http://a?x=/slow HTTP/1.1\r\n", end], "200 home"),
		(&["GET /slow/../%2e%2e/ HTTP/1.1\r\n", end], "200 home"),
		(&["GET /back?v=a%00b HTTP/1.1\r\n", end], "200 a b"),
		(&["HEAD / HTTP/1.1\r\n", end], "200 "),
		(
			&["POST / HTTP/1.1\r\nContent-Length: 5\r\n", end, "ab", "cde"],
			"200 <abcde>",
		),
		(
			&[
				"POST / HTTP/1.1\r\n",
				chunked,
				"Host: a\r\n\r\n3\r\nabc\r\n",
				"A;x=y\r\n0123456789\r\n0\r\nX-End: 1\r\n\r\n",
				"GET /missing HTTP/1.1\r\n",
				end,
			],
			"200 <abc0123456789>",
		),
		(
			&[
				"POST / HTTP/1.1\r\nExpect: 100-continue\r\nContent-Length: 2\r\n",
				end,
				"ab",
			],
			"100 ",
		),
	];
	for target in [Target::Bun, Target::Native] {
		let server = Server::start(target);
		for (parts, expected) in cases {
			let answer = summary(&server.answer(parts));
			assert!(
				answer.starts_with(expected),
				"{target:?} {parts:?}: {answer}"
			);
		}
	}
}

#[test]
fn a_server_refuses_what_is_not_clear() {
	let post = "POST / HTTP/1.1\r\nHost: a\r\n";
	let chunked = "Transfer-Encoding: chunked\r\n";
	let cases: [(&[&str], &str); 16] = [
		(&["nonsense\r\n\r\n"], "400"),
		(&["GET / HTTP/1.1\r\n\r\n"], "400"),
		(&["GET / HTTP/1.1\r\nHost : a\r\n\r\n"], "400"),
		// Another reader of these messages could find another request in them.
		(&[post, "Content\r-Length: 1\r\n\r\na"], "400"),
		(&[post, "X-A: 1\rX-B: 2\r\n\r\n"], "400"),
		(&[post, "X-A: \0\r\n\r\n"], "400"),
		(&[post, "X A: 1\r\n\r\n"], "400"),
		(&["GET / HTTP/1.9z\r\nHost: a\r\n\r\n"], ""),
		(
			&[post, "Content-Length: 1\r\n", chunked, "\r\n0\r\n\r\n"],
			"400",
		),
		(
			&[post, "Content-Length: 1\r\nContent-Length: 2\r\n\r\nabc"],
			"400",
		),
		(&[post, "Content-Length: -1\r\n\r\nabc"], "400"),
		(&[post, "Content-Length: 101\r\n\r\nabc"], "413"),
		(&[post, chunked, "\r\nzz\r\n\r\n"], "400"),
		(&[post, chunked, "\r\n2\r\nabcd\r\n0\r\n\r\n"], "400"),
		// A client that leaves receives nothing.
		(&[], "none"),
		(&[post, "Content-Length: 5\r\n\r\nab"], "none"),
	];
	for target in [Target::Bun, Target::Native] {
		let server = Server::start(target);
		for (parts, expected) in cases {
			let answer = if expected == "none" {
				server
					.connect()
					.write_all(parts.concat().as_bytes())
					.unwrap();
				"none".to_string()
			} else {
				summary(&server.answer(parts))
			};
			assert!(
				answer.starts_with(expected),
				"{target:?} {parts:?}: {answer}"
			);
		}
		// The server still works.
		let mut leaving = server.connect();
		let slow = "GET /slow HTTP/1.1\r\nHost: a\r\n\r\n";
		leaving.write_all(slow.as_bytes()).unwrap();
		drop(leaving);
		std::thread::sleep(Duration::from_millis(100));
		let answer = server.answer(&["GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n"]);
		assert_eq!(summary(&answer), "200 home", "{target:?}");
	}
}

/// Bun answers nothing to a client that sends a request before the answer to another one.
#[test]
fn a_native_server_answers_in_the_order_of_the_requests() {
	let server = Server::start(Target::Native);
	let answer = server.answer(&["GET /slow HTTP/1.1\r\nHost: a\r\n\r\n\
		POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\n\r\na\
		GET /headers HTTP/1.0\r\n\r\n"]);
	assert_eq!(
		answer,
		"HTTP/1.1 200 \r\ncontent-type: text/plain; charset=utf-8\r\ncontent-length: 4\r\n\r\nslow\
		HTTP/1.1 200 \r\ncontent-type: text/plain; charset=utf-8\r\ncontent-length: 3\r\n\r\n<a>\
		HTTP/1.1 200 \r\nx-lines: a  x-other: b\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
	);
}

const CANCELLED: &str = r#"use { Response, Server } = std.http

let serving = start do {
	mutable server = Server { port = 0, host = "127.0.0.1" }
	server.get("/", (_request) => Response.text("home"))
	await server.listen((port) => console.log(port)) catch error => console.error(error)
}
await std.time.sleep(300)
serving.cancel()
"#;

#[test]
fn a_cancelled_server_closes_its_connections() {
	for target in [Target::Bun, Target::Native] {
		let mut server = Server::run(CANCELLED, target);
		// Bun keeps a connection that never said anything.
		let idle = (target == Target::Native).then(|| server.connect());
		let mut answered = server.connect();
		let request = "GET / HTTP/1.1\r\nHost: a\r\n\r\n";
		answered.write_all(request.as_bytes()).unwrap();
		let mut all = String::new();
		answered.read_to_string(&mut all).unwrap();
		assert_eq!(summary(&all), "200 home", "{target:?}");
		assert!(idle.is_none_or(|mut idle| idle.read(&mut [0]).unwrap() == 0));
		assert!(server.process.wait().unwrap().success(), "{target:?}");
	}
}

const SHOP: &str = r#"use { Response, Server } = std.http

type Shop = Worker {
	left: Integer

	async function buy = (self): String mutates self => {
		let number = self.left
		if number == 0 { return "sold out" }
		await std.time.sleep(1)
		self.left = number - 1
		"number {number}"
	}
}

export async function = () => {
	let shop = Shop { left = 10 }
	mutable server = Server { port = 0, host = "127.0.0.1" }
	server.get("/", (_request) => Response.text(await shop.buy()))
	await server.listen((port) => console.log(port)) catch error => console.error(error)
}
"#;

/// The handlers run together, and the worker still sells each number once.
#[test]
fn the_requests_of_a_server_share_a_worker() {
	let request = "GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n";
	let mut expected = vec!["200 sold out".to_owned(); 10];
	expected.extend((1..=10).map(|number| format!("200 number {number}")));
	expected.sort();
	for target in [Target::Bun, Target::Native] {
		let server = Server::run(SHOP, target);
		let mut answers = std::thread::scope(|scope| {
			let clients: Vec<_> = (0..20)
				.map(|_| scope.spawn(|| summary(&server.answer(&[request]))))
				.collect();
			let answers = clients.into_iter().map(|client| client.join().unwrap());
			answers.collect::<Vec<_>>()
		});
		answers.sort();
		assert_eq!(answers, expected, "{target:?}");
	}
}

const CLIENT: &str = r#"export async function = (arguments: Array<String>) => {
	for argument in arguments {
		let port = argument
		let answer = await std.http.get("http://127.0.0.1:{port}/", [("x-kind", "a\r\nx-other: b")]) catch error => {
			console.log(when error is {
				std.http.HttpError.InvalidUrl => "invalid address"
				std.http.HttpError.ConnectionFailed => "failed"
				std.http.HttpError.InvalidResponse => "no sense"
				std.http.HttpError.Timeout => "silent"
			})
			continue
		}
		console.log(answer.status, answer.headers.get("x-a"), answer.readText())
	}
}
"#;

#[test]
fn a_client_reads_answers_of_each_form() {
	let cases = [
		(
			"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nab and more",
			"200 none ab",
		),
		(
			"HTTP/1.1 200\r\nX-A: 1\r\nx-a: 2\r\n\r\nuntil the end",
			"200 1, 2 until the end",
		),
		(
			"HTTP/1.1 404 No\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1;x\r\nc\r\n0\r\n\r\n",
			"404 none abc",
		),
		(
			"HTTP/1.1 103 Early\r\nx-a: 1\r\n\r\nHTTP/1.1 204 \r\n\r\n",
			"204 none ",
		),
		("HTTP/1.1 200 OK\r\nno colon\r\n\r\n", "no sense"),
		(
			"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n",
			"no sense",
		),
		("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nab", "failed"),
	];
	for target in [Target::Bun, Target::Native] {
		let folder = tempfile::tempdir().unwrap();
		let listeners: Vec<_> = cases
			.iter()
			.map(|_| TcpListener::bind(("127.0.0.1", 0)).unwrap())
			.collect();
		let ports = listeners
			.iter()
			.map(|listener| listener.local_addr().unwrap().port().to_string());
		let mut command = command(&folder, CLIENT, target);
		command.args(ports);
		let output = std::thread::scope(|scope| {
			for (listener, (answer, _)) in listeners.iter().zip(cases) {
				scope.spawn(move || {
					let (mut stream, _) = listener.accept().unwrap();
					let mut request = [0; 4096];
					let length = stream.read(&mut request).unwrap();
					let request = String::from_utf8_lossy(&request[..length]).to_lowercase();
					assert!(request.starts_with("get / http/1.1\r\n"), "{request}");
					assert!(
						request.contains("\r\nx-kind: a  x-other: b\r\n"),
						"{request}"
					);
					stream.write_all(answer.as_bytes()).unwrap();
				});
			}
			command.output().unwrap()
		});
		let output = String::from_utf8(output.stdout).unwrap();
		let expected: Vec<_> = cases.iter().map(|(_, expected)| *expected).collect();
		assert_eq!(output.lines().collect::<Vec<_>>(), expected, "{target:?}");
	}
}
