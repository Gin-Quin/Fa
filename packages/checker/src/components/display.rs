//! The renderer that displays. An instance on the display is a task, which ends when the instance
//! goes away. `Element.display.fa`, in the standard library, gives each one a number, starts them
//! and orders their elements. See `design/components.md`.

use fa_parser::{Name, SourceSpan};

use super::{Instance, Renderer, Rendering};
use crate::array_methods::Change;
use crate::check::Checker;
use crate::checked::{
	Block, Builtin, Expression, ExpressionKind, Field, FieldMode, FunctionId, FunctionType, Kind,
	LocalId, ObjectId, ObjectPart, Statement, TableKind, Type,
};
use crate::codes;
use crate::names::Home;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::statements::initialize;
use crate::syntax::{self, View};
use crate::values::{BlockValue, CallFact, Effects, Value, Wants};

/// The hidden fields of an element: what tells it apart from the others of its list, then, once it
/// stands for any component, the functions that create its instance and give it to one. Their names
/// are keywords, so no property has them.
const KEY: &str = "for";
const CREATE: &str = "start";
const UPDATE: &str = "state";

/// The local that holds the number of an instance on the display.
const NUMBER: LocalId = LocalId(0);

/// A property of a primitive on the display.
#[derive(Clone, Copy)]
struct Property {
	instance: Instance,
	position: usize,
	name: Name,
	/// What the component receives.
	ty: Type,
	/// The field is the function that writes a mutable property, and not one that computes it.
	is_setter: bool,
}

/// The code of a block that the compiler writes, and the body around it.
pub(crate) type Written<'code, 'tree> = &'code mut dyn FnMut(
	&mut Checker<'tree>,
	&mut Body<'tree>,
	&mut Body<'tree>,
) -> Option<BlockValue>;

impl<'tree> Checker<'tree> {
	pub(super) fn declare_display(&mut self, renderer: Renderer<'tree>) {
		if let Some(known) = &self.components.display {
			let message = format!(
				"The renderer `{}` already displays the components of this program: only one can",
				known.name
			);
			self.error(codes::RENDERER_SHAPE, message, renderer.declaration.span());
			return;
		}
		self.components.display = Some(renderer);
	}

	/// Whether this code is a part of what displays the components: it keeps their event handlers and
	/// their elements, and drops them with the instances.
	pub(crate) fn displays(&self) -> bool {
		let display = self.components.display.as_ref();
		display.is_some_and(|display| self.modules.displays(self.modules.current, display))
	}

	/// Refuses a function of the renderer that receives handlers or elements, in other code: it can
	/// keep them for longer than the component that gives them.
	pub(crate) fn stays_in_renderer(
		&mut self,
		function: FunctionId,
		span: SourceSpan,
	) -> Option<()> {
		let entry = &self.functions[function.0 as usize];
		let display = self.components.display.as_ref();
		let mut received = entry
			.parameters()
			.iter()
			.filter_map(|state| state.value_type);
		if !display.is_some_and(|display| self.modules.displays(entry.scope, display))
			|| self.displays()
			|| !received.any(|ty| self.types.holds_lent(ty))
		{
			return Some(());
		}
		let message = format!(
			"Only the files of the renderer can use `{}`, which receives functions or elements: it could keep them for longer than the component that gives them",
			entry.name
		);
		self.error(codes::LENT_VALUE_KEPT, message, span);
		None
	}

	pub(super) fn element_key(&self) -> Field {
		Field {
			mode: FieldMode::Readonly,
			..Field::new(KEY.to_owned(), Type::String)
		}
	}

	/// The fields of an `Element` when the program displays some.
	pub(super) fn display_fields(&mut self) -> Vec<Field> {
		if self.components.display.is_none() {
			return Vec::new();
		}
		let mut fields = vec![self.element_key()];
		for name in [CREATE, UPDATE] {
			let mut signature = FunctionType {
				is_lent: true,
				parameters: vec![Type::Integer(self.integer())],
				names: vec![Name::default()],
				..FunctionType::of_block(Type::Void)
			};
			let access = std::mem::take(&mut *signature.contract.access);
			*signature.contract.access = access.handling_events();
			fields.push(Field {
				mode: FieldMode::Readonly,
				..Field::new(name.to_owned(), self.add_signature(signature))
			});
		}
		fields
	}

	/// The key of an element that the code writes here.
	pub(crate) fn written_key(&mut self, field: &Field, span: SourceSpan) -> Option<Value> {
		(field.name == KEY).then(|| {
			let key = format!("{:x}", self.generated_identity());
			Value::new(ExpressionKind::String(key), Type::String, span)
		})
	}

	pub(crate) fn element_key_of(&self, element: Value, id: ObjectId) -> Option<Value> {
		let (key, _) = Field::find(self.types.fields(id), KEY)?;
		let span = element.span();
		Some(self.field_at(element, id, key, span))
	}

	/// The elements that a call gives, or that a list takes from a name, belong to this place of the
	/// source: the same ones can stand elsewhere.
	pub(crate) fn placed_elements(
		&mut self,
		body: &mut Body<'tree>,
		mut value: Value,
	) -> Option<Value> {
		let ty = value.value_type();
		let is_list = self.gives_elements(ty);
		if !value.effects.completes
			|| !is_list && !self.is_an_element(ty)
			|| self.mark_awaited(&mut value.expression.clone())
		{
			return Some(value);
		}
		let site = ExpressionKind::String(format!("{:x}/", self.generated_identity()));
		let site = Value::new(site, Type::String, value.span()).expression;
		match is_list {
			true => self.key_elements(body, &mut value.expression, &site)?,
			false => self.key_element(body, &mut value.expression, &site)?,
		}
		Some(value)
	}

	/// Whether the value is an element, or can be one.
	fn is_an_element(&self, ty: Type) -> bool {
		let mut members = self.types.members(&ty).iter();
		members.any(|&member| self.types.is_element(member))
	}

	fn gives_elements(&self, ty: Type) -> bool {
		let item = self.types.collection_item(ty);
		item.is_some_and(|item| self.is_an_element(item))
	}

	/// The same element, or an optional one, whose key begins with this text.
	pub(crate) fn key_element(
		&mut self,
		body: &mut Body<'tree>,
		element: &mut Expression,
		start: &Expression,
	) -> Option<()> {
		let (ty, span) = (element.value_type, element.span);
		let members = self.types.members(&ty).to_vec();
		if !self.is_an_element(ty) {
			return Some(());
		}
		let kind = std::mem::replace(&mut element.kind, ExpressionKind::None);
		let keyed = self.held(
			body,
			Value::new(kind, ty, span),
			span,
			|checker, body, local| {
				let choices = members.iter().map(|&member| {
					let element = Value::new(ExpressionKind::Local(local), member, span);
					let Type::Object(id) = member else {
						return Some((member, element));
					};
					let own = checker.element_key_of(element.clone(), id)?;
					let key = ExpressionKind::Concatenate {
						left: Box::new(start.clone()),
						right: Box::new(own.expression),
					};
					let key = Value::new(key, Type::String, span).expression;
					let count = checker.types.fields(id).len();
					let parts = (0..count).map(|position| {
						let field = checker.field_at(element.clone(), id, position, span);
						let is_key = checker.types.fields(id)[position].name == KEY;
						let field = if is_key {
							key.clone()
						} else {
							field.expression
						};
						ObjectPart::Value(position, field)
					});
					let kind = ExpressionKind::Object(parts.collect());
					Some((member, Value::new(kind, member, span)))
				});
				let choices = choices.collect::<Option<Vec<_>>>()?;
				checker.select_alternative(body, local, choices, ty, span)
			},
		)?;
		*element = keyed.expression;
		Some(())
	}

	/// The same elements, whose keys begin with this text.
	pub(crate) fn key_elements(
		&mut self,
		body: &mut Body<'tree>,
		elements: &mut Expression,
		start: &Expression,
	) -> Option<()> {
		let (ty, span) = (elements.value_type, elements.span);
		if !self.gives_elements(ty) {
			return Some(());
		}
		let kind = std::mem::replace(&mut elements.kind, ExpressionKind::None);
		let source = Value::new(kind, ty, span);
		let initial = Value::new(ExpressionKind::Array(Vec::new()), ty, span);
		let keyed = self.fold_collection(
			body,
			source,
			initial,
			|checker, body, _, list, mut element, _| {
				checker.key_element(body, &mut element.expression, start)?;
				let push = Change::Push.call(vec![list, element], Type::Void, span);
				Some(Block {
					statements: vec![push.into_statement().0],
					result: None,
				})
			},
		)?;
		*elements = keyed.expression;
		Some(())
	}

	/// The same fields, for an element of a known component.
	pub(super) fn display_parts(
		&mut self,
		element: &Value,
		component: usize,
		any: ObjectId,
		parts: &mut Vec<ObjectPart>,
	) -> Option<()> {
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let span = element.span();
		let fields = self.types.fields(any);
		let (create, update) = (parts.len() + 1, parts.len() + 2);
		let functions = (fields[create].value_type, fields[update].value_type);
		let key = self.element_key_of(element.clone(), id)?;
		parts.push(ObjectPart::Value(parts.len(), key.expression));
		let created = self.element_function(element, functions.0, |checker, body, element| {
			let given = checker.give_element(body, component, element)?;
			let mut started = checker.start_instance(body, component, span)?.into_block();
			started.prepend(Statement::Expression(given.expression), given.effects);
			Some(started.into_value(span))
		})?;
		parts.push(ObjectPart::Value(create, created));
		let updated = self.element_function(element, functions.1, |checker, body, element| {
			checker.give_element(body, component, element)
		})?;
		parts.push(ObjectPart::Value(update, updated));
		Some(())
	}

	/// Begins the task of an instance, which has the element with its number.
	fn start_instance(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let instance = Instance {
			component,
			rendering: Rendering::Display,
		};
		let function = FunctionId(self.instance_function(instance) as u32);
		let callee = self.record_call(function, span)?;
		self.events_run(body, &[], span)?;
		let number = self.local_value(body, NUMBER, span)?;
		let kind = ExpressionKind::Call {
			callee,
			arguments: vec![number.expression.clone()],
		};
		let call = Value::new(kind, Type::Void, span);
		let task = self.types.task_type(Type::Void, Type::Never);
		let kind = ExpressionKind::Start {
			call: Box::new(call.expression),
			is_action: false,
		};
		let effects = Effects::effect(false, true);
		let task = Value::new(kind, task, span).called(CallFact::Result(None), effects);
		self.call_manager(body, "begin", vec![number, task], span)
	}

	/// Keeps the element of the instance with this number.
	fn give_element(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		element: Value,
	) -> Option<Value> {
		let span = element.span();
		let table = self.displayed_elements(body, component, span)?;
		let number = self.local_value(body, NUMBER, span)?;
		let mut element = element;
		element.expression.wrap(ExpressionKind::Copy);
		let mut put = self.map_put(table, number, element, span).into_block();
		let result = put.block.result.take();
		let result = result.map(|result| Statement::Expression(*result));
		put.block.statements.extend(result);
		put.value_type = Type::Void;
		Some(put.into_value(span))
	}

	/// The module value that keeps the elements of a component, by the numbers of the instances.
	fn displayed_elements(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		span: SourceSpan,
	) -> Option<Value> {
		let name = match self.components.displayed.get(&component) {
			Some(&name) => name,
			None => {
				let element = self.resolved(component, span)?;
				let number = Type::Integer(self.integer());
				let fields = [number, element].into_iter().enumerate();
				let fields = fields.map(|(position, ty)| Field::new(position.to_string(), ty));
				let pair = Type::Object(self.types.add_object(fields.collect()));
				let ty = self.types.table(pair, TableKind::Map);
				let beside = self.declared_types[component].name;
				let name = self.hidden_value(beside, LocalKind::State, ty)?;
				self.components.displayed.insert(component, name);
				name
			}
		};
		let local = self.module_local(body, name)?;
		self.local_value(body, local, span)
	}

	/// The element of the instance with this number.
	pub(crate) fn displayed_element(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		number: Value,
	) -> Option<Value> {
		let span = number.span();
		let table = self.displayed_elements(body, component, span)?;
		let Type::Table(id) = table.value_type() else {
			return None;
		};
		let (_, element) = self.types.map_pair(id)?;
		let index = self.key_index(table.clone(), number, false, span);
		let entry = Value::array_read(table, None, index, self.types.table_item(id), span);
		Some(entry.field(1, element))
	}

	/// The body of the task of an instance: what the component declares, then the blocks that keep its
	/// tree up to date.
	pub(crate) fn displayed(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		statements: &'tree [usize],
		tree: Option<usize>,
	) -> Option<BlockValue> {
		let span = self.declared_types[component].name.span();
		let instance = Instance {
			component,
			rendering: Rendering::Display,
		};
		let forget = self.forget_at_the_end(body, component, span)?;
		let mut block = self.with_declarations(body, statements, |checker, body| {
			let mut block = BlockValue::empty();
			match tree {
				Some(tree) => {
					block = checker.instance_declarations(body, instance, statements)?;
					checker.follow_tree(body, tree, &mut block)?;
					checker.mount_all(body, statements, &mut block)?;
					checker.declare_instances(body, &mut block.block.statements)?;
				}
				None => checker.primitive_display(body, instance, statements, &mut block)?,
			}
			Some(block)
		})?;
		block.block.statements.insert(0, forget);
		let ticket = Type::Integer(self.integer());
		let ticket = crate::tasks::call(Builtin::TaskTicket, Vec::new(), ticket, span);
		block.push(self.wait_for(body, Builtin::TaskPark, vec![ticket.expression], span));
		block.value_type = Type::Void;
		Some(block)
	}

	/// The `mount` blocks run at the next turn of the instance. Those of its children come first,
	/// and all the elements are in their places then.
	fn mount_all(
		&mut self,
		body: &mut Body<'tree>,
		statements: &[usize],
		block: &mut BlockValue,
	) -> Option<()> {
		let is_mount = |&index: &usize| matches!(syntax::view(self.tree, index), View::Mount);
		let mounts: Vec<_> = statements.iter().copied().filter(is_mount).collect();
		let Some(&first) = mounts.first() else {
			return Some(());
		};
		let span = self.span(first);
		block.push(self.wait_for(body, Builtin::TaskYield, Vec::new(), span));
		self.waited(body, span)?;
		self.events_run(body, &[], span)?;
		for index in mounts {
			self.mount(body, index, block)?;
		}
		Some(())
	}

	fn wait_for(
		&self,
		body: &mut Body,
		builtin: Builtin,
		arguments: Vec<Expression>,
		span: SourceSpan,
	) -> Statement {
		body.waits = true;
		let mut wait = crate::tasks::call(builtin, arguments, Type::Void, span).expression;
		self.mark_awaited(&mut wait);
		Statement::Expression(wait)
	}

	/// The first observer of the instance is the last one to end.
	fn forget_at_the_end(
		&mut self,
		body: &mut Body<'tree>,
		component: usize,
		span: SourceSpan,
	) -> Option<Statement> {
		self.written_watch(body, span, &mut |checker, body, outer| {
			let number = checker.captured(body, outer, NUMBER, span)?;
			let ExpressionKind::Local(number) = number.expression.kind else {
				return None;
			};
			let forget = checker.written_closure(
				body,
				(ReturnRule::NotWritten, "forget", &[]),
				span,
				&mut |checker, body, outer| {
					let number = checker.captured(body, outer, number, span)?;
					let table = checker.displayed_elements(body, component, span)?;
					let given = vec![number.clone()];
					let removed = checker.table_lookup(body, table, "delete", given, span)?;
					let forget = checker.call_manager(body, "forget", vec![number], span)?;
					let mut block = BlockValue::empty();
					block.push(Statement::Expression(removed.expression));
					block.push(Statement::Expression(forget.expression));
					Some(block)
				},
			)?;
			let cleanup = checker.add_signature(FunctionType::of_block(Type::Void));
			let wants = Wants::Result(checker.optional(cleanup));
			Some(checker.typed(body, forget, wants, false)?.into_block())
		})
	}

	/// The tree is computed again when what chooses its elements changes.
	fn follow_tree(
		&mut self,
		body: &mut Body<'tree>,
		tree: usize,
		block: &mut BlockValue,
	) -> Option<()> {
		let span = self.span(tree);
		let expression = self.tree_expression(tree)?;
		let element = self.element()?;
		let computed = self.property_type(element);
		let compute = self.property_value(body, expression, computed)?;
		let local = body.temporary(span, compute.value_type())?;
		block.push(Statement::Declare {
			local,
			value: compute.expression,
		});
		let elements = self.types.array(element);
		let watch = self.written_watch(body, span, &mut |checker, body, outer| {
			let compute = checker.captured(body, outer, local, span)?;
			let root = checker.call_function(body, compute, Vec::new(), span)?;
			let list = ExpressionKind::Array(vec![root.expression]);
			let list = Value::new(list, elements, span);
			checker.give_children(body, outer, list)
		})?;
		block.push(watch);
		Some(())
	}

	/// The instance has these children from now on.
	fn give_children(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		elements: Value,
	) -> Option<BlockValue> {
		let span = elements.span();
		let number = self.captured(body, outer, NUMBER, span)?;
		let sync = self.call_manager(body, "sync", vec![number, elements], span)?;
		Some(sync.into_block())
	}

	/// The functions of the renderer create the element, then follow each property.
	fn primitive_display(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		statements: &'tree [usize],
		block: &mut BlockValue,
	) -> Option<()> {
		let declared = &self.declared_types[instance.component];
		let (primitive, scope) = (declared.name, declared.scope);
		let span = primitive.span();
		let renderer = self.components.display?;
		let file = self.primitive_file((primitive, scope), &renderer)?;
		let integer = Type::Integer(self.integer());
		let destroy = match self.platform_function(file, "destroy", &[integer], true)? {
			Some(destroy) => destroy,
			None => self.manager_function("nothing")?,
		};
		let number = self.local_value(body, NUMBER, span)?;
		let register = self.call_manager(body, "register", vec![number.clone(), destroy], span)?;
		block.push(register.into_statement().0);
		let create = self.platform_function(file, "create", &[integer], false)??;
		let create = self.call_function(body, create, vec![number], span)?;
		block.push(create.into_statement().0);
		for (position, &index) in statements.iter().enumerate() {
			let View::Property {
				name, is_mutable, ..
			} = syntax::view(self.tree, index)
			else {
				return None;
			};
			let text = self.text(name);
			let ty = self.property_of(instance.component, position)?;
			if let Some(handler) = self.types.alternative(ty, Kind::Function) {
				let set = self.platform_function(file, text, &[integer, ty], false)??;
				let property = Property {
					instance,
					position,
					name,
					ty,
					is_setter: false,
				};
				self.follow_handler(body, property, (set, handler), block)?;
				continue;
			}
			block.push(self.property_statement(
				body,
				instance,
				(position, name),
				&mut |_, _, _, value| Some(value),
			)?);
			let local = LocalId(body.locals.len() as u32 - 1);
			if text == "children" {
				self.follow_children(body, file, local, block)?;
				continue;
			}
			let setter = match is_mutable {
				true => Some(self.setter_of(instance.component, name)?),
				false => None,
			};
			let mut parameters = vec![integer, ty];
			parameters.extend(setter.map(|(_, setter)| setter));
			let set = self.platform_function(file, text, &parameters, false)??;
			let writes = match setter {
				Some((position, _)) => {
					Some(self.follow_writes(body, instance, (position, name), block)?)
				}
				None => None,
			};
			let watch = self.written_watch(body, name.span(), &mut |checker, body, outer| {
				let number = checker.captured(body, outer, NUMBER, span)?;
				let mut value = checker.captured(body, outer, local, span)?;
				// The function can change what the property is computed from.
				value.expression.wrap(ExpressionKind::Copy);
				let mut values = vec![number.clone(), value];
				if let Some((position, ty)) = setter {
					let property = Property {
						instance,
						position,
						name,
						ty,
						is_setter: true,
					};
					values.push(checker.platform_handler(property, ty, &number)?);
				}
				let mut set = checker
					.call_function(body, set.clone(), values, span)?
					.into_block();
				if let Some(writes) = writes {
					let writes = checker.captured(body, outer, writes, span)?;
					set.prepend(Statement::Expression(writes.expression), Effects::NONE);
				}
				Some(set)
			})?;
			block.push(watch);
		}
		Some(())
	}

	/// A derived value that changes each time that the platform writes a mutable property.
	fn follow_writes(
		&mut self,
		body: &mut Body<'tree>,
		instance: Instance,
		property: (usize, Name),
		block: &mut BlockValue,
	) -> Option<LocalId> {
		let span = property.1.span();
		let (derived, ty) = self.computed_property(
			body,
			instance,
			property,
			&mut |checker, compute, outer, _| {
				let number = checker.captured(compute, outer, NUMBER, span)?;
				let position = checker.written_position(property.0, span);
				checker.call_manager(compute, "writesOf", vec![number, position], span)
			},
		)?;
		let writes = body.declare("", span, LocalKind::Derived, Some(ty)).ok()?;
		body.mark_read(writes);
		block.push(self.derive(body, writes, derived));
		Some(writes)
	}

	fn written_position(&self, position: usize, span: SourceSpan) -> Value {
		let number = ExpressionKind::Integer((position as i128).into());
		Value::new(number, Type::Integer(self.integer()), span)
	}

	/// The type of what a component receives for the property at this position.
	fn property_of(&self, component: usize, position: usize) -> Option<Type> {
		let Type::Object(element) = self.declared_types[component].known()? else {
			return None;
		};
		let Type::Function(id) = self.types.fields(element)[position].value_type else {
			return None;
		};
		Some(self.types.function(id).result)
	}

	/// The property of the instance with this number, as its element gives it now.
	fn displayed_property(
		&mut self,
		body: &mut Body<'tree>,
		property: Property,
		number: Value,
	) -> Option<Value> {
		let component = property.instance.component;
		let span = number.span();
		let element = self.displayed_element(body, component, number)?;
		let Type::Object(id) = element.value_type() else {
			return None;
		};
		let value = self.field_at(element, id, property.position, span);
		if property.is_setter {
			return Some(value);
		}
		self.read_property(body, value)
	}

	/// The function that the platform receives in place of an event handler, or of another function.
	/// It stays the same, and calls the present one. An event of an ended instance does nothing, and
	/// a function that has to give a value stops the program.
	fn platform_handler(
		&mut self,
		property: Property,
		handler: Type,
		number: &Value,
	) -> Option<Value> {
		let span = number.span();
		let component = property.instance.component;
		let Type::Function(id) = handler else {
			return None;
		};
		let signature = self.types.function(id).clone();
		let function = self.element_function(number, handler, |checker, body, number| {
			let table = checker.displayed_elements(body, component, span)?;
			let index = checker.key_index(table, number.clone(), false, span);
			let is_displayed = checker.key_found(index, span)?;
			let given = checker.displayed_property(body, property, number.clone())?;
			let ty = given.value_type();
			let called = checker.held(body, given, span, |checker, body, local| {
				let mut arguments = Vec::new();
				for position in 0..signature.parameters.len() {
					arguments.push(checker.local_value(body, LocalId(position as u32), span)?);
				}
				let present = Value::new(ExpressionKind::Local(local), handler, span);
				let mut called = checker.call_function(body, present, arguments, span)?;
				if property.is_setter {
					let given = vec![
						number.clone(),
						checker.written_position(property.position, span),
					];
					let wrote = checker.call_manager(body, "wrote", given, span)?;
					let mut both = called.into_block();
					both.push(wrote.into_statement().0);
					called = both.into_value(span);
				}
				if ty == handler {
					return Some(called);
				}
				let nothing = BlockValue::empty().into_value(span);
				let choices = vec![(handler, called), (Type::None, nothing)];
				checker.select_alternative(body, local, choices, Type::Void, span)
			})?;
			if signature.result.has_values() {
				let mut called = called.into_block();
				let shown = Statement::Assert {
					condition: is_displayed.expression,
					text: "the element is on the display".into(),
					span,
				};
				called.prepend(shown, Effects::NONE);
				return Some(called.into_value(span));
			}
			let nothing = BlockValue::empty().into_value(span);
			Some(Value::choice(
				is_displayed,
				called,
				nothing,
				Type::Void,
				span,
			))
		})?;
		Some(Value::new(function.kind, handler, span))
	}

	/// Gives the function to the platform, once, or each time that an optional one comes or goes.
	fn follow_handler(
		&mut self,
		body: &mut Body<'tree>,
		property: Property,
		(set, handler): (Value, Type),
		block: &mut BlockValue,
	) -> Option<()> {
		let span = property.name.span();
		if !property.ty.may_be_none() {
			let number = self.local_value(body, NUMBER, span)?;
			let given = self.platform_handler(property, handler, &number)?;
			let set = self.call_function(body, set, vec![number, given], span)?;
			block.push(set.into_statement().0);
			return Some(());
		}
		block.push(self.property_statement(
			body,
			property.instance,
			(property.position, property.name),
			&mut |checker, compute, _, value| {
				let is_given = checker.held(compute, value, span, |_, _, local| {
					let alternative = Type::None;
					let is_none = ExpressionKind::Is { local, alternative };
					Some(Checker::negation(Value::new(is_none, Type::Boolean, span)))
				})?;
				Some(is_given)
			},
		)?);
		let is_given = LocalId(body.locals.len() as u32 - 1);
		let watch = self.written_watch(body, span, &mut |checker, body, outer| {
			let number = checker.captured(body, outer, NUMBER, span)?;
			let is_given = checker.captured(body, outer, is_given, span)?;
			let given = checker.platform_handler(property, handler, &number)?;
			let none = Value::new(ExpressionKind::None, Type::None, span);
			let given = Value::choice(is_given, given, none, property.ty, span);
			let set = checker.call_function(body, set.clone(), vec![number, given], span)?;
			Some(set.into_block())
		})?;
		block.push(watch);
		Some(())
	}

	/// The instances of the children, then their elements in that of the primitive.
	fn follow_children(
		&mut self,
		body: &mut Body<'tree>,
		file: usize,
		children: LocalId,
		block: &mut BlockValue,
	) -> Option<()> {
		let span = body.local(children)?.name_span;
		let element = self.element()?;
		let elements = self.types.array(element);
		let sync = self.written_watch(body, span, &mut |checker, body, outer| {
			let children = checker.captured(body, outer, children, span)?;
			let mut children = checker.typed(body, children, Wants::Type(elements), false)?;
			// The new instances can report events, which change it.
			children.expression.wrap(ExpressionKind::Copy);
			checker.give_children(body, outer, children)
		})?;
		block.push(sync);
		let integer = Type::Integer(self.integer());
		let before = self.optional(integer);
		let insert = [integer, integer, before];
		let insert = self.platform_function(file, "insert", &insert, false)??;
		let remove = self.platform_function(file, "remove", &[integer, integer], false)??;
		let place = self.written_watch(body, span, &mut |checker, body, outer| {
			let number = checker.captured(body, outer, NUMBER, span)?;
			let values = vec![number, insert.clone(), remove.clone()];
			let place = checker.call_manager(body, "place", values, span)?;
			Some(place.into_block())
		})?;
		block.push(place);
		Some(())
	}

	/// A function that the file of a primitive exports, with these parameters.
	fn platform_function(
		&mut self,
		file: usize,
		name: &str,
		parameters: &[Type],
		is_optional: bool,
	) -> Option<Option<Value>> {
		if self.modules.is_platform(file) {
			return self.function_of_platform(file, name, parameters).map(Some);
		}
		let export = self.modules.exported_by(file)?;
		let span = export.span();
		let scope = self.modules.namespace_scope(export);
		let function = scope.and_then(|scope| self.names.function(Home::Scope(scope), name));
		if function.is_none() && is_optional {
			return Some(None);
		}
		let value = match function {
			Some(function) => Some(self.value_of_function(FunctionId(function as u32), span)?),
			None => None,
		};
		let fits = value.as_ref().is_some_and(|value| {
			let Type::Function(id) = value.value_type() else {
				return false;
			};
			let signature = self.types.function(id);
			let mut given = signature.parameters.iter().zip(parameters);
			signature.parameters.len() == parameters.len()
				&& given.all(|(&expected, &given)| self.types.accepts(expected, given))
				&& signature.result == Type::Void
				&& signature.errors == Type::Never
				&& !signature.is_async
		});
		if !fits {
			let types: Vec<_> = parameters.iter().map(|&ty| self.type_name(ty)).collect();
			let message = format!(
				"The file of a primitive, for a renderer that displays, exports a namespace with a function `{name}` that receives ({}) and gives nothing",
				types.join(", ")
			);
			let written = function.map(|function| self.functions[function].declaration.span());
			self.error(codes::RENDERER_SHAPE, message, written.unwrap_or(span));
			return None;
		}
		Some(value)
	}

	/// A function of `Element.display.fa`.
	pub(crate) fn manager_function(&mut self, name: &str) -> Option<Value> {
		let export = self.modules.display_manager()?;
		let scope = self.modules.namespace_scope(export)?;
		let function = self.names.function(Home::Scope(scope), name)?;
		self.value_of_function(FunctionId(function as u32), export.span())
	}

	pub(super) fn call_manager(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		values: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let function = self.manager_function(name)?;
		self.call_function(body, function, values, span)
	}

	pub(super) fn call_function(
		&mut self,
		body: &mut Body<'tree>,
		function: Value,
		values: Vec<Value>,
		span: SourceSpan,
	) -> Option<Value> {
		let Type::Function(id) = function.value_type() else {
			return None;
		};
		let signature = self.types.function(id).clone();
		let mut effects = function.effects;
		let mut arguments = Vec::new();
		for (value, &expected) in values.into_iter().zip(&signature.parameters) {
			effects = effects.then(value.effects);
			arguments.push(self.typed(body, value, Wants::Type(expected), false)?);
		}
		self.invoke(body, &signature, (function, None), arguments, effects, span)
	}

	/// A value of the body around a block that the compiler writes.
	pub(crate) fn captured(
		&mut self,
		body: &mut Body<'tree>,
		outer: &Body<'tree>,
		source: LocalId,
		span: SourceSpan,
	) -> Option<Value> {
		let known = body.locals.len();
		let local = self.environment(body, outer, source)?;
		self.share_environment(body, outer, known)?;
		self.local_value(body, local, span)
	}

	/// A `watch` block that the compiler writes, held by the scope around it.
	pub(crate) fn written_watch(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
		code: Written<'_, 'tree>,
	) -> Option<Statement> {
		let block = self.written_closure(body, (ReturnRule::Watch, "watch", &[]), span, code)?;
		let ty = self.subscription();
		let kind = ExpressionKind::Watch(Box::new(block.expression));
		let local = body.temporary(span, ty)?;
		let watch = Value::new(kind, ty, span);
		Some(initialize(self, body, local, watch, None).0)
	}

	/// `@display(element, show)`, which only the function of the renderer that displays can write.
	pub(super) fn display_call(
		&mut self,
		body: &mut Body<'tree>,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		let file = self.modules.file();
		if !(self.components.display.as_ref()).is_some_and(|display| display.file == file) {
			let message = "Only the exported function of `render.fa`, in the folder of a renderer, can write `@display`";
			self.error(codes::RENDERER_SHAPE, message, span);
			return None;
		}
		let run = self.manager_function("run")?;
		self.indirect_call(body, run, arguments, span)
	}

	/// What `Element.display.fa` does with an element or with a task.
	pub(super) fn manager_call(
		&mut self,
		body: &mut Body<'tree>,
		name: &str,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<Value> {
		if !self
			.modules
			.is_standard(self.modules.file(), "ui/Element.display")
		{
			let message = format!("Only the standard library can write `{name}`");
			self.error(codes::RENDERER_SHAPE, message, span);
			return None;
		}
		let mut values = Vec::new();
		for &argument in arguments {
			values.push(self.value(body, argument, Wants::Value)?);
		}
		let mut values = values.into_iter();
		match name {
			"@displayBegin" => {
				let values = values.map(|value| value.expression).collect();
				let begin = Builtin::TaskBegin;
				Some(crate::tasks::call(begin, values, Type::Void, span))
			}
			_ => {
				let name = match name {
					"@displayKey" => KEY,
					"@displayCreate" => CREATE,
					_ => UPDATE,
				};
				let element = values.next()?;
				let Type::Object(id) = element.value_type() else {
					return None;
				};
				let (position, _) = Field::find(self.types.fields(id), name)?;
				let field = self.field_at(element, id, position, span);
				match name {
					KEY => Some(field),
					_ => self.call_function(body, field, values.collect(), span),
				}
			}
		}
	}
}
