//! Reads the arguments of the command line into a `Command`.

/// What the person asked for.
pub enum Command {
	/// `fa` alone: the help, as a mistake.
	Nothing,
	Help,
	Version,
	Check(String),
	Run(String),
	Test(Vec<String>),
	Build {
		file: String,
		output: Option<String>,
	},
	Format {
		files: Vec<String>,
		check: bool,
	},
	Intermediate(String),
	Interpret(String),
}

/// The commands, as `fa help` writes them.
pub const HELP: &str = concat!(
	"fa ",
	env!("CARGO_PKG_VERSION"),
	", the compiler of the Fa language

Usage: fa <command> [arguments]

Commands:
  check <file.fa>                           check a file and write its diagnostics
  run <file.fa>                             compile a file and run it with Bun
  test [<file.test.fa>...]                  run test files with Bun (the current directory
                                            by default)
  build <file.fa> [--output=<directory>]    compile a file into <directory>/bun/
                                            (`build` beside the file by default)
  format <file.fa>... [--check]             format files; with --check, change nothing and
                                            list the files that are not formatted
  help                                      describe the commands
  version                                   write the version of fa

For the developers of the compiler:
  compiler ir <file.fa>                     write the intermediate representation of a file
  compiler interpret <file.fa>              run a file on the reference interpreter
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
		"check" | "run" | "test" | "build" | "format" | "compiler ir" | "compiler interpret" => {}
		"compiler" => return Err("`fa compiler` needs a command: `ir` or `interpret`".to_owned()),
		_ => {
			return Err(format!(
				"unknown command `{name}`; `fa help` lists the commands"
			));
		}
	}
	let mut files = Vec::new();
	let mut output = None;
	let mut check = false;
	for argument in rest {
		match argument.as_str() {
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
			option if option.starts_with('-') => {
				return Err(format!("unknown option `{option}` for `fa {name}`"));
			}
			file => files.push(file.to_owned()),
		}
	}
	if name == "test" {
		if let Some(file) = files.iter().find(|file| !fa_driver::is_test_file(file)) {
			return Err(format!(
				"`{file}` is not a test file: its name must end with `.test.fa`"
			));
		}
		return Ok(Command::Test(files));
	}
	if files.is_empty() {
		return Err(format!("`fa {name}` needs a file"));
	}
	if name != "format" && files.len() > 1 {
		return Err(format!(
			"`fa {name}` takes one file: `{}` is one too many",
			files[1]
		));
	}
	if let Some(file) = files.iter().find(|file| !file.ends_with(".fa")) {
		return Err(format!(
			"`{file}` is not a Fa file: its name does not end with `.fa`"
		));
	}
	let file = files[0].clone();
	if matches!(name.as_str(), "build" | "run") && fa_driver::is_test_file(&file) {
		return Err(format!(
			"`{file}` is a test file: use `fa test` or `fa check`"
		));
	}
	Ok(match name.as_str() {
		"check" => Command::Check(file),
		"run" => Command::Run(file),
		"build" => Command::Build { file, output },
		"format" => Command::Format { files, check },
		"compiler ir" => Command::Intermediate(file),
		_ => Command::Interpret(file),
	})
}
