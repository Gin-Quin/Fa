//! Reads the arguments of the command line into a `Command`.

use fa_driver::Target;

/// The options of every command that compiles.
#[derive(Clone, Copy)]
pub struct Settings {
	pub target: Target,
	pub overflow_checks: Option<bool>,
}

pub enum Selection {
	File(String),
	Packages(Option<String>),
}

/// What the person asked for.
pub enum Command {
	/// `fa` alone: the help, as a mistake.
	Nothing,
	Help,
	Version,
	Check {
		selection: Selection,
		/// The one that the program names, for a file without a package.
		target: Option<Target>,
	},
	Run {
		selection: Selection,
		arguments: Vec<String>,
		settings: Settings,
	},
	Test {
		files: Vec<String>,
		settings: Settings,
	},
	Build {
		selection: Selection,
		output: Option<String>,
		settings: Settings,
	},
	Format {
		files: Vec<String>,
		check: bool,
	},
	Intermediate {
		file: String,
		settings: Settings,
	},
	/// The LLVM IR of the native program.
	Llvm {
		file: String,
		settings: Settings,
	},
	Interpret {
		file: String,
		arguments: Vec<String>,
		settings: Settings,
	},
}

/// The commands, as `fa help` writes them.
pub const HELP: &str = concat!(
	"fa ",
	env!("CARGO_PKG_VERSION"),
	", the compiler of the Fa language

Usage: fa <command> [arguments]

Commands:
  check <file.fa>                           check a file and write its diagnostics
  check [<package>]                         check a package or workspace
  run <package> [args...]                   run the application
  build [<package>] [--output=<directory>]  build package applications
                                            (relative output for several packages
                                             starts at each package root)
  test [<package>]                          run package tests
  run <file.fa> [args...]                   compile a file and run it
  test [<file.test.fa>...]                  run test files (the current directory by default)
  build <file.fa> [--output=<directory>]    compile a file into <directory>/<target>/
                                            (`build` beside the file by default)
  format [<file or folder>...] [--check]    format files or the closest package or workspace
                                            --check lists unformatted files without writing
  help                                      describe the commands
  version                                   write the version of fa

Target:
  --target=bun|web|native                   what the program is for: JavaScript
                                            that runs on Bun (the default), a page (build
                                            and check) or a native executable; applies to
                                            compiler commands too

Arithmetic:
  --overflow-checks=true|false              stop on possible integer overflow (on by
                                            default except for build; applies to
                                            run, test, build and compiler commands)

For the developers of the compiler:
  compiler ir <file.fa>                     write the intermediate representation of a file
  compiler llvm <file.fa>                   write the LLVM IR of a native program
  compiler interpret <file.fa> [args...]    run a file on the reference interpreter
"
);

/// The command the arguments ask for, or the message that says what is wrong with them.
pub fn parse(arguments: &[String]) -> Result<Command, String> {
	let (name, rest) = match arguments {
		[] => return Ok(Command::Nothing),
		[compiler, command, rest @ ..] if compiler == "compiler" => {
			(format!("compiler {command}"), rest)
		}
		[name, rest @ ..] => (name.clone(), rest),
	};
	match name.as_str() {
		"help" | "--help" | "version" => {
			if let Some(extra) = rest.first() {
				return Err(format!("`fa {name}` takes no argument: `{extra}`"));
			}
			return Ok(if name == "version" {
				Command::Version
			} else {
				Command::Help
			});
		}
		"check" | "run" | "test" | "build" | "format" | "compiler ir" | "compiler llvm"
		| "compiler interpret" => {}
		"compiler" => {
			return Err("`fa compiler` needs a command: `ir`, `llvm` or `interpret`".to_owned());
		}
		_ => {
			return Err(format!(
				"unknown command `{name}`; `fa help` lists the commands"
			));
		}
	}
	let (rest, arguments) = if matches!(name.as_str(), "run" | "compiler interpret")
		&& let Some(index) = rest.iter().position(|arg| !arg.starts_with('-'))
		&& !fa_driver::is_test_file(&rest[index])
	{
		let (prefix, arguments) = rest.split_at(index + 1);
		let arguments = if arguments.first().is_some_and(|arg| arg == "--") {
			&arguments[1..]
		} else {
			arguments
		};
		(prefix, arguments.to_vec())
	} else {
		(rest, Vec::new())
	};
	let mut files = Vec::new();
	let mut output = None;
	let mut check = false;
	let mut target = None;
	let mut overflow_checks = None;
	for argument in rest {
		match argument.as_str() {
			option
				if option.starts_with("--target=")
					&& !matches!(name.as_str(), "format" | "compiler llvm") =>
			{
				if target.is_some() {
					return Err("`--target` is given twice".to_owned());
				}
				target = Some(match &option["--target=".len()..] {
					"bun" => Target::Bun,
					"web" => Target::Web,
					"native" => Target::Native,
					other => {
						return Err(format!(
							"unknown target `{other}`: choose `bun`, `web` or `native`"
						));
					}
				});
			}
			"--check" if name == "format" => check = true,
			"--output" | "--output=" if name == "build" => {
				return Err("`--output` needs a directory: `--output=<directory>`".to_owned());
			}
			option if name == "build" && option.starts_with("--output=") => {
				if output.is_some() {
					return Err("`--output` is given twice".to_owned());
				}
				output = Some(option["--output=".len()..].to_owned());
			}
			option
				if !matches!(name.as_str(), "format" | "check")
					&& (option == "--overflow-checks"
						|| option.starts_with("--overflow-checks=")) =>
			{
				if overflow_checks.is_some() {
					return Err("`--overflow-checks` is given twice".to_owned());
				}
				overflow_checks = Some(match option {
					"--overflow-checks=true" => true,
					"--overflow-checks=false" => false,
					_ => {
						return Err(
							"expected `--overflow-checks=true` or `--overflow-checks=false`"
								.to_owned(),
						);
					}
				});
			}
			option if option.starts_with('-') => {
				return Err(format!("unknown option `{option}` for `fa {name}`"));
			}
			file => files.push(file.to_owned()),
		}
	}
	let settings = Settings {
		target: match name.as_str() {
			"compiler llvm" => Target::Native,
			_ => target.unwrap_or(Target::Bun),
		},
		overflow_checks,
	};
	if name == "test" {
		if let Some(file) = files.iter().find(|file| !fa_driver::is_test_file(file))
			&& (files.len() > 1 || file.ends_with(".fa"))
		{
			return Err(format!(
				"`{file}` is not a test file: its name must end with `.test.fa`"
			));
		}
		return Ok(Command::Test { files, settings });
	}
	if name != "format" && files.len() > 1 {
		return Err(format!(
			"`fa {name}` takes one file: `{}` is one too many",
			files[1]
		));
	}
	let package = matches!(name.as_str(), "build" | "check" | "run")
		&& files
			.first()
			.is_none_or(|file| !file.contains('.') || std::path::Path::new(file).is_dir());
	if !package {
		if files.is_empty() && name != "format" {
			return Err(format!("`fa {name}` needs a file"));
		}
		if let Some(file) = files.iter().find(|file| {
			!file.ends_with(".fa") && !(name == "format" && std::path::Path::new(file).is_dir())
		}) {
			return Err(format!(
				"`{file}` is not a Fa file: its name does not end with `.fa`"
			));
		}
	}
	if name == "format" {
		return Ok(Command::Format { files, check });
	}
	let file = files.pop();
	if matches!(name.as_str(), "build" | "run")
		&& let Some(file) = file.as_deref().filter(|file| fa_driver::is_test_file(file))
	{
		return Err(format!(
			"`{file}` is a test file: use `fa test` or `fa check`"
		));
	}
	if name.starts_with("compiler ") {
		let file = file.expect("compiler commands need a file");
		return Ok(match name.as_str() {
			"compiler ir" => Command::Intermediate { file, settings },
			"compiler llvm" => Command::Llvm { file, settings },
			_ => Command::Interpret {
				file,
				arguments,
				settings,
			},
		});
	}
	let selection = if package {
		Selection::Packages(file)
	} else {
		Selection::File(file.expect("source file"))
	};
	Ok(match name.as_str() {
		"check" => Command::Check { selection, target },
		"run" => Command::Run {
			selection,
			arguments,
			settings,
		},
		_ => Command::Build {
			selection,
			output,
			settings,
		},
	})
}
