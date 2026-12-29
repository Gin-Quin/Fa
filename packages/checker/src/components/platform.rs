//! The renderers written in the language of their platform. An engine gives their functions, which
//! the program calls as any other. Only the names that a file exports are read.

use fa_parser::{Name, SourceSpan};

use super::Renderer;
use crate::check::{Checker, checked_body};
use crate::checked::{Block, ExpressionKind, FunctionType, Platform, PlatformFile, Target, Type};
use crate::codes;
use crate::entry::Role;
use crate::scopes::{Body, ReturnRule};
use crate::syntax;
use crate::values::{BlockValue, Value};

/// What an exported function starts with. A file writes it at the start of a line.
const EXPORTS: [&str; 4] = [
	"export const ",
	"export let ",
	"export function ",
	"export async function ",
];

/// The names that a file exports, or the start and the length of a line that can't stay in the file
/// of the program.
fn exported_names(text: &str) -> Result<Vec<&str>, (usize, usize)> {
	let mut names = Vec::new();
	let mut start = 0;
	for line in text.split_inclusive('\n') {
		let is_import = line.strip_prefix("import").is_some_and(|rest| {
			rest.starts_with(|next: char| next.is_whitespace() || "{*\"'".contains(next))
		});
		if line.starts_with("export") || is_import {
			let declared = EXPORTS.iter().find_map(|&start| line.strip_prefix(start));
			let is_letter = |letter: char| letter.is_alphanumeric() || "_$".contains(letter);
			let name = declared.and_then(|rest| rest.split(|letter| !is_letter(letter)).next());
			match name.filter(|name| !name.is_empty()) {
				Some(name) => names.push(name),
				None => return Err((start, line.trim_end().len())),
			}
		}
		start += line.len();
	}
	Ok(names)
}

impl<'tree> Checker<'tree> {
	/// Finds what displays an application that starts with a component: the renderer that its
	/// configuration names, or that of its target. The entry is the current file.
	pub(crate) fn declare_root(&mut self, root: usize) {
		let Some(declaration) = syntax::exported_component(self.tree, root) else {
			return;
		};
		if !matches!(self.modules.role(), Role::Application | Role::Standalone) {
			return;
		}
		let default = (self.target == Target::Web).then_some("dom");
		let Some(name) = self.modules.codebase().renderer.as_deref().or(default) else {
			let message = "This target has no renderer of its own to display a component: name one in the `renderer` field of `package.fa`, or build for `--target=web`";
			self.error(codes::ROOT_RENDERER, message, declaration.span());
			return;
		};
		let Some((folder, file)) = self.modules.codebase().renderer_named(name) else {
			let message = format!(
				"No renderer is named `{name}`: write `dom`, the key of a dependency that is a renderer, or the folder of one in `library`"
			);
			self.error(codes::ROOT_RENDERER, message, declaration.span());
			return;
		};
		let Some(file) = self.modules.needed(file) else {
			return;
		};
		let is_platform = self.modules.is_platform(file);
		if is_platform && self.target != Target::Web {
			let message = format!(
				"The renderer `{name}` displays in a page: build this application for `--target=web`"
			);
			self.error(codes::ROOT_RENDERER, message, declaration.span());
		} else if is_platform {
			self.declare_display(Renderer {
				name: &self.modules.codebase().folders[folder.index()].name,
				folder,
				file,
				output: None,
				declaration,
			});
		} else if self
			.components
			.display
			.is_none_or(|known| known.file != file)
		{
			let message = format!(
				"The renderer `{name}` gives a value, and an application needs one that displays its component"
			);
			self.error(codes::ROOT_RENDERER, message, declaration.span());
		}
	}

	/// The application displays its component until it ends.
	pub(crate) fn display_root(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		span: SourceSpan,
	) -> Option<BlockValue> {
		let renderer = self.components.display?;
		let element = self.root_element(body, component, span)?;
		let shown = match self.modules.is_platform(renderer.file) {
			true => {
				let integer = Type::Integer(self.integer());
				let show = self.function_of_platform(renderer.file, "display", &[integer])?;
				// The engine calls it to begin.
				self.platform_file(renderer.file)
					.and_then(|file| self.exported_by(&file, renderer.file, "start"))?;
				let values = vec![element, show];
				self.call_manager(body, "run", values, span)?
			}
			false => {
				let exported = self.modules.exported_by(renderer.file)?;
				let function = self.exported_function(exported, span)?;
				self.call_function(body, function, vec![element], span)?
			}
		};
		(body.is_async, body.waits) = (true, true);
		Some(self.awaited(shown).into_block())
	}

	/// A function of the platform that receives these values, and gives nothing.
	pub(super) fn function_of_platform(
		&mut self,
		file: usize,
		name: &str,
		parameters: &[Type],
	) -> Option<Value> {
		let read = self.platform_file(file)?;
		// Without this function, an element only leaves the display.
		if name != "destroy" {
			self.exported_by(&read, file, name)?;
		}
		let span = self.start_of(file);
		let mut body = Body::new(ReturnRule::Property);
		body.receive(parameters, span)?;
		let body = checked_body(body, Block::default())?;
		let count = parameters.len();
		let function = self.generated_function("platform", span, count, Type::Void, body);
		let entry = self.functions.get_mut(function.0 as usize);
		if let Some(checked) = entry.and_then(|entry| entry.checked.as_mut()) {
			checked.platform = Some(Platform {
				file: read,
				name: name.to_owned(),
			});
		}
		let ty = self.add_signature(FunctionType {
			parameters: parameters.to_vec(),
			names: vec![Name::default(); count],
			..FunctionType::of_block(Type::Void)
		});
		let kind = ExpressionKind::Closure(function, Vec::new());
		Some(Value::new(kind, ty, span))
	}

	/// Where an error in a file of the platform is shown.
	fn start_of(&self, file: usize) -> SourceSpan {
		let start = self.tree.source_map.file_range(file).start;
		SourceSpan::new(start, start)
	}

	/// Reads the names that a file of the platform exports, once.
	fn platform_file(&mut self, file: usize) -> Option<PlatformFile> {
		if let Some(known) = self.components.platform.get(&file) {
			return known.clone();
		}
		let range = self.tree.source_map.file_range(file);
		let text = &self.tree.source[range.start..range.end.min(self.tree.source.len()) - 1];
		let read = match exported_names(text) {
			Ok(names) => Some(PlatformFile {
				path: self.modules.path(file).into(),
				text: text.into(),
				exports: names.into_iter().map(str::to_owned).collect(),
				is_renderer: self
					.components
					.display
					.is_some_and(|known| known.file == file),
			}),
			Err((start, length)) => {
				let start = range.start + start;
				let message = "The compiler puts this file in the one of the program, so it imports nothing, and exports each function where it declares it: `export const create = …` or `export function create …`";
				let span = SourceSpan::new(start, start + length);
				self.error(codes::RENDERER_SHAPE, message, span);
				None
			}
		};
		self.components.platform.insert(file, read.clone());
		read
	}

	fn exported_by(&mut self, read: &PlatformFile, file: usize, name: &str) -> Option<()> {
		if read.exports.iter().any(|export| export == name) {
			return Some(());
		}
		let message = format!(
			"This file needs a function `{name}`: write `export const {name} = …` at the start of a line"
		);
		let span = self.start_of(file);
		self.error(codes::RENDERER_SHAPE, message, span);
		None
	}

	/// The command-line arguments, for a root that declares `property arguments: Array<String>`.
	pub(crate) fn root_arguments(&mut self, ty: Type, span: SourceSpan) -> Option<Value> {
		let Type::Function(id) = ty else {
			return None;
		};
		let given = self.program_arguments(span);
		let result = given.value_type();
		if self.types.function(id).result != result {
			return None;
		}
		let body = checked_body(Body::new(ReturnRule::Property), given.into_block().block)?;
		let function = self.generated_function("property", span, 0, result, body);
		Some(Value::new(
			ExpressionKind::Closure(function, Vec::new()),
			ty,
			span,
		))
	}
}

#[cfg(test)]
mod tests {
	use super::exported_names;

	#[test]
	fn a_file_exports_the_names_that_start_a_line() {
		let text = "const own = 1;\nexport const create = () => {};\nexport function text(a) {}\n\
			// export const other = 1;\n\texport const inner = 1;\nimportant();\n";
		assert_eq!(exported_names(text), Ok(vec!["create", "text"]));
	}

	#[test]
	fn a_line_that_needs_another_file_is_found() {
		for line in [
			"import x from \"y\";",
			"import{x} from \"y\";",
			"export { x };",
			"export default 1;",
			"export * from \"y\";",
		] {
			let text = format!("let a;\n{line}\n");
			assert_eq!(exported_names(&text), Err((7, line.len())), "{line}");
		}
	}
}
