// Printing (`toString`, interpolation, `console.log`): values brief section
// 2.8, D-5, D-6.
//
// - Top level: a string is its raw text; any other value its Fa notation.
// - Nested in a composite: strings quoted with Fa escapes, integers and
//   floats like JavaScript (`String(x)`), `none`, `{ x = 1, y = 2 }` in
//   declaration order, `[1, 2]`, `(1, "one")`, `Shape.Circle { radius = 1 }`,
//   `1..3`. A map prints like its literal, `[("a", 1)]`, a set like an array.
//
// `faFormat` decides from the JavaScript representation alone, which is
// enough for most values. Where it isn't (a `Float32`, a `Percentage`, an
// enumeration, a tuple, a named union member, relation fields to leave out),
// the backend composes the typed formatters below (`faFormatArray(items,
// faFloat32ToString)`...), passing the formatter of each part.
import { faIsBytes } from "./collections.js";
import { faSides } from "./relations.js";

/** @typedef {(value: any) => string} FaFormatter */

// @fa-helper faQuote
/**
 * A string in Fa literal notation: quoted, with `\\`, `\"`, `\n`, `\r`,
 * `\t`, `\0`, `\xNN` for the other control characters, and `{{`, `}}` for
 * the braces (a lone brace starts an interpolation in Fa).
 * @param {string} text
 * @returns {string}
 */
export function faQuote(text) {
	const escaped = text.replace(/[\x00-\x1f\x7f"\\{}]/g, (character) => {
		switch (character) {
			case "\\":
				return "\\\\";
			case '"':
				return '\\"';
			case "\n":
				return "\\n";
			case "\r":
				return "\\r";
			case "\t":
				return "\\t";
			case "\0":
				return "\\0";
			case "{":
				return "{{";
			case "}":
				return "}}";
			default:
				return `\\x${character.charCodeAt(0).toString(16).toUpperCase().padStart(2, "0")}`;
		}
	});
	return `"${escaped}"`;
}

// @fa-helper faFormat deps: faFormatNested
/**
 * The top-level `toString` of a value: a string is its raw text, anything
 * else its Fa notation.
 * @param {unknown} value
 * @returns {string}
 */
export function faFormat(value) {
	return typeof value === "string" ? value : faFormatNested(value);
}

// @fa-helper faFormatNested deps: faQuote faFormatRange faSides faIsBytes
/**
 * The Fa notation of a value nested in a composite, decided from its
 * JavaScript representation: strings are quoted, `undefined` is `none`,
 * arrays print `[...]`, maps `[(key, value)]`, sets `[...]`, ranges
 * `a..b`, errors their `toString()`, a value that is not data (a function, a
 * task, a handle whose class carries its type's name as `static faHandle`)
 * `<name>`, other objects `{ field = value }`
 * (without the properties starting with `$`: union tags, private fields).
 * @param {unknown} value
 * @returns {string}
 */
export function faFormatNested(value) {
	// Tokens and value frames share one explicit stack. Joining once avoids
	// rebuilding the whole suffix for each node of a recursive value.
	/** @type {(string | { value: any })[]} */
	const pending = [{ value }];
	const parts = [];
	while (pending.length > 0) {
		const frame = /** @type {string | { value: any }} */ (pending.pop());
		if (typeof frame === "string") {
			parts.push(frame);
			continue;
		}
		const item = frame.value;
		if (typeof item !== "object" || item === null) {
			parts.push(
				typeof item === "string"
					? faQuote(item)
					: item == null
						? "none"
						: typeof item === "function"
							? "<function>"
							: String(item),
			);
			continue;
		}
		// a value that is not data: its type's name (an atomic's ends with its value's type)
		const handle = item.constructor.faHandle;
		if (typeof handle === "string") {
			const kind =
				handle === "Atomic" ? (typeof item.value === "boolean" ? "Boolean" : "Integer") : "";
			parts.push(`<${handle}${kind}>`);
			continue;
		}
		const tag = item[Symbol.toStringTag];
		if (tag === "fa:Range") {
			parts.push(faFormatRange(item));
			continue;
		}
		if (typeof item[Symbol.for("fa.error")] === "string") {
			parts.push(String(item));
			continue;
		}
		if (
			Array.isArray(item) ||
			faIsBytes(item) ||
			tag === "Set" ||
			tag === "fa:Set" ||
			tag === "fa:ValuePool" ||
			tag === "Map" ||
			tag === "fa:HashMap"
		) {
			const map = tag === "Map" || tag === "fa:HashMap";
			const items = Array.isArray(item) || faIsBytes(item) ? item : Array.from(item);
			parts.push("[");
			pending.push("]");
			for (let index = items.length - 1; index >= 0; index--) {
				if (map) {
					pending.push(")", { value: items[index][1] }, ", ", { value: items[index][0] }, "(");
				} else {
					pending.push({ value: items[index] });
				}
				if (index > 0) pending.push(", ");
			}
			continue;
		}
		const tagged = typeof item.$t === "string";
		if (tagged) {
			parts.push(item.$t);
			if (Object.hasOwn(item, "$v")) {
				parts.push("(");
				pending.push(")", { value: item.$v });
				continue;
			}
		}
		const sides = item[faSides];
		const keys = Object.keys(item).filter((key) => !key.startsWith("$") && !sides?.includes(key));
		if (keys.length === 0) {
			if (!tagged) parts.push("{}");
			continue;
		}
		parts.push(tagged ? " { " : "{ ");
		pending.push(" }");
		for (let index = keys.length - 1; index >= 0; index--) {
			const key = keys[index];
			pending.push({ value: item[key] }, `${key.endsWith("$") ? key.slice(0, -1) : key} = `);
			if (index > 0) pending.push(", ");
		}
	}
	return parts.join("");
}

// @fa-helper faFormatOptional
/**
 * An optional: `none`, or the value with its formatter.
 * @template T
 * @param {T | undefined} value
 * @param {(value: T) => string} format
 * @returns {string}
 */
export function faFormatOptional(value, format) {
	return value === undefined ? "none" : format(value);
}

// @fa-helper faFormatArray
/**
 * An array (or growing array): `[1, 2, 3]`, `[]`.
 * @template T
 * @param {Iterable<T>} items
 * @param {(item: T) => string} format the formatter of the items
 * @returns {string}
 */
export function faFormatArray(items, format) {
	const parts = [];
	for (const item of items) {
		parts.push(format(item));
	}
	return `[${parts.join(", ")}]`;
}

// @fa-helper faFormatTuple
/**
 * A tuple: `(1, "one")`.
 * @param {unknown[]} tuple
 * @param {FaFormatter[]} formats the formatter of each item
 * @returns {string}
 */
export function faFormatTuple(tuple, formats) {
	const parts = tuple.map((item, index) => formats[index](item));
	return `(${parts.join(", ")})`;
}

// @fa-helper faFormatObject
/**
 * An object of a known type: `{ x = 1, y = 2 }`, `{}`. `fields` lists the
 * properties to print, in declaration order, with their formatters
 * (`[["x", String]]`), so that relation fields and private fields are left
 * out. A property ending with `$` is a field named like a property of
 * `Object.prototype` (`constructor$`): it prints without the `$`.
 * @param {object} object
 * @param {[string, FaFormatter][]} fields
 * @returns {string}
 */
export function faFormatObject(object, fields) {
	const record = /** @type {Record<string, unknown>} */ (object);
	const parts = [];
	for (const [key, format] of fields) {
		parts.push(`${key.endsWith("$") ? key.slice(0, -1) : key} = ${format(record[key])}`);
	}
	return parts.length === 0 ? "{}" : `{ ${parts.join(", ")} }`;
}

// @fa-helper faFormatRecord deps: faFormatNested faSides
/**
 * An object printed from its representation: every own property not
 * starting with `$`, in property order, relation sides left out (D21);
 * `constructor$` prints as `constructor` (see `faFormatObject`).
 * @param {object} object
 * @returns {string}
 */
export function faFormatRecord(object) {
	const record = /** @type {Record<string, unknown>} */ (object);
	const sides = /** @type {any} */ (object)[faSides];
	const parts = [];
	for (const key of Object.keys(record)) {
		if (!key.startsWith("$") && !(sides !== undefined && sides.includes(key))) {
			parts.push(`${key.endsWith("$") ? key.slice(0, -1) : key} = ${faFormatNested(record[key])}`);
		}
	}
	return parts.length === 0 ? "{}" : `{ ${parts.join(", ")} }`;
}

// @fa-helper faFormatMember
/**
 * A member of a named union or of an `Errors` type: its qualified name,
 * then its payload: `Shape.Point` (none), `Shape.Circle { radius = 1 }` (an
 * object, already formatted), `UserId.User(12)` (any other value, already
 * formatted).
 * @param {string} name the qualified name
 * @param {string} [payload] the formatted payload
 * @param {boolean} [object] whether the payload is an object
 * @returns {string}
 */
export function faFormatMember(name, payload, object = false) {
	if (payload === undefined) {
		return name;
	}
	return object ? `${name} ${payload}` : `${name}(${payload})`;
}

// @fa-helper faFormatTagged deps: faFormatNested faFormatRecord faFormatMember
/**
 * A member of a named union, as compiled: `{ $t: "Shape.Circle", radius: 1 }`
 * (data fields), `{ $t: "UserId.User", $v: 12 }` (data that is not an object)
 * or `{ $t: "Shape.Point" }` (no data). The tag is the qualified name.
 * @param {{ $t: string, $v?: unknown }} member
 * @returns {string}
 */
export function faFormatTagged(member) {
	if (Object.hasOwn(member, "$v")) {
		return faFormatMember(member.$t, faFormatNested(member.$v));
	}
	const hasFields = Object.keys(member).some((key) => !key.startsWith("$"));
	return faFormatMember(member.$t, hasFields ? faFormatRecord(member) : undefined, true);
}

// @fa-helper faFormatError deps: faQuote
/**
 * The `toString()` of an error: its qualified name (the static `faName` of
 * its class), then its fields: `IndexError { index = 5, length = 3 }`,
 * `DivisionByZero`. The fields of the runtime's errors are numbers and
 * strings, so this formatter doesn't bring the whole printer into a
 * program; a generated error class with composite fields overrides
 * `toString` with `faFormatErrorFields`.
 * @param {object} error
 * @returns {string}
 */
export function faFormatError(error) {
	const type = /** @type {{ faName?: string, name: string }} */ (error.constructor);
	const record = /** @type {Record<string, unknown>} */ (error);
	const parts = [];
	for (const key of Object.keys(record)) {
		if (!key.startsWith("$")) {
			const value = record[key];
			const text =
				typeof value === "string" ? faQuote(value) : value === undefined ? "none" : String(value);
			parts.push(`${key.endsWith("$") ? key.slice(0, -1) : key} = ${text}`);
		}
	}
	const name = type.faName ?? type.name;
	return parts.length === 0 ? name : `${name} { ${parts.join(", ")} }`;
}

// @fa-helper faFormatErrorFields deps: faFormatRecord faFormatMember
/**
 * The `toString()` of an error whose fields hold composite values (objects,
 * collections, unions): each field in Fa notation.
 * @param {object} error
 * @returns {string}
 */
export function faFormatErrorFields(error) {
	const type = /** @type {{ faName?: string, name: string }} */ (error.constructor);
	const name = type.faName ?? type.name;
	const hasFields = Object.keys(error).some((key) => !key.startsWith("$"));
	return faFormatMember(name, hasFields ? faFormatRecord(error) : undefined, true);
}

// @fa-helper faFormatMap
/**
 * A map, like its literal: `[("a", 1), ("b", 2)]`, `[]`.
 * @template K, V
 * @param {Iterable<[K, V]>} map
 * @param {(key: K) => string} formatKey
 * @param {(value: V) => string} formatValue
 * @returns {string}
 */
export function faFormatMap(map, formatKey, formatValue) {
	const parts = [];
	for (const [key, value] of map) {
		parts.push(`(${formatKey(key)}, ${formatValue(value)})`);
	}
	return `[${parts.join(", ")}]`;
}

// @fa-helper faFormatSet deps: faFormatArray
/**
 * A set, like its literal: `[1, 2]`, `[]`.
 * @template T
 * @param {Iterable<T>} set
 * @param {(item: T) => string} format
 * @returns {string}
 */
export function faFormatSet(set, format) {
	return faFormatArray(set, format);
}

// @fa-helper faFormatRange
/**
 * A range: `1..3`, `0..=10`, `5..`, `..10`, `..=10`, `..`.
 * @param {{ start?: number, end?: number, includesEnd: boolean }} range
 * @returns {string}
 */
export function faFormatRange(range) {
	const start = range.start === undefined ? "" : String(range.start);
	if (range.end === undefined) {
		return `${start}..`;
	}
	return `${start}${range.includesEnd ? "..=" : ".."}${range.end}`;
}

// @fa-helper faFormatBytes
/** @param {Uint8Array} bytes @returns {string} */
export function faFormatBytes(bytes) {
	return `[${bytes.join(", ")}]`;
}
