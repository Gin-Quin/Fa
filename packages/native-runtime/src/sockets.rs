//! Connections, for `std.http`: `packages/std/library/http/native/Socket.foreign.fa` declares these
//! functions. A socket never keeps the thread: the task that has to wait says it to the scheduler.

use alloc::collections::BTreeMap;
use alloc::ffi::CString;
use alloc::format;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::ffi::{CStr, c_int};
use core::iter;
use core::mem::{ManuallyDrop, MaybeUninit, size_of};
use core::ptr::null_mut;

use crate::Global;
use crate::arrays::Array;
use crate::bytes::encoded;
use crate::files::{Answer, Outcome, Problem, checked};
use crate::locks::Shared;
use crate::output::{error_number, fa_flush};
use crate::tasks::{EVENTS, Events, Frame, Task, end_after, milliseconds_until, suspend_until};
use crate::text::{Text, bytes, join};

/// The task that waits for each socket.
static WAITING: Global<BTreeMap<c_int, Rc<Task>>> = Global::new();

/// The listener of each accepted connection, until this listener is closed. A connection without one
/// receives nothing more: it ends after the answer that it waits for.
static ACCEPTED: Shared<BTreeMap<c_int, Option<c_int>>> = Shared::new(BTreeMap::new());

/// The sockets that the system watches, as one of its files.
static WATCHED: Global<Option<Watched>> = Global::new();

struct Watched(c_int);

impl Drop for Watched {
	fn drop(&mut self) {
		// SAFETY: the thread that made the file ends.
		unsafe { libc::close(self.0) };
	}
}

/// What the program reads in place of a number: it has to wait for the socket, to try later since
/// the system has too many sockets, or to forget the connection.
const MUST_WAIT: i64 = -1;
const MUST_RETRY: i64 = -2;
const IS_CLOSED: i64 = -2;

/// Suspends the running task until the socket is ready, or until the time is over. A single task
/// waits for a socket.
#[unsafe(no_mangle)]
pub extern "C" fn fa_wait_socket(
	socket: i64,
	is_writing: bool,
	milliseconds: i64,
	frame: *mut Frame,
) -> bool {
	let (socket, end) = (socket as c_int, end_after(milliseconds));
	let Some(task) = suspend_until(end, frame) else {
		let events = if is_writing {
			libc::POLLOUT
		} else {
			libc::POLLIN
		};
		let mut request = libc::pollfd {
			fd: socket,
			events,
			revents: 0,
		};
		fa_flush();
		// SAFETY: the system reads and writes one request.
		unsafe { libc::poll(&mut request, 1, milliseconds_until(end)) };
		return false;
	};
	EVENTS.with(|events| {
		events.get_or_insert(Events {
			are_awaited: || WAITING.with(|waiting| !waiting.is_empty()),
			wait,
			file: watched,
			forget,
		});
	});
	task.wait_for_socket(socket);
	WAITING.with(|waiting| waiting.insert(socket, task));
	let events = if is_writing {
		libc::EPOLLOUT
	} else {
		libc::EPOLLIN
	};
	watch(socket, (events | libc::EPOLLONESHOT) as u32);
	true
}

fn watched() -> c_int {
	WATCHED.with(|watched| {
		// SAFETY: the call only makes a new file.
		let make = || Watched(unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) });
		watched.get_or_insert_with(make).0
	})
}

/// Asks the system to say once when a socket is ready.
fn watch(socket: c_int, events: u32) {
	let mut event = libc::epoll_event {
		events,
		u64: socket as u64,
	};
	for operation in [libc::EPOLL_CTL_MOD, libc::EPOLL_CTL_ADD] {
		// SAFETY: the system reads the event.
		if unsafe { libc::epoll_ctl(watched(), operation, socket, &mut event) } == 0 {
			return;
		}
	}
}

/// A cancelled task no longer waits for its socket.
fn forget(socket: c_int) {
	if WAITING.with(|waiting| waiting.remove(&socket)).is_some() {
		// SAFETY: the system forgets the socket.
		unsafe { libc::epoll_ctl(watched(), libc::EPOLL_CTL_DEL, socket, null_mut()) };
	}
}

/// Forgets every socket, for the search of leaks: an empty tree keeps a block.
#[cfg(feature = "checked")]
pub(crate) fn forget_all() {
	drop(WAITING.with(core::mem::take));
	drop(ACCEPTED.with(core::mem::take));
}

/// Wakes the tasks whose sockets are ready. Without any, keeps the thread until this time.
fn wait(end: Option<u64>) {
	const COUNT: usize = 64;
	let mut events = [libc::epoll_event { events: 0, u64: 0 }; COUNT];
	let time = end.map_or(-1, milliseconds_until);
	// SAFETY: the system writes at most this many events.
	let count = unsafe { libc::epoll_wait(watched(), events.as_mut_ptr(), COUNT as c_int, time) };
	for event in &events[..usize::try_from(count).unwrap_or(0)] {
		let socket = event.u64 as c_int;
		if let Some(task) = WAITING.with(|waiting| waiting.remove(&socket)) {
			task.wake();
		}
	}
}

/// What a new socket gives to the program: its number, or why there is none.
#[repr(C)]
pub struct Opened {
	socket: i64,
	/// The port of a listener, which the system can choose.
	port: i64,
	message: Text,
}

impl From<Result<(Socket, u16), &[u8]>> for Opened {
	fn from(opened: Result<(Socket, u16), &[u8]>) -> Self {
		let (socket, port, message) = match opened {
			Ok((socket, port)) => (socket.into_number().into(), port.into(), &b""[..]),
			Err(message) => (-1, 0, message),
		};
		Self {
			socket,
			port,
			message: join([message, &[]]),
		}
	}
}

/// A socket, closed at the end of its scope unless the program receives it.
struct Socket(c_int);

impl Socket {
	/// A socket that never keeps the thread, for the kind of an address.
	fn of(address: &libc::addrinfo) -> Outcome<Self> {
		let kind = address.ai_socktype | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC;
		// SAFETY: the call only makes a new socket.
		checked(unsafe { libc::socket(address.ai_family, kind, address.ai_protocol) }).map(Self)
	}

	fn into_number(self) -> c_int {
		ManuallyDrop::new(self).0
	}

	fn set(&self, level: c_int, option: c_int) {
		let value: c_int = 1;
		let size = size_of::<c_int>() as libc::socklen_t;
		// SAFETY: the system reads the value.
		unsafe { libc::setsockopt(self.0, level, option, (&raw const value).cast(), size) };
	}

	fn port(&self) -> u16 {
		let mut address = MaybeUninit::<libc::sockaddr_storage>::zeroed();
		let mut size = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
		// SAFETY: the system writes at most this size. IPv4 and IPv6 have their port at one place.
		unsafe {
			libc::getsockname(self.0, address.as_mut_ptr().cast(), &mut size);
			u16::from_be((*address.as_ptr().cast::<libc::sockaddr_in>()).sin_port)
		}
	}
}

impl Drop for Socket {
	fn drop(&mut self) {
		// SAFETY: nothing else closes this socket.
		unsafe { libc::close(self.0) };
	}
}

/// The addresses of a host, released at the end of their scope.
struct Addresses(*mut libc::addrinfo);

impl Addresses {
	/// # Safety
	/// `host` is a live string.
	unsafe fn of(host: Text, port: i64, flags: c_int) -> Result<Self, &'static [u8]> {
		// SAFETY: the caller lends the string.
		let host = CString::new(encoded(unsafe { bytes(host) }));
		let host = host.map_err(|_| &b"the name of a host cannot contain a zero character"[..])?;
		let port = CString::new(format!("{port}")).expect("digits");
		// SAFETY: every field accepts zero.
		let mut hints: libc::addrinfo = unsafe { MaybeUninit::zeroed().assume_init() };
		hints.ai_socktype = libc::SOCK_STREAM;
		hints.ai_flags = flags | libc::AI_NUMERICSERV;
		let mut found = null_mut();
		// SAFETY: the texts end with a zero, and the system writes one address.
		let problem =
			unsafe { libc::getaddrinfo(host.as_ptr(), port.as_ptr(), &hints, &mut found) };
		match problem {
			0 => Ok(Self(found)),
			// SAFETY: the text is a constant of the C library.
			_ => Err(unsafe { CStr::from_ptr(libc::gai_strerror(problem)) }.to_bytes()),
		}
	}

	fn iter(&self) -> impl Iterator<Item = &libc::addrinfo> {
		// SAFETY: the list is live, and its end is null.
		iter::successors(unsafe { self.0.as_ref() }, |address| unsafe {
			address.ai_next.as_ref()
		})
	}
}

impl Drop for Addresses {
	fn drop(&mut self) {
		// SAFETY: nothing else releases the list.
		unsafe { libc::freeaddrinfo(self.0) };
	}
}

fn listen(address: &libc::addrinfo) -> Outcome<Socket> {
	let socket = Socket::of(address)?;
	socket.set(libc::SOL_SOCKET, libc::SO_REUSEADDR);
	// SAFETY: the address is readable for its size.
	checked(unsafe { libc::bind(socket.0, address.ai_addr, address.ai_addrlen) })?;
	// SAFETY: the socket is open.
	checked(unsafe { libc::listen(socket.0, 1024) })?;
	Ok(socket)
}

/// Starts a connection, whose end makes the socket ready to write.
fn connect(address: &libc::addrinfo) -> Outcome<Socket> {
	let socket = Socket::of(address)?;
	socket.set(libc::IPPROTO_TCP, libc::TCP_NODELAY);
	// SAFETY: the address is readable for its size.
	match checked(unsafe { libc::connect(socket.0, address.ai_addr, address.ai_addrlen) }) {
		Err(Problem::System(number)) if number != libc::EINPROGRESS => Err(Problem::System(number)),
		_ => Ok(socket),
	}
}

/// # Safety
/// `host` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_open_listener(opened: &mut MaybeUninit<Opened>, host: Text, port: i64) {
	// SAFETY: the caller lends the string.
	let addresses = unsafe { Addresses::of(host, port, libc::AI_PASSIVE) };
	let socket = addresses.and_then(|addresses| {
		let address = addresses.iter().next().ok_or(&b"no address"[..])?;
		let socket = listen(address).map_err(|problem| problem.message())?;
		let port = socket.port();
		Ok((socket, port))
	});
	opened.write(socket.into());
}

/// Starts a connection to one of the addresses of a host. The message is empty after the last one. A
/// host without any address says why at the first one.
///
/// # Safety
/// `host` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_open_connection(
	opened: &mut MaybeUninit<Opened>,
	host: Text,
	port: i64,
	position: i64,
) {
	// SAFETY: the caller lends the string.
	let addresses = unsafe { Addresses::of(host, port, 0) };
	let addresses = addresses.map_err(|problem| if position == 0 { problem } else { b"" });
	let socket = addresses.and_then(|addresses| {
		let address = addresses.iter().nth(position as usize).ok_or(&b""[..])?;
		let socket = connect(address).map_err(|problem| problem.message())?;
		Ok((socket, 0))
	});
	opened.write(socket.into());
}

/// Whether a connection is open, once its socket is ready or silent. Otherwise, says why.
#[unsafe(no_mangle)]
pub extern "C" fn fa_check_connection(answer: &mut MaybeUninit<Answer>, socket: i64) {
	let socket = socket as c_int;
	let mut number: c_int = 0;
	let mut size = size_of::<c_int>() as libc::socklen_t;
	let place = (&raw mut number).cast();
	// SAFETY: the system writes one number.
	unsafe { libc::getsockopt(socket, libc::SOL_SOCKET, libc::SO_ERROR, place, &mut size) };
	let mut address = MaybeUninit::<libc::sockaddr_storage>::uninit();
	let mut size = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
	// SAFETY: the system writes at most this size.
	let is_connected =
		unsafe { libc::getpeername(socket, address.as_mut_ptr().cast(), &mut size) } == 0;
	let mut checked = Answer::from(match number {
		0 => Ok(Vec::new()),
		_ => Err(Problem::System(number)),
	});
	if number == 0 && !is_connected {
		checked.status = MUST_WAIT;
	}
	answer.write(checked);
}

/// The next connection of a listener, or what the program has to do first.
#[unsafe(no_mangle)]
pub extern "C" fn fa_accept_connection(listener: i64) -> i64 {
	let flags = libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC;
	loop {
		// SAFETY: the listener is open, and nobody asks for the address.
		match checked(unsafe { libc::accept4(listener as c_int, null_mut(), null_mut(), flags) }) {
			Ok(number) => {
				let socket = Socket(number);
				socket.set(libc::IPPROTO_TCP, libc::TCP_NODELAY);
				ACCEPTED.with(|accepted| accepted.insert(number, Some(listener as c_int)));
				return socket.into_number().into();
			}
			Err(_) if error_number() == libc::EAGAIN => return MUST_WAIT,
			// The client left before its turn, or a signal came.
			Err(_) if matches!(error_number(), libc::ECONNABORTED | libc::EINTR) => {}
			Err(_) => return MUST_RETRY,
		}
	}
}

/// The bytes that have arrived. There are none after the end of the connection.
#[unsafe(no_mangle)]
pub extern "C" fn fa_receive_bytes(answer: &mut MaybeUninit<Answer>, socket: i64) {
	if ACCEPTED.with(|accepted| accepted.get(&(socket as c_int)) == Some(&None)) {
		answer.write(Answer::from(Ok(Vec::new())));
		return;
	}
	let mut content = Vec::with_capacity(1 << 16);
	let room = content.spare_capacity_mut();
	// SAFETY: the room is writable for its length.
	let count = unsafe { libc::recv(socket as c_int, room.as_mut_ptr().cast(), room.len(), 0) };
	let number = error_number();
	let received = match usize::try_from(count) {
		Ok(count) => {
			// SAFETY: the system wrote this many bytes.
			unsafe { content.set_len(count) };
			Ok(content)
		}
		Err(_) => Err(Problem::System(number)),
	};
	let must_wait = count < 0 && matches!(number, libc::EAGAIN | libc::EINTR);
	let mut received = Answer::from(received);
	if must_wait {
		received.status = MUST_WAIT;
	}
	answer.write(received);
}

/// Sends the bytes from a position. Gives how many have left.
///
/// # Safety
/// `content` is a live byte sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_send_bytes(socket: i64, content: &Array, start: i64) -> i64 {
	// SAFETY: the caller lends the bytes.
	let bytes = unsafe { content.as_slice::<u8>() };
	let bytes = bytes.get(start as usize..).unwrap_or_default();
	// SAFETY: the bytes are readable for their length.
	let count = unsafe {
		libc::send(
			socket as c_int,
			bytes.as_ptr().cast(),
			bytes.len(),
			libc::MSG_NOSIGNAL,
		)
	};
	match count {
		0.. => count as i64,
		_ if matches!(error_number(), libc::EAGAIN | libc::EINTR) => MUST_WAIT,
		_ => IS_CLOSED,
	}
}

/// The other side reads the end of the connection, and can still write.
#[unsafe(no_mangle)]
pub extern "C" fn fa_end_sending(socket: i64) {
	// SAFETY: the call changes the socket only.
	unsafe { libc::shutdown(socket as c_int, libc::SHUT_WR) };
}

/// Closes a socket. The connections of a closed listener stop receiving, which wakes those that wait
/// for a request.
#[unsafe(no_mangle)]
pub extern "C" fn fa_close_socket(socket: i64) {
	let socket = socket as c_int;
	ACCEPTED.with(|accepted| {
		accepted.remove(&socket);
		for (&connection, listener) in accepted {
			if *listener == Some(socket) {
				*listener = None;
				// SAFETY: the connection is open, since closing it removes it from here.
				unsafe { libc::shutdown(connection, libc::SHUT_RD) };
			}
		}
	});
	drop(Socket(socket));
}
