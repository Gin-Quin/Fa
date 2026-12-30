//! The data type of a result does not say where it lives. Keep the
//! owner symbolic until all arguments have been evaluated and bound.

use fa_parser::SourceSpan;

use super::{Access, Root, Step, Term};
use crate::check::Checker;
use crate::checked::{
	Expression, ExpressionKind, IndexInput, LocalId, ModuleId, ObjectId, PathStep, Returned,
	Selection, Statement, Type,
};
use crate::codes;
use crate::generics::Instances;
use crate::iteration::place;
use crate::scopes::Body;
use crate::syntax::{self, View};
use crate::values::{Value, Wants};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Owner {
	pub(super) root: Root,
	pub(super) steps: Vec<Step>,
	pub(super) selection: Selection,
}

/// What a default names, or a field of it.
#[derive(Clone)]
pub(crate) struct NamedPlace {
	pub(super) root: PlaceRoot,
	pub(super) fields: Vec<(ObjectId, usize)>,
}

#[derive(Clone)]
pub(super) enum PlaceRoot {
	Parameter(usize),
	Module(ModuleId),
	/// A local of the body that declares the function.
	Around(Instances),
}

/// A path below the declared owner. A checked body can provide more
/// precise information than the function type alone, even across imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Projection {
	Index(Type, Option<Term>),
	/// An element of a pool that the call adds.
	Added(Type),
	View(Type),
	Field(Type, usize),
	/// The rest of the path has no name that a caller could compare.
	Within,
}

impl Access {
	pub(crate) fn returned(&self) -> Option<Selection> {
		self.result.as_ref().map(|r| r.selection)
	}

	pub(crate) fn returns_from(&self, position: usize) -> bool {
		self.result
			.as_ref()
			.is_some_and(|r| r.root == Root::Parameter(position))
	}
}

impl<'tree> Checker<'tree> {
	pub(crate) fn return_type(
		&mut self,
		body: &mut Body<'tree>,
		annotation: usize,
	) -> Option<Type> {
		let (inner, optional) = match syntax::view(self.tree, annotation) {
			View::Optional(inner) => (inner, true),
			_ => (annotation, false),
		};
		let Some((written, path)) = syntax::reference_type(self.tree, inner) else {
			return self.written_in(body, annotation, true);
		};
		let item = self.written_in(body, written, false)?;
		let span = self.span(path);
		let Some((root, _, steps)) = self.signature_path(body, path, false) else {
			self.error(
				codes::RETURN_OWNER,
				"A returned reference needs a collection owned by a parameter or a module",
				span,
			);
			return None;
		};
		let local = match root {
			Root::Requirement(_) | Root::Events => {
				self.error(
					codes::RETURN_OWNER,
					"Return a reference in an explicit parameter or a module value",
					span,
				);
				return None;
			}
			Root::Parameter(i) => LocalId(i as u32),
			Root::Module(name) => self.module_local(body, name)?,
		};
		let owner = self.owner_expression((local, body.local(local)?.value_type?), &steps, span)?;
		if !matches!(
			owner.value_type,
			Type::Array(_) | Type::Table(_) | Type::String
		) {
			self.error(
				codes::RETURN_OWNER,
				"Name the collection owning the returned place after `in`",
				span,
			);
			return None;
		}
		let selection = Selection {
			owner: owner.value_type,
			item,
			optional,
		};
		let selection = self.stored_selection(selection, false, self.span(annotation))?;
		body.access.returned = Some(Box::new(Returned { owner, selection }));
		body.access.interface.result = Some(Owner {
			root,
			steps,
			selection,
		});
		Some(if optional { self.optional(item) } else { item })
	}

	pub(crate) fn wrapper_result(
		&mut self,
		body: &mut Body<'tree>,
		span: SourceSpan,
	) -> Option<()> {
		self.wrapper_dependencies(body, span)?;
		let Some(result) = body.access.interface.result.clone() else {
			return Some(());
		};
		let local = match result.root {
			Root::Requirement(_) | Root::Events => return None,
			Root::Parameter(i) => LocalId(i as u32),
			Root::Module(name) => self.module_local(body, name)?,
		};
		let ty = body.local(local)?.value_type?;
		let owner = self.owner_expression((local, ty), &result.steps, span)?;
		body.access.returned = Some(Box::new(Returned {
			owner,
			selection: result.selection,
		}));
		Some(())
	}

	fn owner_expression(
		&mut self,
		(local, value_type): (LocalId, Type),
		steps: &[Step],
		span: SourceSpan,
	) -> Option<Expression> {
		let mut owner = Expression {
			kind: ExpressionKind::Local(local),
			value_type,
			span,
		};
		for step in steps {
			let value_type = self.step_type(owner.value_type, step)?;
			let kind = match (owner.value_type, step) {
				(Type::Object(id), Step::Field(name)) => {
					let field = self.types.fields(id).iter().position(|f| f.name == *name)?;
					ExpressionKind::Field {
						object: Box::new(owner),
						field,
					}
				}
				_ => {
					self.error(
						codes::RETURN_OWNER,
						"Name one collection as the owner of the returned place",
						span,
					);
					return None;
				}
			};
			owner = Expression {
				kind,
				value_type,
				span,
			};
		}
		Some(owner)
	}

	pub(crate) fn check_return_owner(&mut self, body: &mut Body, value: &Value) -> Option<()> {
		let Some(result) = &body.access.returned else {
			return Some(());
		};
		if result.selection.optional && matches!(value.expression.kind, ExpressionKind::None) {
			return Some(());
		}
		let mut prefix = Vec::new();
		let owner = place(&result.owner, Some(&mut prefix))?;
		let mut path = Vec::new();
		if let Some(local) = place(&value.expression, Some(&mut path))
			&& body.proves_owner(&self.types, owner, &prefix, local, &path)
		{
			let selection = result.selection;
			self.check_stored_type(body, value, (local, &path), selection)?;
			let (_, paths) = body.expand_paths(&self.types, local, &path);
			for path in paths {
				let owner = crate::references::owner_path(&path)?;
				Self::project_result(body, &path[owner.len()..]);
			}
			return Some(());
		}
		self.error(
			codes::WRONG_OWNER,
			"Return an element of the collection named after `in`, or a place inside that element",
			value.span(),
		);
		None
	}

	fn project_result(body: &mut Body, path: &[PathStep]) {
		let mut projection = Vec::new();
		for step in path {
			projection.push(match step {
				PathStep::View(ty, _) => Projection::View(*ty),
				PathStep::Index(ty, index) if ty.is_pool() => {
					match body.facts.references.is_added(index) {
						true => Projection::Added(*ty),
						false => Projection::Index(*ty, None),
					}
				}
				PathStep::Index(ty, index) => {
					Projection::Index(*ty, Term::of(body, &index.operand))
				}
				PathStep::Field(ty, position) => Projection::Field(*ty, *position),
				PathStep::Shared(_) | PathStep::Within => Projection::Within,
			});
			if projection.last() == Some(&Projection::Within) {
				break;
			}
		}
		if !body.access.interface.projections.contains(&projection) {
			body.access.interface.projections.push(projection);
		}
	}

	/// A default that designates a place lends it, like the same argument written in the
	/// call. The caller can name a field. The default itself selects an item.
	pub(crate) fn default_place(
		&mut self,
		body: &mut Body<'tree>,
		value: &Value,
		patterns: &[Statement],
	) -> Option<NamedPlace> {
		let mut path = Vec::new();
		let mut local = place(&value.expression, Some(&mut path))?;
		// A name of a pattern stands for a part of its argument.
		while let Some(part) = patterns.iter().find_map(|binding| match binding {
			Statement::Declare { local: name, value } if *name == local => Some(value),
			_ => None,
		}) {
			let mut above = Vec::new();
			local = place(part, Some(&mut above))?;
			path.splice(..0, above);
		}
		let (local, paths) = body.expand_paths(&self.types, local, &path);
		let [path] = paths.as_slice() else {
			return None;
		};
		let root = self.named_root(body, local)?;
		if matches!(root, Root::Requirement(_)) {
			return None;
		}
		let fields = path
			.iter()
			.map_while(|step| match step {
				PathStep::Field(Type::Object(object), field) => Some((*object, *field)),
				_ => None,
			})
			.collect::<Vec<_>>();
		let (named, rest) = path.split_at(fields.len());
		if rest.is_empty() {
			let root = match root {
				Root::Parameter(position) => PlaceRoot::Parameter(position),
				Root::Module(_) => {
					let mut modules = body.modules.iter();
					let &(_, id) = modules.find(|(module, _)| *module == local)?;
					PlaceRoot::Module(id)
				}
				Root::Requirement(_) | Root::Events => return None,
			};
			return Some(NamedPlace { root, fields });
		}
		if !self.lends_place(value) {
			return None;
		}
		let steps = self.written_path(body, named);
		let owner = self.owner_expression(
			(local, body.local(local)?.value_type?),
			&steps,
			value.span(),
		)?;
		let selection = Selection {
			owner: owner.value_type,
			item: self.without_none(value.value_type())?,
			optional: value.value_type().may_be_none(),
		};
		Self::project_result(body, rest);
		body.access.returned = Some(Box::new(Returned { owner, selection }));
		body.access.interface.result = Some(Owner {
			root,
			steps,
			selection,
		});
		None
	}

	/// The place around a local function that a default names, when the caller lends it.
	pub(crate) fn captured_place(
		&mut self,
		outer: &Body<'tree>,
		instances: &Instances,
		default: usize,
		ty: Type,
	) -> Option<NamedPlace> {
		if !self.types.has_places(ty) && !self.types.is_callback(ty) {
			return None;
		}
		let mut trial = outer.clone();
		let value = self
			.rehearse(|checker| checker.borrowed_argument(&mut trial, default, Wants::Type(ty)))?;
		let mut path = Vec::new();
		let local = place(&value.expression, Some(&mut path))?;
		let fields = path.iter().map(|step| match step {
			PathStep::Field(Type::Object(object), field) => Some((*object, *field)),
			_ => None,
		});
		let fields = fields.collect::<Option<_>>()?;
		let root = Value::new(
			ExpressionKind::Local(local),
			trial.local(local)?.value_type?,
			value.span(),
		);
		self.lend_around(instances, root)?;
		Some(NamedPlace {
			fields,
			..NamedPlace::around(instances.clone())
		})
	}

	/// The place that an omitted argument lends, among the `locals` of the arguments before it.
	pub(crate) fn supplied_place(
		&mut self,
		body: &mut Body<'tree>,
		named: &NamedPlace,
		locals: &[Option<LocalId>],
		span: SourceSpan,
	) -> Option<Value> {
		let local = match &named.root {
			PlaceRoot::Parameter(position) => locals[*position]?,
			PlaceRoot::Module(id) => self.module_at(body, *id)?,
			PlaceRoot::Around(instances) => self.lent_local(body, instances, span)?,
		};
		let place = self.local_value(body, local, span)?;
		named
			.fields
			.iter()
			.try_fold(place, |place, &(object, field)| {
				self.observed_field(body, self.field_at(place, object, field, span))
			})
	}

	/// All visible arguments have slots at this point. Only the call is
	/// evaluated at the index position. The base reuses the owner's slot.
	pub(crate) fn returned_call(
		&mut self,
		body: &mut Body<'tree>,
		access: &Access,
		mut call: Value,
	) -> Option<Value> {
		let Some(result) = &access.result else {
			return Some(call);
		};
		let span = call.span();
		let (local, ty, temporary) = match result.root {
			Root::Requirement(_) | Root::Events => return None,
			Root::Module(name) => {
				let local = self.module_local(body, name)?;
				(local, body.local(local)?.value_type?, false)
			}
			Root::Parameter(position) => {
				let mut inner = &call.expression;
				while let ExpressionKind::Sequence(block) = &inner.kind {
					inner = block.result.as_ref()?;
				}
				let (ExpressionKind::Call { arguments, .. }
				| ExpressionKind::IndirectCall { arguments, .. }) = &inner.kind
				else {
					return None;
				};
				let arg = arguments.get(position)?;
				let ExpressionKind::Local(local) = arg.kind else {
					self.error(
						codes::EXPECTED_PLACE,
						"Bind the collection before using it as a reference owner",
						arg.span,
					);
					return None;
				};
				let temporary = body.local(local)?.name.is_empty()
					&& !body.facts.references.contains(local)
					&& !body.modules.iter().any(|&(slot, _)| slot == local);
				// A test can leave one alternative of a union in this place.
				(local, arg.value_type, temporary)
			}
		};
		let owner = self.owner_expression((local, ty), &result.steps, span)?;
		let designated = result.selection.owner;
		if !self.types.same_storage(owner.value_type, designated) {
			self.error(
				codes::REFERENCE_TYPE,
				format!(
					"The result refers to a place in {}, but the argument holds {}",
					self.describe(designated),
					self.describe(owner.value_type)
				),
				span,
			);
			return None;
		}
		let argument = |i: usize| {
			let mut expr = &call.expression;
			while let ExpressionKind::Sequence(block) = &expr.kind {
				expr = block.result.as_deref()?;
			}
			let (ExpressionKind::Call { arguments, .. }
			| ExpressionKind::IndirectCall { arguments, .. }) = &expr.kind
			else {
				return None;
			};
			Some(arguments.get(i)?.kind.clone())
		};
		let mut path = Vec::new();
		if let Some(first) = access.projections.first() {
			for (i, p) in first.iter().enumerate() {
				let exact = access
					.projections
					.iter()
					.all(|other| other.get(i) == Some(p));
				let key = |kind| {
					Box::new(Expression {
						kind,
						value_type: Type::Integer(self.integer()),
						span,
					})
				};
				path.push(match p {
					Projection::Field(ty, n) if exact => PathStep::Field(*ty, *n),
					Projection::View(ty) => PathStep::View(*ty, key(ExpressionKind::Local(local))),
					Projection::Added(ty) if exact => {
						let operand = *key(ExpressionKind::Local(local));
						let facts = body.facts.references.added();
						PathStep::Index(*ty, Box::new(crate::checked::Index { operand, facts }))
					}
					Projection::Added(ty) => PathStep::Index(
						*ty,
						crate::checked::Index::plain(*key(ExpressionKind::Local(local))),
					),
					Projection::Index(ty, term) => {
						let kind = term
							.as_ref()
							.filter(|_| exact)
							.and_then(|t| t.instantiate(body, argument))
							.unwrap_or(ExpressionKind::Local(local));
						PathStep::Index(*ty, crate::checked::Index::plain(*key(kind)))
					}
					_ => PathStep::Within,
				});
				if path.last() == Some(&PathStep::Within) {
					break;
				}
			}
			if path.len() == first.len()
				&& path.last() != Some(&PathStep::Within)
				&& access
					.projections
					.iter()
					.any(|other| other.len() > first.len())
			{
				path.push(PathStep::Within);
			}
		} else if result.selection.owner == result.selection.item {
			path.push(PathStep::View(owner.value_type, Box::new(owner.clone())));
		} else {
			let entry = crate::checked::Index::plain(call.expression.clone());
			path.push(PathStep::Index(owner.value_type, entry));
			path.extend(self.types.entry_steps(result.selection));
		}
		let value_type = call.value_type();
		call.expression = Expression {
			kind: ExpressionKind::Index {
				array: Box::new(owner),
				input: Some(IndexInput::Returned {
					selection: Box::new(result.selection),
					temporary,
					path: path.into_boxed_slice(),
				}),
				index: crate::checked::Index::plain(call.expression),
			},
			value_type,
			span,
		};
		Some(call)
	}
}
