# Files

`File` and `Directory`, from `std.fs`, read and change the files of the machine.

```fa
use { File, FileError } = std.fs

function increment = (path: String): Integer throws FileError => {
	let text = File.readText(path) catch error => when error is {
		FileError.NotFound => "0"
		else => throw error
	}
	let count = (Integer.parse(text) catch _error => 0) + 1
	try File.writeText(path, "{count}")
	count
}
```

A page has no files: naming `File` or `Directory` in a program for the target `web` is the error `MOD020`.

## Paths

A path is a `String`, relative to the directory where the program was started, unless it starts with `/`. The names inside it are separated with `/`.

## Files

| Function | Result |
| --- | --- |
| `File.read(path)` | the content, as [`Bytes`](/values/bytes) |
| `File.readText(path)` | the content, as a `String`. A file that is not valid UTF-8 is a `FileError.InvalidText` |
| `File.write(path, bytes)`, `File.writeText(path, text)` | writes the whole file, which is created or replaced |
| `File.append(path, bytes)`, `File.appendText(path, text)` | writes after the end of the file, which is created if needed |
| `File.delete(path)` | deletes the file |
| `File.move(path, target)` | gives the file, or a directory, another path. A file that has this path is replaced |
| `File.resolve(path)` | the absolute path of the file, or of a directory, without any `.`, `..` nor symbolic link. `File.resolve(".")` is the directory where the program runs |
| `File.exists(path)` | `true` when a file is there, and `false` for a directory |

Writing never creates the directory of the file: the error is `FileError.NotFound`.

## Directories

| Function | Result |
| --- | --- |
| `Directory.read(path)` | an `Array<DirectoryEntry>`, sorted by name |
| `Directory.create(path)` | creates the directory and those that contain it. It can already exist |
| `Directory.createTemporary()` | creates a directory with a new name among the temporary files of the system, and gives its path. Nothing deletes it |
| `Directory.delete(path)` | deletes an empty directory |
| `Directory.exists(path)` | `true` when a directory is there |

A `DirectoryEntry` is a `{ name: String, path: String, isDirectory: Boolean }`, as for [`@readDirectory`](/advanced/metaprogramming#the-file-system). Its path starts with the one that you gave.

```fa
use { Directory, FileError } = std.fs

function printTree = (path: String, indentation: String = "") throws FileError => {
	for entry in try Directory.read(path) {
		console.log("{indentation}{entry.name}")
		if entry.isDirectory {
			try printTree(entry.path, indentation + "  ")
		}
	}
}
```

## Errors

Everything but `exists` can fail with a `FileError`. Each of its members holds the `path` that you gave:

| Member | Reason |
| --- | --- |
| `NotFound` | nothing has this path, or a directory that contains it is missing |
| `PermissionDenied` | the system refuses the program |
| `AlreadyExists` | a file has the path of the directory to create |
| `IsDirectory` | a directory is there instead of a file |
| `NotDirectory` | a file is there instead of a directory |
| `NotEmpty` | the directory to delete contains something |
| `InvalidText` | the content is not valid UTF-8 |
| `Other` | another reason, such as a full disk, that the `message` of the system describes |

## Waiting

These functions are `async`, and [can be called without `await`](/advanced/concurrency#blocking-calls-and-targets), as above. They keep the thread until the system answers: a server that reads large files answers to nobody else in the meantime.

:::implementation
## Implementation details

[`std.fs`](../../packages/std/library/fs/) is written in Fa over a few [functions of the platform](../../design/platform.md), which answer with a status, a message and bytes. The [runtime](../../packages/native-runtime/src/files.rs) gives them to native programs, and a [JavaScript file](../../packages/std/library/fs/system.platform.js) to Bun. The [programs](../../conformance/level-7/files/) print the same lines on both. The interpreter refuses them.

A later version can let other tasks run during a long operation, without any change in the programs that `await` it.
:::
