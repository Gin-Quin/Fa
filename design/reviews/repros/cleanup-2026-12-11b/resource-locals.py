#!/usr/bin/env python3
"""resource-locals.py <count> <resource|plain>: a function with <count> locals, each a resource given to a call (or a plain
integer), written to <kind>-<count>.foreign.fa. `fa build --target=bun` of the resource form is quadratic in <count>."""
import sys
n, kind = int(sys.argv[1]), sys.argv[2]
out = ["type Resource = {", "\tvalue: Integer", "\tfunction destroy = (self) => {}", "}", "function take = (resource: Resource): Integer => resource.value", "function run = (): Integer => {", "\tmutable total = 0"]
for i in range(n):
	if kind == "resource":
		out.append(f"\tlet r{i} = Resource {{ value = {i} }}")
		out.append(f"\ttotal += take(r{i})")
	else:
		out.append(f"\tlet r{i} = {i}")
		out.append(f"\ttotal += r{i}")
out += ["\ttotal", "}", "console.log(run())"]
open(f"{kind}-{n}.foreign.fa", "w").write("\n".join(out) + "\n")
