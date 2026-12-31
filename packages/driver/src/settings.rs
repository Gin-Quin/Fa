//! The settings that a package writes, and the values of `std.package`, `std.build`,
//! `std.develop` and `std.test`: files of `std` whose text comes from these settings.

use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use fa_checker::configuration::{self as schema, Initial, Shape};
use fa_codebase_parser::settings_of;
use fa_interpreter::Evaluated;

use crate::{Target, target_name};

#[derive(Clone, Debug)]
enum Setting {
	Text(String),
	Boolean(bool),
	Number(u64),
	List(Vec<String>),
	Object(Settings),
}

/// The fields that a configuration writes. Those that it leaves out keep their default.
#[derive(Clone, Debug, Default)]
pub(crate) struct Settings(BTreeMap<String, Setting>);

impl Setting {
	fn read(value: Evaluated) -> Option<Self> {
		let text = value.text().map(Self::Text);
		text.or_else(|| value.boolean().map(Self::Boolean))
			.or_else(|| Some(Self::Number(value.integer()?.as_u64())))
			.or_else(|| {
				let items = value.items()?.map(Evaluated::text);
				Some(Self::List(items.collect::<Option<_>>()?))
			})
			.or_else(|| Settings::read(value).map(Self::Object))
	}

	fn default(initial: Initial) -> Option<Self> {
		Some(match initial {
			Initial::Optional => return None,
			// A program outside a package.
			Initial::Required => Self::Text(String::new()),
			Initial::String(text) => Self::Text(text.to_owned()),
			Initial::List(items) => Self::List(items.iter().map(|&item| item.to_owned()).collect()),
			Initial::Number(number) => Self::Number(number),
			Initial::Flag(value) => Self::Boolean(value),
			Initial::Defaults => Self::Object(Settings::default()),
		})
	}

	/// The literal that writes the setting in Fa.
	fn literal(&self) -> String {
		match self {
			Self::Text(text) => quoted(text),
			Self::Boolean(value) => value.to_string(),
			Self::Number(number) => number.to_string(),
			Self::List(items) => {
				let items: Vec<_> = items.iter().map(|item| quoted(item)).collect();
				format!("[{}]", items.join(", "))
			}
			Self::Object(Settings(fields)) => {
				let fields = fields.iter();
				let fields = fields.map(|(name, value)| format!("{name} = {}", value.literal()));
				format!("{{ {} }}", fields.collect::<Vec<_>>().join(", "))
			}
		}
	}
}

fn quoted(text: &str) -> String {
	let mut quoted = String::from("\"");
	for character in text.chars() {
		match character {
			'\n' => quoted.push_str("\\n"),
			'\r' => quoted.push_str("\\r"),
			'\t' => quoted.push_str("\\t"),
			'\0' => quoted.push_str("\\0"),
			'"' | '\\' => quoted.extend(['\\', character]),
			'{' | '}' => quoted.extend([character, character]),
			_ => quoted.push(character),
		}
	}
	quoted + "\""
}

impl Settings {
	/// Gives nothing for a value that is not an object. Its shape is checked already.
	pub(crate) fn read(value: Evaluated) -> Option<Self> {
		let fields = value.fields()?;
		let written =
			fields.filter_map(|(name, value)| Some((name.to_owned(), Setting::read(value)?)));
		Some(Self(written.collect()))
	}

	/// Replaces the fields that the other configuration writes, at every depth.
	pub(crate) fn replace(&mut self, other: Self) {
		for (name, value) in other.0 {
			match (self.0.get_mut(&name), value) {
				(Some(Setting::Object(known)), Setting::Object(value)) => known.replace(value),
				(_, value) => {
					self.0.insert(name, value);
				}
			}
		}
	}

	pub(crate) fn remove(&mut self, name: &str) -> Option<Self> {
		match self.0.remove(name)? {
			Setting::Object(settings) => Some(settings),
			_ => None,
		}
	}

	pub(crate) fn object(&self, name: &str) -> Option<&Self> {
		match self.0.get(name)? {
			Setting::Object(settings) => Some(settings),
			_ => None,
		}
	}

	pub(crate) fn text(&self, name: &str) -> Option<String> {
		match self.0.get(name)? {
			Setting::Text(text) => Some(text.clone()),
			_ => None,
		}
	}

	pub(crate) fn boolean(&self, name: &str) -> Option<bool> {
		match self.0.get(name)? {
			Setting::Boolean(value) => Some(*value),
			_ => None,
		}
	}

	pub(crate) fn number(&self, name: &str) -> Option<u64> {
		match self.0.get(name)? {
			Setting::Number(number) => Some(*number),
			_ => None,
		}
	}

	pub(crate) fn list(&self, name: &str) -> Option<Vec<String>> {
		match self.0.get(name)? {
			Setting::List(items) => Some(items.clone()),
			_ => None,
		}
	}

	/// One `static` value for each field of this type of the configuration.
	fn values(&self, shape: &str) -> String {
		let fields = schema::settings(shape).expect("a type of the configuration");
		// The package itself: the other namespaces hold the rest.
		let is_there = |name: &str| {
			!["renderer", "build", "develop", "test", "overrides"].contains(&name)
				|| shape != "PackageConfiguration"
		};
		let mut text = String::new();
		for &(name, shape, initial) in fields.iter().filter(|(name, ..)| is_there(name)) {
			let known = self
				.0
				.get(name)
				.cloned()
				.or_else(|| Setting::default(initial));
			let value = known.map_or("none".to_owned(), |value| value.literal());
			let can_be_none = initial == Initial::Optional && name != "overflowChecks";
			let mark = if can_be_none { "?" } else { "" };
			text += &format!("\tstatic {name}: {}{mark} = {value}\n", written_type(shape));
		}
		text
	}
}

fn written_type(shape: Shape) -> String {
	match shape {
		Shape::Text => "String".into(),
		Shape::Strings => "Array<String>".into(),
		Shape::Targets => "Array<Target>".into(),
		Shape::Boolean => "Boolean".into(),
		Shape::Positive(limit) => format!("(Integer where self is in 1..={limit})"),
		Shape::Object(name) => name.into(),
	}
}

fn target_type() -> String {
	let targets: Vec<_> = schema::TARGETS
		.iter()
		.map(|&target| quoted(target))
		.collect();
	format!("type Target = {}\n", targets.join(" | "))
}

/// The start of the command in milliseconds since 1970, or the instant that the environment gives.
fn built_at() -> u64 {
	static START: OnceLock<u64> = OnceLock::new();
	*START.get_or_init(|| {
		let chosen = std::env::var("SOURCE_DATE_EPOCH").ok();
		let chosen = chosen.and_then(|seconds| seconds.trim().parse::<u64>().ok());
		let chosen = chosen.and_then(|seconds| seconds.checked_mul(1000));
		chosen.unwrap_or_else(|| {
			let now = SystemTime::now().duration_since(UNIX_EPOCH);
			now.map_or(0, |now| now.as_millis() as u64)
		})
	})
}

/// The paths of these files in `std`, for this number of packages.
pub(crate) fn paths(packages: usize) -> Vec<String> {
	let packages = (0..packages).map(settings_of);
	let build = ["build.fa", "develop.fa", "test.fa"].map(str::to_owned);
	packages.chain(build).collect()
}

/// The text of one of them. The first package is the one that is built.
pub(crate) fn text(
	path: &str,
	packages: &[Settings],
	target: Target,
	overflow_checks: bool,
) -> String {
	let options = |name: &str| packages[0].object(name).cloned().unwrap_or_default();
	let (types, values) = match path {
		"build.fa" => {
			let mut build = options("build");
			(build.0).insert("overflowChecks".into(), Setting::Boolean(overflow_checks));
			let types = target_type()
				+ "type CLibraryOptions = { header: String, prefix: String, api: String }\n";
			let first = format!(
				"\tstatic target: Target = {}\n\tstatic builtAt = {}\n",
				quoted(target_name(target)),
				built_at()
			);
			(types, first + &build.values("BuildOptions"))
		}
		"develop.fa" => (String::new(), options("develop").values("DevelopOptions")),
		"test.fa" => (String::new(), options("test").values("TestOptions")),
		_ => {
			let mut packages = packages.iter().enumerate();
			let package = packages.find(|&(index, _)| settings_of(index) == path);
			let (_, package) = package.expect("a file of a package");
			(target_type(), package.values("PackageConfiguration"))
		}
	};
	format!("{types}export namespace = {{\n{values}}}\n")
}
