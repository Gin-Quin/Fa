---
status: todo
priority: P1
milestone: alpha
area: JavaScript
tags: [javascript, workers, generics]
---

# Pass generic method arguments to JavaScript workers

On `b8556e1af`, a package with the following two application files passes both package analysis paths. Bun and Node print `undefined`. Native at both optimization levels prints the expected `hello`.

`Reader.worker.fa`

```fa
export type = {
	function echo = <T>(self, value: T): T => copy value
}
```

`main.fa`

```fa
export async function = () => {
	mutable reader = Reader {}
	console.log(await reader.echo("hello"))
	reader.stop()
}
```

The generated method takes three parameters and copies the third. The [worker call](../../packages/codegen-js/src/generate/workers.rs) sends only the string after the receiver. Preserve the generic calling convention for both awaited and started calls. Check methods that use the type information as well as independent value copies. This affects generic methods on a concrete worker, separately from [generic worker types](Recognize%20generic%20worker%20exports.md).
