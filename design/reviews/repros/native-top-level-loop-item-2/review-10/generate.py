from pathlib import Path
r=Path(__file__).parent
prefix='type Callback = () => Integer\ntype Holder = { read: Callback }\ntype Choice = Union { Some = { read: Callback }, Empty }\n'
bodies={
 'array-binding': 'let values = [first]\n let [read] = values\n read',
 'tuple-binding': 'let values = (first, 0)\n let (read, _tag) = values\n read',
 'tuple-literal': 'let (read, _tag) = (first, 0)\n read',
 'object-rest': 'let holder = { tag = 0, read = first }\n let { tag as _tag, ...rest } = holder\n rest.read',
 'array-rest': 'let values = [first, first]\n let [_skip, ...rest] = values\n rest[0] catch _ => () => 0',
 'loop-object': 'let values = [{ read = first }]\n for { read } in values { return read }\n () => 0',
 'loop-rest': 'let values = [{ tag = 0, read = first }]\n for { tag as _tag, ...rest } in values { return rest.read }\n () => 0',
 'loop-tuple': 'let values = [(first, 0)]\n for (read, _tag) in values { return read }\n () => 0',
 'when-field': 'let choice: Choice = Choice.Some { read = first }\n when choice is {\n Choice.Some as { read } => read\n Choice.Empty => () => 0\n }',
 'when-value': 'let choice: Choice = Choice.Some { read = first }\n when choice is {\n Choice.Some as holder => holder.read\n Choice.Empty => () => 0\n }',
 'nested-no-default': 'let holder = { nested = { read = first } }\n let { nested { read } } = holder\n read',
}
for name,body in bodies.items():
 s=prefix+'function choose = (first: Callback): Callback => {\n '+body+'\n}\nfunction make = (value: Integer): Callback => choose(first = () => value)\nlet first = make(10)\nlet second = make(20)\nconsole.log(first(), second())\n'
 (r/(name+'.fa')).write_text(s)
