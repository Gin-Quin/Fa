//! The representation erases some source distinctions, including the
//! capacity of an inline array. Keep their types and exact diagnostic
//! locations alongside the IR until ownership has been decided.

use fa_checker::SourceSpan;
use fa_checker::checked::{Category, Expression, ExpressionKind, ObjectPart, Type, Types};
use fa_ir::{Function, LocalId, Operand, Place, Statement, Value};

#[derive(Clone, Copy)]
pub(super) struct Source {
	pub span: SourceSpan,
	pub ty: Type,
}

impl From<&Expression> for Source {
	fn from(value: &Expression) -> Self {
		Self {
			span: value.span,
			ty: value.value_type,
		}
	}
}

#[derive(Clone, Default)]
pub(crate) struct Site {
	pub(super) source: Option<Source>,
	inputs: Vec<Source>,
	pub(super) ends: Vec<LocalId>,
	pub(super) replaced: Option<Type>,
	pub(super) put: Option<Type>,
	pub(super) omitted: Vec<(fa_ir::Place, Type, Type)>,
	/// The type of the called value says that the function only changes its arguments.
	pub(super) changes_arguments: bool,
}

impl Site {
	/// The same source, for a statement that the ownership pass adds beside this one.
	pub(super) fn beside(&self) -> Self {
		Self {
			source: self.source,
			..Self::default()
		}
	}

	pub(super) fn span(&self) -> SourceSpan {
		self.source
			.map_or(SourceSpan::new(0, 0), |source| source.span)
	}
	/// The result of the task that the statement can start.
	pub(super) fn started(&self, types: &Types) -> Option<Type> {
		match self.source?.ty {
			Type::Task(id) => Some(types.task(id).result),
			_ => None,
		}
	}

	pub(super) fn input(&self, index: usize) -> Option<Source> {
		self.inputs.get(index).copied().or(self.source)
	}

	fn at(value: &Expression, types: &Types) -> Self {
		use ExpressionKind::*;
		let inputs = match &value.kind {
			Array(items)
			| Call {
				arguments: items, ..
			}
			| IndirectCall {
				arguments: items, ..
			} => items.iter().map(Source::from).collect(),
			Object(parts) => {
				let mut values = Vec::new();
				for part in parts {
					match part {
						ObjectPart::Value(index, field)
						| ObjectPart::ConfigurationDefault(index, field) => {
							values.push((*index, Source::from(field)))
						}
						ObjectPart::Spread { source, fields, .. } => {
							values.extend(fields.iter().map(|(_, i)| {
								// A spread requests a copy of each selected field.
								// The source's own destructor is not among them.
								let ty = if let Type::Object(object) = value.value_type {
									types.fields(object)[*i].value_type
								} else {
									source.value_type
								};
								(
									*i,
									Source {
										ty,
										span: source.span,
									},
								)
							}));
						}
					}
				}
				values.sort_by_key(|(index, _)| *index);
				values.into_iter().map(|(_, source)| source).collect()
			}
			Tag(_, Some(data)) | Copy(data) | StoreItems(data) | Throw(data) => {
				vec![Source::from(data.as_ref())]
			}
			Await(call) => return Self::at(call, types),
			Start { call, .. } => Self::at(call, types).inputs,
			_ => Vec::new(),
		};
		let changes_arguments = match &value.kind {
			IndirectCall { callee, .. } => matches!(callee.value_type, Type::Function(id)
				if !types.function(id).changes_outside()),
			_ => false,
		};
		Self {
			source: Some(value.into()),
			inputs,
			changes_arguments,
			..Self::default()
		}
	}
}

#[derive(Default)]
pub(crate) struct Notes {
	/// The builder emits the children of each statement first.
	pub(super) statements: Vec<Site>,
	pub(super) result: Option<Type>,
	pub(super) transferred: Vec<bool>,
	/// The locals that a task may use. Their end needs a statement when the block goes on.
	pub(super) lent: Vec<bool>,
	pub(crate) locals: Vec<Type>,
	pub(super) temporary: Vec<bool>,
	/// Sources consumed by a collection operation even when the loop
	/// over their items only reads the temporary itself.
	pub(crate) item_sources: Vec<LocalId>,
	/// Anonymous guarded reads. An explicit `use` always stays a borrow.
	pub(crate) lookups: Vec<LocalId>,
	/// The closures of local functions. The checker proved that a call
	/// given one of them does not store it.
	pub(crate) direct: Vec<LocalId>,
	/// What a component declares. An element can use it after the code that gave it a function.
	pub(crate) lasting: Vec<LocalId>,
	/// The places of constants: a use that takes the value takes a copy.
	pub(crate) constants: Vec<LocalId>,
	/// Generated declarations with no checked binding last one statement.
	short: Vec<bool>,
	ends: Vec<Option<usize>>,
	/// Anonymous values that a block keeps to its end, with the temporaries they show.
	pub(crate) providers: Vec<LocalId>,
	current: Site,
	/// See [`fa_checker::checked::Function::asked_at`].
	pub(super) asked_at: Option<SourceSpan>,
}

impl Notes {
	pub(crate) fn new(result: Option<Type>, asked_at: Option<SourceSpan>) -> Self {
		Self {
			result,
			asked_at,
			..Self::default()
		}
	}

	/// A lookup used as an owned value expands from one borrow to a
	/// declaration, an assignment and a branch. Keep the end of each
	/// temporary at the same source statement.
	pub(super) fn expand_lookups(&mut self, positions: &[usize]) {
		let mut expanded = Vec::with_capacity(self.statements.len() + positions.len() * 2);
		let mut positions = positions.iter().peekable();
		let mut ends = Vec::with_capacity(self.statements.len());
		for (i, site) in self.statements.drain(..).enumerate() {
			if positions.next_if_eq(&&i).is_some() {
				expanded.extend([site.clone(), site.clone()]);
			}
			ends.push(expanded.len());
			expanded.push(site);
		}
		for end in self.ends.iter_mut().flatten() {
			*end = ends[*end];
		}
		self.statements = expanded;
	}

	pub(crate) fn ty(&self, local: LocalId) -> Type {
		self.locals[local.index()]
	}
	pub(crate) fn enter(&mut self, types: &Types, value: &Expression) -> Site {
		let mut site = Site::at(value, types);
		if let Some(span) = self.asked_at {
			let sources = site.source.iter_mut().chain(&mut site.inputs);
			sources.for_each(|source| source.span = span);
		}
		std::mem::replace(&mut self.current, site)
	}

	/// A closure stands for its captures.
	pub(crate) fn enter_captures(&mut self, types: Vec<Type>) -> Site {
		let previous = self.current.clone();
		self.current.inputs.clear();
		self.capture(types);
		previous
	}

	/// The function that the statement calls receives its captures first.
	pub(crate) fn capture(&mut self, types: Vec<Type>) {
		let span = self.current.span();
		let captures = types.into_iter().map(|ty| Source { span, ty });
		self.current.inputs.splice(0..0, captures);
	}

	pub(crate) fn leave(&mut self, previous: Site) {
		self.current = previous;
	}

	pub(crate) fn emit(&mut self, statement: &Statement) {
		let mut site = self.current.clone();
		if matches!(
			statement,
			Statement::Return(_)
				| Statement::Assign {
					value: fa_ir::Value::Use(_),
					..
				}
		) {
			site.inputs.clear();
		}
		self.statements.push(site);
	}

	pub(crate) fn put(&mut self, table: Type, item: &Expression) {
		let span = self.asked_at.unwrap_or(item.span);
		let source = |ty| Source { span, ty };
		let site = self.statements.last_mut().unwrap();
		site.put = Some(table);
		site.inputs = vec![source(table), source(item.value_type)];
	}

	pub(crate) fn replacement(&mut self, ty: Type) {
		self.statements.last_mut().unwrap().replaced = Some(ty);
	}

	/// A name introduced to order operands lasts to the end of the source
	/// statement, just like a temporary introduced during lowering.
	pub(crate) fn prepare(&mut self, statements: &[Statement]) {
		for statement in statements {
			if let Statement::Declare { local, .. }
			| Statement::Borrow { local, .. }
			| Statement::Resolve {
				local,
				rebind: false,
				..
			} = statement
			{
				let i = local.index();
				self.short[i] |= self.temporary[i];
			}
		}
	}

	/// A source block may be flattened into a larger IR block. Retain its
	/// lexical end as well as the end of each statement's temporaries.
	pub(crate) fn end(&mut self, statements: &[Statement], scope: bool, keep: Option<LocalId>) {
		for statement in statements {
			let local = match statement {
				Statement::Declare { local, .. }
				| Statement::Borrow { local, .. }
				| Statement::Resolve {
					local,
					rebind: false,
					..
				} => *local,
				_ => continue,
			};
			let i = local.index();
			if (scope || self.short[i]) && keep != Some(local) {
				self.ends[i].get_or_insert(self.statements.len() - 1);
			}
		}
	}

	/// A hidden binding can borrow a temporary through a field, a lookup,
	/// or a returned selection. Keep the owner to the end of that binding.
	/// A missing end means that the enclosing IR block runs the cleanup.
	pub(super) fn lifetimes(
		&mut self,
		types: &Types,
		function: &Function,
		flow: &super::Flow,
		places: &super::Places,
	) {
		for (alias, root) in places.aliases() {
			let i = root.index();
			// A nested binding (in particular an iteration item) is gone
			// on every exit of its own IR block. Only a sibling declaration
			// can extend a temporary beyond its statement.
			if self.temporary[i] && flow.depth[alias.index()] == flow.depth[i] {
				self.ends[i] = self.ends[i]
					.zip(self.ends[alias.index()])
					.map(|(a, b)| a.max(b));
			}
		}
		self.keep_provided(types, flow, places);
		self.lent = self.lent(types, function, flow, places);
		for statement in flow.steps.iter().rev() {
			if let Statement::Declare { local, .. } = statement
				&& let Some(end) = self.ends[local.index()]
				&& (types.ownership(self.ty(*local)) == Category::Unique
					|| self.lent[local.index()])
			{
				self.statements[end].ends.push(*local);
			}
		}
	}

	/// The locals that a task may use: those that a call receives in code with tasks.
	fn lent(
		&self,
		types: &Types,
		function: &Function,
		flow: &super::Flow,
		places: &super::Places,
	) -> Vec<bool> {
		let mut lent = vec![false; self.locals.len()];
		if !self.locals.iter().any(|&ty| types.holds_task(ty)) {
			return lent;
		}
		for step in &flow.steps {
			let is_closure = matches!(super::value(step), Some(Value::Closure(..)));
			if is_closure || super::called(step).is_some() {
				for input in step.inputs() {
					let Some(place) = input.place() else { continue };
					let owner = places.resolve(place).local;
					let declared = function.local(owner);
					let is_used = is_closure
						|| matches!(input, Operand::Borrow(_))
						|| !declared.value_type.is_scalar();
					lent[owner.index()] |= is_used && !declared.is_static;
				}
			}
		}
		lent
	}

	/// A branch gives a copy of the fields that the block needs, not an alias of their owner.
	fn keep_provided(&mut self, types: &Types, flow: &super::Flow, places: &super::Places) {
		let mut kept = std::mem::take(&mut self.providers);
		for statement in flow.steps.iter().rev() {
			let (Statement::Assign {
				place: Place { local, .. },
				value: Value::Use(Operand::Place(source) | Operand::Copy(source)),
			}
			| Statement::Declare {
				local,
				value: Some(Value::Use(Operand::Place(source) | Operand::Copy(source))),
			}) = statement
			else {
				continue;
			};
			let owner = places.resolve(source).local;
			if kept.contains(local)
				&& self.temporary[owner.index()]
				&& types.ownership(self.ty(*local)) != Category::Unique
			{
				self.ends[owner.index()] = self.ends[local.index()];
				kept.push(owner);
			}
		}
	}

	pub(crate) fn local(&mut self, id: LocalId, ty: Type, temporary: bool, short: bool) {
		debug_assert_eq!(id.index(), self.locals.len());
		self.locals.push(ty);
		self.temporary.push(temporary);
		self.short.push(short);
		self.ends.push(None);
	}
}
