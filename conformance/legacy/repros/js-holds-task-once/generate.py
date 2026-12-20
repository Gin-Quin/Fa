"""Generates the programs measuring the JavaScript generator's cost per task
local and task parameter (js-holds-task-once).

python3 generate.py <parameters|locals> <count> [plain|catch] > program.fa

parameters: <count> functions with a `Task` parameter, each called with a
started task; locals: <count> task locals in one function, each awaited.
`plain` writes the same program without tasks (the reference time); `catch`
adds `catch _ => "cancelled"` to each `await` of the locals (the analyzer's
cost, design/todo.md)."""
import sys

kind, count = sys.argv[1], int(sys.argv[2])
plain = sys.argv[3:] == ["plain"]
catch = ' catch _ => "cancelled"' if sys.argv[3:] == ["catch"] else ""
task = "String" if plain else "Task<String>"
make = 'work("{0}")' if plain else 'start work("{0}")'
lines = [
	("function" if plain else "async function") + ' work = (label: String): String => label',
	"",
]
if kind == "parameters":
	for index in range(count):
		lines.append(f"function f{index} = (_value: {task}): Integer => {index}")
	lines += ["", "async function main = () => {"]
	for index in range(count):
		lines.append(f"\tconsole.log(f{index}({make.format(index)}))")
else:
	lines += ["async function main = () => {"]
	for index in range(count):
		lines.append(f"\tlet value{index} = {make.format(index)}")
	for index in range(count):
		read = f"value{index}" if plain else f"await value{index}{catch}"
		lines.append(f"\tconsole.log({read})")
lines += ["}", "", "await main()"]
print("\n".join(lines))
