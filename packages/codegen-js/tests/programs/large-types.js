function copied(shape) {
	return $copy0(shape);
}

function narrowed(frame) {
	return {...frame, a: {...frame.a}, b: {...frame.b}, c: {...frame.c}, d: {...frame.d}, list: $treeCopy(0, frame.list)};
}

const list = {item: 1, next: undefined};
const edge = {x: 1, y: 0.5};
const frame = {a: edge, b: edge, c: edge, d: edge, list: $treeCopy(1, list)};
const shape = {$t: 2, ...{...frame, a: {...frame.a}, b: {...frame.b}, c: {...frame.c}, d: {...frame.d}, list: $treeCopy(0, frame.list)}};
const other = copied(shape);
const $0 = $equal0(shape, other);
const $1 = $equal1(other, frame);
const empty = {$t: 1};
console.log($0, $1, $equal0(shape, empty));
other.c.x = 9;
console.log(other.c.x, shape.c.x);
console.log(!$equal0(shape, other), !$equal1(frame, frame));
const nan = 0.0 / 0.0;
const point = {y: nan, x: 1, z: 7};
const source = {a: point, b: point, c: point, d: point, list: $treeCopy(1, list), hidden: 7};
const kept = narrowed(source);
console.log(`{ a = { x = ${kept.a.x}, y = ${kept.a.y} }, b = { x = ${kept.b.x}, y = ${kept.b.y} }, c = { x = ${kept.c.x}, y = ${kept.c.y} }, d = { x = ${kept.d.x}, y = ${kept.d.y} }, list = ${kept.list === undefined ? "none" : $treeText(0, kept.list)} }`);
console.log($equal2(kept, source));
const kinds = $table([$copy1(kept)], false);
console.log($keyIndex(kinds, source) === 0);

function $treeParts($layout, $node) {
	const $child = (layout, value) => ({ layout, value });
	switch ($layout) {
		case 0: return ["{ item = ", $node.item, ", next = ", $node.next === undefined ? "none" : $child(0, $node.next), " }"];
	}
}

function $treeSame($pair, $node, $peer, $child) {
	switch ($pair) {
		case 0: return $node === undefined ? $peer === undefined : $peer !== undefined && $node.item === $peer.item && $child(0, $node.next, $peer.next);
	}
}

function $equal0($node, $peer, $child = $treeEqual) {
	return $node.$t === 5 ? $peer.$t === 5 && $equal3($node, $peer, $child) : $node.$t === 4 ? $peer.$t === 4 && $node.value.length === $peer.value.length && $node.value.every((item1, index1) => item1.x === $peer.value[index1].x && item1.y === $peer.value[index1].y) : $node.$t === 3 ? $peer.$t === 3 && $node.x === $peer.x && $node.y === $peer.y : $node.$t === 2 ? $peer.$t === 2 && $equal1($node, $peer, $child) : $node.$t === 1 ? $peer.$t === 1 : $node.$t === 0 && $peer.$t === 0 && $node.x === $peer.x && $node.y === $peer.y;
}

function $equal1($node, $peer, $child = $treeEqual) {
	return $node.a.x === $peer.a.x && $node.a.y === $peer.a.y && $node.b.x === $peer.b.x && $node.b.y === $peer.b.y && $node.c.x === $peer.c.x && $node.c.y === $peer.c.y && $node.d.x === $peer.d.x && $node.d.y === $peer.d.y && $child(0, $node.list, $peer.list);
}

function $equal2($node, $peer, $child = $treeEqual) {
	return $node.a.x === $peer.a.x && $node.a.y === $peer.a.y && $node.b.x === $peer.b.x && $node.b.y === $peer.b.y && $node.c.x === $peer.c.x && $node.c.y === $peer.c.y && $node.d.x === $peer.d.x && $node.d.y === $peer.d.y && $child(0, $node.list, $peer.list);
}

function $equal3($node, $peer, $child = $treeEqual) {
	return $equal1($node.first, $peer.first, $child) && $equal1($node.second, $peer.second, $child);
}

function $treeNode($pair, $node, $child) {
	switch ($pair) {
		case 0: return $node && {item: $node.item, next: $child(0, $node.next)};
		case 1: return {item: $node.item, next: $child(0, $node.next)};
	}
}

function $copy0($node, $child = $treeCopy) {
	return $node.$t === 5 ? {...$node, first: {...$node.first, a: {...$node.first.a}, b: {...$node.first.b}, c: {...$node.first.c}, d: {...$node.first.d}, list: $child(0, $node.first.list)}, second: {...$node.second, a: {...$node.second.a}, b: {...$node.second.b}, c: {...$node.second.c}, d: {...$node.second.d}, list: $child(0, $node.second.list)}} : $node.$t === 4 ? {...$node, value: $node.value.map(item1 => ({...item1}))} : $node.$t === 2 ? {...$node, a: {...$node.a}, b: {...$node.b}, c: {...$node.c}, d: {...$node.d}, list: $child(0, $node.list)} : {...$node};
}

function $copy1($node, $child = $treeCopy) {
	return {a: {x: $node.a.x, y: $node.a.y}, b: {x: $node.b.x, y: $node.b.y}, c: {x: $node.c.x, y: $node.c.y}, d: {x: $node.d.x, y: $node.d.y}, list: $child(0, $node.list)};
}

function $table(items, map, same) {
	const entries = [];
	entries.$map = map;
	entries.$same = same;
	for (const item of items) $tablePut(entries, item);
	return entries;
}

function $tablePut(entries, item) {
	const key = entries.$map ? item[0] : item;
	const position = $keyIndex(entries, key);
	const index = entries.$index;
	if (position < 0) {
		entries.push(item);
		index?.set(key, index.next++);
		if (index?.size > 2 * entries.length) entries.$index = undefined;
	} else if (entries.$map) {
		entries[position] = item;
		if (typeof key === "object") entries.$index = undefined;
	}
	return position < 0;
}

function $tableEqual(left, right, key = false) {
	const pending = [[left, right]];
	const visible = field => !field.startsWith('#');
	while (pending.length) {
		const [a, b] = pending.pop();
		if (a == null || b == null || typeof a !== "object" || typeof b !== "object") {
			if (a !== b && !(key && Number.isNaN(a) && Number.isNaN(b))) return false;
			continue;
		}
		if (Array.isArray(a) !== Array.isArray(b) || ArrayBuffer.isView(a) !== ArrayBuffer.isView(b)) return false;
		if (a.$map !== b.$map) return false;
		if (a.$map !== undefined) {
			if (a.length !== b.length) return false;
			for (const item of a) {
				const index = $keyIndex(b, a.$map ? item[0] : item);
				if (index < 0) return false;
				if (!a.$map) continue;
				if (a.$same === undefined) pending.push([item[1], b[index][1]]);
				else if (!$treeEqual(a.$same + (key ? 2 : 1), item[1], b[index][1])) return false;
			}
			continue;
		}
		const fields = Object.keys(a).filter(visible);
		const list = Array.isArray(a) || ArrayBuffer.isView(a);
		if ((list || !key) && fields.length !== Object.keys(b).filter(visible).length) return false;
		for (const field of fields) {
			if (!Object.hasOwn(b, field)) return false;
			pending.push([a[field], b[field]]);
		}
	}
	return true;
}

function $treeCopy(pair, value) {
	const root = { pair, value, children: [] };
	const nodes = [root];
	for (const node of nodes) {
		$treeNode(node.pair, node.value, (pair, value) => {
			const child = { pair, value, children: [] };
			node.children.push(child);
			nodes.push(child);
		});
	}
	for (const node of nodes.reverse()) {
		let next = 0;
		node.copy = $treeNode(node.pair, node.value, () => node.children[next++].copy);
	}
	return root.copy;
}

function $treeEqual(pair, left, right) {
	const pending = [[pair, left, right]];
	while (pending.length) {
		if (!$treeSame(...pending.pop(), (...child) => pending.push(child))) return false;
	}
	return true;
}

function $treeText(layout, value) {
	const pending = [{ layout, value }];
	const parts = [];
	while (pending.length) {
		const part = pending.pop();
		if (Array.isArray(part)) {
			for (let i = part.length - 1; i >= 0; i--) pending.push(part[i]);
		} else if (part != null && typeof part === "object") {
			pending.push($treeParts(part.layout, part.value));
		} else {
			parts.push(String(part));
		}
	}
	return parts.join("");
}

function $keyIndex(entries, key) {
	const { $same } = entries;
	if (typeof key === "object" || $same !== undefined || key !== key) {
		return entries.findIndex(item => {
			const own = entries.$map ? item[0] : item;
			return $same === undefined ? $tableEqual(own, key, true) : $treeEqual($same, own, key);
		});
	}
	if (entries.length < 16) {
		for (let position = 0; position < entries.length; position++) {
			if ((entries.$map ? entries[position][0] : entries[position]) === key) return position;
		}
		return -1;
	}
	let index = entries.$index;
	if (!index) {
		index = entries.$index = new Map(entries.map((item, number) => [entries.$map ? item[0] : item, number]));
		index.next = entries.length;
	}
	const number = index.get(key);
	if (number === undefined) return -1;
	let low = Math.max(number - index.next + entries.length, 0);
	let high = Math.min(number, entries.length - 1);
	while (low < high) {
		const middle = (low + high) >>> 1;
		if (index.get(entries.$map ? entries[middle][0] : entries[middle]) < number) low = middle + 1;
		else high = middle;
	}
	return (entries.$map ? entries[low][0] : entries[low]) === key ? low : -1;
}
