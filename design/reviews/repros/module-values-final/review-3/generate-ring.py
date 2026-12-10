#!/usr/bin/env python3
"""Shapes for the worklist of `module_values_used` (round 3).
usage: generate-ring.py <shape> <chain> [<helpers>] > file.fa
  ring     p -> c0 -> c1 -> ... -> c<chain-1> -> p: one recursion group that is one cycle
  helpers  the ring, and <helpers> functions that p calls, each calling c0
"""
import sys

shape, chain = sys.argv[1], int(sys.argv[2])
helpers = int(sys.argv[3]) if len(sys.argv) > 3 else 0
out = [
	"type Lists = { text: Array<Integer>, other: Array<Integer> }",
	"mutable shared = Lists { text = [1], other = [2] }",
	"function p = (lists: Lists, depth: Integer): Void mutates lists => {",
	"\tif depth > 0 {",
	"\t\tc0(lists)",
]
if shape == "helpers":
	out += [f"\t\tg{i}(lists)" for i in range(helpers)]
out += ["\t}", "\tlists.other.push(shared.text.length)", "}"]
for i in range(chain):
	callee = f"c{i + 1}(lists)" if i + 1 < chain else "p(lists, 0)"
	out.append(f"function c{i} = (lists: Lists): Void mutates lists => {{ {callee} }}")
for i in range(helpers if shape == "helpers" else 0):
	out.append(f"function g{i} = (lists: Lists): Void mutates lists => {{ c0(lists) }}")
out += ["mutable mine = Lists { text = [1], other = [2] }", "p(mine, 1)"]
print("\n".join(out))
