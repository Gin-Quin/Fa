//! The start of a linked program, and what a Rust program without its standard library needs.

use core::ffi::{c_char, c_int, c_void};
use core::mem::MaybeUninit;
use core::ptr::null_mut;

use crate::memory::Blocks;
use crate::{Global, output, stop};

#[global_allocator]
static ALLOCATOR: Blocks = Blocks;

#[panic_handler]
fn panicked(_: &core::panic::PanicInfo) -> ! {
	stop::internal_error()
}

/// The division of 128-bit integers names this function in its unwinding tables. Nothing unwinds in
/// a Fa program, so nothing calls it.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {}

unsafe extern "C" {
	/// The entry of the program, written by the generator. Gives the exit status.
	safe fn fa_entry() -> i32;
}

#[unsafe(no_mangle)]
extern "C" fn main(_arguments: c_int, _values: *const *const c_char) -> c_int {
	// SAFETY: called once, before anything else runs.
	unsafe {
		// A closed pipe is a failed write, not a signal.
		libc::signal(libc::SIGPIPE, libc::SIG_IGN);
		limit_memory();
		report_stack_overflows();
	}
	let status = fa_entry();
	#[cfg(feature = "checked")]
	report_leaks(status);
	output::flush();
	status & 0xff
}

/// Refuses an allocation beyond the memory of the machine, before the system has to choose a
/// process to end.
unsafe fn limit_memory() {
	// SAFETY: plain questions to the system. A refused limit changes nothing.
	unsafe {
		let pages = libc::sysconf(libc::_SC_PHYS_PAGES);
		let size = libc::sysconf(libc::_SC_PAGESIZE);
		let mut limit = MaybeUninit::<libc::rlimit>::uninit();
		if pages > 0 && size > 0 && libc::getrlimit(libc::RLIMIT_DATA, limit.as_mut_ptr()) == 0 {
			let mut limit = limit.assume_init();
			limit.rlim_cur = limit.rlim_cur.min(pages as u64 * size as u64);
			libc::setrlimit(libc::RLIMIT_DATA, &limit);
		}
	}
}

/// The addresses that the stack of the program can reach, from the lowest.
static STACK: Global<(usize, usize)> = Global::new((0, 0));

/// The handler needs a stack, and that of the program is full.
const HANDLER_STACK: usize = 64 * 1024;
static HANDLER_MEMORY: Global<[u8; HANDLER_STACK]> = Global::new([0; HANDLER_STACK]);

/// A frame can cross the guard page by as much as this before it touches the memory below.
const BEYOND_THE_GUARD: usize = 1 << 20;

unsafe fn report_stack_overflows() {
	let local = 0u8;
	let top = &raw const *core::hint::black_box(&local) as usize;
	// SAFETY: the structures are those of the C library, filled before their use.
	unsafe {
		let mut limit = MaybeUninit::<libc::rlimit>::uninit();
		if libc::getrlimit(libc::RLIMIT_STACK, limit.as_mut_ptr()) != 0 {
			return;
		}
		let size = usize::try_from(limit.assume_init().rlim_cur).unwrap_or(usize::MAX);
		STACK.with(|stack| {
			*stack = (
				top.saturating_sub(size).saturating_sub(BEYOND_THE_GUARD),
				top,
			);
		});
		let handler_stack = libc::stack_t {
			ss_sp: HANDLER_MEMORY.with(|memory| memory.as_mut_ptr().cast()),
			ss_flags: 0,
			ss_size: HANDLER_STACK,
		};
		libc::sigaltstack(&handler_stack, null_mut());
		let mut action = MaybeUninit::<libc::sigaction>::zeroed().assume_init();
		action.sa_sigaction = on_segmentation_fault as *const () as usize;
		action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK | libc::SA_RESETHAND;
		libc::sigaction(libc::SIGSEGV, &action, null_mut());
	}
}

/// Returning from the handler repeats the access, which then ends the process as usual.
extern "C" fn on_segmentation_fault(_: c_int, info: *mut libc::siginfo_t, _: *mut c_void) {
	// SAFETY: the system describes the access that failed.
	let address = unsafe { (*info).si_addr() } as usize;
	if STACK.with(|&mut (lowest, top)| (lowest..top).contains(&address)) {
		stop::stack_overflow();
	}
}

#[cfg(feature = "checked")]
fn report_leaks(status: i32) {
	let blocks = crate::memory::checked::live_blocks() - output::held_blocks();
	if status == 0 && blocks != 0 {
		output::piece(b"leak: ");
		output::print_digits(blocks.unsigned_abs() as u128, blocks < 0);
		output::piece(b" blocks\n");
		output::write_pieces_to_errors();
	}
}
