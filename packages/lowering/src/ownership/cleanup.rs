//! Insert destruction only after ownership transfers have been decided.
//! A registration is reached after a successful declaration. It also
//! covers exceptional exits, including a failure in a later initializer.
//! Explicit conditional drops mark the earlier ends of flattened scopes.

use std::mem;
use std::sync::Arc;

use fa_checker::checked::{Category, Cleanup, Field, ObjectId, Type, Types};
use fa_checker::identity;
use fa_ir::{
	BinaryOperator, Block, Builtin, Call, Callee, Constant, Function, FunctionId, Label, Layouts,
	LengthUse, Local, LocalId, Operand, Ownership, PathStep, Place, Range, Statement,
	UnaryOperator, Value,
};
use rustc_hash::FxHashMap as HashMap;

use super::notes::{Destruction, Notes, Site};
use crate::assembly::{Assembly, Piece};
use crate::{binary, types, unary};

pub(super) fn insert(assembly: &mut Assembly, notes: &mut [Option<Notes>], types: &Types) {
	if !types.has_destructors() {
		return;
	}
	let program = &mut assembly.program;
	let mut plans = Plans {
		types,
		layouts: &program.layouts,
		base: program.functions.len(),
		ids: HashMap::default(),
		puts: HashMap::default(),
		pending: Vec::new(),
		sites: Vec::new(),
	};
	let tests = program.tests.iter().map(|test| test.function);
	let roots: Vec<_> = tests.chain([program.entry]).collect();
	for (index, (function, notes)) in program.functions.iter_mut().zip(notes).enumerate() {
		let Some(notes) = notes else { continue };
		let mut destructors: Vec<_> = notes
			.locals
			.iter()
			.copied()
			.enumerate()
			.map(|(i, ty)| {
				if notes.transferred[i] {
					None
				} else if notes.reversed.contains(&LocalId(i as u32)) {
					plans.reserve(ty, None, true)
				} else {
					plans.destructor(ty)
				}
			})
			.collect();
		// A narrower type can take the last owner and still leave its resources behind.
		if destructors.iter().all(Option::is_none)
			&& !notes.lent.contains(&true)
			&& (notes.statements.iter())
				.all(|site| site.destruction().omitted.is_empty() && site.started(types).is_none())
		{
			continue;
		}
		for (destructor, local) in destructors.iter_mut().zip(&function.locals) {
			if local.ownership != Ownership::Owned {
				*destructor = None;
			}
		}
		for statement in &function.body.statements {
			if let Statement::Declare {
				local,
				value: Some(Value::Module(_)),
			} = statement
			{
				// Only the entry owns a module binding.
				destructors[local.index()] = None;
			}
		}
		let function = Arc::make_mut(function);
		let taken = (0..function.parameter_count).filter_map(|position| {
			let local = LocalId(position as u32);
			destructors[position].map(|destructor| Statement::Defer { local, destructor })
		});
		let taken: Vec<_> = taken.collect();
		plans.sites = vec![Site::default(); taken.len()];
		let sites = std::mem::take(&mut notes.statements);
		let ends = Ends {
			destructors: &destructors,
			lent: &notes.lent,
			is_root: roots.contains(&FunctionId(index as u32)),
		};
		plans.block(&mut function.body, ends, &mut sites.into_iter());
		function.body.statements.splice(..0, taken);
		notes.statements = std::mem::take(&mut plans.sites);
	}
	let file = program.functions[program.entry.index()].file.clone();
	// Reserve before expanding. A recursive field can therefore reuse
	// the helper currently being built.
	let mut i = 0;
	while let Some(&helper) = plans.pending.get(i) {
		let (identity, function) = match helper {
			Helper::Destroy(ty, kept, reversed) => {
				let kept_identity = kept.map_or(0, |ty| types.identity(ty));
				let identity = identity(("destroy", types.identity(ty), kept_identity, reversed));
				(identity, plans.helper(ty, kept, reversed, &file))
			}
			Helper::Put(table) => {
				let identity = identity(("put", types.identity(table)));
				(identity, plans.put(table, &file))
			}
		};
		program.functions.push(Arc::new(function));
		assembly.functions.push(Piece::new(identity));
		i += 1;
	}
}

#[derive(Clone, Copy)]
enum Helper {
	Destroy(Type, Option<Type>, bool),
	Put(Type),
}

/// The source type, including its written owner, is the key. Two records
/// with identical IR fields can have completely different finalizers.
struct Plans<'a> {
	types: &'a Types,
	layouts: &'a Layouts,
	base: usize,
	ids: HashMap<(Type, Option<Type>, bool), Option<FunctionId>>,
	puts: HashMap<Type, FunctionId>,
	pending: Vec<Helper>,
	/// The source of each statement of the current function, added ones included.
	sites: Vec<Site>,
}

/// What the end of a local needs.
#[derive(Clone, Copy)]
struct Ends<'a> {
	destructors: &'a [Option<FunctionId>],
	lent: &'a [bool],
	/// The pending `watch` blocks run at the end of the outer scope of an entry or a test, so the
	/// end of a scope inside it stays written.
	is_root: bool,
}

impl Ends<'_> {
	fn has(&self, local: LocalId) -> bool {
		self.destructors[local.index()].is_some() || self.lent[local.index()]
	}
}

impl Plans<'_> {
	fn destructor(&mut self, ty: Type) -> Option<FunctionId> {
		self.remainder(ty, None)
	}

	/// A projection releases just the resources that the destination
	/// omits. Keep the two types in the key, including for recursive
	/// calls, so each pair generates at most one helper.
	fn remainder(&mut self, ty: Type, kept: Option<Type>) -> Option<FunctionId> {
		let kept = kept
			.map(|target| self.types.alternative_for(target, ty).unwrap_or(target))
			.filter(|&target| self.types.ownership(target) != Category::Ordinary);
		self.reserve(ty, kept, false)
	}

	fn reserve(&mut self, ty: Type, kept: Option<Type>, reversed: bool) -> Option<FunctionId> {
		if let Some(id) = self.ids.get(&(ty, kept, reversed)) {
			return *id;
		}
		let id = if self.types.ownership(ty) != Category::Unique
			|| kept.is_some_and(|target| self.types.cleanup_projection(ty, target) == Cleanup::Same)
		{
			None
		} else if let Type::Object(object) = ty
			&& let Some(destroy) = self.types.destructor(ty)
			&& self
				.types
				.fields(object)
				.iter()
				.all(|field| self.types.ownership(field.value_type) != Category::Unique)
		{
			Some(FunctionId(destroy.0))
		} else {
			let id = FunctionId((self.base + self.pending.len()) as u32);
			self.pending.push(Helper::Destroy(ty, kept, reversed));
			Some(id)
		};
		self.ids.insert((ty, kept, reversed), id);
		id
	}

	fn block(&mut self, block: &mut Block, ends: Ends<'_>, sites: &mut std::vec::IntoIter<Site>) {
		let mut statements = mem::take(&mut block.statements).into_iter();
		let out = &mut block.statements;
		// The locals of this block that its end drops, in the order of their declarations.
		let mut kept = Vec::new();
		while let Some(mut statement) = statements.next() {
			match &mut statement {
				Statement::If {
					then_block: first,
					else_block: second,
					..
				}
				| Statement::Catch {
					body: first,
					handler: second,
					..
				} => {
					self.block(first, ends, sites);
					self.block(second, ends, sites);
				}
				Statement::Loop { body, .. } => self.block(body, ends, sites),
				_ => {}
			}
			let site = sites.next().unwrap();
			let before = out.len();
			let Destruction {
				ends: ended,
				replaced,
				omitted,
				..
			} = site.destruction();
			for (place, source, target) in omitted {
				if let Some(destructor) = self.remainder(*source, Some(*target)) {
					out.push(invoke(place.clone(), destructor));
				}
			}
			self.insertion(&mut statement, &site);
			if let Some(result) = site.started(self.types)
				&& let Some(start) = statement.start_mut()
			{
				start.destructor = self.destructor(result);
			}
			if let Statement::Assign { place, .. } = &statement
				&& let Some(ty) = *replaced
				&& let Some(destructor) = self.destructor(ty)
			{
				// Finalize the previous contents without ending the lifetime
				// of the destination. A borrow of the slot survives the store.
				out.push(Statement::Finalize {
					place: place.clone(),
					destructor,
				});
			}
			let declared = match statement {
				Statement::Declare { local, .. } => Some(local),
				_ => None,
			};
			let added = out.len() - before;
			(self.sites).extend(std::iter::repeat_with(|| site.beside()).take(added));
			out.push(statement);
			let after = out.len();
			let destructor = declared.and_then(|local| ends.destructors[local.index()]);
			if let Some((local, destructor)) = declared.zip(destructor) {
				out.push(Statement::Defer { local, destructor });
			}
			kept.extend(declared.filter(|&local| ends.has(local)));
			// The end of the block drops the last registration first.
			let mut last = kept.iter().rev().skip_while(|local| ended.contains(local));
			if ends.is_root
				|| !statements.as_slice().is_empty()
				|| last.any(|local| ended.contains(local))
			{
				for &local in ended.iter().filter(|&&local| ends.has(local)) {
					out.push(Statement::Drop {
						local,
						destructor: ends.destructors[local.index()],
						conditional: true,
					});
				}
				kept.retain(|local| !ended.contains(local));
			}
			let added = out.len() - after;
			let beside = site.beside();
			self.sites.push(site);
			self.sites.extend(std::iter::repeat_n(beside, added));
		}
	}

	/// An insertion in a table of resources also destroys the row that
	/// does not stay. A helper holds both steps.
	fn insertion(&mut self, statement: &mut Statement, site: &Site) {
		let (Statement::Declare {
			value: Some(Value::Call(call)),
			..
		}
		| Statement::Assign {
			value: Value::Call(call),
			..
		}) = statement
		else {
			return;
		};
		if call.callee != Callee::Builtin(Builtin::TablePut) {
			return;
		}
		let Some(table @ Type::Table(_)) = site
			.destruction()
			.put
			.or_else(|| site.input(0).map(|s| s.ty))
		else {
			return;
		};
		if self.types.ownership(table) != Category::Unique {
			return;
		}
		let helper = *self.puts.entry(table).or_insert_with(|| {
			let id = FunctionId((self.base + self.pending.len()) as u32);
			self.pending.push(Helper::Put(table));
			id
		});
		call.callee = Callee::Function(helper);
		call.arguments[0] = Operand::Borrow(call.arguments[0].place().unwrap().clone());
	}

	fn storage(&self, ty: Type) -> fa_ir::Type {
		types::storage(self.types, self.layouts, ty)
	}

	/// A map replaces the old row, a set retains the existing one. In
	/// either case the insert consumes the new row in the caller.
	fn put(&mut self, ty: Type, file: &str) -> Function {
		let Type::Table(id) = ty else { unreachable!() };
		let item = self.types.table_item(id);
		let destructor = self.destructor(item).unwrap();
		let mut locals = vec![
			Local::new("table", Ownership::Mutable, self.storage(ty)),
			Local::new("entry", Ownership::Owned, self.storage(item)),
		];
		let table = LocalId(0);
		let entry = LocalId(1);
		let position = add(&mut locals, fa_ir::Type::Integer(Range::INT53));
		let found = add(&mut locals, fa_ir::Type::Boolean);
		let inserted = add(&mut locals, fa_ir::Type::Boolean);
		let mut key = Place::from(entry);
		let duplicate = if id.is_map() {
			key.push_field(0);
			let mut place = Place::from(table);
			place.path.push(PathStep::Index(read(position)));
			Statement::Finalize { place, destructor }
		} else {
			Statement::Return(Some(Operand::Constant(Constant::Boolean(false))))
		};
		let call = Call::new(
			Callee::Builtin(Builtin::TablePut),
			vec![read(table), Operand::Move(entry.into())],
		);
		let body = Block {
			statements: vec![
				Statement::Defer {
					local: entry,
					destructor,
				},
				Statement::Declare {
					local: position,
					value: Some(binary(
						BinaryOperator::KeyIndex,
						read(table),
						Operand::Place(key),
					)),
				},
				Statement::Declare {
					local: found,
					value: Some(binary(
						BinaryOperator::GreaterOrEqual,
						read(position),
						Operand::Constant(Constant::Integer(0.into())),
					)),
				},
				Statement::If {
					condition: read(found),
					then_block: Block {
						statements: vec![duplicate],
					},
					else_block: Block::default(),
				},
				Statement::Declare {
					local: inserted,
					value: Some(Value::Call(call)),
				},
				Statement::Return(Some(read(inserted))),
			],
		};
		Function {
			name: "%put".to_owned(),
			file: file.to_owned(),
			parameter_count: 2,
			result: fa_ir::Type::Boolean,
			errors: None,
			is_async: false,
			locals,
			body,
			outside: None,
		}
	}

	fn helper(&mut self, ty: Type, kept: Option<Type>, reversed: bool, file: &str) -> Function {
		let shape = self.storage(ty);
		let mut function = Function {
			name: "%cleanup".to_owned(),
			file: file.to_owned(),
			parameter_count: 1,
			result: fa_ir::Type::Void,
			errors: None,
			is_async: false,
			locals: vec![Local::new("value", Ownership::Borrowed, shape.clone())],
			body: Block::default(),
			outside: None,
		};
		let recursive = self.types.contains_recursion(ty);
		let root = Place::from(LocalId(0));
		let out = &mut function.body.statements;
		if kept.is_none()
			&& let Some(id) = self.types.destructor(ty)
		{
			out.push(invoke(root.clone(), FunctionId(id.0)));
		}
		match ty {
			Type::Object(id) => {
				// The last field goes first, like locals. A recursive type
				// already runs its deferred children from the last one.
				let mut fields = self.field_drops(id, kept, recursive);
				if !recursive {
					fields.reverse();
				}
				out.append(&mut fields);
			}
			Type::Tagged(id) => {
				let data = self.types.tagged(id).data().unwrap();
				let retained = kept.and_then(|target| match target {
					Type::Tagged(id) => self.types.tagged(id).data(),
					_ => None,
				});
				if let Some(destructor) = self.remainder(data, retained) {
					out.push(field_drop(0, destructor, recursive));
				}
			}
			Type::Union(id) => {
				for &member in self.types.alternatives(id) {
					let retained =
						kept.and_then(|target| self.types.alternative_for(target, member));
					if let Some(destructor) = self.remainder(member, retained) {
						self.member_drop(&mut function, member, destructor, recursive);
					}
				}
			}
			Type::Table(_) | Type::Array(_) => {
				let item = self.types.collection_item(ty).unwrap();
				let retained = kept.and_then(|target| self.types.collection_item(target));
				if let Some(destructor) = self.remainder(item, retained) {
					collection(&mut function, destructor, recursive, reversed);
				}
			}
			Type::Task(_) | Type::Subscription => {
				let end = match ty {
					Type::Task(_) => Builtin::TaskCancel,
					_ => Builtin::ObserverEnd,
				};
				let handle = vec![Operand::Place(root)];
				out.push(Statement::Call(Call::new(Callee::Builtin(end), handle)));
			}
			_ => unreachable!("only records, members, collections and handles own resources"),
		}
		function
	}

	fn field_drops(
		&mut self,
		object: ObjectId,
		kept: Option<Type>,
		recursive: bool,
	) -> Vec<Statement> {
		let types = self.types;
		let kept: &[Field] = match kept {
			Some(Type::Object(target)) => types.fields(target),
			_ => &[],
		};
		let mut drops = Vec::new();
		for (index, field) in types.fields(object).iter().enumerate() {
			let retained = kept.iter().find(|other| other.name == field.name);
			let retained = retained.map(|other| other.value_type);
			if let Some(destructor) = self.remainder(field.value_type, retained) {
				drops.push(field_drop(index, destructor, recursive));
			}
		}
		drops
	}

	/// Test the member first. A tagged one keeps its data in a field.
	fn member_drop(
		&self,
		function: &mut Function,
		member: Type,
		destructor: FunctionId,
		recursive: bool,
	) {
		let root = Place::from(LocalId(0));
		let shape = &function.locals[0].value_type;
		let (test, action) = if let Type::Object(id) = member
			&& let Some(record) = shape.tagged(&self.types.object_tag(id))
		{
			(
				record.value_type.clone(),
				field_drop(record.offset, destructor, recursive),
			)
		} else if recursive {
			let place = root.clone();
			(
				self.storage(member),
				Statement::DeferChild { place, destructor },
			)
		} else {
			(self.storage(member), invoke(root.clone(), destructor))
		};
		let local = add(&mut function.locals, fa_ir::Type::Boolean);
		function.body.statements.extend([
			Statement::Declare {
				local,
				value: Some(Value::Is(Operand::Place(root), test)),
			},
			Statement::If {
				condition: read(local),
				then_block: Block {
					statements: vec![action],
				},
				else_block: Block::default(),
			},
		]);
	}
}

pub(super) fn add(locals: &mut Vec<Local>, value_type: fa_ir::Type) -> LocalId {
	let local = LocalId(locals.len() as u32);
	locals.push(Local::new(
		format!("%{}", local.0),
		Ownership::Owned,
		value_type,
	));
	local
}

fn read(local: LocalId) -> Operand {
	Operand::Place(local.into())
}

fn invoke(place: Place, destructor: FunctionId) -> Statement {
	Statement::Call(Call::new(
		Callee::Function(destructor),
		vec![Operand::Borrow(place)],
	))
}

fn field_drop(position: usize, destructor: FunctionId, recursive: bool) -> Statement {
	let mut place = Place::from(LocalId(0));
	place.push_field(position);
	if recursive {
		Statement::DeferChild { place, destructor }
	} else {
		Statement::Finalize { place, destructor }
	}
}

/// Collection order is fixed here, just like field order. The engines
/// execute an ordinary loop and call the same item destructor.
fn collection(function: &mut Function, destructor: FunctionId, recursive: bool, reversed: bool) {
	let array = LocalId(0);
	let is_pool = function.locals[0].value_type.is_pool();
	let number = fa_ir::Type::Integer(Range::INT53);
	let index = add(&mut function.locals, number.clone());
	let limit = add(&mut function.locals, number);
	let end = add(&mut function.locals, fa_ir::Type::Boolean);
	let live = is_pool.then(|| add(&mut function.locals, fa_ir::Type::Boolean));
	let out = &mut function.body.statements;
	let length = unary(UnaryOperator::Length(LengthUse::Walk), read(array));
	let zero = Value::Use(Operand::Constant(Constant::Integer(0.into())));
	// Deferred children run last to first. An array taken by a loop
	// also has its remaining items in the opposite order.
	let backward = recursive != reversed;
	let (initial, stop) = if backward {
		(length, zero)
	} else {
		(zero, length)
	};
	out.push(Statement::Declare {
		local: index,
		value: Some(initial),
	});
	out.push(Statement::Declare {
		local: limit,
		value: Some(stop),
	});
	let label = Label(0);
	let mut body = Block {
		statements: vec![
			Statement::Declare {
				local: end,
				value: Some(binary(BinaryOperator::Equal, read(index), read(limit))),
			},
			Statement::If {
				condition: read(end),
				then_block: Block {
					statements: vec![Statement::Break(label)],
				},
				else_block: Block::default(),
			},
		],
	};
	let mut place = Place::from(array);
	place.path.push(PathStep::Index(read(index)));
	let step = |operator| Statement::Assign {
		place: index.into(),
		value: binary(
			operator,
			read(index),
			Operand::Constant(Constant::Integer(1.into())),
		),
	};
	if backward {
		body.statements.push(step(BinaryOperator::Subtract));
	}
	let drop = if recursive {
		Statement::DeferChild { place, destructor }
	} else {
		Statement::Finalize { place, destructor }
	};
	body.statements.extend(drop_item(drop, index, live));
	if !backward {
		body.statements.push(step(BinaryOperator::Add));
	}
	out.push(Statement::Loop {
		label,
		parallel: None,
		body,
	});
}

/// Destroys the item at an index, unless the slot of a pool is free.
fn drop_item(drop: Statement, index: LocalId, live: Option<LocalId>) -> Vec<Statement> {
	let Some(live) = live else {
		return vec![drop];
	};
	let pool = read(LocalId(0));
	vec![
		Statement::Declare {
			local: live,
			value: Some(binary(BinaryOperator::IsLive, pool, read(index))),
		},
		Statement::If {
			condition: read(live),
			then_block: Block {
				statements: vec![drop],
			},
			else_block: Block::default(),
		},
	]
}
