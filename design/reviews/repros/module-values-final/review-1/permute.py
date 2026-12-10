#!/usr/bin/env python3
"""Order independence: every scenario is checked with its functions and its
top-level calls in every order (a sample when there are many); the verdict
(the diagnostics, by code and source line text) must not depend on the order.

permute.py <fa binary> <output folder> [scenario...]
"""
import itertools, random, subprocess, sys, pathlib, re
from concurrent.futures import ThreadPoolExecutor

HEADER = """type Lists = { text: Array<Integer>, other: Array<Integer> }
type Plain = (lists: Lists) => Void
type Clearing = (lists: Lists) => Void mutates lists
mutable shared = Lists { text = [1], other = [2] }
mutable second = Lists { text = [1], other = [2] }
mutable cache: Array<Integer> = [1]
"""
LOG = "(lists) => { console.log(lists.other.length) }"
CLEAR = "(lists) => { lists.other.clear() }"

def fn(text):
	return text.strip("\n")

SCENARIOS = {
	# the value is named after the recursive call
	"direct": ([fn(f"""
function passes = (action: Plain, depth: Integer): Void => {{
	if depth > 0 {{
		passes({CLEAR}, depth - 1)
	}}
	action(shared)
}}"""), fn(f"""
function holder = () throws IndexError => {{
	use first = try shared.other[0]
	passes({LOG}, 1)
	console.log(first)
}}""")], [f"passes({LOG}, 0)", 'holder() catch _error => console.log("error")']),
	"mutual": ([fn("""
function passes = (action: Plain, depth: Integer): Void => {
	if depth > 0 {
		middle(depth)
	}
	action(shared)
}"""), fn(f"""
function middle = (depth: Integer): Void => {{
	passes({CLEAR}, depth - 1)
}}"""), fn(f"""
function holder = () throws IndexError => {{
	use first = try shared.other[0]
	passes({LOG}, 1)
	console.log(first)
}}""")], [f"passes({LOG}, 0)", "middle(1)", 'holder() catch _error => console.log("error")']),
	"lower-ancestor": ([fn("""
function lowest = (action: Plain, depth: Integer): Void => {
	action(second)
	if depth > 0 {
		middle(action, depth)
	}
}"""), fn(f"""
function middle = (action: Plain, depth: Integer): Void => {{
	lowest(action, depth - 1)
	if depth > 1 {{
		finished({CLEAR}, depth - 1)
	}}
}}"""), fn("""
function finished = (action: Plain, depth: Integer): Void => {
	if depth > 0 {
		middle(action, depth)
	}
}"""), fn(f"""
function holder = () throws IndexError => {{
	use first = try second.other[0]
	finished({LOG}, 3)
	console.log(first)
}}""")], [f"lowest({LOG}, 0)", f"finished({LOG}, 1)", 'holder() catch _error => console.log("error")']),
	# the value is used by a function outside the group, which the group calls
	"helper-below": ([fn("""
function helper = (action: Plain): Void => {
	action(shared)
}"""), fn("""
function first = (action: Plain, depth: Integer): Void => {
	if depth > 0 {
		other(action, depth - 1)
	}
	helper(action)
}"""), fn(f"""
function other = (action: Plain, depth: Integer): Void => {{
	first({CLEAR}, depth)
	action(Lists {{ text = [1], other = [1] }})
}}""")], [f"first({LOG}, 1)", f"other({LOG}, 0)", f"helper({LOG})"]),
	# two groups, the lower one uses the value; the lambda is given from the upper one
	"two-groups": ([fn("""
function lowA = (action: Plain, depth: Integer): Void => {
	if depth > 0 {
		lowB(action, depth - 1)
	}
}"""), fn("""
function lowB = (action: Plain, depth: Integer): Void => {
	lowA(action, depth)
	action(shared)
}"""), fn(f"""
function highA = (depth: Integer): Void mutates shared => {{
	if depth > 0 {{
		highB(depth - 1)
	}}
	lowA({CLEAR}, 1)
}}"""), fn("""
function highB = (depth: Integer): Void mutates shared => {
	highA(depth)
}""")], ["highA(1)", f"lowB({LOG}, 0)", "highB(0)"]),
	# the group holds a reference across its own recursive call
	"holds-inside": ([fn(f"""
function passes = (action: Plain, depth: Integer): Void throws IndexError => {{
	use kept = try shared.other[0]
	if depth > 0 {{
		try middle(depth)
	}}
	console.log(kept)
	action(shared)
}}"""), fn(f"""
function middle = (depth: Integer): Void throws IndexError => {{
	try passes({CLEAR}, depth - 1)
}}""")], [f'passes({LOG}, 1) catch _error => console.log("error")', 'middle(1) catch _error => console.log("error")']),
	# declared effects: accepted in the group, exact outside
	"declared": ([fn("""
function passes = (action: Clearing, depth: Integer): Void mutates shared => {
	if depth > 0 {
		middle(depth)
	}
	action(shared)
}"""), fn(f"""
function middle = (depth: Integer): Void mutates shared => {{
	passes({CLEAR}, depth - 1)
}}"""), fn(f"""
function holder = () throws IndexError mutates shared => {{
	use first = try shared.other[0]
	passes({LOG}, 1)
	console.log(first)
}}""")], [f"passes({LOG}, 0)", "middle(1)", 'holder() catch _error => console.log("error")']),
	# a changed argument the group reads
	"read": ([fn("""
function reads = (items: Array<Integer>, count: Integer): Void mutates items => {
	if count > 0 {
		again(count)
	}
	items.push(cache.length)
}"""), fn("""
function again = (count: Integer): Void mutates cache => {
	reads(cache, count - 1)
}"""), fn("""
function outside = (): Void mutates cache => {
	reads(cache, 0)
}""")], ["mutable local: Array<Integer> = []\nreads(local, 1)", "again(1)", "outside()"]),
	# methods
	"methods": ([fn("""
type Tool = {
	count: Integer

	function passes = (self, action: Plain, depth: Integer): Void => {
		if depth > 0 {
			middle(self, depth)
		}
		action(shared)
	}
}"""), fn(f"""
function middle = (tool: Tool, depth: Integer): Void => {{
	tool.passes({CLEAR}, depth - 1)
}}"""), fn(f"""
function holder = (tool: Tool) throws IndexError => {{
	use first = try shared.other[0]
	tool.passes({LOG}, 1)
	console.log(first)
}}""")], [f"Tool {{ count = 1 }}.passes({LOG}, 0)", "middle(Tool { count = 1 }, 1)", 'holder(Tool { count = 1 }) catch _error => console.log("error")']),
	# generic functions
	"generic": ([fn("""
function passes = <Item>(item: Item, action: Plain, depth: Integer): Void => {
	if depth > 0 {
		middle(item, depth)
	}
	action(shared)
}"""), fn(f"""
function middle = <Item>(item: Item, depth: Integer): Void => {{
	passes(item, {CLEAR}, depth - 1)
}}"""), fn(f"""
function holder = () throws IndexError => {{
	use first = try shared.other[0]
	passes("text", {LOG}, 1)
	console.log(first)
}}""")], [f"passes(1, {LOG}, 0)", 'middle("a", 1)', 'holder() catch _error => console.log("error")']),
	# a function of the group named, not called
	"named-only": ([fn("""
function passes = (action: Plain): Void => {
	let _again = holder
	action(shared)
}"""), fn(f"""
function holder = (): Void throws IndexError mutates shared => {{
	use first = try shared.other[0]
	passes({CLEAR})
	console.log(first)
}}""")], [f"passes({LOG})", 'holder() catch _error => console.log("error")']),
}

LOCAL = {
	# local functions of one function, in every order
	"local": ("function main = (): Void throws IndexError => {\n", [fn(f"""
	function passes = (action: Plain, depth: Integer): Void => {{
		if depth > 0 {{
			middle(depth)
		}}
		action(shared)
	}}"""), fn(f"""
	function middle = (depth: Integer): Void => {{
		passes({CLEAR}, depth - 1)
	}}"""), fn(f"""
	function holder = () throws IndexError => {{
		use first = try shared.other[0]
		passes({LOG}, 1)
		console.log(first)
	}}""")], [f"\tpasses({LOG}, 0)", "\tmiddle(1)", "\ttry holder()"], '}\nmain() catch _error => console.log("error")\n'),
}

def verdict(binary, path):
	out = subprocess.run(["taskset", "-c", "0-6", binary, "check", str(path)], capture_output=True, text=True)
	lines = path.read_text().splitlines()
	found = []
	for line in (out.stdout + out.stderr).splitlines():
		match = re.match(r".*\.fa:(\d+):\d+: (\w+)\[([\w-]+)\]: (.*)", line)
		if match and match.group(2) == "error":
			found.append((match.group(3), lines[int(match.group(1)) - 1].strip(), match.group(4)))
	if "panicked" in out.stderr:
		found.append(("PANIC", out.stderr.strip().splitlines()[0], ""))
	return tuple(sorted(found))

def main():
	binary, output = sys.argv[1], pathlib.Path(sys.argv[2])
	wanted = sys.argv[3:]
	random.seed(1)
	failed = False
	for name in list(SCENARIOS) + list(LOCAL):
		if wanted and name not in wanted:
			continue
		if name in SCENARIOS:
			functions, calls = SCENARIOS[name]
			before, after = "", ""
		else:
			before, functions, calls, after = LOCAL[name]
		orders = list(itertools.product(itertools.permutations(functions), itertools.permutations(calls)))
		# the calls before the functions too
		orders = [(f, c, first) for (f, c) in orders for first in (False, True)]
		if len(orders) > 150:
			orders = random.sample(orders, 150)
		paths = []
		for index, (ordered, called, calls_first) in enumerate(orders):
			path = output / f"{name}-{index}.fa"
			parts = ["\n".join(called), "\n".join(ordered)] if calls_first and name in SCENARIOS else ["\n".join(ordered), "\n".join(called)]
			path.write_text(HEADER + before + "\n".join(parts) + "\n" + after)
			paths.append(path)
		with ThreadPoolExecutor(6) as pool:
			verdicts = list(pool.map(lambda path: verdict(binary, path), paths))
		groups = {}
		for path, found in zip(paths, verdicts):
			groups.setdefault(found, []).append(path.name)
		print(f"== {name}: {len(paths)} orders, {len(groups)} verdict(s)")
		for found, names in groups.items():
			print(f"  {len(names)} orders (ex: {names[0]}): " + ("accepted" if not found else ""))
			for code, line, message in found:
				print(f"    {code} at `{line}`: {message[:150]}")
		failed |= len(groups) > 1
	sys.exit(1 if failed else 0)

main()
