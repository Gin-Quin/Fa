export const create = () => document.createElement("p");

export const insert = (paragraph, child, before) => paragraph.insertBefore(child, before ?? null);

export const remove = (_paragraph, child) => child.remove();
