#!/usr/bin/env python3
"""Large inputs for the cost of the per-function fact `module_values_used`.
usage: generate-large.py <shape> <count> > file.fa
shapes:
  chain      function i calls function i-1 with an argument it changes (one query of the fact per call, each reaching i functions)
  lambdas    function i calls function i-1 with a mutating lambda
  lambdas-unrelated  the same, the module value of a type the lambda's parameter can't designate (no diagnostic)
  parser     <count> mutually recursive functions of ten calls each, passing a state they change
  values     <count> module-level values, function i reads value i and calls function i-1
  values-recursive  the same in one recursive group
  recursive  one recursive function with <count> calls to itself (never `Done` while its body is checked)
  flat       <count> functions calling one leaf (the base line)
"""
import sys

shape, count = sys.argv[1], int(sys.argv[2])
out = [
	"type Lists = { text: Array<Integer>, other: Array<Integer> }",
	"type Plain = (lists: Lists) => Void",
	"mutable shared = Lists { text = [1], other = [2] }",
]
if shape == "chain":
	out.append("function f0 = (lists: Lists): Void mutates lists => { lists.other.push(shared.text.length) }")
	for i in range(1, count):
		out.append(f"function f{i} = (lists: Lists): Void mutates lists => {{ f{i - 1}(lists) }}")
	out.append("mutable mine = Lists { text = [1], other = [2] }")
	out.append(f"f{count - 1}(mine)")
elif shape == "lambdas":
	out.append("function f0 = (action: Plain): Void => { action(Lists { text = [shared.text.length], other = [] }) }")
	for i in range(1, count):
		out.append(f"function f{i} = (action: Plain): Void => {{ f{i - 1}((lists) => {{ lists.other.push({i}) }})\n\taction(Lists {{ text = [], other = [] }}) }}")
	out.append(f"f{count - 1}((lists) => {{ lists.other.push(0) }})")
elif shape == "lambdas-unrelated":
	out[2] = "mutable shared = [1, 2]"
	out.append("function f0 = (action: Plain): Void => { action(Lists { text = [shared.length], other = [] }) }")
	for i in range(1, count):
		out.append(f"function f{i} = (action: Plain): Void => {{ f{i - 1}((lists) => {{ lists.other.push({i}) }})\n\taction(Lists {{ text = [], other = [] }}) }}")
	out.append(f"f{count - 1}((lists) => {{ lists.other.push(0) }})")
elif shape == "parser":
	# <count> mutually recursive functions, ten calls each, passing a state they change (a recursive descent parser)
	out.append("type State = { position: Integer, depth: Integer, seen: Array<Integer> }")
	for i in range(count):
		out.append(f"function parse{i} = (state: State): Void mutates state => {{")
		out.append("\tstate.position += 1")
		out.append(f"\tif state.position > shared.text.length + {i} {{ return }}")
		for k in range(1, 11):
			out.append(f"\tif state.depth == {k} {{ parse{(i + k * 7) % count}(state) }}")
		out.append("}")
	out.append("mutable state = State { position = 0, depth = 0, seen = [] }")
	out.append("parse0(state)")
elif shape == "values":
	# <count> module-level values: function i reads value i and calls function i-1 (analyzed before it)
	for i in range(count):
		out.append(f"mutable value{i} = [{i}]")
	out.append("function f0 = (lists: Lists): Void mutates lists => { lists.other.push(value0.length) }")
	for i in range(1, count):
		out.append(f"function f{i} = (lists: Lists): Void mutates lists => {{ lists.other.push(value{i}.length)\n\tf{i - 1}(lists) }}")
	out.append("mutable mine = Lists { text = [1], other = [2] }")
	for i in range(count):
		out.append(f"f{i}(mine)")
elif shape == "values-recursive":
	# the same in one recursive group: function i calls function i+1, the last one calls the first
	for i in range(count):
		out.append(f"mutable value{i} = [{i}]")
	for i in range(count):
		out.append(f"function f{i} = (lists: Lists, depth: Integer): Void mutates lists => {{ lists.other.push(value{i}.length)\n\tif depth > 0 {{ f{(i + 1) % count}(lists, depth - 1) }} }}")
	out.append("mutable mine = Lists { text = [1], other = [2] }")
	out.append("f0(mine, 3)")
elif shape == "recursive":
	out.append("function walk = (lists: Lists, depth: Integer): Void mutates lists => {")
	out.append("\tlists.other.push(shared.text.length)")
	out.append("\tif depth > 0 {")
	for i in range(count):
		out.append("\t\twalk(lists, depth - 1)")
	out.append("\t}")
	out.append("}")
	out.append("mutable mine = Lists { text = [1], other = [2] }")
	out.append("walk(mine, 0)")
elif shape == "flat":
	out.append("function f0 = (lists: Lists): Void mutates lists => { lists.other.push(shared.text.length) }")
	for i in range(1, count):
		out.append(f"function f{i} = (lists: Lists): Void mutates lists => {{ f0(lists) }}")
	out.append("mutable mine = Lists { text = [1], other = [2] }")
	for i in range(1, count):
		out.append(f"f{i}(mine)")
print("\n".join(out))
