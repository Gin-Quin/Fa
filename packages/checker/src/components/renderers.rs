//! The renderers that give a value. A renderer is a file whose function gives `@render(element)`:
//! its folder names it, and the files that implement the primitives for it.

use fa_codebase_parser::FolderId;
use fa_parser::{Name, SourceSpan};

use super::Instance;
use crate::array_methods::Change;
use crate::check::{Checker, checked_body};
use crate::checked::{ExpressionKind, Field, FieldMode, FunctionType, LocalId, ObjectPart, Type};
use crate::codes;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, RENDER, View};
use crate::values::{Value, Wants};

#[derive(Clone, Copy)]
pub(crate) struct Renderer<'tree> {
	pub name: &'tree str,
	/// The folder of its files.
	pub folder: FolderId,
	/// The position of its file among the loaded ones.
	file: usize,
	/// The type that its function gives, as written.
	output: Option<usize>,
	declaration: Name,
}

impl Renderer<'_> {
	/// The field of `Element` that holds its function. A package can have a hyphen in its name.
	fn field(&self) -> String {
		format!("#{}", self.name.replace('-', "_"))
	}
}

impl<'tree> Checker<'tree> {
	/// Finds the renderers of the program, once its files are declared. Those of the standard library
	/// are the last files, and keep their names.
	pub(crate) fn declare_renderers(&mut self, roots: &[usize]) {
		for (file, &root) in roots.iter().enumerate().rev() {
			let Some((name, folder)) = self.modules.renderer(file) else {
				continue;
			};
			for &index in syntax::module(self.tree, root) {
				let Some(declaration) = syntax::export(self.tree, index) else {
					continue;
				};
				if !matches!(syntax::view(self.tree, index), View::Function { .. })
					|| !(self.names(index).into_iter()).any(|name| self.text(name) == RENDER)
				{
					continue;
				}
				let signature = syntax::specialized_signature(self.tree, index);
				let renderer = Renderer {
					name,
					folder,
					file,
					output: signature.and_then(|signature| signature.result_type),
					declaration,
				};
				let mut known = self.components.renderers.iter();
				if known.any(|known| known.field() == renderer.field()) {
					let message = format!(
						"Another renderer of the program is named `{name}`, so a file like `Text.{name}.fa` would serve both: rename this folder"
					);
					self.error(codes::RENDERER_SHAPE, message, declaration.span());
					continue;
				}
				self.components.renderers.push(renderer);
			}
		}
	}

	/// The type of what a renderer gives for each element.
	pub(crate) fn renderer_output(&mut self, renderer: usize) -> Option<Type> {
		let Renderer {
			file,
			output,
			declaration,
			..
		} = self.components.renderers[renderer];
		let Some(output) = output else {
			let message = "Write what this renderer gives, like `(element: Element): String => @render(element)`";
			self.error(codes::RENDERER_SHAPE, message, declaration.span());
			return None;
		};
		self.in_scope(file, |checker| checker.written_type(output, false))
	}

	/// The type `Element` of the standard library, which stands for the elements of any component.
	pub(crate) fn element(&mut self) -> Option<Type> {
		let name = self.modules.standard_export(&["ui", "Element"])?;
		let position = self.type_named(name)?;
		self.resolved(position, name.span())
	}

	pub(super) fn is_any_element(&self, component: usize) -> bool {
		self.modules
			.is_standard(self.declared_types[component].scope, "ui/Element")
	}

	/// An `Element` has one function for each renderer, which creates an instance.
	pub(super) fn any_element(&mut self) -> Option<Vec<Field>> {
		let mut fields = Vec::new();
		for renderer in 0..self.components.renderers.len() {
			let output = self.renderer_output(renderer)?;
			let mut signature = FunctionType {
				is_lent: true,
				..FunctionType::of_block(output)
			};
			let access = std::mem::take(&mut *signature.contract.access);
			*signature.contract.access = access.handling_events();
			let name = self.components.renderers[renderer].field();
			fields.push(Field {
				mode: FieldMode::Readonly,
				..Field::new(name, self.add_signature(signature))
			});
		}
		Some(fields)
	}

	/// An element of a known component, where one of any component is wanted.
	pub(crate) fn as_any_element(
		&mut self,
		body: &mut Body<'tree>,
		value: Value,
		expected: Type,
	) -> Option<Value> {
		let is_any = |ty: Type| {
			let component = self.types.component(ty);
			component.is_some_and(|component| self.is_any_element(component))
		};
		let given = value.value_type();
		if let Type::Array(elements) = given
			&& let Some(wanted) = self.types.array_id(expected)
			&& wanted != elements
			&& (self.types.members(&self.types.item_type(elements)).iter())
				.all(|&member| self.types.is_element(member))
		{
			return self.as_any_elements(body, value, Type::Array(wanted));
		}
		let any = (self.types.members(&expected).iter().copied()).find(|&ty| is_any(ty));
		let Some(any) = any.filter(|&any| any != given) else {
			return Some(value);
		};
		let members = self.types.members(&given).to_vec();
		let is_element = |&ty: &Type| self.types.is_element(ty) || ty == Type::None;
		if !members.iter().all(is_element)
			|| given == Type::None
			|| self.types.accepts(expected, given)
		{
			return Some(value);
		}
		let span = value.span();
		self.held(body, value, span, |checker, body, local| {
			let choices = members.iter().map(|&member| {
				let element = Value::new(ExpressionKind::Local(local), member, span);
				match checker.types.component(member) {
					Some(component) if member != any => checker
						.erased(element, component, any)
						.map(|it| (member, it)),
					_ => Some((member, element)),
				}
			});
			let choices = choices.collect::<Option<Vec<_>>>()?;
			let result = match members.contains(&Type::None) {
				true => checker.optional(any),
				false => any,
			};
			checker.select_alternative(body, local, choices, result, span)
		})
	}

	/// The same for each element of an array.
	fn as_any_elements(
		&mut self,
		body: &mut Body<'tree>,
		elements: Value,
		wanted: Type,
	) -> Option<Value> {
		let span = elements.span();
		let item = self.types.collection_item(wanted)?;
		let empty = Value::new(ExpressionKind::Array(Vec::new()), wanted, span);
		self.fold_collection(
			body,
			elements,
			empty,
			|checker, body, _, output, element, _| {
				let element = checker.typed(body, element, Wants::Type(item), false)?;
				let push = Change::Push.call(vec![output, element], Type::Void, span);
				Some(push.into_block().block)
			},
		)
	}

	/// The functions that create the instances of an element, one for each renderer.
	fn erased(&mut self, element: Value, component: usize, any: Type) -> Option<Value> {
		let Type::Object(id) = any else {
			return None;
		};
		let span = element.span();
		let functions: Vec<_> = self.types.fields(id).iter().map(|f| f.value_type).collect();
		let mut parts = Vec::new();
		for (renderer, function) in functions.into_iter().enumerate() {
			let mut body = Body::new(ReturnRule::Property);
			let kept = body
				.declare("", span, LocalKind::Parameter, Some(element.value_type()))
				.ok()?;
			let state = &mut body.locals[kept.0 as usize];
			(state.capture_from, state.is_snapshot) = (Some(LocalId(0)), true);
			body.mark_read(kept);
			let kept = self.local_value(&mut body, kept, span)?;
			let instance = Instance {
				component,
				renderer: Some(renderer),
			};
			let call = self.instance_call(&mut body, kept, instance, span)?;
			let output = call.value_type();
			let checked = checked_body(body, call.into_block().block)?;
			let created = self.generated_function("element", span, 0, output, checked);
			let mut captured = element.expression.clone();
			captured.wrap(ExpressionKind::Copy);
			let kind = ExpressionKind::Closure(created, vec![captured]);
			let value = Value::new(kind, function, span).expression;
			parts.push(ObjectPart::Value(renderer, value));
		}
		Some(Value::new(ExpressionKind::Object(parts), any, span))
	}

	/// What a renderer makes of an element.
	pub(crate) fn rendered(
		&mut self,
		body: &mut Body<'tree>,
		element: Value,
		renderer: usize,
	) -> Option<Value> {
		let any = self.element()?;
		let span = element.span();
		if let Some(component) = self.types.component(element.value_type())
			&& element.value_type() != any
		{
			let renderer = Some(renderer);
			let instance = Instance {
				component,
				renderer,
			};
			return self.instance_call(body, element, instance, span);
		}
		let element = self.typed(body, element, Wants::Type(any), false)?;
		let Type::Object(id) = any else {
			return None;
		};
		let create = self.field_at(element, id, renderer, span);
		self.read_property(body, create)
	}

	/// `@render(element)`, which only the function of a renderer can write.
	pub(crate) fn render_call(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let argument = self.single_argument(RENDER, span, arguments, "element")?;
		let file = self.modules.file();
		let mut renderers = self.components.renderers.iter();
		let Some(renderer) = renderers.position(|renderer| renderer.file == file) else {
			let message = "Only the exported function of `render.fa`, in the folder of a renderer, can write `@render`";
			self.error(codes::RENDERER_SHAPE, message, span);
			return None;
		};
		let any = self.element()?;
		let element = self.value(body, argument, Wants::Type(any))?;
		self.rendered(body, element, renderer)
	}
}
