//! Insert destruction only after ownership transfers have been decided.
//! A registration is reached after a successful declaration. It also
//! covers exceptional exits, including a failure in a later initializer.
//! Explicit conditional drops mark the earlier ends of flattened scopes.

use std::collections::HashMap;
use std::mem;

use fa_checker::checked::{Category, Cleanup, Type, Types};
use fa_ir::{
	BinaryOperator, Block, Call, Callee, Constant, Function, FunctionId, Label, Layouts, Local,
	LocalId, Operand, Ownership, PathStep, Place, Program, Range, Statement, UnaryOperator, Value,
};

use super::notes::{Notes, Site};
use crate::{binary, types, unary};

pub(super) fn insert(program: &mut Program, notes: &[Notes], types: &Types) {
	let mut plans = Plans {
		types,
		layouts: &program.layouts,
		base: program.functions.len(),
		ids: HashMap::new(),
		puts: HashMap::new(),
		pending: Vec::new(),
	};
	for (function, notes) in program.functions.iter_mut().zip(notes) {
		let mut destructors: Vec<_> = notes
			.locals
			.iter()
			.copied()
			.enumerate()
			.map(|(i, ty)| {
				if notes.transferred[i] {
					None
				} else {
					plans.destructor(ty)
				}
			})
			.collect();
		if destructors.iter().all(Option::is_none) {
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
		plans.block(
			&mut function.body,
			&destructors,
			&mut notes.statements.iter(),
		);
	}
	let file = program.functions[program.entry.index()].file.clone();
	// Reserve before expanding. A recursive field can therefore reuse
	// the helper currently being built.
	let mut i = 0;
	while let Some(&helper) = plans.pending.get(i) {
		program.functions.push(match helper {
			Helper::Destroy(ty, kept) => plans.helper(ty, kept, &file, i),
			Helper::Put(table) => plans.put(table, &file, i),
		});
		i += 1;
	}
}

#[derive(Clone, Copy)]
enum Helper {
	Destroy(Type, Option<Type>),
	Put(Type),
}

/// The source type, including its written owner, is the key. Two records
/// with identical IR fields can have completely different finalizers.
struct Plans<'a> {
	types: &'a Types,
	layouts: &'a Layouts,
	base: usize,
	ids: HashMap<(Type, Option<Type>), Option<FunctionId>>,
	puts: HashMap<Type, FunctionId>,
	pending: Vec<Helper>,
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
		if let Some(id) = self.ids.get(&(ty, kept)) {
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
			self.pending.push(Helper::Destroy(ty, kept));
			Some(id)
		};
		self.ids.insert((ty, kept), id);
		id
	}

	fn block(
		&mut self,
		block: &mut Block,
		destructors: &[Option<FunctionId>],
		sites: &mut std::slice::Iter<'_, Site>,
	) {
		let mut statements = mem::take(&mut block.statements).into_iter();
		let out = &mut block.statements;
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
					self.block(first, destructors, sites);
					self.block(second, destructors, sites);
				}
				Statement::Loop { body, .. } => self.block(body, destructors, sites),
				_ => {}
			}
			let site = sites.next().unwrap();
			for (place, source, target) in &site.omitted {
				if let Some(destructor) = self.remainder(*source, Some(*target)) {
					out.push(invoke(place.clone(), destructor));
				}
			}
			if let Statement::Declare {
				value: Some(Value::Call(call)),
				..
			}
			| Statement::Assign {
				value: Value::Call(call),
				..
			} = &mut statement
				&& call.callee == Callee::Builtin(fa_ir::Builtin::TablePut)
				&& let Some(table) = site.put.or_else(|| site.input(0).map(|s| s.ty))
				&& matches!(table, Type::Table(_))
				&& self.types.ownership(table) == Category::Unique
			{
				let helper = *self.puts.entry(table).or_insert_with(|| {
					let id = FunctionId((self.base + self.pending.len()) as u32);
					self.pending.push(Helper::Put(table));
					id
				});
				call.callee = Callee::Function(helper);
				call.arguments[0] = Operand::Borrow(call.arguments[0].place().unwrap().clone());
			}
			if let Statement::Assign { place, .. } = &statement
				&& let Some(ty) = site.replaced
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
			out.push(statement);
			if let Some(local) = declared
				&& let Some(destructor) = destructors[local.index()]
			{
				out.push(Statement::Defer { local, destructor });
			}
			if !statements.as_slice().is_empty() {
				for &local in &site.ends {
					if let Some(destructor) = destructors[local.index()] {
						out.push(drop_if_live(local, destructor));
					}
				}
			}
		}
	}

	fn storage(&self, ty: Type) -> fa_ir::Type {
		types::storage(self.types, self.layouts, ty)
	}

	/// A map replaces the old row, a set retains the existing one. In
	/// either case the insert consumes the new row in the caller.
	fn put(&mut self, ty: Type, file: &str, index: usize) -> Function {
		let Type::Table(id) = ty else { unreachable!() };
		let item = self.types.table_item(id);
		let destructor = self.destructor(item).unwrap();
		let mut locals = vec![
			Local {
				name: "table".into(),
				value_type: self.storage(ty),
				ownership: Ownership::Mutable,
			},
			Local {
				name: "entry".into(),
				value_type: self.storage(item),
				ownership: Ownership::Owned,
			},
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
		let call = Call {
			callee: Callee::Builtin(fa_ir::Builtin::TablePut),
			arguments: vec![read(table), Operand::Move(entry.into())],
		};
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
			name: format!("%put{index}"),
			file: file.to_owned(),
			parameter_count: 2,
			result: fa_ir::Type::Boolean,
			errors: None,
			locals,
			body,
		}
	}

	fn helper(&mut self, ty: Type, kept: Option<Type>, file: &str, index: usize) -> Function {
		let shape = self.storage(ty);
		let mut function = Function {
			name: format!("%cleanup{index}"),
			file: file.to_owned(),
			parameter_count: 1,
			result: fa_ir::Type::Void,
			errors: None,
			locals: vec![Local {
				name: "value".into(),
				value_type: shape.clone(),
				ownership: Ownership::Borrowed,
			}],
			body: Block::default(),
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
				let start = out.len();
				for (index, field) in self.types.fields(id).iter().enumerate() {
					let retained = kept.and_then(|target| {
						let Type::Object(object) = target else {
							return None;
						};
						self.types
							.fields(object)
							.iter()
							.find(|f| f.name == field.name)
							.map(|f| f.value_type)
					});
					if let Some(destructor) = self.remainder(field.value_type, retained) {
						out.push(field_drop(index, destructor, recursive));
					}
				}
				if recursive {
					out[start..].reverse()
				}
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
					let Some(destructor) = self.remainder(member, retained) else {
						continue;
					};
					let (test, action) = if let Type::Object(id) = member
						&& let Some(record) = shape.tagged(&id.ir_tag())
					{
						(
							record.value_type.clone(),
							field_drop(record.offset, destructor, recursive),
						)
					} else {
						(
							self.storage(member),
							if recursive {
								Statement::DeferChild {
									place: root.clone(),
									destructor,
								}
							} else {
								invoke(root.clone(), destructor)
							},
						)
					};
					let local = add(&mut function.locals, fa_ir::Type::Boolean);
					out.push(Statement::Declare {
						local,
						value: Some(Value::Is(Operand::Place(root.clone()), test)),
					});
					out.push(Statement::If {
						condition: read(local),
						then_block: Block {
							statements: vec![action],
						},
						else_block: Block::default(),
					});
				}
			}
			Type::Table(_) | Type::Array(_) => {
				let item = self.types.collection_item(ty).unwrap();
				let retained = kept.and_then(|target| self.types.collection_item(target));
				if let Some(destructor) = self.remainder(item, retained) {
					collection(&mut function, destructor, recursive);
				}
			}
			_ => unreachable!("only records, members and collections own resources"),
		}
		function
	}
}

fn add(locals: &mut Vec<Local>, value_type: fa_ir::Type) -> LocalId {
	let local = LocalId(locals.len() as u32);
	locals.push(Local {
		name: format!("%{}", local.0),
		value_type,
		ownership: Ownership::Owned,
	});
	local
}

fn read(local: LocalId) -> Operand {
	Operand::Place(local.into())
}

fn invoke(place: Place, destructor: FunctionId) -> Statement {
	Statement::Call(Call {
		callee: Callee::Function(destructor),
		arguments: vec![Operand::Borrow(place)],
	})
}

fn drop_if_live(local: LocalId, destructor: FunctionId) -> Statement {
	Statement::Drop {
		local,
		destructor: Some(destructor),
		conditional: true,
	}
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
fn collection(function: &mut Function, destructor: FunctionId, recursive: bool) {
	let array = LocalId(0);
	let number = fa_ir::Type::Integer(Range::INT53);
	let index = add(&mut function.locals, number.clone());
	let limit = add(&mut function.locals, number);
	let end = add(&mut function.locals, fa_ir::Type::Boolean);
	let out = &mut function.body.statements;
	let length = unary(UnaryOperator::Length, read(array));
	let zero = Value::Use(Operand::Constant(Constant::Integer(0.into())));
	let (initial, stop) = if recursive {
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
	if recursive {
		body.statements.push(step(BinaryOperator::Subtract));
		body.statements
			.push(Statement::DeferChild { place, destructor });
	} else {
		body.statements
			.push(Statement::Finalize { place, destructor });
		body.statements.push(step(BinaryOperator::Add));
	}
	out.push(Statement::Loop { label, body });
}
