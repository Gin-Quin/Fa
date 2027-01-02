//! Other programs and the environment, for `std.process`:
//! `packages/std/library/process/system.fa` declares these functions.

use alloc::ffi::CString;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{CStr, c_int, c_short};
use core::mem::MaybeUninit;
use core::ptr::null_mut;

use crate::arrays::Array;
use crate::files::{File, Outcome, Problem, checked, path};
use crate::output;
use crate::tasks::{MILLISECOND, now};
use crate::text::{Text, join};

/// What a program gives to the one that ran it.
#[repr(C)]
pub struct Ending {
	/// Zero when the program started.
	problem: i64,
	message: Text,
	status: i64,
	output: Array,
	errors: Array,
}

/// A program that ended, and what it wrote if this one captured it.
#[derive(Default)]
struct Finished {
	status: i64,
	output: Vec<u8>,
	errors: Vec<u8>,
}

impl From<Outcome<Option<Finished>>> for Ending {
	fn from(outcome: Outcome<Option<Finished>>) -> Self {
		let (problem, message, finished) = match outcome {
			Ok(Some(finished)) => (0, &b""[..], finished),
			Ok(None) => (TIMED_OUT, &b""[..], Finished::default()),
			Err(problem) => (problem.status(), problem.message(), Finished::default()),
		};
		Self {
			problem,
			message: join([message, &[]]),
			status: finished.status,
			output: Array::of(&finished.output),
			errors: Array::of(&finished.errors),
		}
	}
}

/// Two files: what the second receives comes out of the first.
struct Pipe(File, File);

impl Pipe {
	fn open() -> Outcome<Self> {
		let mut ends = [0; 2];
		// SAFETY: the system can write both ends.
		checked(unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) })?;
		Ok(Self(File(ends[0]), File(ends[1])))
	}
}

/// What the system does in the new process before it starts the program.
struct Preparation {
	actions: libc::posix_spawn_file_actions_t,
	attributes: libc::posix_spawnattr_t,
}

/// The result of a function that gives the number of its error.
fn done(number: c_int) -> Outcome {
	match number {
		0 => Ok(()),
		_ => Err(Problem::System(number)),
	}
}

impl Preparation {
	fn new() -> Outcome<Self> {
		let mut actions = MaybeUninit::uninit();
		let mut attributes = MaybeUninit::uninit();
		let mut signals = MaybeUninit::uninit();
		// SAFETY: each function fills what it receives, before its use.
		unsafe {
			done(libc::posix_spawn_file_actions_init(actions.as_mut_ptr()))?;
			done(libc::posix_spawnattr_init(attributes.as_mut_ptr()))?;
			let mut preparation = Self {
				actions: actions.assume_init(),
				attributes: attributes.assume_init(),
			};
			// This program ignores the signal of a closed pipe. The other one decides for itself.
			libc::sigemptyset(signals.as_mut_ptr());
			libc::sigaddset(signals.as_mut_ptr(), libc::SIGPIPE);
			let attributes = &raw mut preparation.attributes;
			done(libc::posix_spawnattr_setsigdefault(
				attributes,
				signals.as_ptr(),
			))?;
			let flags = libc::POSIX_SPAWN_SETSIGDEF as c_short;
			done(libc::posix_spawnattr_setflags(attributes, flags))?;
			Ok(preparation)
		}
	}

	/// Starts the program in this directory.
	fn enter(&mut self, directory: &CStr) -> Outcome {
		// SAFETY: the system copies the path.
		done(unsafe {
			libc::posix_spawn_file_actions_addchdir_np(&mut self.actions, directory.as_ptr())
		})
	}

	/// Gives an empty input to the program, and these files as its outputs.
	fn redirect(&mut self, output: &File, errors: &File) -> Outcome {
		let actions = &mut self.actions;
		// SAFETY: the system copies the path, and the files are open until the start.
		unsafe {
			done(libc::posix_spawn_file_actions_addopen(
				actions,
				0,
				c"/dev/null".as_ptr(),
				libc::O_RDONLY,
				0,
			))?;
			done(libc::posix_spawn_file_actions_adddup2(actions, output.0, 1))?;
			done(libc::posix_spawn_file_actions_adddup2(actions, errors.0, 2))
		}
	}
}

impl Drop for Preparation {
	fn drop(&mut self) {
		// SAFETY: both were initialized.
		unsafe {
			libc::posix_spawn_file_actions_destroy(&mut self.actions);
			libc::posix_spawnattr_destroy(&mut self.attributes);
		}
	}
}

unsafe extern "C" {
	#[link_name = "environ"]
	static ENVIRONMENT: *const *mut libc::c_char;
}

/// The number of the new process. The first text is the name of the program.
fn start(texts: &[CString], preparation: &Preparation) -> Outcome<libc::pid_t> {
	let mut addresses: Vec<_> = texts.iter().map(|text| text.as_ptr().cast_mut()).collect();
	addresses.push(null_mut());
	let mut process = 0;
	// SAFETY: the texts end with a zero and live until the return. The array ends with a null.
	done(unsafe {
		libc::posix_spawnp(
			&mut process,
			addresses[0],
			&preparation.actions,
			&preparation.attributes,
			addresses.as_ptr(),
			ENVIRONMENT,
		)
	})?;
	Ok(process)
}

/// The status of a process after its end. A shell gives the same one after a signal.
fn end(process: libc::pid_t) -> Outcome<i64> {
	let mut status = 0;
	loop {
		// SAFETY: the system can write the status.
		match checked(unsafe { libc::waitpid(process, &mut status, 0) }) {
			Err(Problem::System(libc::EINTR)) => {}
			Err(problem) => return Err(problem),
			Ok(_) if libc::WIFSIGNALED(status) => {
				return Ok(128 + i64::from(libc::WTERMSIG(status)));
			}
			Ok(_) => return Ok(i64::from(libc::WEXITSTATUS(status))),
		}
	}
}

/// The status that `system.fa` reads when a program takes too long.
const TIMED_OUT: i64 = 3;

/// Waits for one of these files. Gives false when the time comes before, if there is one.
fn wait(files: &mut [libc::pollfd], time: Option<u64>) -> Outcome<bool> {
	loop {
		let left = time.map_or(-1, |time| {
			let left = time.saturating_sub(now()).div_ceil(MILLISECOND);
			left.min(c_int::MAX as u64) as c_int
		});
		// SAFETY: the system writes into the array, which has this length.
		let result = unsafe { libc::poll(files.as_mut_ptr(), files.len() as libc::nfds_t, left) };
		match checked(result) {
			Err(Problem::System(libc::EINTR)) => {}
			Ok(0) if time.is_none_or(|time| now() < time) => {}
			Err(problem) => return Err(problem),
			Ok(count) => return Ok(count > 0),
		}
	}
}

fn waited(file: &File) -> libc::pollfd {
	libc::pollfd {
		fd: file.0,
		events: libc::POLLIN,
		revents: 0,
	}
}

/// Waits for the end of a process. Gives false when it still runs at this time.
fn ends_before(process: libc::pid_t, time: u64) -> Outcome<bool> {
	// SAFETY: a plain call of the system, which gives a new file.
	let file = File(checked(unsafe {
		libc::syscall(libc::SYS_pidfd_open, process, 0) as c_int
	})?);
	wait(&mut [waited(&file)], Some(time))
}

/// Reads several files until the end of each, or until this time. The one that nobody reads would
/// stop the program.
fn read_all<const COUNT: usize>(
	files: &[File; COUNT],
	time: Option<u64>,
) -> Outcome<[Vec<u8>; COUNT]> {
	let mut contents = [const { Vec::new() }; COUNT];
	let mut waits = files.each_ref().map(waited);
	while waits.iter().any(|wait| wait.fd >= 0) && wait(&mut waits, time)? {
		for ((wait, file), content) in waits.iter_mut().zip(files).zip(&mut contents) {
			// The system passes over a negative file.
			if wait.revents != 0 && file.read_part(content)? == 0 {
				wait.fd = -1;
			}
		}
	}
	Ok(contents)
}

/// Runs a program for some milliseconds at most, or without a limit when they are negative. Gives
/// nothing when it took too long.
fn run(
	texts: &[CString],
	directory: &CStr,
	is_captured: bool,
	time_limit: i64,
) -> Outcome<Option<Finished>> {
	let mut preparation = Preparation::new()?;
	if !directory.is_empty() {
		preparation.enter(directory)?;
	}
	let limit = u64::try_from(time_limit).ok();
	let time = limit.map(|limit| now().saturating_add(limit.saturating_mul(MILLISECOND)));
	let (process, contents) = if is_captured {
		let (output, errors) = (Pipe::open()?, Pipe::open()?);
		preparation.redirect(&output.1, &errors.1)?;
		let process = start(texts, &preparation)?;
		// The end comes when nobody can write any more, this program included.
		drop((output.1, errors.1));
		(process, read_all(&[output.0, errors.0], time))
	} else {
		// The output of the other program comes after that of this one.
		output::flush();
		(start(texts, &preparation)?, Ok(Default::default()))
	};
	let is_ended = match time {
		Some(time) => ends_before(process, time)?,
		None => true,
	};
	if !is_ended {
		// SAFETY: nobody waited for the process, so its number is still its own.
		unsafe { libc::kill(process, libc::SIGKILL) };
	}
	let status = end(process)?;
	let [output, errors] = contents?;
	Ok(is_ended.then_some(Finished {
		status,
		output,
		errors,
	}))
}

/// # Safety
/// The strings are live, and so are those of the array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_run_program(
	ending: &mut MaybeUninit<Ending>,
	command: Text,
	arguments: &Array,
	directory: Text,
	is_captured: bool,
	time_limit: i64,
) {
	// SAFETY: the caller lends the strings.
	let (texts, directory) = unsafe {
		let arguments = arguments.as_slice::<Text>().iter().copied();
		let texts = [command].into_iter().chain(arguments);
		let texts: Outcome<Vec<_>> = texts.map(|text| path(text)).collect();
		(texts, path(directory))
	};
	let result = texts.and_then(|texts| run(&texts, &directory?, is_captured, time_limit));
	ending.write(result.into());
}

/// The value of an environment variable, in an array that is empty without it.
///
/// # Safety
/// `name` is a live string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fa_read_variable(target: &mut MaybeUninit<Array>, name: Text) {
	// SAFETY: the caller lends the string, whose copy ends with a zero, like the value. Nothing in
	// a program changes the environment.
	let value = unsafe {
		path(name).ok().and_then(|name| {
			let value = libc::getenv(name.as_ptr());
			(!value.is_null()).then(|| CStr::from_ptr(value))
		})
	};
	let texts: Vec<_> = value
		.into_iter()
		.map(|value| text(value.to_bytes()))
		.collect();
	target.write(Array::of(&texts));
}

/// The path of the executable that runs. Empty when the system can't tell it.
#[unsafe(no_mangle)]
pub extern "C" fn fa_program_path() -> Text {
	let mut path = [0u8; libc::PATH_MAX as usize];
	// SAFETY: the system can write the whole array.
	let length = unsafe {
		libc::readlink(
			c"/proc/self/exe".as_ptr(),
			path.as_mut_ptr().cast(),
			path.len(),
		)
	};
	text(&path[..usize::try_from(length).unwrap_or(0)])
}

/// A new string. U+FFFD replaces what is not UTF-8.
fn text(bytes: &[u8]) -> Text {
	join([String::from_utf8_lossy(bytes).as_bytes(), &[]])
}
