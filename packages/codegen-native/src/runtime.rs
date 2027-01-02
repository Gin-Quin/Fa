//! The functions of `fa-native-runtime` that generated code calls. Their signatures repeat those
//! of the Rust source: the two change together.

use std::fmt::{self, Display, Formatter};

use crate::llvm::{BOOLEAN, Machine, list};
use crate::module::SHARED;

pub struct Function {
	pub name: &'static str,
	pub result: Option<Machine>,
	parameters: &'static [Machine],
	/// Whether the function ends the program.
	stops: bool,
	shortcut: Option<Shortcut>,
}

/// What spares most calls of a function that programs call all the time. It stands before the call,
/// in a small function that LLVM copies to its own calls.
struct Shortcut {
	/// Instructions that tell in `%skips` whether the program can go on without the runtime.
	test: &'static str,
	/// The instructions that it needs then, up to `ret`.
	end: &'static str,
}

/// An address without a block.
const EMPTY: &str = "%skips = icmp eq ptr %0, null";
/// The block of an array without items.
const NO_ITEM: &str = "%skips = icmp eq i64 %0, 0";
/// A big integer without a block.
const SMALL: &str = "\
	%word = ptrtoint ptr %0 to i64
	%odd = trunc i64 %word to i1
	%empty = icmp eq ptr %0, null
	%skips = or i1 %odd, %empty";
/// A table that never had an entry.
const UNUSED: &str = "\
	%place = getelementptr i8, ptr %0, i64 24
	%index = load ptr, ptr %place
	%skips = icmp eq ptr %index, null";
/// A new item at the end of an array whose block has room for it.
const ROOM: &str = "\
	%place = getelementptr i8, ptr %0, i64 8
	%length = load i64, ptr %place
	%limit = getelementptr i8, ptr %0, i64 16
	%capacity = load i64, ptr %limit
	%fits = icmp ult i64 %length, %capacity
	%ends = icmp eq i64 %1, %length
	%skips = and i1 %fits, %ends";
const TAKE_ROOM: &str = "\
	%longer = add i64 %length, 1
	store i64 %longer, ptr %place
	%items = load ptr, ptr %0
	%offset = mul i64 %length, %2
	%room = getelementptr i8, ptr %items, i64 %offset
	ret ptr %room";
/// The same with a number of items.
const ROOMS: &str = "\
	%place = getelementptr i8, ptr %0, i64 8
	%length = load i64, ptr %place
	%limit = getelementptr i8, ptr %0, i64 16
	%capacity = load i64, ptr %limit
	%free = sub i64 %capacity, %length
	%skips = icmp ule i64 %1, %free";

pub const WORD: Machine = Machine::Integer(64);
const POINTER: Machine = Machine::Pointer;
const FLOAT: Machine = Machine::Double;
/// `fa_operations::integers::Operator`.
pub const OPERATOR: Machine = Machine::Integer(32);

const fn function(
	name: &'static str,
	result: Option<Machine>,
	parameters: &'static [Machine],
) -> Function {
	Function {
		name,
		result,
		parameters,
		stops: false,
		shortcut: None,
	}
}

const fn stop(name: &'static str, parameters: &'static [Machine]) -> Function {
	Function {
		stops: true,
		..function(name, None, parameters)
	}
}

impl Function {
	const fn unless(self, test: &'static str, end: &'static str) -> Self {
		let shortcut = Some(Shortcut { test, end });
		Self { shortcut, ..self }
	}
}

pub const ARGUMENTS: Function = function("fa_arguments", None, &[POINTER]);
pub const TEST_INDEX: Function = function("fa_test_index", Some(WORD), &[]);

pub const ALLOCATE: Function = function("fa_allocate", Some(POINTER), &[WORD]);
pub const RELEASE: Function = function("fa_release", None, &[POINTER]).unless(EMPTY, "ret void");

pub const RECURSIVE_TRANSFER: Function =
	function("fa_recursive_transfer", None, &[POINTER, POINTER, POINTER]);
pub const RECURSIVE_RELEASE: Function =
	function("fa_recursive_release", None, &[POINTER, POINTER]).unless(EMPTY, "ret void");
pub const RECURSIVE_HASH: Function = function("fa_recursive_hash", Some(WORD), &[POINTER, POINTER]);
pub const RECURSIVE_PRINT: Function = function("fa_recursive_print", None, &[POINTER, POINTER]);
pub const RECURSIVE_EQUAL: Function = function(
	"fa_recursive_equal",
	Some(BOOLEAN),
	&[POINTER, POINTER, POINTER],
);

pub const ALLOCATE_ITEMS: Function =
	function("fa_allocate_items", Some(POINTER), &[WORD, WORD]).unless(NO_ITEM, "ret ptr null");
pub const ARRAY_OPEN: Function =
	function("fa_array_open", Some(POINTER), &[POINTER, WORD, WORD, WORD]).unless(ROOM, TAKE_ROOM);
pub const ARRAY_RESERVE: Function =
	function("fa_array_reserve", None, &[POINTER, WORD, WORD, WORD]).unless(ROOMS, "ret void");
pub const ARRAY_CLOSE: Function = function("fa_array_close", None, &[POINTER, WORD, WORD]);
pub const ARRAY_SWAP: Function = function("fa_array_swap", None, &[POINTER, WORD, WORD, WORD]);
pub const ARRAY_REVERSE: Function = function("fa_array_reverse", None, &[POINTER, WORD]);
pub const HOLD_CONTENTS: Function = function("fa_hold_contents", None, &[POINTER]);
pub const LEAVE_CONTENTS: Function = function("fa_leave_contents", None, &[POINTER]);
pub const RUN_ROUNDS: Function = function("fa_run_rounds", Some(POINTER), &[POINTER]);

pub const ARRAY_SORT: Function = function("fa_array_sort", None, &[POINTER, WORD, POINTER]);

pub const OPEN_DESTRUCTOR: Function = function("fa_open_destructor", Some(WORD), &[POINTER]);
pub const CLOSE_DESTRUCTOR: Function = function("fa_close_destructor", None, &[WORD]);
pub const DEFER_CHILD: Function = function("fa_defer_child", None, &[POINTER, POINTER]);
pub const ADD_HOLE: Function = function("fa_add_hole", None, &[POINTER, POINTER]);
pub const REMOVE_HOLES: Function = function("fa_remove_holes", None, &[WORD]);
pub const IS_HOLE: Function = function("fa_is_hole", Some(BOOLEAN), &[POINTER, POINTER]);

pub const HASH_PAIR: Function = function("fa_hash_pair", Some(WORD), &[WORD, WORD]);
pub const HASH_KEY: Function = function("fa_hash_key", Some(WORD), &[POINTER, POINTER]);
pub const HASH_TEXT: Function = function("fa_hash_text", Some(WORD), &[POINTER]);
pub const HASH_BIG: Function = function("fa_hash_big", Some(WORD), &[POINTER]);
pub const TABLE_FIND: Function = function(
	"fa_table_find",
	Some(WORD),
	&[POINTER, POINTER, WORD, POINTER],
);
pub const TABLE_PUSH: Function = function("fa_table_push", Some(POINTER), &[POINTER, WORD, WORD]);
pub const TABLE_REMOVE: Function = function("fa_table_remove", None, &[POINTER, WORD]);
pub const TABLE_COPY: Function = function("fa_table_copy", None, &[POINTER, POINTER, WORD]);
pub const TABLE_RELEASE: Function =
	function("fa_table_release", None, &[POINTER]).unless(UNUSED, "ret void");

pub const GROWING_EXTEND: Function = function("fa_growing_extend", None, &[POINTER, WORD, WORD]);
pub const GROWING_RELEASE: Function = function("fa_growing_release", None, &[POINTER]);
pub const POOL_OPEN: Function = function("fa_pool_open", Some(WORD), &[POINTER, WORD]);
pub const COLUMNAR_EXTEND: Function =
	function("fa_columnar_extend", None, &[POINTER, WORD, WORD, WORD]);
pub const COLUMNAR_OPEN: Function =
	function("fa_columnar_open", Some(WORD), &[POINTER, WORD, WORD]);
pub const COLUMNAR_RELEASE: Function = function("fa_columnar_release", None, &[POINTER, WORD]);
pub const POOL_CLOSE: Function = function("fa_pool_close", None, &[POINTER, WORD]);
pub const POOL_SIZE: Function = function("fa_pool_size", Some(WORD), &[POINTER]);
pub const POOL_IS_LIVE: Function = function("fa_pool_is_live", Some(BOOLEAN), &[POINTER, WORD]);
pub const POOL_DEPARTURES: Function = function("fa_pool_departures", Some(WORD), &[POINTER, WORD]);
pub const POOL_SLOT_OF: Function =
	function("fa_pool_slot_of", Some(WORD), &[POINTER, POINTER, WORD]);
pub const POOL_COPY_HOLES: Function = function("fa_pool_copy_holes", None, &[POINTER, POINTER]);
pub const POOL_RELEASE: Function = function("fa_pool_release", None, &[POINTER]);
pub const POOL_EQUAL: Function = function(
	"fa_pool_equal",
	Some(BOOLEAN),
	&[POINTER, WORD, POINTER, WORD, POINTER],
);

pub const ENCODE_UTF8: Function = function("fa_encode_utf8", None, &[POINTER, POINTER]);
pub const DECODE_UTF8: Function = function("fa_decode_utf8", Some(POINTER), &[POINTER, POINTER]);
pub const DECODE_UTF8_LOSSY: Function = function("fa_decode_utf8_lossy", Some(POINTER), &[POINTER]);

pub const ENVIRONMENT_CREATE: Function =
	function("fa_environment_create", Some(POINTER), &[WORD, POINTER]);
pub const ENVIRONMENT_COPY: Function =
	function("fa_environment_copy", Some(POINTER), &[POINTER]).unless(EMPTY, "ret ptr %0");
pub const ENVIRONMENT_RELEASE: Function =
	function("fa_environment_release", None, &[POINTER]).unless(EMPTY, "ret void");

pub const OPEN_TASKS: Function = function("fa_open_tasks", None, &[]);
pub const RUN_TASKS: Function = function("fa_run_tasks", Some(POINTER), &[]);
pub const OPEN_BLOCKING_CALL: Function = function("fa_open_blocking_call", None, &[]);
pub const CLOSE_BLOCKING_CALL: Function = function("fa_close_blocking_call", None, &[]);

pub const TASK_START: Function =
	function("fa_task_start", Some(POINTER), &[POINTER, POINTER, BOOLEAN]);
pub const TASK_SEND: Function = function(
	"fa_task_send",
	Some(POINTER),
	&[POINTER, POINTER, BOOLEAN, POINTER, POINTER],
);
pub const WORKER_OPEN: Function = function("fa_worker_open", None, &[POINTER; 4]);
pub const WORKER_CLOSE: Function = function("fa_worker_close", None, &[POINTER]);
pub const WORKER_READ: Function = function("fa_worker_read", Some(POINTER), &[POINTER, WORD]);
pub const TASK_COPY: Function = function("fa_task_copy", Some(POINTER), &[POINTER]);
pub const TASK_RELEASE: Function = function("fa_task_release", None, &[POINTER]);
pub const TASK_CANCEL: Function = function("fa_task_cancel", None, &[POINTER]);
pub const TASK_BEGIN: Function = function("fa_task_begin", None, &[POINTER]);
pub const TASK_IS_CANCELLED: Function = function("fa_task_is_cancelled", Some(BOOLEAN), &[POINTER]);
pub const TASK_IS_CLOSING: Function = function("fa_task_is_closing", Some(BOOLEAN), &[]);
pub const TASK_RESULT: Function = function("fa_task_result", Some(POINTER), &[POINTER]);
pub const TASK_BLOCK: Function = function("fa_task_block", Some(POINTER), &[POINTER]);
pub const RUNNING_TASK_BLOCK: Function = function("fa_running_task_block", Some(POINTER), &[]);

pub const TASK_AWAIT: Function = function("fa_task_await", None, &[POINTER]);
pub const TASK_RETURN: Function = function("fa_task_return", None, &[POINTER]);
pub const TASK_STATUS: Function = function("fa_task_status", Some(POINTER), &[]);

/// The last argument of a function that can wait is the frame of its caller. The answer says
/// whether the caller has to suspend itself.
pub const TASK_WAIT: Function = function("fa_task_wait", Some(BOOLEAN), &[POINTER, POINTER]);
pub const TASK_FIRST: Function =
	function("fa_task_first", Some(WORD), &[POINTER, BOOLEAN, POINTER]);
pub const TASK_YIELD: Function = function("fa_task_yield", Some(BOOLEAN), &[POINTER]);
pub const TASK_TICKET: Function = function("fa_task_ticket", Some(WORD), &[]);
pub const TASK_PARK: Function = function("fa_task_park", Some(BOOLEAN), &[WORD, POINTER]);
pub const TASK_WAKE: Function = function("fa_task_wake", None, &[WORD]);
pub const TASK_TURN: Function = function("fa_task_turn", Some(BOOLEAN), &[POINTER]);
pub const TASK_SLEEP: Function = function("fa_task_sleep", Some(BOOLEAN), &[WORD, POINTER]);
pub const TASK_DRAIN: Function = function("fa_task_drain", Some(BOOLEAN), &[POINTER]);

/// The steps of a path stand side by side, with their number after their address.
pub const SOURCE_OPEN: Function = function("fa_source_open", None, &[POINTER]);
pub const SOURCE_PART: Function =
	function("fa_source_part", Some(POINTER), &[POINTER, POINTER, WORD]);
/// The addresses of the sources stand side by side, with their number after their address.
pub const SOURCE_AMONG: Function = function("fa_source_among", Some(POINTER), &[POINTER, WORD]);
pub const SOURCE_READ: Function = function("fa_source_read", None, &[POINTER, POINTER, WORD]);
pub const SOURCE_CHANGE: Function = function("fa_source_change", None, &[POINTER, POINTER, WORD]);
pub const SOURCE_RELEASE: Function = function("fa_source_release", None, &[POINTER]);

pub const OBSERVER_CREATE: Function = function("fa_observer_create", Some(POINTER), &[]);
pub const OBSERVER_COPY: Function = function("fa_observer_copy", Some(POINTER), &[POINTER]);
pub const OBSERVER_RELEASE: Function = function("fa_observer_release", None, &[POINTER]);
pub const OBSERVER_WATCH: Function =
	function("fa_observer_watch", None, &[POINTER, POINTER, POINTER]);
pub const OBSERVER_DERIVE: Function =
	function("fa_observer_derive", None, &[POINTER, POINTER, POINTER]);
pub const OBSERVER_REFRESH: Function = function("fa_observer_refresh", None, &[POINTER]);
pub const OBSERVER_END: Function = function("fa_observer_end", None, &[POINTER]);

pub const TEXT_COPY: Function = function("fa_text_copy", Some(POINTER), &[POINTER]);
pub const TEXT_RELEASE: Function = function("fa_text_release", None, &[POINTER]);
pub const TEXT_CONCATENATE: Function =
	function("fa_text_concatenate", Some(POINTER), &[POINTER, POINTER]);
pub const TEXT_APPEND: Function = function("fa_text_append", None, &[POINTER, POINTER]);
/// The bytes of a string and a zero, which the caller releases.
pub const TEXT_TO_C: Function = function("fa_text_to_c", Some(POINTER), &[POINTER]);
pub const TEXT_FROM_C: Function = function("fa_text_from_c", Some(POINTER), &[POINTER]);
pub const TEXT_EQUAL: Function = function("fa_text_equal", Some(BOOLEAN), &[POINTER, POINTER]);
pub const TEXT_ORDER: Function = function(
	"fa_text_order",
	Some(Machine::Integer(32)),
	&[POINTER, POINTER],
);

pub const TEXT_POSITION: Function =
	function("fa_text_position", Some(WORD), &[POINTER, POINTER, BOOLEAN]);
pub const TEXT_STARTS_WITH: Function =
	function("fa_text_starts_with", Some(BOOLEAN), &[POINTER, POINTER]);
pub const TEXT_ENDS_WITH: Function =
	function("fa_text_ends_with", Some(BOOLEAN), &[POINTER, POINTER]);
pub const TEXT_SLICE: Function = function("fa_text_slice", Some(POINTER), &[POINTER, WORD, WORD]);
pub const TEXT_CODE_UNIT_AT: Function = function(
	"fa_text_code_unit_at",
	Some(Machine::Integer(32)),
	&[POINTER, WORD],
);
pub const TEXT_CODE_POINT_AT: Function =
	function("fa_text_code_point_at", Some(POINTER), &[POINTER, WORD]);
pub const TEXT_IS_WELL_FORMED: Function =
	function("fa_text_is_well_formed", Some(BOOLEAN), &[POINTER]);
pub const TEXT_CHANGE_CASE: Function =
	function("fa_text_change_case", Some(POINTER), &[POINTER, BOOLEAN]);
pub const TEXT_TRIM: Function =
	function("fa_text_trim", Some(POINTER), &[POINTER, BOOLEAN, BOOLEAN]);
pub const TEXT_REPLACE: Function = function(
	"fa_text_replace",
	Some(POINTER),
	&[POINTER, POINTER, POINTER, BOOLEAN],
);
pub const TEXT_REPEAT: Function = function("fa_text_repeat", Some(POINTER), &[POINTER, WORD]);
pub const TEXT_PAD: Function = function(
	"fa_text_pad",
	Some(POINTER),
	&[POINTER, WORD, POINTER, BOOLEAN],
);

pub const TEXT_CODE_POINTS: Function = function("fa_text_code_points", None, &[POINTER, POINTER]);
pub const TEXT_CHARACTERS: Function = function("fa_text_characters", None, &[POINTER, POINTER]);
pub const TEXT_SPLIT: Function = function("fa_text_split", None, &[POINTER, POINTER, POINTER]);
pub const TEXT_JOIN: Function = function("fa_text_join", Some(POINTER), &[POINTER, POINTER]);

pub const BIG_COPY: Function =
	function("fa_big_copy", Some(POINTER), &[POINTER]).unless(SMALL, "ret ptr %0");
pub const BIG_RELEASE: Function =
	function("fa_big_release", None, &[POINTER]).unless(SMALL, "ret void");
pub const BIG_COMPUTE: Function = function(
	"fa_big_compute",
	Some(POINTER),
	&[OPERATOR, POINTER, POINTER],
);
pub const BIG_ORDER: Function = function(
	"fa_big_order",
	Some(Machine::Integer(32)),
	&[POINTER, POINTER],
);
pub const BIG_FROM_INTEGER: Function = function("fa_big_from_integer", Some(POINTER), &[POINTER]);
pub const BIG_TO_INTEGER: Function = function("fa_big_to_integer", None, &[POINTER, POINTER]);
pub const BIG_TO_FLOAT: Function = function("fa_big_to_float", Some(FLOAT), &[POINTER]);
pub const PARSE_INTEGER: Function = function("fa_parse_integer", Some(POINTER), &[POINTER]);
pub const PRINT_BIG: Function = function("fa_print_big", None, &[POINTER]);

pub const PRINT_LITERAL: Function = function("fa_print_literal", None, &[POINTER, WORD]);
pub const PRINT_TEXT: Function = function("fa_print_text", None, &[POINTER]);
pub const PRINT_QUOTED_TEXT: Function = function("fa_print_quoted_text", None, &[POINTER]);
pub const PRINT_INTEGER: Function = function("fa_print_integer", None, &[WORD]);
pub const PRINT_WIDE_INTEGER: Function = function("fa_print_wide_integer", None, &[POINTER]);
pub const PRINT_FIELDS: Function = function("fa_print_fields", None, &[POINTER, POINTER, WORD]);
pub const PRINT_FLOAT: Function = function("fa_print_float", None, &[FLOAT]);
pub const PRINT_SINGLE: Function = function("fa_print_single", None, &[FLOAT]);
pub const PRINT_PERCENTAGE: Function = function("fa_print_percentage", None, &[FLOAT]);
pub const PRINTED_TEXT: Function = function("fa_printed_text", Some(POINTER), &[]);
pub const FLUSH: Function = function("fa_flush", None, &[]);
pub const WRITE_LINE: Function = function("fa_write_line", None, &[BOOLEAN]);

pub const POWER: Function = function("fa_power", None, &[POINTER; 3]);
pub const POWER_MODULO: Function = function("fa_power_modulo", None, &[POINTER; 4]);

pub const FLOAT_FLOOR_DIVIDE: Function =
	function("fa_float_floor_divide", Some(FLOAT), &[FLOAT, FLOAT]);
pub const FLOAT_FLOOR_REMAINDER: Function =
	function("fa_float_floor_remainder", Some(FLOAT), &[FLOAT, FLOAT]);
pub const FLOAT_POWER: Function = function("fa_float_power", Some(FLOAT), &[FLOAT, FLOAT]);
pub const PARSE_FLOAT: Function = function("fa_parse_float", Some(BOOLEAN), &[POINTER, POINTER]);

pub const STOP: Function = stop("fa_stop", &[POINTER, POINTER]);
pub const ASSERTION_FAILED: Function = stop("fa_assertion_failed", &[POINTER, BOOLEAN]);
pub const STOP_OVERFLOW: Function = stop(
	"fa_stop_overflow",
	&[OPERATOR, POINTER, POINTER, POINTER, POINTER],
);

/// The C interface extends a Boolean to a whole register, on both sides of a call.
pub fn extension(machine: Machine) -> &'static str {
	if machine == BOOLEAN { "zeroext " } else { "" }
}

impl Function {
	/// The symbol of the function for the code that calls it.
	pub fn symbol(&self) -> String {
		match self.shortcut {
			Some(_) => format!("@\"short {}\"", self.name),
			None => format!("@{}", self.name),
		}
	}

	/// The type that a call gives.
	pub fn result_text(&self) -> String {
		let result = self.result;
		result.map_or("void".into(), |machine| {
			format!("{}{machine}", extension(machine))
		})
	}

	/// The function that stands before the calls.
	fn define_short(&self, shortcut: &Shortcut) -> String {
		let parameters = self.parameters.iter().enumerate();
		let parameters = parameters.map(|(index, machine)| format!("{machine} %{index}"));
		let (result, parameters) = (self.result_text(), list(parameters));
		let (call, end) = match self.result {
			Some(machine) => ("%result = call", format!("ret {machine} %result")),
			None => ("call", "ret void".into()),
		};
		format!(
			"define {SHARED} {result} {}({parameters}) alwaysinline nounwind {{
	{}
	br i1 %skips, label %end, label %call
end:
	{}
call:
	{call} {result} @{}({parameters})
	{end}
}}",
			self.symbol(),
			shortcut.test,
			shortcut.end,
			self.name,
		)
	}
}

/// The declaration, and what stands before the calls.
impl Display for Function {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		let parameters = self.parameters.iter().map(|&machine| {
			let extension = extension(machine).trim_end();
			let separator = if extension.is_empty() { "" } else { " " };
			format!("{machine}{separator}{extension}")
		});
		let (result, parameters) = (self.result_text(), list(parameters));
		write!(
			output,
			"declare {result} @{}({parameters}) nounwind",
			self.name
		)?;
		if self.stops {
			output.write_str(" noreturn cold")?;
		}
		if let Some(shortcut) = &self.shortcut {
			write!(output, "\n{}", self.define_short(shortcut))?;
		}
		Ok(())
	}
}
