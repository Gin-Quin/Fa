//! The sources that the names of a function and the arguments of its calls receive.

use fa_ir::{Call, Callee, Constant, LocalId, Operand, Place, SourcePath, Statement, Value};

use super::super::code::{Argument, Taking, is_name};
use super::super::parts::Part;
use super::super::signatures::optional_source;
use super::{Writer, none};

impl Writer<'_> {
	pub fn alias(&mut self, handle: LocalId, part: &Part, statement: &Statement) {
		let (is_new, guard) = match statement {
			Statement::Borrow { guard, .. } => (true, guard.as_ref()),
			Statement::Reborrow { guard, .. } => (false, guard.as_ref()),
			Statement::Resolve { rebind, .. } => (!rebind, None),
			Statement::Declare {
				value: Some(Value::Select(Some(selected))),
				..
			} => (true, selected.guard.as_ref()),
			Statement::Assign {
				value: Value::Select(Some(selected)),
				..
			} => (false, selected.guard.as_ref()),
			_ => (true, None),
		};
		// The function makes the source of the owner when its caller gives none.
		let owner = self.code.selected(statement);
		let own = owner.filter(|owner| self.sources.owns_source(self.id, owner.root));
		let source = match (guard, own) {
			(Some(_), _) => None,
			(None, Some(owner)) => self.among(&[part.clone(), owner]),
			(None, None) => self.source_of(part),
		};
		let source = source.unwrap_or_else(none);
		match is_new {
			true => self.declare(handle, source),
			false => self.store(handle, source),
		}
		if let Some(guard) = guard {
			let select = |writer: &mut Self| {
				if let Some(source) = writer.source_of(part) {
					writer.store(handle, source);
				}
			};
			self.when(guard.clone(), select, |_| {});
		}
	}

	pub fn store(&mut self, local: LocalId, value: Value) {
		let place = local.into();
		self.statements.push(Statement::Assign { place, value });
	}

	/// The source of a part, or what stands for the part when nothing says which one it is.
	pub fn source_of(&mut self, part: &Part) -> Option<Value> {
		match part.is_exact {
			true => self.path(part).map(|path| Value::Source(Some(path))),
			false => self.among(std::slice::from_ref(part)),
		}
	}

	pub fn among(&mut self, parts: &[Part]) -> Option<Value> {
		let paths: Vec<_> = parts.iter().filter_map(|part| self.path(part)).collect();
		let places = paths.into_iter().map(|path| match path.steps.is_empty() {
			true => path.source,
			false => (self.temporary(optional_source(), Value::Source(Some(path)))).into(),
		});
		let places: Vec<Place> = places.collect();
		(!places.is_empty()).then_some(Value::SourceAmong(places))
	}

	pub fn path(&self, part: &Part) -> Option<SourcePath> {
		let handle = self.handles[part.root.index()]?;
		self.sources.follows(self.id, part).then(|| SourcePath {
			source: handle.into(),
			steps: part.steps.clone(),
		})
	}

	/// The statement with a source before each argument that needs one.
	pub fn with_arguments(&mut self, statement: &Statement) -> Statement {
		let mut written = statement.clone();
		match &mut written {
			Statement::Declare {
				value: Some(value), ..
			}
			| Statement::Assign { value, .. } => match value {
				Value::Is(_, ty) => *ty = self.signatures.written(ty.clone()),
				Value::Closure(function, captures) => {
					let callee = Callee::Function(*function);
					*captures = self.arguments(callee, captures, Taking::Closure);
				}
				Value::Call(call) => self.call(call),
				Value::Start(start) => {
					let callee = Callee::Function(start.function);
					start.arguments = self.arguments(callee, &start.arguments, Taking::Start);
				}
				_ => {}
			},
			Statement::Call(call) => self.call(call),
			Statement::Start(start) => {
				let callee = Callee::Function(start.function);
				start.arguments = self.arguments(callee, &start.arguments, Taking::Detached);
			}
			_ => {}
		}
		written
	}

	fn call(&mut self, call: &mut Call) {
		if !matches!(call.callee, Callee::Builtin(_)) {
			call.arguments = self.arguments(call.callee, &call.arguments, Taking::Call);
		}
	}

	fn arguments(&mut self, callee: Callee, arguments: &[Operand], taking: Taking) -> Vec<Operand> {
		let mut written = Vec::with_capacity(arguments.len());
		for (position, argument) in arguments.iter().enumerate() {
			let (ownership, seen) = self.code.parameter(callee, position);
			let has_source = match callee {
				Callee::Function(function) => {
					let parameter = LocalId(position as u32);
					is_name(ownership, seen) && self.sources.has_source(function, parameter)
				}
				Callee::Indirect(local) => {
					let signature = self.code.function.signature(local);
					self.sources.of_signature(signature, position).0
				}
				Callee::Builtin(_) => false,
			};
			if has_source {
				let source = self.source(self.code.argument(argument, taking, seen), taking);
				written.push(source);
			}
			written.push(argument.clone());
		}
		written
	}

	/// The source to give with an argument: none for a value, which nothing else can change.
	fn source(&mut self, argument: Argument, taking: Taking) -> Operand {
		let source = match argument {
			Argument::Value => None,
			Argument::Part(part) => self.source_of(&part),
			Argument::Gathered(parts) => self.among(&parts),
		};
		let handle = match source {
			None => return Operand::Constant(Constant::None),
			Some(Value::Source(Some(path)))
				if path.steps.is_empty() && taking != Taking::Closure =>
			{
				path.source
			}
			Some(source) => self.temporary(optional_source(), source).into(),
		};
		match taking {
			Taking::Call => Operand::Place(handle),
			Taking::Closure => Operand::Move(handle),
			// The task can outlive the block that starts it.
			Taking::Start | Taking::Detached => Operand::Copy(handle),
		}
	}
}
