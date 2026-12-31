const { spawnSync } = process.getBuiltinModule("node:child_process");
const { constants } = process.getBuiltinModule("node:os");
const { getSystemErrorMessage } = process.getBuiltinModule("node:util");

const none = new Uint8Array(0);
const problems = { ENOENT: 1, EACCES: 2, EPERM: 2, ETIMEDOUT: 3 };

export function runProgram(command, texts, directory, isCaptured, timeLimit) {
	const { error, status, signal, stdout, stderr } = spawnSync(command, texts, {
		cwd: directory || undefined,
		maxBuffer: Infinity,
		// A limit of zero means none to this function.
		timeout: timeLimit < 0 ? undefined : Math.max(timeLimit, 1),
		killSignal: "SIGKILL",
		stdio: isCaptured ? ["ignore", "pipe", "pipe"] : "inherit",
	});
	if (error) {
		if (error.errno === undefined) throw error;
		const message = getSystemErrorMessage(error.errno);
		const problem = problems[error.code] ?? 8;
		return { problem, message, status: 0, output: none, errors: none };
	}
	return {
		problem: 0,
		message: "",
		// A shell gives the same status to a program that a signal ended.
		status: status ?? 128 + constants.signals[signal],
		output: isCaptured ? new Uint8Array(stdout) : none,
		errors: isCaptured ? new Uint8Array(stderr) : none,
	};
}

export function readVariable(name) {
	const value = process.env[name];
	return value === undefined ? [] : [value];
}

export const programPath = () => process.argv[1];
