const files = process.getBuiltinModule("node:fs");
const { tmpdir } = process.getBuiltinModule("node:os");
const { getSystemErrorMessage } = process.getBuiltinModule("node:util");

const none = new Uint8Array(0);
const statuses = {
	ENOENT: 1,
	EACCES: 2,
	EPERM: 2,
	EEXIST: 3,
	EISDIR: 4,
	ENOTDIR: 5,
	ENOTEMPTY: 6,
};

/** What `system.fa` reads: the result of an action, or what stopped it. */
function answer(action) {
	try {
		return { status: 0, message: "", content: action() ?? none };
	} catch (error) {
		if (error.code === "ERR_INVALID_ARG_VALUE") {
			return { status: 8, message: "a path cannot contain a zero character", content: none };
		}
		if (error.errno === undefined) throw error;
		const message = getSystemErrorMessage(error.errno);
		return { status: statuses[error.code] ?? 8, message, content: none };
	}
}

export const readFile = (path) => answer(() => new Uint8Array(files.readFileSync(path)));

export const writeFile = (path, content, isAppended) =>
	answer(() => files.writeFileSync(path, content, { flag: isAppended ? "a" : "w" }));

export const deleteFile = (path) => answer(() => files.unlinkSync(path));

export const movePath = (path, target) => answer(() => files.renameSync(path, target));

export const resolvePath = (path) =>
	answer(() => new TextEncoder().encode(files.realpathSync.native(path)));

export function pathKind(path) {
	try {
		const found = files.statSync(path);
		return found.isDirectory() ? 2 : found.isFile() ? 1 : 0;
	} catch {
		return 0;
	}
}

export const readDirectory = (path) =>
	answer(() => {
		const names = files.readdirSync(path);
		const marked = names.map((name) => (pathKind(`${path}/${name}`) === 2 ? `${name}\0` : name));
		return new TextEncoder().encode(marked.join("/"));
	});

export const createDirectory = (path) =>
	answer(() => void files.mkdirSync(path, { recursive: true }));

export const createTemporary = () =>
	answer(() => new TextEncoder().encode(files.mkdtempSync(`${tmpdir()}/fa-`)));

export const deleteDirectory = (path) => answer(() => files.rmdirSync(path));
