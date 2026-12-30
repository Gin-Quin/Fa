//! The functions of C, and the memory behind their pointers: see `design/foreign-code.md`.
//!
//! A foreign function is a function without a body. A call that gives C something else than what
//! the declaration writes, such as an array for a pointer, calls another function of the same
//! symbol, which receives this array.

use std::collections::HashSet;

use fa_parser::{Name, SourceSpan};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{FunctionEntry, ResultState, Signature};
use crate::access::Access;
use crate::check::{Checker, checked_body};
use crate::checked::{
	Block, ExpressionKind, Field, Foreign, ForeignCode, Function, FunctionId, FunctionTypeId,
	IntegerBase, ObjectId, ObjectOrigin, Outside, Passing, Platform, PlatformFile, Target, Type,
};
use crate::codes;
use crate::contracts::Contract;
use crate::identity::identity;
use crate::scopes::{Body, LocalKind, ReturnRule};
use crate::syntax::{self, View};
use crate::values::Wants;

/// What gives the function of a declaration.
#[derive(Clone)]
pub(crate) enum Given {
	Symbol(Symbol),
	Platform(Platform),
}

/// The C function of a declaration, and the type that it writes.
#[derive(Clone)]
pub(crate) struct Symbol {
	name: String,
	interface: FunctionTypeId,
}

/// The functions made for what the program gives to C, and for its pointers.
#[derive(Default)]
pub(crate) struct Instances {
	calls: FxHashMap<(FunctionId, Vec<(Passing, Type)>), FunctionId>,
	methods: FxHashMap<(ForeignCode, Type), FunctionId>,
	/// The functions that C receives, and where.
	callbacks: Vec<(usize, SourceSpan)>,
	/// The types without a pointer that another file could reach.
	harmless: FxHashSet<Type>,
}

/// A function on a pointer: its parameters after `self`, and its result.
type PointerMethod = (ForeignCode, Vec<(&'static str, Type)>, Type);

impl<'tree> Checker<'tree> {
	/// `Pointer<Target>`.
	pub(crate) fn pointer_type(&mut self, targets: &[usize], span: SourceSpan) -> Option<Type> {
		self.in_foreign_file("Pointer", span)?;
		let &[target] = targets else {
			let message = "Write what the pointer designates, for example `Pointer<Int32>`";
			self.error(codes::UNKNOWN_TYPE, message, span);
			return None;
		};
		let ty = self.written_type(target, true)?;
		if ty != Type::Void {
			self.c_type(ty, self.span(target))?;
		}
		Some(self.types.pointer(ty))
	}

	pub(crate) fn c_string(&mut self, span: SourceSpan) -> Option<Type> {
		self.in_foreign_file("CString", span)?;
		Some(self.types.pointer(Type::String))
	}

	fn in_foreign_file(&mut self, name: &str, span: SourceSpan) -> Option<()> {
		if self.modules.is_foreign(self.modules.file()) {
			return Some(());
		}
		let message = format!("Only a `.foreign.fa` file can use `{name}`");
		self.error(codes::FOREIGN_TYPE, message, span);
		None
	}

	/// Another file can hold a value of C only behind the private fields of an object. A generic
	/// function that a foreign file calls can receive one.
	pub(crate) fn stays_foreign(&mut self, ty: Type, span: SourceSpan) -> Option<()> {
		if !self.types.has_pointers() || self.foreign.harmless.contains(&ty) {
			return Some(());
		}
		let Some(pointer) = self.public_pointer(ty) else {
			self.foreign.harmless.insert(ty);
			return Some(());
		};
		let holds_pointer = |ty| self.public_pointer(ty).is_some();
		if self.modules.is_foreign(self.modules.file())
			|| self.generics.active.types().any(holds_pointer)
		{
			return Some(());
		}
		let message = format!(
			"This value holds a `{}`, which only a `.foreign.fa` file can use: keep it in a private field, like `#handle`",
			self.type_name(pointer)
		);
		self.error(codes::FOREIGN_TYPE, message, span);
		None
	}

	/// A pointer that the code outside a type can reach.
	fn public_pointer(&self, ty: Type) -> Option<Type> {
		let mut pending = vec![ty];
		let mut seen = HashSet::new();
		while let Some(held) = pending.pop() {
			if let Type::Pointer(_) = held {
				return Some(held);
			}
			if seen.insert(held) {
				pending.extend(self.types.public_parts(held));
			}
		}
		None
	}

	/// Refuses what C can't hold.
	pub(crate) fn c_type(&mut self, ty: Type, span: SourceSpan) -> Option<()> {
		if self.is_c_type(ty) {
			return Some(());
		}
		let (what, advice) = (self.describe(ty), self.advice_for_c(ty));
		let message = format!("C can't hold {what}: {advice}");
		self.error(codes::FOREIGN_LAYOUT, message, span);
		None
	}

	fn advice_for_c(&self, ty: Type) -> &'static str {
		if self.abstract_parameter(ty).is_some() {
			return "its layout depends on the call, so write the type instead of a generic parameter";
		}
		match ty {
			Type::Integer(integer) if integer.base == IntegerBase::Integer => {
				"write its size, like `Int32`, or use a type of `std.c`, like `c.Int`"
			}
			Type::String | Type::Literal(_) => "write `CString` for a string of C",
			Type::Object(_) => "declare it with `CStruct { … }`",
			_ => "use a number with a size, a `Boolean`, a pointer or a `CStruct`",
		}
	}

	fn is_c_type(&self, ty: Type) -> bool {
		match ty {
			Type::Integer(integer) => {
				use IntegerBase::*;
				!matches!(integer.base, Integer | Int128 | UInt128)
					&& integer == integer.base.whole(self.target)
			}
			Type::Float | Type::Float32 | Type::Boolean => true,
			Type::Object(id) => match self.types.object_origin(id) {
				ObjectOrigin::Declaration(owner) => {
					syntax::is_c_structure(self.tree, self.declared_types[owner].value())
				}
				_ => false,
			},
			_ => self.pointed(ty).is_some(),
		}
	}

	/// Reports each field that C can't hold.
	pub(crate) fn check_structure(&mut self, object: ObjectId, span: SourceSpan) -> Option<()> {
		let fields = self.types.fields(object).iter();
		let refused = fields.filter(|field| !self.is_c_type(field.value_type));
		let messages: Vec<_> = refused
			.map(
				|Field {
				     name, value_type, ..
				 }| {
					let (what, advice) =
						(self.describe(*value_type), self.advice_for_c(*value_type));
					format!("C can't hold the field `{name}`, {what}: {advice}")
				},
			)
			.collect();
		for message in &messages {
			self.error(codes::FOREIGN_LAYOUT, message, span);
		}
		messages.is_empty().then_some(())
	}

	/// Whether the declaration of the function gives its symbol.
	pub(super) fn names_symbol(&self, function: FunctionId) -> bool {
		let signature = self.functions[function.0 as usize].signature.as_ref();
		let given = signature.and_then(|signature| signature.outside.as_deref());
		matches!(given, Some(Given::Symbol(_)))
	}

	/// What a pointer designates, which can be `none`.
	fn pointed(&self, ty: Type) -> Option<Type> {
		match self.types.members(&ty) {
			&[Type::Pointer(id)] | &[Type::None, Type::Pointer(id)] => {
				Some(self.types.pointer_target(id))
			}
			_ => None,
		}
	}

	/// The signature of `function name: Type = @extern("symbol")`.
	pub(super) fn foreign_signature(
		&mut self,
		annotation: Option<usize>,
		symbol: &str,
		expression: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		let span = self.span(expression);
		let is_name =
			|character: char| character.is_ascii_alphanumeric() || "_$.".contains(character);
		if symbol.is_empty()
			|| symbol.starts_with(|first: char| first.is_ascii_digit())
			|| !symbol.chars().all(is_name)
		{
			let message = "Give the name of a function of C, like `@extern(\"close\")`";
			self.error(codes::FOREIGN_DECLARATION, message, span);
			return None;
		}
		if symbol.starts_with("fa_") {
			let message = "The names that start with `fa_` belong to the programs of Fa: rename this function";
			self.error(codes::FOREIGN_DECLARATION, message, span);
			return None;
		}
		if !self.modules.is_foreign(self.modules.file()) {
			let message = "Declare a function of C in a `.foreign.fa` file";
			self.error(codes::FOREIGN_DECLARATION, message, span);
			return None;
		}
		if self.target == Target::Web {
			let message = "A page can't call C: use another target";
			self.error(codes::FOREIGN_TARGET, message, span);
			return None;
		}
		let written = match annotation {
			Some(annotation) => self.written_type(annotation, false)?,
			None => Type::None,
		};
		let Type::Function(id) = written else {
			let message = "Write the type of the function, like `function close: (handle: c.Int) => c.Int = @extern(\"close\")`";
			self.error(codes::FOREIGN_SIGNATURE, message, span);
			return None;
		};
		let interface = self.types.function(id).clone();
		if interface.errors != Type::Never
			|| interface.is_async
			|| interface.variadic
			|| !interface.requirements().is_empty()
		{
			let message = "A function of C can't declare `throws`, `async`, `requires` or a variadic parameter";
			self.error(codes::FOREIGN_SIGNATURE, message, span);
			return None;
		}
		for &parameter in &interface.parameters {
			if let Type::Function(callback) = parameter {
				let callback = self.types.function(callback).clone();
				self.scalars_of_c(&callback.parameters, callback.result, span)?;
			} else {
				self.scalars_of_c(&[parameter], Type::Void, span)?;
			}
		}
		self.scalars_of_c(&[], interface.result, span)?;
		let mut signature = self.interface_signature(id, None, expression)?;
		signature.0.start.access.interface = Access::default();
		signature.0.contract = Default::default();
		signature.0.outside = Some(Box::new(Given::Symbol(Symbol {
			name: symbol.to_owned(),
			interface: id,
		})));
		Some(signature)
	}

	/// The signature of `function name: Type = @platform("name")`. The file of the platform is beside
	/// the one of the declaration.
	pub(super) fn platform_signature(
		&mut self,
		annotation: Option<usize>,
		name: &str,
		expression: usize,
	) -> Option<(Signature<'tree>, ResultState)> {
		if !self.modules.is_library(self.modules.file()) {
			let message = "Only the standard library can write `@platform`";
			self.error(codes::FOREIGN_DECLARATION, message, self.span(expression));
			return None;
		}
		let Type::Function(id) = self.written_type(annotation?, false)? else {
			return None;
		};
		// A native program finds the function in its runtime.
		let file = match self.target {
			Target::Native => PlatformFile::default(),
			_ => {
				let beside = self.modules.beside(".platform.js")?;
				let file = self.platform_file(beside)?;
				self.exported_by(&file, beside, name)?;
				file
			}
		};
		let mut signature = self.interface_signature(id, None, expression)?;
		signature.0.outside = Some(Box::new(Given::Platform(Platform {
			file,
			name: name.to_owned(),
		})));
		Some(signature)
	}

	/// A structure crosses the boundary behind a pointer.
	fn scalars_of_c(&mut self, inputs: &[Type], result: Type, span: SourceSpan) -> Option<()> {
		let result = Some(result).filter(|&result| result != Type::Void);
		for ty in inputs.iter().copied().chain(result) {
			self.c_type(ty, span)?;
			if let Type::Object(_) = ty {
				let name = self.type_name(ty);
				let message = format!("Give this structure to C with a `Pointer<{name}>`");
				self.error(codes::FOREIGN_LAYOUT, message, span);
				return None;
			}
		}
		Some(())
	}

	fn reaches_c(&mut self, span: SourceSpan) -> Option<()> {
		if self.modules.is_foreign(self.modules.file()) {
			return Some(());
		}
		let message = "Only a `.foreign.fa` file can call a function of C: call it there, in a function with types of Fa";
		self.error(codes::FOREIGN_DECLARATION, message, span);
		None
	}

	/// Checks the use of a function as a value. C receives the address of a function when the
	/// program calls it directly.
	pub(super) fn check_function_value(&mut self, function: usize, span: SourceSpan) -> Option<()> {
		if !self.names_symbol(FunctionId(function as u32)) {
			return Some(());
		}
		self.reaches_c(span)?;
		let mut parameters = self.functions[function].parameters().iter();
		if !parameters.any(|local| matches!(local.value_type, Some(Type::Function(_)))) {
			return Some(());
		}
		let message = "This function of C receives a function: call it directly";
		self.error(codes::FOREIGN_CALLBACK, message, span);
		None
	}

	/// The function that a call of a foreign function needs, and the arguments that it receives.
	pub(crate) fn foreign_call(
		&mut self,
		body: &mut Body<'tree>,
		function: FunctionId,
		arguments: &[usize],
		span: SourceSpan,
	) -> Option<(FunctionId, Vec<usize>)> {
		self.reaches_c(span)?;
		let entry = &self.functions[function.0 as usize];
		let name = entry.name;
		let signature = entry.signature.as_ref()?;
		let Some(Given::Symbol(symbol)) = signature.outside.as_deref().cloned() else {
			return None;
		};
		let parameters: Vec<_> = (entry.parameters().iter())
			.filter_map(|parameter| Some((parameter.parameter_name(), parameter.value_type?)))
			.collect();
		let positions = self.positions(name, span, arguments, &parameters, |_| false)?;
		let mut passed = vec![(Passing::Value, Type::Never); parameters.len()];
		let mut given = Vec::new();
		for ((position, value), &argument) in positions.into_iter().zip(arguments) {
			let mut ty = parameters[position].1;
			if let Type::Function(_) = ty {
				ty = self.callback_type(body, value, ty)?;
			}
			passed[position] = match ty {
				// The rehearsal of a loop doesn't keep the functions that it writes.
				Type::Function(_) if !self.loops.is_rehearsal() => {
					(self.callback_of_c(body, value, ty)?, ty)
				}
				_ => {
					given.push(argument);
					let is_changed =
						(self.types.function(symbol.interface).contract.access).mutates(position);
					self.passing(body, value, ty, is_changed)?
				}
			};
		}
		let is_declared = |(&(passing, ty), &(_, declared)): (&(_, _), &(_, _))| {
			passing == Passing::Value && ty == declared
		};
		if passed.iter().zip(&parameters).all(is_declared) {
			return Some((function, given));
		}
		let key = (function, passed);
		if let Some(&known) = self.foreign.calls.get(&key) {
			return Some((known, given));
		}
		let instance = self.foreign_instance(function, &symbol, &key.1)?;
		self.foreign.calls.insert(key, instance);
		Some((instance, given))
	}

	/// How an argument reaches a parameter of C, and the type that the function receives.
	fn passing(
		&mut self,
		body: &Body<'tree>,
		argument: usize,
		parameter: Type,
		is_changed: bool,
	) -> Option<(Passing, Type)> {
		let Some(target) = self.pointed(parameter) else {
			return Some((Passing::Value, parameter));
		};
		let given = match syntax::view(self.tree, argument) {
			View::None => return Some((Passing::Value, parameter)),
			View::List(_) => {
				let list = self.probe_type(body, argument);
				list.unwrap_or_else(|| self.types.array(Type::Never))
			}
			_ => (self.probe_type(body, argument)).unwrap_or(Type::Never),
		};
		let given_target = self.pointed(given);
		// C reads or fills a variable that holds a pointer.
		let is_place = self.pointed(target).is_some()
			&& given_target != Some(target)
			&& (given_target.is_some() || given == Type::None && is_changed);
		let is_text = |ty: &Type| matches!(ty, Type::String | Type::Literal(_));
		let passing = match given {
			Type::Never => Passing::Value,
			_ if target == Type::String => match self.types.members(&given).iter().all(is_text) {
				true => Passing::Text,
				false => Passing::Value,
			},
			Type::Array(_) => Passing::Items,
			_ if is_place => Passing::Address,
			Type::None => Passing::Value,
			_ if given_target.is_some() => Passing::Value,
			_ => Passing::Address,
		};
		let span = self.span(argument);
		let received = match (passing, given) {
			(Passing::Text, _) if is_changed => {
				let message = "C can't change a `String`: declare a `Pointer<c.Char>`, and give it an `Array<c.Char>`";
				self.error(codes::FOREIGN_LAYOUT, message, span);
				return None;
			}
			(Passing::Text, _) => Type::String,
			(Passing::Items, Type::Array(array)) => {
				if array.only_grows() || array.is_pool() {
					let message = "C needs items that follow one another, and this collection has several blocks of them: give it an `Array`";
					self.error(codes::FOREIGN_LAYOUT, message, span);
					return None;
				}
				let item = match (target, self.types.item_type(array)) {
					// Nothing is behind the address of an empty list.
					(Type::Void, Type::Never) => {
						Type::Integer(IntegerBase::UInt8.whole(self.target))
					}
					(Type::Void, item) => item,
					_ => target,
				};
				self.c_type(item, span)?;
				self.types.array_with_storage(item, array.storage)
			}
			(Passing::Address, _) => {
				let ty = if target == Type::Void { given } else { target };
				self.c_type(ty, span)?;
				ty
			}
			_ => self.designating(parameter, given),
		};
		Some((passing, received))
	}

	/// The type that a function given to C must have.
	fn callback_type(&mut self, body: &mut Body<'tree>, value: usize, ty: Type) -> Option<Type> {
		if let Some(given) = self.probe_type(body, value) {
			return Some(self.designating(ty, given));
		}
		let Type::Function(id) = ty else {
			return Some(ty);
		};
		if !syntax::lambda(self.tree, value) {
			return Some(ty);
		}
		let mut signature = self.types.function(id).clone();
		let written = self.arrow_signature(value)?.parameters;
		for (ty, &parameter) in signature.parameters.iter_mut().zip(written) {
			if let syntax::Parameter::Typed {
				type_expression, ..
			} = syntax::parameter(self.tree, parameter)
			{
				let given = self.parameter_type(body, type_expression)?;
				*ty = self.designating(*ty, given);
			}
		}
		Some(self.add_signature(signature))
	}

	/// A type of C with the targets of another one in place of `Void`: C converts any pointer to
	/// `void *`, and lets a function read what is behind it.
	fn designating(&mut self, ty: Type, given: Type) -> Type {
		if let (Type::Function(id), Type::Function(given)) = (ty, given) {
			let mut signature = self.types.function(id).clone();
			let given = self.types.function(given).clone();
			for (ty, given) in signature.parameters.iter_mut().zip(given.parameters) {
				*ty = self.designating(*ty, given);
			}
			signature.result = self.designating(signature.result, given.result);
			return self.add_signature(signature);
		}
		let (Some(Type::Void), Some(target)) = (self.pointed(ty), self.pointed(given)) else {
			return ty;
		};
		let pointer = self.types.pointer(target);
		match ty {
			Type::Pointer(_) => pointer,
			_ => self.optional(pointer),
		}
	}

	/// The function of the program that C can call.
	fn callback_of_c(
		&mut self,
		body: &mut Body<'tree>,
		argument: usize,
		ty: Type,
	) -> Option<Passing> {
		let value = self.value(body, argument, Wants::Type(ty))?;
		if let ExpressionKind::Closure(function, captured) = &value.expression.kind
			&& captured.is_empty()
		{
			let function = *function;
			self.record_call(function, value.span())?;
			self.needs_program();
			let given = (function.0 as usize, value.span());
			self.foreign.callbacks.push(given);
			return Some(Passing::Code(function));
		}
		let message = "C receives the address of this function: name a function that the file declares, or write one here that uses no variable around it";
		self.error(codes::FOREIGN_CALLBACK, message, value.span());
		None
	}

	/// Nothing shows when C calls a function, which could then find a value half changed.
	pub(crate) fn check_callbacks(&mut self) {
		for (callback, span) in std::mem::take(&mut self.foreign.callbacks) {
			let mut pending = vec![callback];
			let mut seen = HashSet::new();
			let mut read = None;
			while let Some(function) = pending.pop().filter(|_| read.is_none()) {
				if seen.insert(function) {
					let node = &self.graph[function];
					let is_mutable = |&&module: &&_| self.globals.kind(module).is_mutable();
					read = node.reads.iter().chain(&node.writes).find(is_mutable);
					pending.extend(&node.calls);
				}
			}
			if let Some(&module) = read {
				let name = self.text(self.globals.name_of(module));
				let message = format!(
					"C can call this function at any time, so it can't use `{name}`, which is `mutable`: give C a pointer to the data that the function needs"
				);
				self.error(codes::FOREIGN_CALLBACK, message, span);
			}
		}
	}

	/// The function of the same symbol for these arguments.
	fn foreign_instance(
		&mut self,
		function: FunctionId,
		symbol: &Symbol,
		passed: &[(Passing, Type)],
	) -> Option<FunctionId> {
		let entry = &self.functions[function.0 as usize];
		let parts = passed.iter().map(|&(passing, ty)| {
			let callback = match passing {
				Passing::Code(callback) => self.functions[callback.0 as usize].identity,
				_ => 0,
			};
			let way = std::mem::discriminant(&passing);
			(way, callback, self.types.identity(ty))
		});
		let identity = identity((entry.identity, parts.collect::<Vec<_>>()));
		let names: Vec<_> = (entry.parameters().iter())
			.map(|parameter| parameter.parameter_name())
			.collect();
		let named = (entry.name, entry.declaration);
		let interface = self.types.function(symbol.interface);
		let (result, declared) = (interface.result, interface.contract.access.clone());
		let received = passed.iter().zip(names).enumerate();
		let received =
			received.filter(|(_, ((passing, _), _))| !matches!(passing, Passing::Code(_)));
		let received: Vec<_> = received
			.map(|(position, (&(passing, ty), name))| {
				let is_changed = passing != Passing::Value && declared.mutates(position);
				(name, ty, is_changed)
			})
			.collect();
		let foreign = Foreign {
			code: ForeignCode::Symbol(symbol.name.clone()),
			arguments: passed.iter().map(|&(passing, _)| passing).collect(),
		};
		self.foreign_function(named, identity, foreign, &received, result)
	}

	/// The function that calls this method of a pointer.
	pub(crate) fn pointer_method(
		&mut self,
		receiver: Type,
		name: &'tree str,
	) -> Option<FunctionId> {
		let Type::Pointer(id) = receiver else {
			return None;
		};
		let (code, parameters, result) = self.pointer_code(self.types.pointer_target(id), name)?;
		let key = (code, receiver);
		if let Some(&known) = self.foreign.methods.get(&key) {
			return Some(known);
		}
		let identity = identity((name, self.types.identity(receiver)));
		let mut received = vec![("self", receiver, false)];
		received.extend(parameters.into_iter().map(|(name, ty)| (name, ty, false)));
		let foreign = Foreign {
			code: key.0.clone(),
			arguments: vec![Passing::Value; received.len()],
		};
		let function = self.foreign_function(
			(name, Name::default()),
			identity,
			foreign,
			&received,
			result,
		)?;
		self.foreign.methods.insert(key, function);
		Some(function)
	}

	fn pointer_code(&mut self, target: Type, name: &str) -> Option<PointerMethod> {
		let integer = Type::Integer(self.integer());
		Some(match (target, name) {
			(Type::Void, _) => return None,
			// Only C knows what an opaque structure holds.
			(Type::Object(id), _) if self.types.fields(id).is_empty() => return None,
			(Type::String, "toString") => (ForeignCode::Text, Vec::new(), Type::String),
			(Type::String, _) => return None,
			(_, "read") => (ForeignCode::Read, Vec::new(), target),
			(_, "write") => (ForeignCode::Write, vec![("value", target)], Type::Void),
			(_, "offset") => {
				let pointer = self.types.pointer(target);
				(
					ForeignCode::Offset(target),
					vec![("count", integer)],
					pointer,
				)
			}
			(_, "toArray") => {
				let mut count = self.integer();
				count.minimum = 0.into();
				let array = self.types.array(target);
				(
					ForeignCode::Copy,
					vec![("count", Type::Integer(count))],
					array,
				)
			}
			_ => return None,
		})
	}

	/// The function of a declaration that something else gives. C receives each parameter as it is.
	pub(super) fn declared_outside(&self, function: usize) -> Option<Function> {
		let entry = &self.functions[function];
		let signature = entry.signature.as_ref()?;
		let count = signature.parameters().len();
		let outside = match signature.outside.as_deref()? {
			Given::Symbol(symbol) => Outside::Foreign(Foreign {
				code: ForeignCode::Symbol(symbol.name.clone()),
				arguments: vec![Passing::Value; count],
			}),
			Given::Platform(platform) => Outside::Platform(platform.clone()),
		};
		Some(Function {
			name: self.function_label(function),
			identity: entry.identity,
			is_reused: false,
			span: entry.declaration.span(),
			parameter_count: count,
			result: entry.outcome()?.0,
			body: checked_body(signature.start.clone(), Block::default())?,
			outside: Some(outside),
			asked_at: None,
		})
	}

	/// Adds a function without a body, given its parameters and those that C changes.
	fn foreign_function(
		&mut self,
		(name, declaration): (&'tree str, Name),
		identity: u64,
		foreign: Foreign,
		received: &[(&'tree str, Type, bool)],
		result: Type,
	) -> Option<FunctionId> {
		let mut start = Body::new(ReturnRule::Written(result));
		start.declared_errors = Some(Type::Never);
		start.access.parameters = received.len();
		for &(name, ty, _) in received {
			let span = SourceSpan::new(0, 0);
			let kind = LocalKind::Parameter;
			start.declare(name, span, kind, Some(ty)).ok()?;
		}
		let changed = received.iter().enumerate();
		let changed = changed.filter(|(_, (.., is_changed))| *is_changed);
		let changed = changed.map(|(position, &(_, ty, _))| (position, ty));
		start.access.interface = Access::changing(changed);
		let signature = Signature {
			contract: Contract {
				access: Box::new(start.access.interface.clone()),
				..Contract::default()
			},
			start,
			defaults: vec![None; received.len()],
			variadic: false,
			parameter_nodes: &[],
			forward: None,
			outside: None,
			condition: None,
			errors: None,
			body: 0,
		};
		let callees = foreign.callbacks().collect();
		let mut entry = FunctionEntry::generated(Function {
			name: "%foreign".to_owned(),
			identity,
			is_reused: false,
			span: declaration.span(),
			parameter_count: received.len(),
			result,
			body: checked_body(signature.start.clone(), Block::default())?,
			outside: Some(Outside::Foreign(foreign)),
			asked_at: None,
		});
		(entry.name, entry.declaration) = (name, declaration);
		entry.signature = Some(signature);
		entry.callees = callees;
		self.functions.push(entry);
		Some(FunctionId(self.functions.len() as u32 - 1))
	}
}
