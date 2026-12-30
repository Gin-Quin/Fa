//! A primitive is a component without a `render` block. A function of each renderer implements it, in
//! a file named after both.

use super::{Instance, Renderer, Rendering};
use fa_parser::Name;

use crate::check::Checker;
use crate::checked::{Block, ExpressionKind, Field, FunctionType, Kind, LocalId, Type, Types};
use crate::codes;
use crate::object_unions::literal_type;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{BlockValue, Effects, Value};

/// What the file of a renderer that displays exports beside one function for each property.
const PLATFORM_FUNCTIONS: [&str; 4] = ["create", "insert", "remove", "destroy"];

/// The names that a file of JavaScript can't declare. The others are words of Fa too.
const JAVASCRIPT_WORDS: [&str; 28] = [
	"arguments",
	"case",
	"class",
	"const",
	"debugger",
	"default",
	"delete",
	"enum",
	"eval",
	"extends",
	"finally",
	"implements",
	"import",
	"instanceof",
	"interface",
	"new",
	"null",
	"package",
	"private",
	"protected",
	"public",
	"super",
	"switch",
	"this",
	"typeof",
	"var",
	"void",
	"yield",
];

impl Types {
	/// Whether the platform of a renderer can receive this value. A function stands alone, or with
	/// `none` when it gives nothing: the platform receives another one in its place.
	fn crosses(&self, ty: Type) -> bool {
		let Some(Type::Function(id)) = self.alternative(ty, Kind::Function) else {
			return self.crosses_inside(ty);
		};
		let signature = self.function(id);
		let mut values = signature.parameters.iter().chain([&signature.result]);
		let is_event = !signature.result.has_values();
		values.all(|&value| self.crosses_inside(value))
			&& (self.members(&ty).iter())
				.all(|&member| member == Type::Function(id) || is_event && member == Type::None)
			&& !signature.is_async
			&& !signature.variadic
			&& signature.errors == Type::Never
			&& signature.contract.preconditions.is_empty()
	}

	fn crosses_inside(&self, ty: Type) -> bool {
		!self.visits_type([ty], false, |part| match part {
			Type::Function(_) => true,
			Type::Pointer(_)
			| Type::Task(_)
			| Type::Subscription
			| Type::Cell(_)
			| Type::Tagged(_)
			| Type::Table(_) => true,
			Type::Object(_) => self.is_element(part),
			Type::Union(id) => {
				let values = self.alternatives(id).iter();
				let mut values = values.filter(|&&value| value != Type::None);
				values.clone().count() > 1 && !values.all(|&value| literal_type(value))
			}
			_ => false,
		})
	}
}

impl<'tree> Checker<'tree> {
	/// The properties of a primitive are its contract with the renderers.
	fn primitive_properties(&mut self, component: usize, statements: &[usize]) -> Option<()> {
		let mut is_valid = true;
		let Type::Object(id) = self.declared_types[component].known()? else {
			return None;
		};
		for (position, &index) in statements.iter().enumerate() {
			let View::Property {
				name,
				is_mutable,
				default,
				..
			} = syntax::view(self.tree, index)
			else {
				let message = "This component has no `render` block, so it is a primitive, which only declares properties: add the block, or remove this";
				self.error(codes::COMPONENT_STATEMENT, message, self.span(index));
				return None;
			};
			let Type::Function(property) = self.types.fields(id)[position].value_type else {
				return None;
			};
			let ty = self.types.function(property).result;
			let text = self.text(name);
			let message = if PLATFORM_FUNCTIONS.contains(&text) {
				format!(
					"The files of a renderer export a function `{text}`, so a primitive can't name a property `{text}`"
				)
			} else if JAVASCRIPT_WORDS.contains(&text) {
				format!(
					"The file of a renderer in JavaScript can't export a function `{text}`, a word of this language: give this property another name"
				)
			} else if is_mutable && default.is_some() {
				format!(
					"A primitive has no value of its own, so its mutable property `{text}` has no default: declare a component with a default, which gives its value to the primitive"
				)
			} else if text == "children" && (is_mutable || !self.are_children(ty)) {
				"The `children` of a primitive are an array of elements, like `Array<Element>`"
					.into()
			} else if text != "children" && !self.types.crosses(ty) {
				format!(
					"A renderer can't receive a value of type `{}`: a primitive takes numbers, texts, booleans, enumerations, unions of literals, objects and arrays of these types, a function that only takes and gives them (an optional one gives nothing), and its elements in `children`",
					self.type_name(ty)
				)
			} else {
				continue;
			};
			self.error(codes::PRIMITIVE_PROPERTY, message, name.span());
			is_valid = false;
		}
		is_valid.then_some(())
	}

	fn are_children(&self, ty: Type) -> bool {
		let item = self
			.types
			.collection_item(ty)
			.filter(|_| matches!(ty, Type::Array(_)));
		item.is_some_and(|item| {
			let mut members = self.types.members(&item).iter();
			members.all(|&member| self.types.is_element(member))
		})
	}

	/// The function that implements a primitive for this renderer receives the element, then what
	/// the renderer made of its children.
	pub(crate) fn primitive_body(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		statements: &[usize],
	) -> Option<BlockValue> {
		let declared = &self.declared_types[instance.component];
		let (name, scope) = (declared.name, declared.scope);
		let Rendering::Value(renderer) = instance.rendering else {
			self.primitive_properties(instance.component, statements)?;
			return Some(BlockValue::empty());
		};
		let span = name.span();
		let text = self.text(name);
		let known = self.components.renderers[renderer];
		let output = self.renderer_output(renderer)?;
		let file = self.primitive_file((name, scope), &known)?;
		let export = self.modules.exported_by(file)?;
		let function = self.exported_function(export, export.span())?;
		let element = self.local_value(body, LocalId(0), span)?;
		body.mark_read(LocalId(0));
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let children = Field::find(self.types.fields(id), "children").map(|(position, _)| position);
		let rendered = self.types.array(output);
		let given = children.map(|_| rendered);
		let signature =
			self.implementation_signature(&function, (element.value_type(), given), output, text)?;
		let mut arguments = vec![element.clone()];
		if let Some(position) = children {
			let children = self.field_at(element, id, position, span);
			let children = self.read_property(body, children)?;
			arguments.push(self.rendered_children(body, children, renderer, rendered)?);
		}
		let effects = arguments.iter().fold(Effects::NONE, |effects, argument| {
			effects.then(argument.effects)
		});
		let call = self.invoke(body, &signature, (function, None), arguments, effects, span)?;
		Some(call.into_block())
	}

	/// The file of a renderer for this primitive.
	pub(super) fn primitive_file(
		&mut self,
		(name, scope): (Name, usize),
		renderer: &Renderer,
	) -> Option<usize> {
		let text = self.text(name);
		let file = self.modules.implementation(scope, text, renderer);
		if file.is_none() {
			let extension = match self.modules.is_platform(renderer.file) {
				true => "js",
				false => "fa",
			};
			let message = format!(
				"The program renders `{text}` with `{renderer}`, which has no file for it: add `{text}.{renderer}.{extension}` beside the component, or beside the `render.{extension}` of `{renderer}`",
				renderer = renderer.name
			);
			self.error(codes::MISSING_PRIMITIVE_FILE, message, name.span());
		}
		self.modules.needed(file?)
	}

	/// The signature of the function that implements a primitive, once it is what the renderer needs.
	fn implementation_signature(
		&mut self,
		function: &Value,
		(element, children): (Type, Option<Type>),
		output: Type,
		primitive: &str,
	) -> Option<FunctionType> {
		let Type::Function(id) = function.value_type() else {
			return None;
		};
		let signature = self.types.function(id).clone();
		let mut expected = vec![element];
		expected.extend(children);
		if signature.parameters != expected
			|| signature.result != output
			|| signature.errors != Type::Never
			|| signature.is_async
		{
			let children = match children {
				Some(children) => format!(", children: {}", self.type_name(children)),
				None => String::new(),
			};
			let message = format!(
				"The function that implements `{primitive}` is `(element: {primitive}{children}): {} =>`",
				self.type_name(output)
			);
			self.error(codes::RENDERER_SHAPE, message, function.span());
			return None;
		}
		if signature.contract.access.handles_events() {
			let message = format!(
				"The function that implements `{primitive}` calls one of its event handlers, but no event happens to the value that it gives"
			);
			self.error(codes::RENDERER_SHAPE, message, function.span());
			return None;
		}
		Some(signature)
	}

	fn rendered_children(
		&mut self,
		body: &mut Body<'tree>,
		children: Value,
		renderer: usize,
		output: Type,
	) -> Option<Value> {
		let initial = Value::new(ExpressionKind::Array(Vec::new()), output, children.span());
		self.fold_collection(
			body,
			children,
			initial,
			|checker, body, _, list, child, _| {
				let span = child.span();
				let child = checker.rendered(body, child, renderer)?;
				let push = crate::array_methods::Change::Push;
				let push = push.call(vec![list, child], Type::Void, span);
				Some(Block {
					statements: vec![push.into_statement().0],
					result: None,
				})
			},
		)
	}
}
