// As much of a page as the files of the `dom` renderer need, with what a person does in it.
"use strict";

class PageElement {
	constructor(tag) {
		Object.assign(this, { tag, style: {}, nodes: [], parent: undefined, value: "", href: "" });
	}

	get firstChild() {
		return this.nodes[0];
	}

	get textContent() {
		return this.nodes.map((node) => node.textContent ?? node).join("");
	}

	set textContent(text) {
		this.replaceChildren(text);
	}

	append(node) {
		this.insertBefore(node, null);
	}

	insertBefore(node, before) {
		if (before && !this.nodes.includes(before)) throw new Error("not a child of this element");
		node.remove?.();
		this.nodes.splice(before ? this.nodes.indexOf(before) : this.nodes.length, 0, node);
		if (typeof node === "object") node.parent = this;
	}

	replaceChildren(...nodes) {
		for (const node of [...this.nodes]) node.remove?.();
		this.nodes = [];
		for (const node of nodes) this.append(node);
	}

	replaceWith(node) {
		this.parent.insertBefore(node, this);
		this.remove();
	}

	remove() {
		if (this.parent === undefined) return;
		this.parent.nodes.splice(this.parent.nodes.indexOf(this), 1);
		this.parent = undefined;
	}

	toString() {
		const { display, flexDirection, ...style } = this.style;
		const attributes = Object.entries({ ...style, value: this.value, href: this.href });
		const written = attributes
			.filter(([, value]) => value)
			.map(([name, value]) => ` ${name}=${value}`);
		return `<${this.tag}${written.join("")}>${this.nodes.join("")}</${this.tag}>`;
	}

	*all() {
		yield this;
		for (const node of this.nodes) if (typeof node === "object") yield* node.all();
	}
}

const listeners = {};
globalThis.addEventListener = (name, listener) => (listeners[name] = listener);
globalThis.document = {
	body: new PageElement("body"),
	createElement: (tag) => new PageElement(tag),
};

const all = (tag) => [...document.body.all()].filter((element) => element.tag === tag);
const show = () => console.log(document.body.nodes.join(""));
const click = (text) =>
	all("button")
		.find((button) => button.textContent === text)
		.onclick();
const press = (key) => all("input")[0].onkeydown({ key });
const leave = (persisted) => listeners.pagehide({ persisted });
const write = (text) => {
	all("input")[0].value = text;
	all("input")[0].oninput();
};
