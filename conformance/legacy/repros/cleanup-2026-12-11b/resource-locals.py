#!/usr/bin/env python3
"""resource-locals.py <count> <resource|moved|plain>: a function with <count> locals, each a resource given to a borrowing
call (resource), a resource pushed into an array (moved: each local has a drop flag), or a plain integer, written to
<kind>-<count>.foreign.fa. `fa build --target=bun` of the resource forms was quadratic in <count>."""
import sys
n, kind = int(sys.argv[1]), sys.argv[2]
out = ["type Resource = {", "\tvalue: Integer", "\tfunction destroy = (self) => {}", "}", "function take = (resource: Resource): Integer => resource.value", "function run = (): Integer => {", "\tmutable total = 0"]
if kind == "moved":
	out.append("\tmutable kept = [Resource { value = -1 }]")
for i in range(n):
	if kind == "plain":
		out.append(f"\tlet r{i} = {i}")
		out.append(f"\ttotal += r{i}")
	else:
		out.append(f"\tlet r{i} = Resource {{ value = {i} }}")
		out.append(f"\ttotal += take(r{i})")
		if kind == "moved":
			out.append(f"\tkept.push(r{i})")
out += ["\ttotal", "}", "console.log(run())"]
open(f"{kind}-{n}.foreign.fa", "w").write("\n".join(out) + "\n")
