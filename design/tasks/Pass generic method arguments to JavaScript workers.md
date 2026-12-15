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

[Return the first argument of two](../reviews/repros/alpha-transport/method-arguments/application/Reader.worker.fa). With [a string followed by an integer](../reviews/repros/alpha-transport/method-arguments/application/main.fa), both package paths accept the call on `0d4542476`. Bun and Node print the second argument `42` in place of `hello`. The same happens with `start` followed by `await`. Native O0 and O3 and the equivalent local method return `hello`. Check repeated types and two different type parameters, including type information needed inside the method.
