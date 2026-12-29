//! A library of C, compiled here, that a package binds and another package uses.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use super::{command, fa, finish, folder, outcome};

const LIBRARY: &str = r#"#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int8_t kind; double width; float height; bool open; uint16_t code; } Shape;
typedef struct { int value; } Counter;

double geometry_area(const Shape *shape) { return shape->width * shape->height * (shape->open ? -1 : 1); }

void geometry_grow(Shape *shape, int32_t by) {
	shape->width += by;
	shape->code += 1;
	shape->open = !shape->open;
}

int64_t geometry_sum(const int64_t *values, size_t count) {
	int64_t sum = 0;
	for (size_t index = 0; index < count; index++) sum += values[index];
	return sum;
}

Counter *counter_open(const char *name) {
	if (!*name) return NULL;
	Counter *counter = malloc(sizeof *counter);
	counter->value = strlen(name);
	return counter;
}

int8_t counter_step(Counter *counter, int8_t by) {
	counter->value += by;
	return (int8_t)-counter->value;
}

void counter_close(Counter *counter) { free(counter); }

void geometry_each(int count, void (*code)(int index, bool last, void *data), void *data) {
	for (int index = 0; index < count; index++) code(index, index + 1 == count, data);
}

bool geometry_is_odd(uint8_t value) { return value & 1; }
float geometry_half(float value) { return value / 2; }
uint32_t geometry_top(void) { return 4000000000u; }
uint64_t geometry_huge(void) { return 18000000000000000000ull; }
"#;

const GEOMETRY: &str = r#"use c = std.c

export namespace = {
	type Shape = CStruct {
		kind: Int8
		width: Float
		height: Float32
		isOpen: Boolean
		code: UInt16
	}
	type Counter = CStruct { }

	function area: (shape: Pointer<Shape>) => c.Double = @extern("geometry_area")
	function grow: (shape: Pointer<Shape>, by: c.Int) => Void mutates shape = @extern("geometry_grow")
	function sum: (values: Pointer<Int64>, count: c.SizeT) => Int64 = @extern("geometry_sum")
	function openCounter: (name: CString) => Pointer<Counter>? = @extern("counter_open")
	function step: (counter: Pointer<Counter>, by: Int8) => Int8 = @extern("counter_step")
	function closeCounter: (counter: Pointer<Counter>) => Void = @extern("counter_close")
	function isOdd: (value: UInt8) => Boolean = @extern("geometry_is_odd")
	function each: (count: c.Int, code: (index: c.Int, isLast: Boolean, data: Pointer<Void>?) => Void, data: Pointer<Void>?) => Void mutates data = @extern("geometry_each")
	function half: (value: Float32) => Float32 = @extern("geometry_half")
	function top: () => UInt32 = @extern("geometry_top")
	function huge: () => UInt64 = @extern("geometry_huge")
}
"#;

const COUNTER: &str = r#"use geometry = folder.geometry
use c = std.c

type Total = CStruct { sum: c.Int, last: c.Int }

function add = (index: c.Int, isLast: Boolean, data: Pointer<Total>?): Void => {
	if data is none {
		return
	}
	let { sum, last } = data.read()
	data.write({ sum = sum.wrappingAdd(index), last = if isLast { index } else { last } })
}

export type = {
	#handle: Pointer<geometry.Counter>

	function open = (name: String): Self? => {
		let handle = geometry.openCounter(name)
		if handle is none {
			return none
		}
		return Self { #handle = handle }
	}

	function step = (self, by: Int8): Int8 => geometry.step(self.#handle, by)

	function total = (count: Int32): Int32 => {
		mutable total = Total { sum = 0, last = -1 }
		geometry.each(count, add, total)
		console.log(total)
		return total.sum
	}

	function destroy = (self) => {
		geometry.closeCounter(self.#handle)
		console.log("closed")
	}
}
"#;

const SHAPES: &str = r#"use geometry = folder.geometry

export function = () => {
	mutable shape: geometry.Shape = { kind = -3, width = 4.5, height = 2.0, isOpen = false, code = 65534 }
	console.log(geometry.area(shape))
	geometry.grow(shape, 3)
	console.log(shape)
	console.log(geometry.area(shape), geometry.sum([1, 2, 9000000000], 3), geometry.sum([], 0))
	console.log(geometry.isOdd(3), geometry.isOdd(254), geometry.half(0.3), geometry.top(), geometry.huge())
}
"#;

const MAIN: &str = r#"use Counter = deps.farm.Counter
use shapes = deps.farm.shapes

export function = () => {
	shapes()
	let counter = Counter.open("goat")
	if counter is not none {
		console.log(counter.step(3), counter.step(100), counter.step(100))
	}
	console.log(Counter.open("") is none)
	console.log(Counter.total(5))
}
"#;

const PRINTS: &str = "\
9
{ kind = -3, width = 7.5, height = 2, isOpen = true, code = 65535 }
-15 9000000003 0
true false 0.15 4000000000 18000000000000000000
-7 -107 49
true
{ sum = 10, last = 4 }
10
closed
";

/// The application of the workspace names no library: they come with its dependency.
fn farm(name: &str) -> PathBuf {
	let root = folder(
		name,
		&[
			(
				"workspace.fa",
				"export = { targets = [\"native\", \"bun\"] }\n",
			),
			(
				"packages/farm/package.fa",
				"export = { name = \"farm\", build = { link = [\"geometry\", \"m\"], libraryPaths = [\"native\"] } }\n",
			),
			("packages/farm/native/geometry.c", LIBRARY),
			("packages/farm/library/geometry.foreign.fa", GEOMETRY),
			("packages/farm/library/Counter.foreign.fa", COUNTER),
			("packages/farm/library/shapes.foreign.fa", SHAPES),
			("packages/shop/package.fa", "export = { name = \"shop\" }\n"),
			(
				"packages/shop/dependencies.fa",
				"export = { farm = \"../farm\" }\n",
			),
			("packages/shop/application/main.fa", MAIN),
		],
	);
	let native = root.join("packages/farm/native");
	let status = Command::new("cc")
		.args(["-shared", "-fPIC", "geometry.c", "-o"])
		.arg(library())
		.current_dir(&native)
		.status()
		.unwrap();
	assert!(status.success());
	root
}

/// The name that the system gives to the library `geometry`.
fn library() -> String {
	format!(
		"{}geometry{}",
		std::env::consts::DLL_PREFIX,
		std::env::consts::DLL_SUFFIX
	)
}

#[test]
fn a_package_brings_the_library_of_c_that_it_binds() {
	let root = farm("library-of-c");
	assert_eq!(fa(&root, &["check"]), outcome(0, "", ""));
	for target in ["--target=native", "--target=bun"] {
		let run = fa(&root, &["run", target, "shop"]);
		assert_eq!(run, outcome(0, PRINTS, ""), "{target}");
	}
	// A built program finds the library from any folder.
	assert_eq!(
		fa(&root, &["build", "--target=native", "shop"]),
		outcome(0, "", "")
	);
	assert_eq!(
		fa(&root, &["build", "--target=bun", "shop"]),
		outcome(0, "", "")
	);
	let build = root.join("packages/shop/build");
	let mut native = Command::new(build.join("native/shop"));
	assert_eq!(finish(native.current_dir("/")), outcome(0, PRINTS, ""));
	let mut bun = Command::new(fa_driver::bun().unwrap());
	bun.arg(build.join("bun/main.js"));
	assert_eq!(finish(bun.current_dir("/")), outcome(0, PRINTS, ""));
}

#[test]
fn a_missing_library_of_c_is_named() {
	let root = farm("missing-library-of-c");
	fs::remove_file(root.join("packages/farm/native").join(library())).unwrap();
	for target in ["--target=native", "--target=bun"] {
		let run = fa(&root, &["run", target, "shop"]);
		assert_ne!(run.status, 0, "{run:?}");
		assert_eq!(run.output, "");
		assert!(
			run.errors.contains("geometry") && run.errors.contains("build.link"),
			"{run:?}"
		);
	}
}

#[test]
fn the_interpreter_and_a_page_refuse_a_call_of_c() {
	let source = "use c = std.c\nfunction absolute: (value: c.Int) => c.Int = @extern(\"abs\")\nconsole.log(absolute(-4))\n";
	let root = folder("call-of-c", &[("main.foreign.fa", source)]);
	assert_eq!(
		fa(&root, &["run", "main.foreign.fa"]),
		outcome(0, "4\n", "")
	);
	let interpreted = fa(&root, &["compiler", "interpret", "main.foreign.fa"]);
	assert_eq!(
		interpreted,
		outcome(
			1,
			"",
			"fa: the interpreter can't call C, nor reach the files, the network and the clock: use `fa run`\n"
		)
	);
	let page = finish(&mut command(
		&root,
		&["build", "--target=web", "main.foreign.fa"],
	));
	assert_eq!(page.status, 1, "{page:?}");
	assert!(page.errors.contains("FFI008"), "{page:?}");
}

#[test]
fn the_output_of_the_program_is_written_before_c_runs() {
	let source = "use c = std.c\nfunction exit: (code: c.Int) => Void = @extern(\"_exit\")\nconsole.log(\"saved\")\nexit(3)\n";
	let root = folder("exit-of-c", &[("main.foreign.fa", source)]);
	for target in ["--target=native", "--target=bun"] {
		let run = fa(&root, &["run", target, "main.foreign.fa"]);
		assert_eq!(run, outcome(3, "saved\n", ""), "{target}");
	}
}
