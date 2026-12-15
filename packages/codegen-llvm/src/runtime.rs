//! The runtime of a program, emitted into its module.
//!
//! Two tiers (`design/archive/llvm-backend-plan.md`):
//!
//! - **Tier 0, the platform layer**, built here as LLVM IR per target, on
//!   first use only, with `internal` linkage:
//!
//! | Runtime function | Native (libc) | Freestanding (Linux x86-64 or AArch64) | Wasm (imports of the `fa` module) |
//! | --- | --- | --- | --- |
//! | `fa_write(fd, bytes, length)` | `write` | the `write` system call | `fa.write(fd, bytes, length)` |
//! | `fa_exit(code)` | `exit` | `exit_group` | `fa.exit(code)` |
//! | `fa_alloc(size, align)` | `fa_heap_alloc` (size classes, tier 1; `malloc` under leak checks) | `fa_heap_alloc` | `fa_heap_alloc` |
//! | `fa_free(bytes, size, align)` | `fa_heap_free` (`free`) | `fa_heap_free` | `fa_heap_free` |
//! | `fa_pages(count)` (64 KiB pages for `fa_heap_alloc`) | `aligned_alloc` | `mmap` | `memory.grow` |
//!
//! - **Tier 1**, `runtime/fa_runtime.c` (printing, strings, stops, errors),
//!   compiled by clang 18 to the IR checked in next to it (`generate.sh`),
//!   pre-linked to bitcode at build time (`build.rs`), and opened lazily as
//!   the program's module ([`tier1_module`]). Every definition is made
//!   `internal` once the program is built ([`Runtime::internalize`]), and
//!   [`Runtime::materialize_reachable`] reads only the reachable runtime
//!   bodies and drops the rest before verification and optimization.
//!
//! The freestanding target has no libc at all: [`FREESTANDING_ASSEMBLY`]
//! and [`FREESTANDING_AARCH64_ASSEMBLY`] provide `_start` and the system
//! calls, each in its own section so the linker drops the unused ones.

use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::memory_buffer::MemoryBuffer;
use inkwell::module::{Linkage, Module};
use inkwell::types::{FunctionType, IntType};
use inkwell::values::{FunctionValue, PointerValue};
use inkwell::{AddressSpace, IntPredicate};

use crate::error::Error;
use crate::target::{Target, TargetMachineExt};

unsafe extern "C" {
	/// `shim/thin_bitcode.cpp`: LLVM has no C API for Function::deleteBody.
	fn fa_delete_function_body(function: llvm_sys::prelude::LLVMValueRef);
	/// `shim/thin_bitcode.cpp`: materializes only reachable lazy runtime
	/// definitions and drops the unreachable ones.
	fn fa_materialize_reachable(module: llvm_sys::prelude::LLVMModuleRef) -> std::ffi::c_int;
}

/// The exit status of a stopped program (values brief 2.7).
pub const STOP_EXIT_CODE: i32 = 101;
pub(crate) const ENTRY_ERROR: &str = "fa.entry_error";

/// The tier 1 runtime bitcode assembled from `runtime/fa_runtime.*.ll` by `build.rs`.
const TIER1_64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fa_runtime.64.bc"));
const TIER1_AARCH64: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fa_runtime.aarch64.bc"));
const TIER1_WASM32: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fa_runtime.wasm32.bc"));

/// The symbols kept external: the entry points, and the compiler builtins
/// that instruction selection calls by name.
const EXTERNAL: &[&str] = &[
	"main",
	"_start",
	// exported on wasm, for the loader
	"fa_flush",
	// the event loop of an asynchronous program on wasm (`lower/tasks.rs`)
	"fa_run",
	"fa_wake",
	"__multi3",
	"__udivti3",
	"__umodti3",
	"__divti3",
	"__modti3",
	"pow",
	"round",
];

const WASM_PAGE_SIZE: u64 = 65536;

/// The startup code and system calls of the freestanding Linux x86-64
/// target, as module-level assembly. `_start` is entered with a 16-byte
/// aligned stack holding `argc` then `argv`, so `call main(argc, argv)`
/// gives `main` the alignment of the ABI.
/// `memcpy`, `memmove` and `memset` are what LLVM calls for large or variable copies.
pub const FREESTANDING_ASSEMBLY: &str = r#"
	.section .text._start,"ax",@progbits
	.globl _start
_start:
	xor %ebp, %ebp
	mov (%rsp), %edi
	lea 8(%rsp), %rsi
	call main
	mov %eax, %edi
	mov $231, %eax
	syscall
	.section .text.fa_sys_write,"ax",@progbits
	.globl fa_sys_write
fa_sys_write:
	mov $1, %eax
	syscall
	ret
	.section .text.fa_sys_exit,"ax",@progbits
	.globl fa_sys_exit
fa_sys_exit:
	mov $231, %eax
	syscall
	.section .text.fa_sys_clock_gettime,"ax",@progbits
	.globl fa_sys_clock_gettime
fa_sys_clock_gettime:
	mov $228, %eax
	syscall
	ret
	.section .text.fa_sys_nanosleep,"ax",@progbits
	.globl fa_sys_nanosleep
fa_sys_nanosleep:
	mov $35, %eax
	syscall
	ret
	.section .text.fa_sys_mmap,"ax",@progbits
	.globl fa_sys_mmap
fa_sys_mmap:
	mov %rcx, %r10
	mov $9, %eax
	syscall
	ret
	.section .text.fa_sys_mprotect,"ax",@progbits
	.globl fa_sys_mprotect
fa_sys_mprotect:
	mov $10, %eax
	syscall
	ret
	.section .text.memcpy,"ax",@progbits
	.globl memcpy
memcpy:
	mov %rdi, %rax
	mov %rdx, %rcx
	rep movsb
	ret
	.section .text.memmove,"ax",@progbits
	.globl memmove
memmove:
	mov %rdi, %rax
	mov %rdx, %rcx
	cmp %rsi, %rdi
	jbe 1f
	lea -1(%rsi,%rdx), %rsi
	lea -1(%rdi,%rdx), %rdi
	std
	rep movsb
	cld
	ret
1:
	rep movsb
	ret
	.section .text.memset,"ax",@progbits
	.globl memset
memset:
	mov %rdi, %r9
	mov %esi, %eax
	mov %rdx, %rcx
	rep stosb
	mov %r9, %rax
	ret
"#;

/// Linux AArch64 startup, system calls and freestanding memory routines.
/// Syscall numbers follow Linux's asm-generic/unistd.h; x0–x5 already hold
/// the arguments in the order used by the kernel, with x8 naming the call.
pub const FREESTANDING_AARCH64_ASSEMBLY: &str = r#"
	.section .text._start,"ax",@progbits
	.globl _start
_start:
	mov x29, xzr
	mov x30, xzr
	ldr x0, [sp]
	add x1, sp, #8
	bl main
	mov x8, #94
	svc #0
	.section .text.fa_sys_write,"ax",@progbits
	.globl fa_sys_write
fa_sys_write:
	mov x8, #64
	svc #0
	ret
	.section .text.fa_sys_exit,"ax",@progbits
	.globl fa_sys_exit
fa_sys_exit:
	mov x8, #94
	svc #0
	.section .text.fa_sys_clock_gettime,"ax",@progbits
	.globl fa_sys_clock_gettime
fa_sys_clock_gettime:
	mov x8, #113
	svc #0
	ret
	.section .text.fa_sys_nanosleep,"ax",@progbits
	.globl fa_sys_nanosleep
fa_sys_nanosleep:
	mov x8, #101
	svc #0
	ret
	.section .text.fa_sys_mmap,"ax",@progbits
	.globl fa_sys_mmap
fa_sys_mmap:
	mov x8, #222
	svc #0
	ret
	.section .text.fa_sys_mprotect,"ax",@progbits
	.globl fa_sys_mprotect
fa_sys_mprotect:
	mov x8, #226
	svc #0
	ret
	.section .text.memcpy,"ax",@progbits
	.globl memcpy
memcpy:
	mov x3, x0
	cbz x2, 2f
1:
	ldrb w4, [x1], #1
	strb w4, [x3], #1
	subs x2, x2, #1
	b.ne 1b
2:
	ret
	.section .text.memmove,"ax",@progbits
	.globl memmove
memmove:
	cmp x0, x1
	b.ls memcpy
	cbz x2, 2f
	add x3, x0, x2
	add x1, x1, x2
1:
	ldrb w4, [x1, #-1]!
	strb w4, [x3, #-1]!
	subs x2, x2, #1
	b.ne 1b
2:
	ret
	.section .text.memset,"ax",@progbits
	.globl memset
memset:
	mov x3, x0
	cbz x2, 2f
1:
	strb w1, [x3], #1
	subs x2, x2, #1
	b.ne 1b
2:
	ret
"#;

/// Emits the runtime functions into a module, on demand.
pub struct Runtime<'ctx, 'module> {
	context: &'ctx Context,
	module: &'module Module<'ctx>,
	target: Target,
	/// The pointer-sized integer of the target (`i64` or `i32` on wasm32).
	usize: IntType<'ctx>,
	/// `fa_alloc` and `fa_free` count the live blocks (`Options::leak_check`).
	leak_check: bool,
	/// A unit of a program compiled per unit (`units.rs`): the runtime is an
	/// object of its own, so the platform layer is declared, not defined.
	declare_only: bool,
}

impl<'ctx, 'module> Runtime<'ctx, 'module> {
	pub fn new(
		context: &'ctx Context,
		module: &'module Module<'ctx>,
		target: Target,
		usize: IntType<'ctx>,
	) -> Self {
		if target == Target::NativeFreestanding {
			let triple = module.get_triple();
			let assembly = if triple.as_str().to_bytes().starts_with(b"aarch64")
				|| triple.as_str().to_bytes().starts_with(b"arm64")
			{
				FREESTANDING_AARCH64_ASSEMBLY
			} else {
				FREESTANDING_ASSEMBLY
			};
			module.set_inline_assembly(assembly);
		}
		Runtime {
			context,
			module,
			target,
			usize,
			leak_check: false,
			declare_only: false,
		}
	}

	/// The runtime of a unit of a program compiled per unit: declared only
	/// (no platform layer, no startup assembly), defined by the runtime
	/// object ([`runtime_object_module`]).
	pub fn declaring_only(mut self) -> Self {
		self.declare_only = true;
		self.module.set_inline_assembly("");
		self
	}

	/// Counts the live blocks in `fa_alloc` and `fa_free` (`fa_leak_check`).
	pub fn with_leak_check(mut self, enabled: bool) -> Self {
		self.leak_check = enabled;
		self
	}

	/// A top-level error survives until the event loop and module drops
	/// have finished. Only a throwing entry needs the slot and the check.
	pub fn report_entry_error(&self, builder: &Builder<'_>) -> Result<(), Error> {
		let Some(slot) = self.module.get_global(ENTRY_ERROR) else {
			return Ok(());
		};
		let pointer = self.context.ptr_type(AddressSpace::default());
		let value = builder.build_load(pointer, slot.as_pointer_value(), "")?;
		let error = value.into_pointer_value();
		let block = builder.get_insert_block().expect("an exit block");
		let function = block.get_parent().expect("the entry function");
		let failed = self.context.append_basic_block(function, "uncaught");
		let success = self.context.append_basic_block(function, "success");
		builder.build_conditional_branch(builder.build_is_not_null(error, "")?, failed, success)?;
		builder.position_at_end(failed);
		builder.build_call(self.function("fa_uncaught")?, &[error.into()], "")?;
		builder.build_unreachable()?;
		builder.position_at_end(success);
		Ok(())
	}

	pub fn usize(&self) -> IntType<'ctx> {
		self.usize
	}

	/// Prepares the tier 1 runtime already loaded into `self.module` by
	/// [`tier1_module`]: return attributes on segmented constructors and
	/// non-thread-local globals on freestanding.
	pub fn link_tier1(&self) -> Result<(), Error> {
		// Every constructor returns a complete initialized growing header,
		// including empty, frame and heap results. Preserve that fact when
		// an owner slot is promoted, so conditional header loads can leave a
		// stable loop just as loads through borrowed collection slots can.
		let bytes = if self.usize.get_bit_width() == 64 {
			64
		} else {
			40
		};
		for name in [
			"fa_segmented_new",
			"fa_segmented_local",
			"fa_segmented_new_into",
			"fa_segmented_from_array",
			"fa_segmented_from_array_capacity",
		] {
			let function = self.function(name)?;
			for (kind, value) in [("dereferenceable", bytes), ("align", 8)] {
				function.add_attribute(
					AttributeLoc::Return,
					self.context
						.create_enum_attribute(Attribute::get_named_enum_kind_id(kind), value),
				);
			}
		}
		// no threads without the C library: the state of each thread is global
		if self.target == Target::NativeFreestanding {
			for global in self.module.get_globals() {
				if global.is_thread_local() {
					global.set_thread_local(false);
				}
			}
		}
		Ok(())
	}

	/// Materializes the reachable lazy runtime functions and drops the rest.
	pub fn materialize_reachable(&self) -> Result<(), Error> {
		// SAFETY: `self.module` is alive and belongs to `self.context`.
		if unsafe { fa_materialize_reachable(self.module.as_mut_ptr()) } != 0 {
			return Err(Error::Llvm(
				"could not materialize the runtime module".to_string(),
			));
		}
		Ok(())
	}

	/// A function of the tier 1 runtime.
	pub fn function(&self, name: &str) -> Result<FunctionValue<'ctx>, Error> {
		self.module
			.get_function(name)
			.ok_or_else(|| Error::Llvm(format!("the runtime has no `{name}`")))
	}

	/// Defines the platform layer that the tier 1 runtime declares, then makes
	/// every definition `internal` but the entry points and the compiler
	/// builtins, so that the optimizer removes what the program doesn't use.
	pub fn internalize(&self) -> Result<(), Error> {
		self.define_platform()?;
		let mut function = self.module.get_first_function();
		while let Some(current) = function {
			let name = current.get_name().to_string_lossy().into_owned();
			if !current.as_global_value().is_declaration() && !EXTERNAL.contains(&name.as_str()) {
				current.set_linkage(Linkage::Internal);
			}
			function = current.get_next_function();
		}
		for global in self.module.get_globals() {
			if !global.is_declaration() && !global.get_name().to_bytes().starts_with(b"llvm.") {
				global.set_linkage(Linkage::Internal);
				// a variable of the executable itself: one `%fs`-relative
				// access (a C library takes the dynamic model, `use_dynamic_tls`)
				if global.is_thread_local() && self.target != Target::Wasm {
					global.set_thread_local_mode(Some(inkwell::ThreadLocalMode::LocalExecTLSModel));
				}
			}
		}
		Ok(())
	}

	/// Defines the platform layer that the tier 1 runtime declares (and,
	/// with the C library, leaves the 128-bit builtins to the compiler's
	/// support library).
	pub fn define_platform(&self) -> Result<(), Error> {
		if self.target != Target::Native {
			self.cstring_length()?;
		}
		self.write()?;
		self.free()?;
		self.exit()?;
		self.alloc()?;
		self.pages()?;
		if self.module.get_function("fa_os_map").is_some()
			|| self.module.get_function("fa_grow").is_some()
		{
			self.mappings()?;
		}
		if self.module.get_function("fa_os_reserve").is_some() {
			self.arena_space()?;
		}
		if self.module.get_function("fa_clock").is_some() {
			self.clock()?;
			self.nanosleep()?;
		}
		// with the C library, the compiler's own support library provides
		// the 128-bit builtins: the runtime's copies are left out
		if self.target == Target::Native {
			for name in ["__multi3", "__udivti3", "__umodti3", "__divti3", "__modti3"] {
				if let Some(builtin) = self.module.get_function(name) {
					// SAFETY: drop cross-block uses before deleting the body,
					// just as for the declaration-only runtime module.
					unsafe {
						fa_delete_function_body(inkwell::values::AsValueRef::as_value_ref(&builtin))
					}
					builtin.set_linkage(Linkage::External);
				}
			}
		}
		Ok(())
	}

	/// C strings on targets without libc, also callable by separate units.
	pub fn cstring_length(&self) -> Result<FunctionValue<'ctx>, Error> {
		let pointer = self.context.ptr_type(AddressSpace::default());
		let ty = self.usize.fn_type(&[pointer.into()], false);
		if self.target == Target::Native {
			return Ok(self.declare("strlen", ty));
		}
		let function = self.define("fa_cstring_length", ty, &[], |builder, function| {
			let entry = builder.get_insert_block().expect("an entry block");
			let scan = self.context.append_basic_block(function, "scan");
			let advance = self.context.append_basic_block(function, "advance");
			let end = self.context.append_basic_block(function, "end");
			builder.build_unconditional_branch(scan)?;
			builder.position_at_end(scan);
			let index = builder.build_phi(self.usize, "length")?;
			index.add_incoming(&[(&self.usize.const_zero(), entry)]);
			let offset = index.as_basic_value().into_int_value();
			let address = unsafe {
				builder.build_gep(
					self.context.i8_type(),
					function.get_nth_param(0).unwrap().into_pointer_value(),
					&[offset],
					"",
				)?
			};
			let byte = builder
				.build_load(self.context.i8_type(), address, "")?
				.into_int_value();
			let zero = builder.build_int_compare(
				IntPredicate::EQ,
				byte,
				self.context.i8_type().const_zero(),
				"",
			)?;
			builder.build_conditional_branch(zero, end, advance)?;
			builder.position_at_end(advance);
			let next = builder.build_int_add(offset, self.usize.const_int(1, false), "")?;
			index.add_incoming(&[(&next, advance)]);
			builder.build_unconditional_branch(scan)?;
			builder.position_at_end(end);
			builder.build_return(Some(&offset))?;
			Ok(())
		})?;
		function.add_attribute(
			AttributeLoc::Function,
			self.context.create_string_attribute("no-builtins", ""),
		);
		Ok(function)
	}

	/// An enum attribute, by its LLVM name.
	pub fn attribute(&self, name: &str) -> Attribute {
		let kind = Attribute::get_named_enum_kind_id(name);
		assert!(kind != 0, "unknown LLVM attribute `{name}`");
		self.context.create_enum_attribute(kind, 0)
	}

	/// Adds function attributes by name.
	pub fn add_attributes(&self, function: FunctionValue<'ctx>, names: &[&str]) {
		for name in names {
			function.add_attribute(AttributeLoc::Function, self.attribute(name));
		}
	}

	/// A private, constant, unnamed global holding `bytes`, and its length.
	pub fn bytes(&self, name: &str, bytes: &[u8]) -> (PointerValue<'ctx>, u64) {
		let global = match self.module.get_global(name) {
			Some(global) => global,
			None => {
				let value = self.context.const_string(bytes, false);
				let global = self.module.add_global(value.get_type(), None, name);
				global.set_initializer(&value);
				global.set_constant(true);
				global.set_linkage(Linkage::Private);
				global.set_unnamed_addr(true);
				global.set_alignment(1);
				global
			}
		};
		(global.as_pointer_value(), bytes.len() as u64)
	}

	/// `fa_write(i32 fd, ptr bytes, usize length)`.
	pub fn write(&self) -> Result<FunctionValue<'ctx>, Error> {
		let i32 = self.context.i32_type();
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = self
			.context
			.void_type()
			.fn_type(&[i32.into(), ptr.into(), self.usize.into()], false);
		self.define("fa_write", r#type, &[], |builder, function| {
			let fd = function.get_nth_param(0).unwrap();
			let bytes = function.get_nth_param(1).unwrap();
			let length = function.get_nth_param(2).unwrap();
			let libc_type = self
				.usize
				.fn_type(&[i32.into(), ptr.into(), self.usize.into()], false);
			let platform = match self.target {
				Target::Native => self.declare("write", libc_type),
				Target::NativeFreestanding => self.system_call("write", libc_type),
				Target::Wasm => self.import("write", r#type),
			};
			builder.build_call(platform, &[fd.into(), bytes.into(), length.into()], "")?;
			builder.build_return(None)?;
			Ok(())
		})
	}

	/// `fa_exit(i32 code)`, which does not return.
	pub fn exit(&self) -> Result<FunctionValue<'ctx>, Error> {
		let i32 = self.context.i32_type();
		let r#type = self.context.void_type().fn_type(&[i32.into()], false);
		self.define("fa_exit", r#type, &["noreturn"], |builder, function| {
			let platform = match self.target {
				Target::Native => self.declare("exit", r#type),
				Target::NativeFreestanding => self.system_call("exit", r#type),
				Target::Wasm => self.import("exit", r#type),
			};
			self.add_attributes(platform, &["noreturn", "nounwind"]);
			let code = function.get_nth_param(0).unwrap();
			builder.build_call(platform, &[code.into()], "")?;
			builder.build_unreachable()?;
			Ok(())
		})
	}

	/// `fa_alloc(usize size, usize align) -> ptr`. Never returns null: an
	/// allocation failure stops the program. The alignment is at most 16, the
	/// largest of a Fa type, which `malloc` and `fa_heap_alloc` give.
	pub fn alloc(&self) -> Result<FunctionValue<'ctx>, Error> {
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = ptr.fn_type(&[self.usize.into(), self.usize.into()], false);
		self.define("fa_alloc", r#type, &[], |builder, function| {
			// Each successful allocation is a fresh, non-overlapping block;
			// reused free-list blocks have no live owner. This is a return
			// property, not an assumption that user arguments cannot alias.
			for name in ["noalias", "nonnull"] {
				let attribute = self
					.context
					.create_enum_attribute(Attribute::get_named_enum_kind_id(name), 0);
				function.add_attribute(AttributeLoc::Return, attribute);
			}
			let size = function.get_nth_param(0).unwrap().into_int_value();
			let align = function.get_nth_param(1).unwrap().into_int_value();
			let failed = self.context.append_basic_block(function, "failed");
			let (out_of_memory, length) = self.bytes("fa_out_of_memory", b"stop: out of memory\n");
			let length = self.usize.const_int(length, false);
			let allocate = match self.target {
				Target::Native if self.leak_check => {
					self.declare("malloc", ptr.fn_type(&[self.usize.into()], false))
				}
				Target::Native | Target::NativeFreestanding | Target::Wasm => self
					.module
					.get_function("fa_heap_alloc")
					.ok_or_else(|| Error::Llvm("the runtime has no `fa_heap_alloc`".into()))?,
			};
			let succeeded = self.context.append_basic_block(function, "succeeded");
			let arguments: &[inkwell::values::BasicMetadataValueEnum<'ctx>] =
				if self.target == Target::Native && self.leak_check {
					&[size.into()]
				} else {
					&[size.into(), align.into()]
				};
			let bytes = builder
				.build_call(allocate, arguments, "bytes")?
				.try_as_basic_value()
				.basic()
				.unwrap()
				.into_pointer_value();
			let null = builder.build_is_null(bytes, "")?;
			builder.build_conditional_branch(null, failed, succeeded)?;
			builder.position_at_end(succeeded);
			self.count_block(builder, 1)?;
			builder.build_return(Some(&bytes))?;
			builder.position_at_end(failed);
			let stderr = self.context.i32_type().const_int(2, false);
			let code = self
				.context
				.i32_type()
				.const_int(STOP_EXIT_CODE as u64, false);
			builder.build_call(
				self.write()?,
				&[stderr.into(), out_of_memory.into(), length.into()],
				"",
			)?;
			builder.build_call(self.exit()?, &[code.into()], "")?;
			builder.build_unreachable()?;
			Ok(())
		})
	}

	/// Adds `delta` to `fa_live_blocks` (tier 1) when counting blocks.
	fn count_block(&self, builder: &Builder<'ctx>, delta: i64) -> Result<(), Error> {
		if !self.leak_check {
			return Ok(());
		}
		let Some(counter) = self.module.get_global("fa_live_blocks") else {
			return Err(Error::Llvm("the runtime has no `fa_live_blocks`".into()));
		};
		let pointer = counter.as_pointer_value();
		// threads allocate and free at the same time (`for parallel`)
		builder.build_atomicrmw(
			inkwell::AtomicRMWBinOp::Add,
			pointer,
			self.usize.const_int(delta as u64, true),
			inkwell::AtomicOrdering::Monotonic,
		)?;
		Ok(())
	}

	/// `fa_free(ptr bytes, usize size, usize align)`: sized deallocation.
	pub fn free(&self) -> Result<FunctionValue<'ctx>, Error> {
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = self
			.context
			.void_type()
			.fn_type(&[ptr.into(), self.usize.into(), self.usize.into()], false);
		self.define("fa_free", r#type, &[], |builder, function| {
			let release = match self.target {
				Target::Native if self.leak_check => self.declare(
					"free",
					self.context.void_type().fn_type(&[ptr.into()], false),
				),
				Target::Native | Target::NativeFreestanding | Target::Wasm => self
					.module
					.get_function("fa_heap_free")
					.ok_or_else(|| Error::Llvm("the runtime has no `fa_heap_free`".into()))?,
			};
			let bytes = function.get_nth_param(0).unwrap();
			if self.leak_check && self.target == Target::Native {
				// a block read after it is freed reads 0xAB bytes (the tests)
				let usable = self.declare(
					"malloc_usable_size",
					self.usize.fn_type(&[ptr.into()], false),
				);
				let size = builder
					.build_call(usable, &[bytes.into()], "")?
					.try_as_basic_value()
					.basic()
					.unwrap()
					.into_int_value();
				let poison = self.context.i8_type().const_int(0xAB, false);
				builder
					.build_memset(bytes.into_pointer_value(), 1, poison, size)
					.map_err(|error| Error::Llvm(error.to_string()))?;
			}
			builder.build_call(release, &[bytes.into()], "")?;
			self.count_block(builder, -1)?;
			builder.build_return(None)?;
			Ok(())
		})
	}

	/// The mappings of large blocks, which grow without a copy (`fa_heap_grow`
	/// of the tier 1 runtime, native Linux only; elsewhere `fa_os_map` and
	/// `fa_os_remap` return null and blocks grow by copying):
	/// `fa_os_map(usize length, i32 protection) -> ptr` (anonymous, private),
	/// `fa_os_unmap(ptr, usize length)`, `fa_os_remap(ptr old, usize
	/// old_length, usize length, ptr at) -> ptr` (moves the pages to `at`).
	pub fn mappings(&self) -> Result<(), Error> {
		let ptr = self.context.ptr_type(AddressSpace::default());
		let usize = self.usize;
		// `fa_grow(ptr bytes, usize old, usize used, usize size) -> ptr`: the
		// allocator's `fa_heap_grow`, `realloc` under leak checks (`fa_alloc`
		// is `malloc` then)
		self.define(
			"fa_grow",
			ptr.fn_type(
				&[ptr.into(), usize.into(), usize.into(), usize.into()],
				false,
			),
			&[],
			|builder, function| {
				let bytes = function.get_nth_param(0).unwrap();
				let size = function.get_nth_param(3).unwrap();
				let result = if self.target == Target::Native && self.leak_check {
					let realloc =
						self.declare("realloc", ptr.fn_type(&[ptr.into(), usize.into()], false));
					builder.build_call(realloc, &[bytes.into(), size.into()], "")?
				} else {
					let grow = self
						.module
						.get_function("fa_heap_grow")
						.ok_or_else(|| Error::Llvm("the runtime has no `fa_heap_grow`".into()))?;
					let arguments: Vec<inkwell::values::BasicMetadataValueEnum<'ctx>> = function
						.get_param_iter()
						.map(|parameter| parameter.into())
						.collect();
					builder.build_call(grow, &arguments, "")?
				};
				let result = result.try_as_basic_value().basic().unwrap();
				builder.build_return(Some(&result))?;
				Ok(())
			},
		)?;
		let i32 = self.context.i32_type();
		let available = self.target == Target::Native && cfg!(target_os = "linux");
		// `MAP_FAILED`, -1, as null
		let checked = |builder: &Builder<'ctx>, result: PointerValue<'ctx>| {
			let failed = builder.build_int_compare(
				IntPredicate::EQ,
				builder.build_ptr_to_int(result, usize, "")?,
				usize.const_all_ones(),
				"",
			)?;
			Ok::<_, Error>(builder.build_select(failed, ptr.const_null(), result, "")?)
		};
		self.define(
			"fa_os_map",
			ptr.fn_type(&[usize.into(), i32.into()], false),
			&[],
			|builder, function| {
				if !available {
					builder.build_return(Some(&ptr.const_null()))?;
					return Ok(());
				}
				let mmap = self.declare(
					"mmap",
					ptr.fn_type(
						&[
							ptr.into(),
							usize.into(),
							i32.into(),
							i32.into(),
							i32.into(),
							self.context.i64_type().into(),
						],
						false,
					),
				);
				const MAP_PRIVATE_ANONYMOUS: u64 = 0x22;
				let result = builder
					.build_call(
						mmap,
						&[
							ptr.const_null().into(),
							function.get_nth_param(0).unwrap().into(),
							function.get_nth_param(1).unwrap().into(),
							i32.const_int(MAP_PRIVATE_ANONYMOUS, false).into(),
							i32.const_all_ones().into(),
							self.context.i64_type().const_zero().into(),
						],
						"",
					)?
					.try_as_basic_value()
					.basic()
					.unwrap()
					.into_pointer_value();
				let result = checked(builder, result)?;
				builder.build_return(Some(&result))?;
				Ok(())
			},
		)?;
		self.define(
			"fa_os_unmap",
			self.context
				.void_type()
				.fn_type(&[ptr.into(), usize.into()], false),
			&[],
			|builder, function| {
				if available {
					let munmap =
						self.declare("munmap", i32.fn_type(&[ptr.into(), usize.into()], false));
					builder.build_call(
						munmap,
						&[
							function.get_nth_param(0).unwrap().into(),
							function.get_nth_param(1).unwrap().into(),
						],
						"",
					)?;
				}
				builder.build_return(None)?;
				Ok(())
			},
		)?;
		self.define(
			"fa_os_remap",
			ptr.fn_type(&[ptr.into(), usize.into(), usize.into(), ptr.into()], false),
			&[],
			|builder, function| {
				if !available {
					builder.build_return(Some(&ptr.const_null()))?;
					return Ok(());
				}
				let mremap = self.declare(
					"mremap",
					ptr.fn_type(&[ptr.into(), usize.into(), usize.into(), i32.into()], true),
				);
				const MREMAP_MAYMOVE_FIXED: u64 = 3;
				let result = builder
					.build_call(
						mremap,
						&[
							function.get_nth_param(0).unwrap().into(),
							function.get_nth_param(1).unwrap().into(),
							function.get_nth_param(2).unwrap().into(),
							i32.const_int(MREMAP_MAYMOVE_FIXED, false).into(),
							function.get_nth_param(3).unwrap().into(),
						],
						"",
					)?
					.try_as_basic_value()
					.basic()
					.unwrap()
					.into_pointer_value();
				let result = checked(builder, result)?;
				builder.build_return(Some(&result))?;
				Ok(())
			},
		)?;
		Ok(())
	}

	/// Whether the target can reserve the range of compressed arena links
	/// (`fa_os_reserve`): 64-bit Linux, with or without the C library.
	pub fn reserves_arena_space(target: Target) -> bool {
		match target {
			Target::Native => cfg!(all(target_os = "linux", target_pointer_width = "64")),
			Target::NativeFreestanding => true,
			Target::Wasm => false,
		}
	}

	/// The range of compressed arena links (the runtime's `take_arena_page`):
	/// `fa_os_reserve(ptr start, usize length) -> ptr`, address space at
	/// `start` (`MAP_FIXED_NOREPLACE`: an older kernel may place it elsewhere,
	/// which the runtime checks) that is neither readable nor writable (so not
	/// counted as committed memory), or null;
	/// `fa_os_commit(ptr, usize length) -> i32`, which makes part of it
	/// readable and writable, 0 on success. Elsewhere, null and -1.
	fn arena_space(&self) -> Result<(), Error> {
		let ptr = self.context.ptr_type(AddressSpace::default());
		let usize = self.usize;
		let i32 = self.context.i32_type();
		let i64 = self.context.i64_type();
		let available = Self::reserves_arena_space(self.target);
		const PROT_NONE: u64 = 0;
		const PROT_READ_WRITE: u64 = 0x3;
		// MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED_NOREPLACE
		const MAP_RESERVE: u64 = 0x10_4022;
		let freestanding = self.target == Target::NativeFreestanding;
		self.define(
			"fa_os_reserve",
			ptr.fn_type(&[ptr.into(), usize.into()], false),
			&[],
			|builder, function| {
				if !available {
					builder.build_return(Some(&ptr.const_null()))?;
					return Ok(());
				}
				let start = function.get_nth_param(0).unwrap();
				let length = function.get_nth_param(1).unwrap();
				let arguments = [
					builder
						.build_ptr_to_int(start.into_pointer_value(), usize, "")?
						.into(),
					length.into(),
					i32.const_int(PROT_NONE, false).into(),
					i32.const_int(MAP_RESERVE, false).into(),
					i32.const_all_ones().into(),
					i64.const_zero().into(),
				];
				let parameters = [
					usize.into(),
					usize.into(),
					i32.into(),
					i32.into(),
					i32.into(),
					i64.into(),
				];
				let result = if freestanding {
					let mmap = self.system_call("mmap", usize.fn_type(&parameters, false));
					builder
						.build_call(mmap, &arguments, "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_int_value()
				} else {
					let parameters = [
						ptr.into(),
						usize.into(),
						i32.into(),
						i32.into(),
						i32.into(),
						i64.into(),
					];
					let arguments = [
						start.into(),
						length.into(),
						i32.const_int(PROT_NONE, false).into(),
						i32.const_int(MAP_RESERVE, false).into(),
						i32.const_all_ones().into(),
						i64.const_zero().into(),
					];
					let mmap = self.declare("mmap", ptr.fn_type(&parameters, false));
					let result = builder
						.build_call(mmap, &arguments, "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_pointer_value();
					builder.build_ptr_to_int(result, usize, "")?
				};
				// `MAP_FAILED` (-1), or -errno in [-4095, -1] from the system call
				let failed = builder.build_int_compare(
					IntPredicate::UGT,
					result,
					usize.const_int(-4096i64 as u64, true),
					"",
				)?;
				let pointer = builder.build_int_to_ptr(result, ptr, "")?;
				let result = builder.build_select(failed, ptr.const_null(), pointer, "")?;
				builder.build_return(Some(&result))?;
				Ok(())
			},
		)?;
		self.define(
			"fa_os_commit",
			i32.fn_type(&[ptr.into(), usize.into()], false),
			&[],
			|builder, function| {
				if !available {
					builder.build_return(Some(&i32.const_all_ones()))?;
					return Ok(());
				}
				let arguments = [
					function.get_nth_param(0).unwrap().into(),
					function.get_nth_param(1).unwrap().into(),
					i32.const_int(PROT_READ_WRITE, false).into(),
				];
				let result = if freestanding {
					let mprotect = self.system_call(
						"mprotect",
						usize.fn_type(&[ptr.into(), usize.into(), i32.into()], false),
					);
					let result = builder
						.build_call(mprotect, &arguments, "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_int_value();
					builder.build_int_truncate(result, i32, "")?
				} else {
					let mprotect = self.declare(
						"mprotect",
						i32.fn_type(&[ptr.into(), usize.into(), i32.into()], false),
					);
					builder
						.build_call(mprotect, &arguments, "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_int_value()
				};
				builder.build_return(Some(&result))?;
				Ok(())
			},
		)?;
		Ok(())
	}

	/// `fa_pages(usize count) -> ptr`: `count` new pages of 64 KiB, aligned
	/// on 64 KiB, for the allocator of the tier 1 runtime; null when the
	/// system has no more memory.
	pub fn pages(&self) -> Result<FunctionValue<'ctx>, Error> {
		let ptr = self.context.ptr_type(AddressSpace::default());
		let usize = self.usize;
		let r#type = ptr.fn_type(&[usize.into()], false);
		self.define("fa_pages", r#type, &[], |builder, function| {
			let count = function.get_nth_param(0).unwrap().into_int_value();
			let page_size = usize.const_int(WASM_PAGE_SIZE, false);
			match self.target {
				Target::Wasm => {
					let grow = self.intrinsic("llvm.wasm.memory.grow", &[usize.into()])?;
					let i32 = self.context.i32_type();
					let previous = builder
						.build_call(grow, &[i32.const_zero().into(), count.into()], "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_int_value();
					let failed = builder.build_int_compare(
						IntPredicate::EQ,
						previous,
						usize.const_all_ones(),
						"",
					)?;
					let address = builder.build_int_mul(previous, page_size, "")?;
					let address = builder.build_int_to_ptr(address, ptr, "")?;
					let result = builder.build_select(failed, ptr.const_null(), address, "")?;
					builder.build_return(Some(&result))?;
				}
				Target::NativeFreestanding => {
					// one page more than asked, to align the start on 64 KiB
					let i32 = self.context.i32_type();
					let mmap = self.system_call(
						"mmap",
						usize.fn_type(
							&[
								usize.into(),
								usize.into(),
								i32.into(),
								i32.into(),
								i32.into(),
								usize.into(),
							],
							false,
						),
					);
					let pages = builder.build_int_add(count, usize.const_int(1, false), "")?;
					let length = builder.build_int_mul(pages, page_size, "")?;
					const PROT_READ_WRITE: u64 = 0x3;
					const MAP_PRIVATE_ANONYMOUS: u64 = 0x22;
					let chunk = builder
						.build_call(
							mmap,
							&[
								usize.const_zero().into(),
								length.into(),
								i32.const_int(PROT_READ_WRITE, false).into(),
								i32.const_int(MAP_PRIVATE_ANONYMOUS, false).into(),
								i32.const_all_ones().into(),
								usize.const_zero().into(),
							],
							"chunk",
						)?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_int_value();
					// Linux returns -errno, in [-4095, -1], on failure.
					let failed = builder.build_int_compare(
						IntPredicate::UGT,
						chunk,
						usize.const_int(-4096i64 as u64, true),
						"",
					)?;
					let mask = usize.const_int(WASM_PAGE_SIZE - 1, false);
					let aligned = builder.build_int_add(chunk, mask, "")?;
					let aligned = builder.build_and(aligned, builder.build_not(mask, "")?, "")?;
					let aligned = builder.build_int_to_ptr(aligned, ptr, "")?;
					let result = builder.build_select(failed, ptr.const_null(), aligned, "")?;
					builder.build_return(Some(&result))?;
				}
				Target::Native => {
					let aligned_alloc = self.declare(
						"aligned_alloc",
						ptr.fn_type(&[usize.into(), usize.into()], false),
					);
					let length = builder.build_int_mul(count, page_size, "")?;
					// no huge-page advice (`design/decisions.md`, "No huge-page advice
					// for the heap by default"): predictable system time
					let result = builder
						.build_call(aligned_alloc, &[page_size.into(), length.into()], "")?
						.try_as_basic_value()
						.basic()
						.unwrap()
						.into_pointer_value();
					builder.build_return(Some(&result))?;
				}
			}
			Ok(())
		})
	}

	/// `fa_clock() -> i64`: the monotonic clock in nanoseconds (on wasm,
	/// the host's `performance.now()`, imported as `fa.clock`).
	/// `fa_now() -> i64`: the milliseconds since the Unix epoch
	/// (`std.time.now`): `clock_gettime(CLOCK_REALTIME)`, the system call
	/// when freestanding, `Date.now()` of the host on wasm.
	pub fn now(&self) -> Result<FunctionValue<'ctx>, Error> {
		let i64 = self.context.i64_type();
		let i32 = self.context.i32_type();
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = i64.fn_type(&[], false);
		self.define("fa_now", r#type, &[], |builder, _| {
			if self.target == Target::Wasm {
				let f64 = self.context.f64_type();
				let host = self.import("now", f64.fn_type(&[], false));
				let milliseconds = builder
					.build_call(host, &[], "")?
					.try_as_basic_value()
					.basic()
					.expect("a number")
					.into_float_value();
				let milliseconds = builder.build_float_to_signed_int(milliseconds, i64, "")?;
				builder.build_return(Some(&milliseconds))?;
				return Ok(());
			}
			let timespec = self.context.struct_type(&[i64.into(), i64.into()], false);
			let slot = builder.build_alloca(timespec, "time")?;
			let get_type = i32.fn_type(&[i32.into(), ptr.into()], false);
			let get = match self.target {
				Target::NativeFreestanding => self.system_call("clock_gettime", get_type),
				_ => self.declare("clock_gettime", get_type),
			};
			// CLOCK_REALTIME
			builder.build_call(get, &[i32.const_zero().into(), slot.into()], "")?;
			let seconds = builder.build_struct_gep(timespec, slot, 0, "")?;
			let seconds = builder.build_load(i64, seconds, "")?.into_int_value();
			let nanoseconds = builder.build_struct_gep(timespec, slot, 1, "")?;
			let nanoseconds = builder.build_load(i64, nanoseconds, "")?.into_int_value();
			let total = builder.build_int_mul(seconds, i64.const_int(1000, false), "")?;
			let part =
				builder.build_int_signed_div(nanoseconds, i64.const_int(1_000_000, false), "")?;
			let total = builder.build_int_add(total, part, "")?;
			builder.build_return(Some(&total))?;
			Ok(())
		})
	}

	pub fn clock(&self) -> Result<FunctionValue<'ctx>, Error> {
		let i64 = self.context.i64_type();
		let i32 = self.context.i32_type();
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = i64.fn_type(&[], false);
		self.define("fa_clock", r#type, &[], |builder, _| {
			if self.target == Target::Wasm {
				let f64 = self.context.f64_type();
				let host = self.import("clock", f64.fn_type(&[], false));
				let milliseconds = builder
					.build_call(host, &[], "")?
					.try_as_basic_value()
					.basic()
					.expect("a number")
					.into_float_value();
				let nanoseconds =
					builder.build_float_mul(milliseconds, f64.const_float(1e6), "")?;
				let nanoseconds = builder.build_float_to_signed_int(nanoseconds, i64, "")?;
				builder.build_return(Some(&nanoseconds))?;
				return Ok(());
			}
			let timespec = self.context.struct_type(&[i64.into(), i64.into()], false);
			let slot = builder.build_alloca(timespec, "time")?;
			let get_type = i32.fn_type(&[i32.into(), ptr.into()], false);
			let get = match self.target {
				Target::NativeFreestanding => self.system_call("clock_gettime", get_type),
				_ => self.declare("clock_gettime", get_type),
			};
			// CLOCK_MONOTONIC
			builder.build_call(get, &[i32.const_int(1, false).into(), slot.into()], "")?;
			let seconds = builder.build_struct_gep(timespec, slot, 0, "")?;
			let seconds = builder.build_load(i64, seconds, "")?.into_int_value();
			let nanoseconds = builder.build_struct_gep(timespec, slot, 1, "")?;
			let nanoseconds = builder.build_load(i64, nanoseconds, "")?.into_int_value();
			let total = builder.build_int_mul(seconds, i64.const_int(1_000_000_000, false), "")?;
			let total = builder.build_int_add(total, nanoseconds, "")?;
			builder.build_return(Some(&total))?;
			Ok(())
		})
	}

	/// `fa_nanosleep(i64 nanoseconds)`: a blocking sleep (nothing on wasm).
	pub fn nanosleep(&self) -> Result<FunctionValue<'ctx>, Error> {
		let i64 = self.context.i64_type();
		let i32 = self.context.i32_type();
		let ptr = self.context.ptr_type(AddressSpace::default());
		let r#type = self.context.void_type().fn_type(&[i64.into()], false);
		self.define("fa_nanosleep", r#type, &[], |builder, function| {
			if self.target == Target::Wasm {
				builder.build_return(None)?;
				return Ok(());
			}
			let duration = function.get_nth_param(0).unwrap().into_int_value();
			let timespec = self.context.struct_type(&[i64.into(), i64.into()], false);
			let slot = builder.build_alloca(timespec, "time")?;
			let billion = i64.const_int(1_000_000_000, false);
			let seconds = builder.build_int_signed_div(duration, billion, "")?;
			let nanoseconds = builder.build_int_signed_rem(duration, billion, "")?;
			let field = builder.build_struct_gep(timespec, slot, 0, "")?;
			builder.build_store(field, seconds)?;
			let field = builder.build_struct_gep(timespec, slot, 1, "")?;
			builder.build_store(field, nanoseconds)?;
			let sleep_type = i32.fn_type(&[ptr.into(), ptr.into()], false);
			let sleep = match self.target {
				Target::NativeFreestanding => self.system_call("nanosleep", sleep_type),
				_ => self.declare("nanosleep", sleep_type),
			};
			builder.build_call(sleep, &[slot.into(), ptr.const_null().into()], "")?;
			builder.build_return(None)?;
			Ok(())
		})
	}

	fn intrinsic(
		&self,
		name: &str,
		types: &[inkwell::types::BasicTypeEnum<'ctx>],
	) -> Result<FunctionValue<'ctx>, Error> {
		inkwell::intrinsics::Intrinsic::find(name)
			.and_then(|intrinsic| intrinsic.get_declaration(self.module, types))
			.ok_or_else(|| Error::Llvm(format!("unknown intrinsic {name}")))
	}

	/// Declares an external function of the platform (libc on native).
	fn declare(&self, name: &str, r#type: FunctionType<'ctx>) -> FunctionValue<'ctx> {
		self.module.get_function(name).unwrap_or_else(|| {
			let function = self
				.module
				.add_function(name, r#type, Some(Linkage::External));
			self.add_attributes(function, &["nounwind"]);
			function
		})
	}

	/// Declares a system call stub of [`FREESTANDING_ASSEMBLY`].
	fn system_call(&self, name: &str, r#type: FunctionType<'ctx>) -> FunctionValue<'ctx> {
		self.declare(&format!("fa_sys_{name}"), r#type)
	}

	/// Declares a function imported from the `fa` module of the wasm host.
	pub(crate) fn import(&self, name: &str, r#type: FunctionType<'ctx>) -> FunctionValue<'ctx> {
		let symbol = format!("fa_host_{name}");
		self.module.get_function(&symbol).unwrap_or_else(|| {
			let function = self
				.module
				.add_function(&symbol, r#type, Some(Linkage::External));
			function.add_attribute(
				AttributeLoc::Function,
				self.context
					.create_string_attribute("wasm-import-module", "fa"),
			);
			function.add_attribute(
				AttributeLoc::Function,
				self.context
					.create_string_attribute("wasm-import-name", name),
			);
			self.add_attributes(function, &["nounwind"]);
			function
		})
	}

	/// Defines an internal `nounwind` runtime function once, with `body`
	/// building its blocks from the entry block.
	fn define(
		&self,
		name: &str,
		r#type: FunctionType<'ctx>,
		attributes: &[&str],
		body: impl FnOnce(&Builder<'ctx>, FunctionValue<'ctx>) -> Result<(), Error>,
	) -> Result<FunctionValue<'ctx>, Error> {
		if self.declare_only {
			// defined by the runtime object
			return Ok(self.module.get_function(name).unwrap_or_else(|| {
				let function = self
					.module
					.add_function(name, r#type, Some(Linkage::External));
				self.add_attributes(function, &["nounwind"]);
				self.add_attributes(function, attributes);
				function
			}));
		}
		let function = match self.module.get_function(name) {
			// defined already
			Some(function) if function.count_basic_blocks() > 0 => return Ok(function),
			// declared by the tier 1 runtime
			Some(function) => {
				function.set_linkage(Linkage::Internal);
				function
			}
			None => self
				.module
				.add_function(name, r#type, Some(Linkage::Internal)),
		};
		self.add_attributes(function, &["nounwind"]);
		self.add_attributes(function, attributes);
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(function, "entry"));
		body(&builder, function)?;
		Ok(function)
	}
}

/// A new module holding the declarations of the tier 1 runtime (no
/// definition): what a unit compiled on its own calls. (Linking a module of
/// declarations would bring none of them.)
pub fn declarations_module<'ctx>(
	context: &'ctx Context,
	target: Target,
	name: &str,
) -> Result<Module<'ctx>, Error> {
	let bitcode = declarations_bitcode(target)?;
	let buffer = MemoryBuffer::create_from_memory_range_copy(bitcode, name);
	let module = context.create_module_from_ir(buffer)?;
	module.set_name(name);
	// no threads without the C library (as `link_tier1`)
	if target == Target::NativeFreestanding {
		for global in module.get_globals() {
			global.set_thread_local(false);
		}
	}
	Ok(module)
}

/// Loads the tier 1 runtime bitcode of `target` as a new module named `name`.
/// When `lazy` is set, function bodies are read on demand by
/// [`Runtime::materialize_reachable`].
pub fn tier1_module<'ctx>(
	context: &'ctx Context,
	machine: &inkwell::targets::TargetMachine,
	target: Target,
	name: &str,
	lazy: bool,
) -> Result<Module<'ctx>, Error> {
	let triple = target.triple();
	let bytes = tier1_for_triple(target, triple.as_str().to_bytes());
	let module = if lazy {
		// SAFETY: `bytes` is `'static` and read-only; LLVM owns the buffer
		// wrapper when `LLVMGetBitcodeModuleInContext2` succeeds.
		unsafe {
			let buffer = llvm_sys::core::LLVMCreateMemoryBufferWithMemoryRange(
				bytes.as_ptr().cast(),
				bytes.len(),
				c"fa_runtime".as_ptr(),
				0,
			);
			let mut raw = std::ptr::null_mut();
			if llvm_sys::bit_reader::LLVMGetBitcodeModuleInContext2(context.raw(), buffer, &mut raw)
				!= 0
			{
				llvm_sys::core::LLVMDisposeMemoryBuffer(buffer);
				return Err(Error::Llvm(
					"could not open the runtime bitcode".to_string(),
				));
			}
			Module::new(raw)
		}
	} else {
		let buffer = MemoryBuffer::create_from_memory_range_copy(bytes, "fa_runtime");
		context.create_module_from_ir(buffer)?
	};
	module.set_name(name);
	module.set_source_file_name(name);
	module.set_triple(&triple);
	module.set_data_layout(&machine.get_target_data().get_data_layout());
	Ok(module)
}

/// The bitcode bytes of the tier 1 runtime of a target.
pub fn tier1_bytes(target: Target) -> &'static [u8] {
	tier1_for_triple(target, target.triple().as_str().to_bytes())
}

fn tier1_for_triple(target: Target, triple: &[u8]) -> &'static [u8] {
	match target {
		Target::Wasm => TIER1_WASM32,
		Target::Native | Target::NativeFreestanding
			if triple.starts_with(b"aarch64") || triple.starts_with(b"arm64") =>
		{
			TIER1_AARCH64
		}
		Target::Native | Target::NativeFreestanding => TIER1_64,
	}
}

/// The declarations of the tier 1 runtime of a target, as bitcode: parsed
/// once per process, then linked into each unit.
fn declarations_bitcode(target: Target) -> Result<&'static [u8], Error> {
	use std::sync::OnceLock;
	static BITS_64: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
	static BITS_AARCH64: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
	static BITS_WASM32: OnceLock<Result<Vec<u8>, String>> = OnceLock::new();
	let (cell, bytes) = match target {
		Target::Wasm => (&BITS_WASM32, TIER1_WASM32),
		Target::Native | Target::NativeFreestanding
			if target.triple().as_str().to_bytes().starts_with(b"aarch64")
				|| target.triple().as_str().to_bytes().starts_with(b"arm64") =>
		{
			(&BITS_AARCH64, TIER1_AARCH64)
		}
		Target::Native | Target::NativeFreestanding => (&BITS_64, TIER1_64),
	};
	let bits = cell.get_or_init(|| declarations_of(bytes).map_err(|error| error.to_string()));
	match bits {
		Ok(bits) => Ok(bits.as_slice()),
		Err(message) => Err(Error::Llvm(message.clone())),
	}
}

/// The tier 1 runtime (bitcode or IR text) with its definitions removed: its
/// functions declared, its globals gone.
fn declarations_of(bytes: &[u8]) -> Result<Vec<u8>, Error> {
	let context = Context::create();
	let buffer = MemoryBuffer::create_from_memory_range_copy(bytes, "fa_runtime");
	let module = context.create_module_from_ir(buffer)?;
	for function in module.get_functions() {
		if function.count_basic_blocks() == 0 {
			continue;
		}
		// SAFETY: this is a function owned by this local module. LLVM drops
		// every cross-block use before freeing any instruction or block.
		unsafe { fa_delete_function_body(inkwell::values::AsValueRef::as_value_ref(&function)) };
		function.set_linkage(Linkage::External);
	}
	// the globals the program reads (`fa_blocking_depth`): declared; the
	// others, now unused, deleted (those holding the addresses of others last)
	for global in module.get_globals() {
		if matches!(global.get_linkage(), Linkage::External) && !global.is_declaration() {
			// SAFETY: a null initializer makes the global a declaration
			unsafe {
				llvm_sys::core::LLVMSetInitializer(
					inkwell::values::AsValueRef::as_value_ref(&global),
					std::ptr::null_mut(),
				);
			}
		}
	}
	loop {
		let unused: Vec<_> = module
			.get_globals()
			.filter(|global| !global.is_declaration())
			.filter(|global| {
				inkwell::values::BasicValue::get_first_use(&global.as_pointer_value()).is_none()
			})
			.collect();
		if unused.is_empty() {
			break;
		}
		for global in unused {
			// SAFETY: nothing uses it
			unsafe { global.delete() };
		}
	}
	Ok(module.write_bitcode_to_memory().as_slice().to_vec())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn runtime_declarations_drop_cross_block_values_before_freeing_blocks() {
		let source = r#"
@callback = constant ptr @forward
define i64 @loop(i64 %length) {
entry:
  %buffer = alloca i64
  br label %body
body:
  %index = phi i64 [0, %entry], [%next, %body]
  store i64 %index, ptr %buffer
  %value = load i64, ptr %buffer
  %next = add i64 %value, 1
  %more = icmp ult i64 %next, %length
  br i1 %more, label %body, label %exit
exit:
  ret i64 %next
}
define i64 @forward(i64 %length) {
  %result = call i64 @loop(i64 %length)
  ret i64 %result
}
"#;
		// The old per-block deletion writes through freed cross-block Use
		// links under Valgrind. Repetition also exercises context teardown.
		for _ in 0..8 {
			let bits = declarations_of(source.as_bytes()).expect("runtime declarations");
			let context = Context::create();
			let buffer = MemoryBuffer::create_from_memory_range_copy(&bits, "declarations");
			let module =
				Module::parse_bitcode_from_buffer(&buffer, &context).expect("valid bitcode");
			module.verify().expect("valid declarations");
			assert_eq!(module.get_functions().count(), 2);
			assert!(
				module
					.get_functions()
					.all(|function| function.count_basic_blocks() == 0)
			);
		}
	}

	#[test]
	fn every_runtime_can_be_reduced_to_verified_declarations() {
		for bytes in [TIER1_64, TIER1_AARCH64, TIER1_WASM32] {
			let bits = declarations_of(bytes).expect("runtime declarations");
			let context = Context::create();
			let buffer = MemoryBuffer::create_from_memory_range_copy(&bits, "runtime declarations");
			let module =
				Module::parse_bitcode_from_buffer(&buffer, &context).expect("valid bitcode");
			module.verify().expect("valid runtime declarations");
			assert!(
				module
					.get_functions()
					.all(|function| function.count_basic_blocks() == 0)
			);
		}
	}
}
