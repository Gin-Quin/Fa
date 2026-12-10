# a growing path through a cycle of three (g2 calls g0 then g1 back, so g1,
# stale, marks g0), plus h helpers walked from g0: the marked, never-settling
# shape that design/todo.md records (cycle-effects review 4)
import sys
h=int(sys.argv[1])
out=["type Tree = { values: Array<Integer>, children: Array<Tree> }"]
helpers=" + ".join(f"helper{i}(count)" for i in range(h)) or "0"
def f(name, calls):
    return f"function {name} = (tree: Tree, count: Integer): Integer throws IndexError => if count == 0 {{\n\ttree.values.push(1)\n\t0\n}} else {{\n\t{calls}\n}}"
out.append(f("g0", "try g1(try tree.children[0], count - 1) + " + helpers))
out.append(f("g1", "try g2(try tree.children[0], count - 1)"))
out.append(f("g2", "try g0(try tree.children[0], count - 1) + try g1(try tree.children[1], count - 1)"))
for i in range(h):
    out.append(f"function helper{i} = (count: Integer): Integer => if count == 0 {{ {i} }} else {{ helper{i}(count - 1) }}")
for g in ["g0","g1","g2"]:
    out.append(f"function calls_{g} = (tree: Tree): Integer throws IndexError mutates tree => {{\n\tlet result = try {g}(tree, 3)\n\tresult\n}}")
print("\n".join(out))
