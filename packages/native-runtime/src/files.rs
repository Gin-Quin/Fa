//! Files and directories, for `std.fs`: `packages/std/library/fs/system.fa` declares these functions.

use alloc::borrow::ToOwned;
use alloc::ffi::CString;
use alloc::vec::Vec;
use core::ffi::{CStr, c_int};
use core::mem::MaybeUninit;
use core::ptr::NonNull;

use crate::arrays::Array;
use crate::bytes::encoded;
use crate::output::{clear_error_number, error_number, try_write};
use crate::text::{Text, bytes, join};

/// What a function gives to the program.
#[repr(C)]
pub struct Answer {
	pub(crate) status: i64,
	pub(crate) message: Text,
	pub(crate) content: Array,
}

/// What stopped an action.
pub(crate) enum Problem {
	System(c_int),
	ZeroInPath,
}

pub(crate) type Outcome<T = ()> = Result<T, Problem>;

impl From<Outcome<Vec<u8>>> for Answer {
	fn from(outcome: Outcome<Vec<u8>>) -> Self {
		let (status, message, content) = match outcome {
			Ok(content) => (0, &b""[..], content),
			Err(problem) => (problem.status(), problem.message(), Vec::new()),
		};
		Self {
			status,
			message: join([message, &[]]),
			content: Array::of(&content),
		}
	}
}

impl Problem {
	pub fn status(&self) -> i64 {
		match self {
			Self::System(number) => status(*number),
			Self::ZeroInPath => OTHER,
		}
	}

	pub fn message(&self) -> &'static [u8] {
		match self {
			// SAFETY: the text is a constant of the C library, and the program has one thread.
			Self::System(number) => unsafe { CStr::from_ptr(libc::strerror(*number)) }.to_bytes(),
			Self::ZeroInPath => b"a path cannot contain a zero character",
		}
	}
}

const OTHER: i64 = 8;

/// The statuses that `system.fa` knows.
fn status(number: c_int) -> i64 {
	match number {
		libc::ENOENT => 1,
		libc::EACCES | libc::EPERM => 2,
		libc::EEXIST => 3,
		libc::EISDIR => 4,
		libc::ENOTDIR => 5,
		libc::ENOTEMPTY => 6,
		_ => OTHER,
	}
}

/// The result of a call of the system, which is negative when it failed.
pub(crate) fn checked(result: c_int) -> Outcome<c_int> {
	match result {
		0.. => Ok(result),
		_ => Err(Problem::System(error_number())),
	}
}

/// # Safety
/// `text` is a live string.
pub(crate) unsafe fn path(text: Text) -> Outcome<CString> {
	// SAFETY: the caller lends the string.
	CString::new(encoded(unsafe { bytes(text) })).map_err(|_| Problem::ZeroInPath)
}

/// An open file, closed at the end of its scope.
pub(crate) struct File(pub(crate) c_int);

impl File {
	fn open(path: &CStr, flags: c_int) -> Outcome<Self> {
		// SAFETY: the path ends with a zero.
		checked(unsafe { libc::open(path.as_ptr(), flags | libc::O_CLOEXEC, 0o666) }).map(Self)
	}

	fn read(&self) -> Outcome<Vec<u8>> {
		let mut content = Vec::new();
		while self.read_part(&mut content)? != 0 {}
		Ok(content)
	}

	/// Adds what the file has now. Gives the number of bytes, which is zero at the end.
	pub(crate) fn read_part(&self, content: &mut Vec<u8>) -> Outcome<usize> {
		content.reserve(1 << 16);
		let room = content.spare_capacity_mut();
		loop {
			// SAFETY: the room is writable for its length.
			let count = unsafe { libc::read(self.0, room.as_mut_ptr().cast(), room.len()) };
			match usize::try_from(count) {
				Ok(count) => {
					// SAFETY: the system wrote this many bytes.
					unsafe { content.set_len(content.len() + count) };
					return Ok(count);
				}
				Err(_) if error_number() == libc::EINTR => {}
				Err(_) => return Err(Problem::System(error_number())),
			}
		}
	}
}

impl Drop for File {
	fn drop(&mut self) {
		// SAFETY: nothing else closes this file.
		unsafe { libc::close(self.0) };
	}
}

/// The names of a directory, closed at the end of its scope.
struct Directory(NonNull<libc::DIR>);

impl Directory {
	fn open(path: &CStr) -> Outcome<Self> {
		// SAFETY: the path ends with a zero.
		let opened = NonNull::new(unsafe { libc::opendir(path.as_ptr()) });
		opened
			.map(Self)
			.ok_or_else(|| Problem::System(error_number()))
	}

	/// The next name. The directory itself and the one that contains it are not among them.
	fn next(&mut self) -> Outcome<Option<CString>> {
		loop {
			clear_error_number();
			// SAFETY: the directory is open.
			let Some(entry) = NonNull::new(unsafe { libc::readdir(self.0.as_ptr()) }) else {
				return match error_number() {
					0 => Ok(None),
					number => Err(Problem::System(number)),
				};
			};
			// SAFETY: the entry is readable until the next one, and its name ends with a zero.
			let name = unsafe { CStr::from_ptr((&raw const (*entry.as_ptr()).d_name).cast()) };
			if name != c"." && name != c".." {
				return Ok(Some(name.to_owned()));
			}
		}
	}
}

impl Drop for Directory {
	fn drop(&mut self) {
		// SAFETY: nothing else closes this directory.
		unsafe { libc::closedir(self.0.as_ptr()) };
	}
}

/// The kinds that `system.fa` knows: a file, a directory, or neither.
fn kind(path: &CStr) -> i64 {
	let mut found = MaybeUninit::<libc::stat>::uninit();
	// SAFETY: the path ends with a zero, and the system can write what it finds.
	if unsafe { libc::stat(path.as_ptr(), found.as_mut_ptr()) } != 0 {
		return 0;
	}
	// SAFETY: the system wrote it.
	match unsafe { found.assume_init() }.st_mode & libc::S_IFMT {
		libc::S_IFREG => 1,
		libc::S_IFDIR => 2,
		_ => 0,
	}
}

/// Each name, with a `/` between two of them and a zero after the one of a directory.
fn names(path: &CStr) -> Outcome<Vec<u8>> {
	let mut directory = Directory::open(path)?;
	let mut names = Vec::new();
	while let Some(name) = directory.next()? {
		if !names.is_empty() {
			names.push(b'/');
		}
		names.extend_from_slice(name.to_bytes());
		let whole = [path.to_bytes(), b"/", name.to_bytes()].concat();
		let whole = CString::new(whole).map_err(|_| Problem::ZeroInPath)?;
		if kind(&whole) == 2 {
			names.push(0);
		}
	}
	Ok(names)
}

/// Creates a directory after those that contain it.
fn create(path: &CStr) -> Outcome {
	// SAFETY: the path ends with a zero.
	let created = checked(unsafe { libc::mkdir(path.as_ptr(), 0o777) });
	match created {
		Err(Problem::System(libc::EEXIST)) if kind(path) == 2 => Ok(()),
		Err(Problem::System(libc::ENOENT)) => {
			let Some(container) = container(path) else {
				return created.map(drop);
			};
			create(&container)?;
			// SAFETY: as above.
			checked(unsafe { libc::mkdir(path.as_ptr(), 0o777) }).map(drop)
		}
		_ => created.map(drop),
	}
}

/// The path before the last name of another one.
fn container(path: &CStr) -> Option<CString> {
	let bytes = path.to_bytes();
	let end = bytes.iter().rposition(|&byte| byte != b'/')?;
	let slash = bytes[..end].iter().rposition(|&byte| byte == b'/')?;
	CString::new(&bytes[..slash]).ok()
}

/// The answer of an action on a path that only succeeds or fails.
///
/// # Safety
/// `text` is a live string.
unsafe fn act(answer: &mut MaybeUninit<Answer>, text: Text, action: impl FnOnce(&CStr) -> Outcome) {
	// SAFETY: the caller lends the string.
	let path = unsafe { path(text) };
	let done = path.and_then(|path| action(&path));
	answer.write(done.map(|()| Vec::new()).into());
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_read_file(answer: &mut MaybeUninit<Answer>, text: Text) {
	// SAFETY: the caller lends the string.
	let path = unsafe { path(text) };
	let content = path.and_then(|path| File::open(&path, libc::O_RDONLY)?.read());
	answer.write(content.into());
}

/// # Safety
/// `text` is a live string, and `content` a live byte sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_write_file(
	answer: &mut MaybeUninit<Answer>,
	text: Text,
	content: &Array,
	is_appended: bool,
) {
	let place = if is_appended {
		libc::O_APPEND
	} else {
		libc::O_TRUNC
	};
	let write = |path: &CStr| {
		let file = File::open(path, libc::O_WRONLY | libc::O_CREAT | place)?;
		// SAFETY: the caller lends the bytes.
		match try_write(file.0, unsafe { content.as_slice() }) {
			true => Ok(()),
			false => Err(Problem::System(error_number())),
		}
	};
	// SAFETY: the caller lends the string.
	unsafe { act(answer, text, write) };
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_delete_file(answer: &mut MaybeUninit<Answer>, text: Text) {
	// SAFETY: the caller lends the string, whose path ends with a zero.
	unsafe {
		act(answer, text, |path| {
			checked(libc::unlink(path.as_ptr())).map(drop)
		})
	};
}

/// # Safety
/// Both strings are live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_move_path(answer: &mut MaybeUninit<Answer>, text: Text, target: Text) {
	// SAFETY: the caller lends the strings, whose paths end with a zero.
	unsafe {
		act(answer, text, |path| {
			checked(libc::rename(path.as_ptr(), self::path(target)?.as_ptr())).map(drop)
		});
	}
}

/// Gives the absolute path without links.
///
/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_resolve_path(answer: &mut MaybeUninit<Answer>, text: Text) {
	let mut resolved = [0u8; libc::PATH_MAX as usize];
	// SAFETY: the caller lends the string.
	let path = unsafe { path(text) };
	let content = path.and_then(|path| {
		// SAFETY: the path ends with a zero, and the system can write its longest path.
		let found = unsafe { libc::realpath(path.as_ptr(), resolved.as_mut_ptr().cast()) };
		if found.is_null() {
			return Err(Problem::System(error_number()));
		}
		// SAFETY: the system wrote a path that ends with a zero.
		Ok(unsafe { CStr::from_ptr(found) }.to_bytes().to_vec())
	});
	answer.write(content.into());
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_path_kind(text: Text) -> i64 {
	// SAFETY: the caller lends the string.
	unsafe { path(text) }.map_or(0, |path| kind(&path))
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_read_directory(answer: &mut MaybeUninit<Answer>, text: Text) {
	// SAFETY: the caller lends the string.
	let path = unsafe { path(text) };
	answer.write(path.and_then(|path| names(&path)).into());
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_create_directory(answer: &mut MaybeUninit<Answer>, text: Text) {
	// SAFETY: the caller lends the string.
	unsafe { act(answer, text, create) };
}

/// Creates a directory with a new name, and gives its path.
#[unsafe(no_mangle)]
pub extern "C" fn fa_create_temporary(answer: &mut MaybeUninit<Answer>) {
	// SAFETY: the name ends with a zero. Nothing in a program changes the environment, so the value
	// lives as long as the program.
	let folder = unsafe {
		let folder = libc::getenv(c"TMPDIR".as_ptr());
		(!folder.is_null()).then(|| CStr::from_ptr(folder).to_bytes())
	};
	let folder = folder
		.filter(|folder| !folder.is_empty())
		.unwrap_or(b"/tmp");
	let mut path = [folder, b"/fa-XXXXXX\0"].concat();
	// SAFETY: the path ends with a zero, and the system only writes its last letters.
	let is_created = !unsafe { libc::mkdtemp(path.as_mut_ptr().cast()) }.is_null();
	path.pop();
	let created = match is_created {
		true => Ok(path),
		false => Err(Problem::System(error_number())),
	};
	answer.write(created.into());
}

/// # Safety
/// `text` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_delete_directory(answer: &mut MaybeUninit<Answer>, text: Text) {
	// SAFETY: the caller lends the string, whose path ends with a zero.
	unsafe {
		act(answer, text, |path| {
			checked(libc::rmdir(path.as_ptr())).map(drop)
		})
	};
}
