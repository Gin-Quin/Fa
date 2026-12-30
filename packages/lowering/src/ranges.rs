//! Stored ranges have optional endpoints. A loop and a membership test
//! share the comparison with the end, including the case of equality.

use fa_checker::checked::{self, Expression, ExpressionKind, IntegerBase, Type};
use fa_ir::{
	BinaryOperator, Constant, Label, LengthUse, Operand, Overflow, Parallel, PathStep, Place,
	Statement, UnaryOperator, Value,
};

use super::{Builder, Counter, Destination, Enclosing, binary, unary};

#[derive(Clone)]
pub(super) enum Limit {
	Open,
	Bound { end: Operand, inclusive: bool },
	Stored(Place),
}

fn field(range: &Place, index: usize) -> Operand {
	let mut place = range.clone();
	place.push_field(index);
	Operand::Place(place)
}

impl Builder<'_> {
	fn integer(&self) -> Type {
		Type::Integer(IntegerBase::Integer.whole(self.context.target))
	}

	fn range_place(&mut self, range: &Expression) -> Place {
		let Operand::Place(place) = self.expression(range, Destination::Temporary) else {
			unreachable!("a stored range is a record")
		};
		place
	}

	fn compare(&mut self, operator: BinaryOperator, left: Operand, right: Operand) -> Operand {
		self.write(
			Destination::Temporary,
			Type::Boolean,
			binary(operator, left, right),
		)
	}

	/// An empty array contains nothing. A range without bounds contains every integer.
	fn initial_result(&mut self, found: bool) -> Place {
		let value = Value::Use(Operand::Constant(Constant::Boolean(found)));
		let Operand::Place(result) = self.write(Destination::Temporary, Type::Boolean, value)
		else {
			unreachable!("a temporary is a place")
		};
		result
	}

	/// Evaluate the full array before the first comparison. The ordinary
	/// equality operation handles records, nested arrays and NaN.
	pub(super) fn in_array(
		&mut self,
		array: &Expression,
		receiver: Operand,
		item: Operand,
		result_type: Type,
	) -> Value {
		let span = array.span;
		let Operand::Place(mut element) = receiver else {
			unreachable!("an array has a place")
		};
		let boolean = result_type == Type::Boolean;
		let miss = Value::Use(Operand::Constant(if boolean {
			Constant::Boolean(false)
		} else {
			Constant::None
		}));
		if self.context.types.array_item(array.value_type) == Some(Type::Never) {
			return miss;
		}
		let Operand::Place(result) = self.write(Destination::Temporary, result_type, miss) else {
			unreachable!("a temporary is a place")
		};
		let zero = Value::Use(Operand::Constant(Constant::Integer(0.into())));
		let Operand::Place(index) = self.write(Destination::Temporary, self.integer(), zero) else {
			unreachable!("a temporary is a place")
		};
		let length = unary(
			UnaryOperator::Length(LengthUse::Walk),
			Operand::Place(element.clone()),
		);
		let end = self.write(Destination::Temporary, self.integer(), length);
		let counter = Counter {
			local: index.local,
			code_point: None,
			span,
			limit: Limit::Bound {
				end,
				inclusive: false,
			},
		};
		let walked = array.value_type.is_pool().then(|| element.clone());
		element
			.path
			.push(PathStep::Index(Operand::Place(index.clone())));
		self.labeled_loop(|builder, label| {
			builder.loop_test(label, &counter);
			builder.when_live(walked, &counter, |builder| {
				let found = builder.compare(BinaryOperator::Equal, item, Operand::Place(element));
				builder.when(found, |builder| {
					let hit = if boolean {
						Operand::Constant(Constant::Boolean(true))
					} else {
						Operand::Place(index)
					};
					builder.emit(Statement::Assign {
						place: result.clone(),
						value: Value::Use(hit),
					});
					builder.emit(Statement::Break(label))
				});
			});
			builder.advance(label, &counter);
		});
		Value::Use(Operand::Place(result))
	}

	pub(super) fn in_range(&mut self, item: &Expression, range: &Expression) -> Value {
		let item = self.before(item, [range]);
		let range = self.range_place(range);
		let start = field(&range, 0);
		let present = self.compare(
			BinaryOperator::NotEqual,
			start.clone(),
			Operand::Constant(Constant::None),
		);
		let result = self.initial_result(true);
		self.when(present, |builder| {
			let start = builder.write(Destination::Temporary, builder.integer(), Value::Use(start));
			builder.emit(Statement::Assign {
				place: result.clone(),
				value: binary(BinaryOperator::GreaterOrEqual, item.clone(), start),
			});
		});
		self.when(Operand::Place(result.clone()), |builder| {
			builder.test_end(&range, item, result.clone());
		});
		Value::Use(Operand::Place(result))
	}

	/// The result starts true. An absent end leaves it unchanged.
	fn test_end(&mut self, range: &Place, item: Operand, result: Place) {
		let end = field(range, 1);
		let present = self.compare(
			BinaryOperator::NotEqual,
			end.clone(),
			Operand::Constant(Constant::None),
		);
		self.when(present, |builder| {
			let end = builder.write(Destination::Temporary, builder.integer(), Value::Use(end));
			builder.emit(Statement::Assign {
				place: result.clone(),
				value: binary(BinaryOperator::Less, item.clone(), end.clone()),
			});
			let equal = builder.compare(BinaryOperator::Equal, item, end);
			builder.when(equal, |builder| {
				builder.emit(Statement::Assign {
					place: result,
					value: Value::Use(field(range, 2)),
				});
			});
		});
	}

	/// A temporary that holds an ordinary integer, even when the value has a smaller type.
	fn ordinary(&mut self, value: Operand) -> Operand {
		self.write(Destination::Temporary, self.integer(), Value::Use(value))
	}

	/// Read the source before entering the loop. A write to the original
	/// range in the body cannot change the bounds or the end convention.
	fn start_count(
		&mut self,
		local: checked::LocalId,
		code_point: Option<checked::LocalId>,
		range: &checked::Range,
		body: &checked::Block,
		is_parallel: bool,
	) -> Counter {
		let destination = self.named(local);
		let limit = match range {
			checked::Range::Direct {
				start,
				end,
				inclusive,
				..
			} => {
				self.expression(start, destination);
				match end {
					Some(end) => Limit::Bound {
						end: match is_parallel {
							true => {
								let end = self.operand(end);
								self.ordinary(end)
							}
							false => self
								.preserve(end, |builder, local| builder.block_writes(body, local)),
						},
						inclusive: *inclusive,
					},
					None => Limit::Open,
				}
			}
			checked::Range::Stored(source) => {
				let place = self.range_place(source);
				let start = field(&place, 0);
				let absent = self.compare(
					BinaryOperator::Equal,
					start.clone(),
					Operand::Constant(Constant::None),
				);
				self.when(absent, |builder| {
					builder.emit(Statement::Stop {
						reason: "range has no start".to_string(),
						location: builder.location(source.span),
					})
				});
				self.write(destination, self.integer(), Value::Use(start));
				Limit::Stored(place)
			}
		};
		Counter {
			local: self.bindings[&local].local,
			code_point,
			limit,
			span: range.span(),
		}
	}

	/// A `while` on the counter, which the end of the body and each `continue` advance.
	pub(super) fn for_range(
		&mut self,
		(local, code_point): (checked::LocalId, Option<checked::LocalId>),
		range: &checked::Range,
		body: &checked::Block,
		body_completes: bool,
		parallel: Option<checked::Parallel>,
	) {
		let walked = self.walked_pool(range);
		let counter = self.start_count(local, code_point, range, body, parallel.is_some());
		let parallel = parallel.map(|parallel| {
			let Limit::Bound { end, inclusive } = &counter.limit else {
				unreachable!("a parallel loop knows its end")
			};
			Parallel {
				counter: counter.local,
				end: end.place().expect("a temporary").local,
				is_inclusive: *inclusive,
				threads: parallel.threads.map(|threads| {
					let threads = self.bindings[&threads].local;
					let threads = self.ordinary(Operand::Place(threads.into()));
					threads.place().expect("a temporary").local
				}),
			}
		});
		self.counted_loop(parallel, |builder, label| {
			builder.loop_test(label, &counter);
			let enclosing = Enclosing {
				label,
				counter: Some(counter.clone()),
				result: None,
			};
			builder.when_live(walked, &counter, |builder| {
				builder.loop_body(enclosing, body)
			});
			if body_completes {
				builder.advance(label, &counter);
			}
		});
	}

	/// The pool whose slots a loop counts.
	fn walked_pool(&mut self, range: &checked::Range) -> Option<Place> {
		let checked::Range::Direct { end: Some(end), .. } = range else {
			return None;
		};
		match &end.kind {
			ExpressionKind::Length(pool, checked::LengthUse::Walk) if pool.value_type.is_pool() => {
				Some(self.place(pool))
			}
			_ => None,
		}
	}

	/// Runs the code for each slot, or only for those of a pool that hold an element.
	fn when_live(&mut self, pool: Option<Place>, counter: &Counter, build: impl FnOnce(&mut Self)) {
		let Some(pool) = pool else {
			return build(self);
		};
		let slot = Operand::Place(counter.local.into());
		let live = self.compare(BinaryOperator::IsLive, Operand::Place(pool), slot);
		self.when(live, build);
	}

	fn loop_test(&mut self, label: Label, counter: &Counter) {
		let current = Operand::Place(counter.local.into());
		let test = match &counter.limit {
			Limit::Open => return,
			Limit::Bound { end, inclusive } => {
				let within = if *inclusive {
					BinaryOperator::LessOrEqual
				} else {
					BinaryOperator::Less
				};
				self.compare(within, current, end.clone())
			}
			Limit::Stored(range) => {
				let result = self.initial_result(true);
				self.test_end(range, current, result.clone());
				Operand::Place(result)
			}
		};
		self.leave_unless(label, test);
	}

	/// An end equal to the current value can only be an included end.
	/// Leave before adding one, even at Integer.maxValue.
	pub(super) fn advance(&mut self, label: Label, counter: &Counter) {
		let current = Operand::Place(counter.local.into());
		let end = match &counter.limit {
			Limit::Bound {
				end,
				inclusive: true,
			} => Some(end.clone()),
			Limit::Stored(range) => Some(field(range, 1)),
			_ => None,
		};
		if let Some(end) = end {
			let last = self.compare(BinaryOperator::Equal, current.clone(), end);
			self.when(last, |builder| builder.emit(Statement::Break(label)));
		}
		let overflow = match &counter.limit {
			Limit::Bound { .. } => Overflow::Impossible,
			Limit::Open | Limit::Stored(_) => Overflow::Stop {
				type_name: "Integer".to_owned(),
				location: self.location(counter.span),
			},
		};
		let step = match counter.code_point {
			Some(point) => self.write(
				Destination::Temporary,
				self.integer(),
				unary(
					UnaryOperator::Length(LengthUse::Value),
					Operand::Place(self.bindings[&point].clone()),
				),
			),
			None => Operand::Constant(Constant::Integer(1.into())),
		};
		self.emit(Statement::Assign {
			place: counter.local.into(),
			value: Value::Binary {
				operator: BinaryOperator::Add,
				left: current,
				right: step,
				overflow,
			},
		});
	}
}
