//! One schema supplies the built-in configuration types, their defaults and
//! the checks on values returned by configuration code.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{ExpressionKind, Field, FieldDefault, ObjectPart, Type};
use crate::values::Value;

pub const TARGETS: &[&str] = &[
	"web",
	"bun",
	"node",
	"native",
	"wasm",
	"native-linux",
	"native-windows",
	"native-macos",
	"native-linux-arm64",
	"native-windows-arm64",
	"native-macos-arm64",
];

pub const DEFAULT_TARGETS: &[&str] = &["web", "bun", "native"];
pub const ENTRY: &str = "application/main.fa";
pub const OUTPUT: &str = "build";
pub const TESTS: &[&str] = &["**/*.test.fa"];
pub const TIMEOUT: u64 = 5000;

#[derive(Clone, Copy)]
pub enum Shape {
	Text,
	Strings,
	Targets,
	Boolean,
	Positive(u64),
	Object(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Initial {
	Required,
	Optional,
	String(&'static str),
	List(&'static [&'static str]),
	Number(u64),
	Flag(bool),
	Defaults,
}

pub type Setting = (&'static str, Shape, Initial);

pub fn settings(object: &str) -> Option<&'static [Setting]> {
	use Initial::*;
	use Shape::*;
	Some(match object {
		"PackageConfiguration" | "WorkspaceConfiguration" => &[
			("name", Text, Required),
			("version", Text, Optional),
			("targets", Targets, List(DEFAULT_TARGETS)),
			("entry", Text, String(ENTRY)),
			("renderer", Text, Optional),
			("description", Text, Optional),
			("license", Text, Optional),
			("repository", Text, Optional),
			("authors", Strings, List(&[])),
			("build", Object("BuildOptions"), Defaults),
			("develop", Object("DevelopOptions"), Defaults),
			("test", Object("TestOptions"), Defaults),
			("overrides", Object("TargetOverrides"), Defaults),
		],
		"BuildOptions" => &[
			("optimize", Boolean, Flag(true)),
			("overflowChecks", Boolean, Optional),
			("sourceMaps", Boolean, Flag(false)),
			("output", Text, String(OUTPUT)),
			("minify", Boolean, Flag(true)),
			("asynchronous", Boolean, Optional),
			("link", Strings, List(&[])),
			("libraryPaths", Strings, List(&[])),
			("cLibrary", Object("CLibraryOptions"), Optional),
		],
		"CLibraryOptions" => &[
			("header", Text, Required),
			("prefix", Text, Required),
			("api", Text, Required),
		],
		"DevelopOptions" => &[
			("port", Positive(65535), Number(3000)),
			("open", Boolean, Flag(false)),
			("hotReload", Boolean, Flag(true)),
		],
		"TestOptions" => &[
			("include", Strings, List(TESTS)),
			("timeout", Positive((1 << 53) - 1), Number(TIMEOUT)),
		],
		"TargetOverride" => &[
			("entry", Text, Optional),
			("renderer", Text, Optional),
			("build", Object("BuildOptions"), Optional),
			("develop", Object("DevelopOptions"), Optional),
			("test", Object("TestOptions"), Optional),
		],
		"TargetOverrides" => &[
			("web", Object("TargetOverride"), Optional),
			("bun", Object("TargetOverride"), Optional),
			("node", Object("TargetOverride"), Optional),
			("native", Object("TargetOverride"), Optional),
			("wasm", Object("TargetOverride"), Optional),
		],
		_ => return None,
	})
}

impl Checker<'_> {
	pub(crate) fn configuration_type(&mut self, name: &str) -> Option<Type> {
		if name == "Target" {
			let variants: Vec<_> = TARGETS
				.iter()
				.map(|name| self.types.add_literal(name))
				.collect();
			return Some(self.types.union(variants));
		}
		let mut fields = Vec::new();
		for &(field, shape, initial) in settings(name)? {
			let ty = match shape {
				Shape::Text => Type::String,
				Shape::Boolean => Type::Boolean,
				Shape::Positive(limit) => {
					let mut number = self.integer();
					number.minimum = 1.into();
					number.maximum = limit.into();
					Type::Integer(number)
				}
				Shape::Strings => self.types.array(Type::String),
				Shape::Targets => {
					let item = self.configuration_type("Target")?;
					self.types.array(item)
				}
				Shape::Object(nested) => self.configuration_type(nested)?,
			};
			let mut field = Field::new(field.into(), ty);
			if name == "WorkspaceConfiguration" || initial == Initial::Optional {
				field.value_type = self.optional(ty);
			} else if initial != Initial::Required {
				field.default = Some(FieldDefault::Configuration(initial));
			}
			fields.push(field);
		}
		Some(Type::Object(self.types.add_object(fields)))
	}

	pub(crate) fn configuration_default(
		&self,
		initial: Initial,
		ty: Type,
		span: SourceSpan,
	) -> Value {
		let string =
			|text: &str| Value::new(ExpressionKind::String(text.to_owned()), Type::String, span);
		match initial {
			Initial::Number(n) => Value::integer(n.into(), ty, span),
			Initial::Flag(value) => Value::boolean(value, span),
			Initial::String(text) => string(text),
			Initial::List(texts) => {
				let items = texts.iter().map(|text| string(text).expression).collect();
				Value::new(ExpressionKind::Array(items), ty, span)
			}
			Initial::Defaults => {
				let Type::Object(id) = ty else {
					unreachable!("default object")
				};
				let parts = self
					.types
					.fields(id)
					.iter()
					.enumerate()
					.map(|(index, field)| {
						let value = match field.default {
							Some(FieldDefault::Configuration(initial)) => {
								self.configuration_default(initial, field.value_type, span)
							}
							_ => Value::new(ExpressionKind::None, Type::None, span),
						};
						ObjectPart::ConfigurationDefault(index, value.expression)
					})
					.collect();
				Value::new(ExpressionKind::Object(parts), ty, span)
			}
			Initial::Required | Initial::Optional => unreachable!("no default"),
		}
	}
}
