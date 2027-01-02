---
status: backlog
priority: P4
milestone: next
area: Language
tags: [language, references]
ids: []
depends-on: []
---

# Return a reference into a collection of an item

A function can return a reference to an item of a collection or to one of its fields, but not to an item of a collection that this item holds:

```fa
type Shelf = { name: String, books: Array<String> = [] }

function firstBook = (shelves: Array<Shelf>): (String in shelves)? => {
	if shelves.length == 0 { return none }
	use { books } = shelves[0]
	if books.length > 0 { books[0] } else { none } -- error: REF009
}
```

The type `(String in shelves.books)?` is refused too (`REF008`), since an array has no field `books`. The function has to copy the book, or to give two indices. The [queue of the library](../../packages/std/library/collections/PriorityQueue.fa) met it: a queue made of several sorted lists could not have a method `first`.

## To decide

The smallest answer is to accept this function as it is written: `in shelves` would mean anywhere under `shelves`, and any change under `shelves` would end the reference. Inside one function, `use` already follows such a place. Check what the callers know of the result: the message should still name the change that ended it.

## Acceptance

- The function above compiles, and a change of `shelves[0].books` by the caller ends the reference (`REF001`).
