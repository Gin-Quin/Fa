//! Generic function values (phase 2 of "Generic functions carry their list
//! on the function value", `design/decisions.md`; the design is in
//! `design/archive/llvm-backend-plan.md`, "Generic function values").
//!
//! A value of a generic function type, `<T>(value: T) => T`, is a closure
//! pair like any function value, `{ ptr table, ptr environment }`, with no
//! box: `table` points to a constant array holding one entry per instance
//! of its type that the program uses, in an order fixed for the type, and
//! the environment is the one every instance of the lambda reads. An entry
//! has the indirect call convention of its instance (`indirect_type`).
//!
//! The instances a type needs are known from the whole program: every call
//! of a value of the type (`transform(1)`, `transform<String>("a")`), and
//! every conversion to a function type that isn't generic, adds its type
//! arguments to the type's *class* (the generic function types equal once
//! their parameters are renamed and their constraints erased: a value of a
//! narrower type is accepted by a wider place). Every *producer* of a value
//! of the class (a generic lambda, under the bindings of the instance around
//! it, or a generic function declaration used as a value) gets a table with
//! an entry for each of them; an instance its constraints don't allow is a
//! trap, never called (no value of that producer reaches such a call). The
//! tables are filled at the end of the lowering, until no entry asks for
//! another instance; a class that keeps growing (a polymorphic recursion,
//! `f` called at `Array<T>` from its instance at `T`) is an error naming it.
//!
//! A program compiled per unit (design/decisions.md, "Generic function
//! tables per unit") reports its producers and the instances it calls to
//! the driver: the tables (`fa.gv.table.<module>.<node>[.<bindings>]`) and
//! the indices (`fa.gv.index.<class>.<instance>`) are external hidden
//! symbols; once the instance waves are over, the waves of the producers'
//! modules define their entries (`fa.gv.entry.…`), and the entry object
//! defines the tables and the indices (`units.rs`).

use std::cell::RefCell;

use fa_analyzer::analysis::GenericMethod;
use fa_analyzer::ids::{FileId, NodeId, ParamId, TypeId};
use fa_analyzer::types::{Bindings, TypeKind, TypeStore};
use inkwell::module::Linkage;
use inkwell::values::{FunctionValue, GlobalValue, PointerValue};
use rustc_hash::FxHashMap;

use crate::error::Error;
use crate::lower::values::{Repr, Val};
use crate::lower::{FAST_CALLING_CONVENTION, Lowering};

/// The most instances a generic function type may have: more is a
/// polymorphic recursion (its instances keep growing).
pub(crate) const MOST_INSTANCES: usize = 64;

type GenericInstance = (Vec<Repr>, Vec<TypeId>, Vec<GenericMethod>);
type ProducerKey = (
	FileId,
	NodeId,
	Vec<(Repr, TypeId)>,
	Vec<(ParamId, GenericMethod)>,
);

/// A table of `class_adapter_table`: its placeholder, the file, the value's
/// type and the type it is given as, the node.
type AdapterRequest<'ctx> = (GlobalValue<'ctx>, FileId, TypeId, TypeId, NodeId);

/// An adapter of `function_adapter` to lower: the adapter, the file, the
/// value's type and the type it is given as, the index of the value's
/// instance in its table (a generic value), the node.
type AdapterBody<'ctx> = (
	FunctionValue<'ctx>,
	FileId,
	TypeId,
	TypeId,
	Option<usize>,
	NodeId,
);

type ProducerBindings = (
	FxHashMap<ParamId, Repr>,
	FxHashMap<ParamId, TypeId>,
	Vec<(ParamId, GenericMethod)>,
);

/// The generic function types equal up to the names of their parameters.
pub(crate) struct GenericClass {
	/// The first type of the class met (global ids).
	representative: TypeId,
	/// Its own parameters (global ids).
	generics: Vec<ParamId>,
	/// The instances, in table order: the type arguments' representations
	/// and types.
	instances: Vec<GenericInstance>,
}

/// What makes values of a class.
#[derive(Clone)]
enum ProducerKind {
	/// A generic lambda, under the bindings of the instance around it.
	Lambda,
	/// A generic function declaration used as a value.
	Declaration,
	/// A generic function value of the first type given as the second, of
	/// the class.
	ClassAdapter(TypeId, TypeId),
}

/// A maker of values of a class, and its table.
pub(crate) struct Producer<'ctx> {
	class: usize,
	file: FileId,
	node: NodeId,
	kind: ProducerKind,
	bindings: FxHashMap<ParamId, Repr>,
	types: FxHashMap<ParamId, TypeId>,
	methods: Vec<(ParamId, GenericMethod)>,
	/// Stands for the table until it is defined (`finish_generic_tables`).
	placeholder: GlobalValue<'ctx>,
	entries: Vec<PointerValue<'ctx>>,
}

/// The classes and the producers of the program.
#[derive(Default)]
pub(crate) struct GenericValues<'ctx> {
	classes: Vec<GenericClass>,
	producers: Vec<Producer<'ctx>>,
	keys: FxHashMap<ProducerKey, usize>,
	/// The tables of `class_adapter_table`, not yet producers.
	adapters: RefCell<Vec<AdapterRequest<'ctx>>>,
	/// The adapters of `function_adapter`, not yet lowered.
	pub(crate) adapter_bodies: RefCell<Vec<AdapterBody<'ctx>>>,
}

impl<'ctx> Lowering<'_, 'ctx> {
	/// The parameters of a generic function type (its own), empty for any
	/// other type.
	pub(crate) fn own_generics(&self, ty: TypeId) -> Vec<ParamId> {
		let types = self.types();
		let TypeKind::Function(sig) = types.kind(ty) else {
			return Vec::new();
		};
		types
			.list_items(types.sig(sig).generics)
			.iter()
			.filter_map(|&generic| match types.kind(generic) {
				TypeKind::Param(param) => Some(param),
				_ => None,
			})
			.collect()
	}

	/// Whether a type is a generic function type.
	pub(crate) fn is_generic_function_type(&self, ty: TypeId) -> bool {
		!self.own_generics(ty).is_empty()
	}

	/// A generic function type with its own parameters bound to `arguments`
	/// (both concrete): the type of an instance.
	fn instantiate_generic(&self, generic: TypeId, arguments: &[TypeId]) -> TypeId {
		let module = self.session.module_id(self.file);
		let mut merger = self.types().merger(Some(module));
		let global = merger.ty(generic);
		let arguments: Vec<TypeId> = arguments.iter().map(|&ty| merger.ty(ty)).collect();
		let module = merger.module(module);
		drop(merger);
		let mut scratch = TypeStore::view(self.types().global());
		let own = scratch_generics(&scratch, global);
		let bindings = Bindings {
			params: own,
			types: arguments,
			..Default::default()
		};
		let instance = scratch.substitute(global, &bindings);
		let mut merger = scratch.merger(Some(module));
		merger.ty(instance)
	}

	/// A type with parameters bound to `arguments` (concrete): the type of an
	/// instance of a generic function declaration (`identity` given to `map`).
	pub(crate) fn substitute_params(
		&self,
		ty: TypeId,
		params: &[ParamId],
		arguments: &[TypeId],
	) -> TypeId {
		let module = self.session.module_id(self.file);
		let mut merger = self.types().merger(Some(module));
		let global = merger.ty(ty);
		let params: Vec<ParamId> = params.iter().map(|&param| merger.param(param)).collect();
		let arguments: Vec<TypeId> = arguments.iter().map(|&ty| merger.ty(ty)).collect();
		let module = merger.module(module);
		drop(merger);
		let mut scratch = TypeStore::view(self.types().global());
		let instance = scratch.substitute(
			global,
			&Bindings {
				params,
				types: arguments,
				..Default::default()
			},
		);
		let mut merger = scratch.merger(Some(module));
		merger.ty(instance)
	}

	/// The class of a (concrete) generic function type.
	fn generic_class(&mut self, ty: TypeId) -> usize {
		let module = self.session.module_id(self.file);
		let mut merger = self.types().merger(Some(module));
		let global = merger.ty(ty);
		drop(merger);
		let mut scratch = TypeStore::view(self.types().global());
		let own = scratch_generics(&scratch, global);
		for (index, class) in self.generic_values.classes.iter().enumerate() {
			if class.generics.len() != own.len() {
				continue;
			}
			if class.representative == global {
				return index;
			}
			if crate::map_facts::same_function_class(&mut scratch, global, class.representative) {
				return index;
			}
		}
		self.generic_values.classes.push(GenericClass {
			representative: global,
			generics: own,
			instances: Vec::new(),
		});
		self.generic_values.classes.len() - 1
	}

	/// The index of an instance of a class (added when new).
	fn class_instance(
		&mut self,
		class: usize,
		reprs: Vec<Repr>,
		types: Vec<TypeId>,
		methods: Vec<GenericMethod>,
		node: NodeId,
	) -> Result<usize, Error> {
		let site = self.location(node.index());
		let data = &self.generic_values.classes[class];
		if let Some(index) = data
			.instances
			.iter()
			.position(|(known, _, selected)| *known == reprs && *selected == methods)
		{
			return Ok(index);
		}
		if data.instances.len() >= MOST_INSTANCES {
			// the cycle: the call that keeps asking for a new instance, and
			// the first types it asked for
			let representative = data.representative;
			let types = self.types();
			let growing: Vec<String> = data
				.instances
				.iter()
				.take(3)
				.map(|(_, arguments, _)| {
					arguments
						.iter()
						.map(|&ty| types.display(ty))
						.collect::<Vec<_>>()
						.join(", ")
				})
				.collect();
			return Err(Error::Diagnostics(format!(
				"{site}: error: the generic function type `{}` is called here at a new type in each of its instances (`{}`, …): a polymorphic recursion has no end of instances to compile; call it at types that don't grow",
				self.types().display(representative),
				growing.join("`, `")
			)));
		}
		let data = &mut self.generic_values.classes[class];
		data.instances.push((reprs, types, methods));
		Ok(data.instances.len() - 1)
	}

	/// The producer of a class for a node of the file being lowered, under
	/// the current bindings (a lambda) or none (a declaration).
	fn producer(
		&mut self,
		class: usize,
		node: NodeId,
		kind: ProducerKind,
		context: ProducerBindings,
	) -> usize {
		let (bindings, types, mut methods) = context;
		let mut entries: Vec<_> = bindings
			.iter()
			.map(|(&param, &repr)| (param, repr))
			.collect();
		entries.sort_by_key(|(param, _)| *param);
		methods.sort_by_key(|(param, method)| (*param, method.name));
		let key = (
			self.file,
			node,
			entries
				.into_iter()
				.map(|(param, repr)| (repr, types.get(&param).copied().unwrap_or(TypeId::UNKNOWN)))
				.collect(),
			methods.clone(),
		);
		if let Some(&producer) = self.generic_values.keys.get(&key) {
			return producer;
		}
		let index = self.generic_values.producers.len();
		let placeholder = self.module.add_global(
			self.context.i8_type(),
			None,
			&format!("fa.generic_table.{index}"),
		);
		self.generic_values.producers.push(Producer {
			class,
			file: self.file,
			node,
			kind,
			bindings,
			types,
			methods,
			placeholder,
			entries: Vec::new(),
		});
		self.generic_values.keys.insert(key, index);
		index
	}

	/// Whether two generic function types are of the same class.
	pub(crate) fn same_generic_class(&self, left: TypeId, right: TypeId) -> bool {
		let mut merger = self.types().merger(Some(self.session.module_id(self.file)));
		let (left, right) = (merger.ty(left), merger.ty(right));
		drop(merger);
		let mut scratch = TypeStore::view(self.types().global());
		left == right || crate::map_facts::same_function_class(&mut scratch, left, right)
	}

	/// The table of a generic function value of type `from` given as `to`, of
	/// another class: a producer made and filled by `fill_generic_tables`.
	pub(crate) fn class_adapter_table(
		&self,
		from: TypeId,
		to: TypeId,
		node: NodeId,
	) -> Result<PointerValue<'ctx>, Error> {
		if self.is_split() {
			let what = "a generic function value given as a generic function type of another class (split build)";
			return Err(self.unsupported(node.index(), what));
		}
		let table = self
			.module
			.add_global(self.context.i8_type(), None, "fa.generic_table");
		let (from, to) = (self.concrete_type(from), self.concrete_type(to));
		let request = (table, self.file, from, to, node);
		self.generic_values.adapters.borrow_mut().push(request);
		Ok(table.as_pointer_value())
	}

	/// A type of this unit's view in the global store (shared by the units of
	/// a build).
	fn global_type(&self, ty: TypeId) -> TypeId {
		let module = self.session.module_id(self.file);
		let mut merger = self.types().merger(Some(module));
		merger.ty(ty)
	}

	/// The key of the class of a (concrete) generic function type, the same
	/// in every unit of a build: the stable hash of the type with its own
	/// parameters replaced by markers, in order (their names and
	/// constraints left out, as `generic_class` compares them).
	fn class_key(&self, ty: TypeId) -> String {
		let global = self.global_type(ty);
		let mut scratch = TypeStore::view(self.types().global());
		let own = scratch_generics(&scratch, global);
		let markers: Vec<TypeId> = (0..own.len())
			.map(|index| scratch.string_literal(&format!("\u{1}fa.generic.{index}")))
			.collect();
		let marked = scratch.substitute(
			global,
			&Bindings {
				params: own,
				types: markers,
				..Default::default()
			},
		);
		format!("{:x}", scratch.stable_hash(marked))
	}

	/// The key of an instance: the stable hashes of its type arguments.
	fn instance_key(&self, arguments: &[TypeId]) -> String {
		let hashes: Vec<String> = arguments
			.iter()
			.map(|&argument| format!("{:x}", self.types().stable_hash(argument)))
			.collect();
		hashes.join("_")
	}

	fn global_methods(&self, methods: &[GenericMethod]) -> Vec<GenericMethod> {
		let mut merger = self.types().merger(Some(self.session.module_id(self.file)));
		methods
			.iter()
			.map(|method| method.merged(&mut merger))
			.collect()
	}

	/// The table of the values a node makes: a placeholder this module
	/// defines at the end, or, compiled per unit, the table the entry
	/// object defines once every instance of the class is known (the
	/// producer reported to the driver).
	fn generic_table_of(
		&mut self,
		ty: TypeId,
		node: NodeId,
		kind: ProducerKind,
		context: ProducerBindings,
	) -> Result<PointerValue<'ctx>, Error> {
		if !self.is_split() {
			let class = self.generic_class(ty);
			let producer = self.producer(class, node, kind, context);
			return Ok(self.generic_values.producers[producer]
				.placeholder
				.as_pointer_value());
		}
		// the bindings of the instance around a lambda, by the position of
		// each parameter in its owner's list (what another session can
		// find again)
		let mut bindings = Vec::new();
		let mut methods = Vec::new();
		{
			let (captured_bindings, captured_types, captured_methods) = context;
			let current: Vec<(ParamId, Repr)> = captured_bindings
				.iter()
				.map(|(&param, &repr)| (param, repr))
				.collect();
			for (param, repr) in current {
				let owner = if matches!(kind, ProducerKind::Declaration) {
					self.generic_functions
						.get(&node)
						.and_then(|info| info.generics.iter().position(|&generic| generic == param))
						.map(|index| (node.index() as u32, index as u32))
				} else {
					self.generic_functions
						.iter()
						.filter_map(|(owner, info)| {
							info.generics
								.iter()
								.position(|&generic| generic == param)
								.map(|index| (owner.index() as u32, index as u32))
						})
						.min()
				};
				let bound = captured_types
					.get(&param)
					.copied()
					.or_else(|| self.instance_types.borrow().get(&(param, repr)).copied());
				let (Some((owner, index)), Some(bound)) = (owner, bound) else {
					return Err(self.unsupported(
						node.index(),
						"a generic lambda in this instance (split build)",
					));
				};
				bindings.push((owner, index, self.global_type(bound)));
			}
			bindings.sort_by_key(|&(owner, index, _)| (owner, index));
			for (param, method) in captured_methods {
				let owner = if matches!(kind, ProducerKind::Declaration) {
					self.generic_functions
						.get(&node)
						.and_then(|info| info.generics.iter().position(|&generic| generic == param))
						.map(|index| (node.index() as u32, index as u32))
				} else {
					self.generic_functions
						.iter()
						.filter_map(|(owner, info)| {
							info.generics
								.iter()
								.position(|&generic| generic == param)
								.map(|index| (owner.index() as u32, index as u32))
						})
						.min()
				};
				if let Some((owner, index)) = owner {
					methods.push((owner, index, self.global_methods(&[method])[0].clone()));
				}
			}
			methods.sort_by_key(|(owner, index, method)| (*owner, *index, method.name));
		}
		Ok(self.record_generic_table(
			ty,
			self.session.module(self.file).to_string(),
			node,
			matches!(kind, ProducerKind::Lambda),
			bindings,
			methods,
		))
	}

	fn record_generic_table(
		&mut self,
		ty: TypeId,
		module: String,
		node: NodeId,
		lambda: bool,
		bindings: Vec<(u32, u32, TypeId)>,
		methods: Vec<(u32, u32, GenericMethod)>,
	) -> PointerValue<'ctx> {
		let mut table = format!("fa.gv.table.{module}.{}", node.index());
		if !bindings.is_empty() {
			let types: Vec<TypeId> = bindings.iter().map(|&(_, _, ty)| ty).collect();
			table.push('.');
			table.push_str(&self.instance_key(&types));
		}
		let selected: Vec<_> = methods
			.iter()
			.map(|(_, _, method)| method.clone())
			.collect();
		table.push_str(&super::units::method_instance_suffix(
			self.types(),
			&selected,
		));
		let global = match self.module.get_global(&table) {
			Some(global) => global,
			None => {
				let global = self.module.add_global(self.context.i8_type(), None, &table);
				global.set_linkage(Linkage::External);
				global.set_constant(true);
				global.set_visibility(inkwell::GlobalVisibility::Hidden);
				global
			}
		};
		let producer = crate::split::GenericProducer {
			table,
			class: self.class_key(ty),
			module,
			node: node.index() as u32,
			lambda,
			bindings,
			methods,
		};
		let needs = self.generic_needs_mut();
		if !needs.producers.contains(&producer) {
			needs.producers.push(producer);
		}
		global.as_pointer_value()
	}

	/// The index of an instance in the tables of its class: a constant, or,
	/// compiled per unit, the constant the entry object defines once every
	/// instance of the class is known (`fa.gv.index.<class>.<instance>`,
	/// folded by the link's optimization).
	fn instance_index(
		&mut self,
		generic: TypeId,
		reprs: Vec<Repr>,
		arguments: &[TypeId],
		methods: &[GenericMethod],
		node: NodeId,
	) -> Result<inkwell::values::IntValue<'ctx>, Error> {
		if !self.is_split() {
			let class = self.generic_class(generic);
			let index =
				self.class_instance(class, reprs, arguments.to_vec(), methods.to_vec(), node)?;
			return Ok(self.usize.const_int(index as u64, false));
		}
		let arguments: Vec<TypeId> = arguments
			.iter()
			.map(|&argument| self.global_type(argument))
			.collect();
		let instance = crate::split::GenericInstance {
			class: self.class_key(generic),
			key: format!(
				"{}{}",
				self.instance_key(&arguments),
				super::units::method_instance_suffix(self.types(), methods)
			),
			arguments,
			methods: self.global_methods(methods),
		};
		let symbol = instance.index_symbol();
		let global = match self.module.get_global(&symbol) {
			Some(global) => global,
			None => {
				let global = self.module.add_global(self.usize, None, &symbol);
				global.set_linkage(Linkage::External);
				global.set_constant(true);
				global.set_visibility(inkwell::GlobalVisibility::Hidden);
				global
			}
		};
		let needs = self.generic_needs_mut();
		if !needs.instances.contains(&instance) {
			needs.instances.push(instance);
		}
		Ok(self
			.builder
			.build_load(self.usize, global.as_pointer_value(), "")?
			.into_int_value())
	}

	/// Defines the entry of a producer's table for an instance of its class
	/// (an instance wave of the producer's module), exported for the table
	/// the entry object defines.
	pub(crate) fn define_generic_entry(
		&mut self,
		request: &crate::split::GenericEntryRequest,
		files: &[FileId],
	) -> Result<(), Error> {
		let producer = &request.producer;
		let unsupported = |message: &str| Error::Unsupported {
			message: message.to_string(),
			location: String::new(),
		};
		let Some(&file) = files
			.iter()
			.find(|&&file| self.session.module(file) == producer.module)
		else {
			return Err(unsupported(
				"a generic function value of another unit (split build)",
			));
		};
		let current = self.file;
		self.switch_file(file);
		let result = self.define_generic_entry_in_file(request);
		self.switch_file(current);
		result
	}

	fn define_generic_entry_in_file(
		&mut self,
		request: &crate::split::GenericEntryRequest,
	) -> Result<(), Error> {
		let producer = &request.producer;
		let node = NodeId::new(producer.node as usize);
		if !producer.lambda {
			let count = self.declaration_owner_params(node).len();
			if producer.bindings.len() != count
				|| producer
					.bindings
					.iter()
					.enumerate()
					.any(|(index, &(owner, position, _))| {
						owner != producer.node || position as usize != index
					})
				|| producer.methods.iter().any(|(owner, position, _)| {
					*owner != producer.node || *position as usize >= count
				}) {
				return Err(self.unsupported(
					node.index(),
					"an incomplete generic declaration owner (split build)",
				));
			}
		}
		// the bindings of the instance around a lambda
		let mut bindings = FxHashMap::default();
		let mut types = FxHashMap::default();
		for &(owner, index, bound) in &producer.bindings {
			let Some(param) = self
				.generic_functions
				.get(&NodeId::new(owner as usize))
				.and_then(|info| info.generics.get(index as usize).copied())
			else {
				return Err(self.unsupported(node.index(), "this generic lambda (split build)"));
			};
			let repr = self.repr_of(bound, node.index())?;
			self.note_instance_types(&[param], &[bound], &[repr]);
			bindings.insert(param, repr);
			types.insert(param, bound);
		}
		let mut reprs = Vec::new();
		for &argument in &request.instance.arguments {
			reprs.push(self.repr_of(argument, node.index())?);
		}
		let kind = if producer.lambda {
			ProducerKind::Lambda
		} else {
			ProducerKind::Declaration
		};
		let saved = self.bindings.replace(bindings);
		let saved_types = self.type_bindings.replace(types);
		let mut captured_methods = Vec::new();
		for &(owner, index, ref method) in &producer.methods {
			let param = self
				.generic_functions
				.get(&NodeId(owner))
				.and_then(|info| info.generics.get(index as usize))
				.copied()
				.ok_or_else(|| self.unsupported(node.index(), "this captured generic method"))?;
			captured_methods.push((param, method.clone()));
		}
		let saved_methods = self.method_bindings.replace(captured_methods);
		let entry = self.generic_entry_in_file(
			node,
			kind,
			&reprs,
			&request.instance.arguments,
			&request.instance.methods,
		);
		self.bindings.replace(saved);
		self.type_bindings.replace(saved_types);
		self.method_bindings.replace(saved_methods);
		let entry = entry?;
		let name = producer.entry_symbol(&request.instance);
		self.export_entry(entry, &name)?;
		self.generic_needs_mut().entries.push(name);
		Ok(())
	}

	/// Exports the function at `entry` as `name`: renamed when no other name
	/// is needed, else through a function of its own that calls it.
	fn export_entry(&mut self, entry: PointerValue<'ctx>, name: &str) -> Result<(), Error> {
		let target_name = entry.get_name().to_string_lossy().into_owned();
		let Some(target) = self.module.get_function(&target_name) else {
			return Err(Error::Llvm(format!(
				"the entry `{target_name}` is no function"
			)));
		};
		let shared = target_name.starts_with("fa.gv.entry.")
			|| target_name == "fa.generic_instance_never_called"
			|| self.is_exported(&target_name);
		if !shared {
			target.as_global_value().set_name(name);
			self.export_symbol(name.to_string());
			return Ok(());
		}
		let ty = target.get_type();
		let function = self.module.add_function(name, ty, None);
		function.set_call_conventions(target.get_call_conventions());
		// its parameters are passed as the entry's are (a result slot says
		// how, `return_destinations.rs`)
		for index in 0..function.count_params() {
			let location = inkwell::attributes::AttributeLoc::Param(index);
			for attribute in target.attributes(location) {
				function.add_attribute(location, attribute);
			}
		}
		let builder = self.context.create_builder();
		builder.position_at_end(self.context.append_basic_block(function, "entry"));
		let arguments: Vec<inkwell::values::BasicMetadataValueEnum<'ctx>> = function
			.get_param_iter()
			.map(|param| param.into())
			.collect();
		let call = builder.build_call(target, &arguments, "")?;
		call.set_call_convention(target.get_call_conventions());
		call.set_tail_call(true);
		match call.try_as_basic_value().basic() {
			Some(value) => builder.build_return(Some(&value))?,
			None => builder.build_return(None)?,
		};
		self.export_symbol(name.to_string());
		Ok(())
	}

	/// A generic lambda evaluated, `<T>(value: T) => value`, or a local
	/// generic function that produces like one, used as a value at `node`
	/// ([`Self::produces_like_a_lambda`]): its table, under the bindings of
	/// the instance around it, and a new environment.
	pub(crate) fn generic_lambda_value(
		&mut self,
		producer: NodeId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let ty = self.concrete_type(self.type_of(node));
		let context = (
			self.bindings.borrow().clone(),
			self.type_bindings.borrow().clone(),
			self.method_bindings.borrow().clone(),
		);
		let table = self.generic_table_of(ty, producer, ProducerKind::Lambda, context)?;
		let lambda = self.generic_functions[&producer].lambda;
		let captures = self.find_captures(lambda);
		// the environment of every instance (`declare_function` decides the same)
		let by_reference = self.captures_by_reference(lambda);
		// a copying local function's copies, taken where it is declared
		let environment = match self.copied_environment(producer, true)? {
			Some(environment) => environment,
			None => self.build_environment(&captures, by_reference, node)?,
		};
		let closure = self.closure_pair(table, environment, self.type_of(node))?;
		Ok(if by_reference {
			closure
		} else {
			self.fresh(closure)
		})
	}

	/// A generic function declaration used as a generic function value: its
	/// table, with no environment.
	pub(crate) fn generic_declaration_value(
		&mut self,
		declaration: NodeId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		self.generic_declaration_value_in(self.file, declaration, node)
	}

	pub(crate) fn generic_declaration_value_in(
		&mut self,
		file: FileId,
		declaration: NodeId,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let ty = self.concrete_type(self.type_of(node));
		if !self.is_generic_function_type(ty) {
			return Err(self.unsupported(node.index(), "this generic function value"));
		}
		if file == self.file && self.produces_like_a_lambda(declaration) {
			return self.generic_lambda_value(declaration, node);
		}
		let params = self
			.generic_type_methods
			.get(&(file, declaration))
			.map(|(params, _)| params.clone())
			.unwrap_or_default();
		let context = self.fixed_owner_context(&params, node)?;
		let current = self.file;
		self.switch_file(file);
		let table = self.generic_table_of(ty, declaration, ProducerKind::Declaration, context);
		self.switch_file(current);
		self.closure_pair(table?, self.pointer_type().const_null(), ty)
	}

	pub(crate) fn reached_generic_function_value(
		&mut self,
		reached: super::program::Reached,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		match reached {
			super::program::Reached::Function(file, declaration) => {
				self.generic_declaration_value_in(file, declaration, node)
			}
			super::program::Reached::RemoteFunction(key) => {
				let (module_id, keyed) = self.session.keyed(key).ok_or_else(|| {
					self.unsupported(
						node.index(),
						"this generic function declaration of another unit",
					)
				})?;
				let declaration = keyed.node;
				let owner = self
					.session
					.interface(module_id)
					.and_then(|interface| interface.function_owners.get(&declaration))
					.copied();
				let params = owner
					.and_then(|owner| {
						let module = self.types().decl_key_data(owner).module;
						let interface = self.session.interface(module)?;
						let list = interface.type_parameters.get(&interface.node_of(owner)?)?;
						Some(
							self.types()
								.list_items(*list)
								.iter()
								.filter_map(|&ty| match self.types().kind(ty) {
									TypeKind::Param(param) => Some(param),
									_ => None,
								})
								.collect::<Vec<_>>(),
						)
					})
					.unwrap_or_default();
				let (_bindings, types, selected) = self.fixed_owner_context(&params, node)?;
				let records = params
					.iter()
					.enumerate()
					.map(|(index, param)| (declaration.index() as u32, index as u32, types[param]))
					.collect();
				let methods = selected
					.iter()
					.map(|(param, method)| {
						let index = params
							.iter()
							.position(|known| known == param)
							.expect("a captured owner parameter");
						(
							declaration.index() as u32,
							index as u32,
							self.global_methods(std::slice::from_ref(method))[0].clone(),
						)
					})
					.collect();
				let ty = self.concrete_type(self.type_of(node));
				let module = self.types().module_path(module_id).to_string();
				let table =
					self.record_generic_table(ty, module, declaration, false, records, methods);
				self.closure_pair(table, self.pointer_type().const_null(), ty)
			}
			_ => Err(self.unsupported(node.index(), "this generic function value")),
		}
	}

	fn declaration_owner_params(&self, declaration: NodeId) -> Vec<ParamId> {
		self.generic_type_methods
			.get(&(self.file, declaration))
			.map(|(params, _)| params.clone())
			.unwrap_or_default()
	}

	fn fixed_owner_context(
		&self,
		params: &[ParamId],
		node: NodeId,
	) -> Result<ProducerBindings, Error> {
		if params.is_empty() {
			return Ok(Default::default());
		}
		let owner = self.call_method_owner(node).ok_or_else(|| {
			self.unsupported(
				node.index(),
				"this generic function value without its written owner",
			)
		})?;
		let given = self.types().list_items(owner.arguments);
		if params.len() != given.len() {
			return Err(
				self.unsupported(node.index(), "this generic function owner's argument tuple")
			);
		}
		let mut bindings = FxHashMap::default();
		let mut types = FxHashMap::default();
		for (&param, &argument) in params.iter().zip(given) {
			let argument = self.global_type(self.concrete_type(argument));
			if self.mentions_param(argument) {
				return Err(
					self.unsupported(node.index(), "this generic owner with an unbound argument")
				);
			}
			bindings.insert(param, self.repr_of(argument, node.index())?);
			types.insert(param, argument);
		}
		let mut methods = self.forwarded_methods(given);
		methods.extend(owner.methods.iter().cloned());
		let methods = methods
			.into_iter()
			.map(|method| {
				let method = self.concrete_method(method);
				let param = params
					.get(method.parameter as usize)
					.copied()
					.ok_or_else(|| {
						self.unsupported(node.index(), "this generic owner's method parameter")
					})?;
				Ok((param, method))
			})
			.collect::<Result<Vec<_>, Error>>()?;
		Ok((bindings, types, methods))
	}

	/// `{ table, environment }` as a value of type `ty`.
	fn closure_pair(
		&self,
		table: PointerValue<'ctx>,
		environment: PointerValue<'ctx>,
		ty: TypeId,
	) -> Result<Val<'ctx>, Error> {
		let closure = self.closure_type();
		let pair = self
			.builder
			.build_insert_value(closure.get_undef(), table, 0, "")?;
		let pair = self.builder.build_insert_value(pair, environment, 1, "")?;
		Ok(Val::new(Repr::Function(ty), pair.into_struct_value()))
	}

	/// The instance of a generic function value for the type arguments
	/// recorded at `node` (a call, a `f<Integer>`, or a value given where a
	/// function type that isn't generic is expected): a function value of
	/// the instance's type sharing the generic value's environment (a view
	/// of it, never registered as a temporary: storing it copies it).
	pub(crate) fn generic_instance_value(
		&mut self,
		value: Val<'ctx>,
		node: NodeId,
	) -> Result<Val<'ctx>, Error> {
		let Repr::Function(ty) = value.repr else {
			return Ok(value);
		};
		let generic = self.concrete_type(ty);
		if !self.is_generic_function_type(generic) {
			return Ok(value);
		}
		let Some(list) = self.analysis.instantiation(node) else {
			return Err(self.unsupported(node.index(), "this instance of a generic function"));
		};
		let given = self.types().list_items(list);
		let mut methods = self.call_methods(node, given);
		let arguments: Vec<TypeId> = self
			.types()
			.list_items(list)
			.iter()
			.map(|&argument| self.concrete_type(argument))
			.collect();
		// the arguments of the value's own parameters: the last ones (a
		// callee's free parameters come first, `check/calls.rs`)
		let count = self.own_generics(generic).len();
		if arguments.len() < count {
			return Err(self.unsupported(node.index(), "this instance of a generic function"));
		}
		let arguments = arguments[arguments.len() - count..].to_vec();
		let offset = given.len() - count;
		methods.retain_mut(|method| {
			if (method.parameter as usize) < offset {
				return false;
			}
			method.parameter -= offset as u16;
			true
		});
		let mut reprs = Vec::with_capacity(count);
		for &argument in &arguments {
			reprs.push(self.repr_of(argument, node.index())?);
		}
		let index = self.instance_index(generic, reprs, &arguments, &methods, node)?;
		let instance = self.instantiate_generic(generic, &arguments);
		let Some(raw) = value.value else {
			return Ok(value);
		};
		let pair = raw.into_struct_value();
		let table = self
			.builder
			.build_extract_value(pair, 0, "")?
			.into_pointer_value();
		let environment = self
			.builder
			.build_extract_value(pair, 1, "")?
			.into_pointer_value();
		let slot = unsafe {
			self.builder
				.build_in_bounds_gep(self.pointer_type(), table, &[index], "")?
		};
		let entry = self
			.builder
			.build_load(self.pointer_type(), slot, "")?
			.into_pointer_value();
		self.closure_pair(entry, environment, instance)
	}

	/// Makes the entries of the tables the classes need so far: whether one
	/// was made (it may need instances to lower, and other entries).
	pub(crate) fn fill_generic_tables(&mut self) -> Result<bool, Error> {
		let mut made = false;
		for (placeholder, file, from, to, node) in self.generic_values.adapters.take() {
			let current = self.file;
			self.switch_file(file);
			let class = self.generic_class(to);
			self.switch_file(current);
			self.generic_values.producers.push(Producer {
				class,
				file,
				node,
				kind: ProducerKind::ClassAdapter(from, to),
				bindings: FxHashMap::default(),
				types: FxHashMap::default(),
				methods: Vec::new(),
				placeholder,
				entries: Vec::new(),
			});
		}
		for producer in 0..self.generic_values.producers.len() {
			loop {
				let (class, done) = {
					let data = &self.generic_values.producers[producer];
					(data.class, data.entries.len())
				};
				let Some((reprs, types, methods)) = self.generic_values.classes[class]
					.instances
					.get(done)
					.cloned()
				else {
					break;
				};
				let entry = self.generic_entry(producer, &reprs, &types, &methods)?;
				self.generic_values.producers[producer].entries.push(entry);
				made = true;
			}
		}
		Ok(made)
	}

	/// The entry of a producer's table for an instance.
	fn generic_entry(
		&mut self,
		producer: usize,
		reprs: &[Repr],
		types: &[TypeId],
		methods: &[GenericMethod],
	) -> Result<PointerValue<'ctx>, Error> {
		let (file, node, kind, bindings, types_bindings, captured_methods) = {
			let data = &self.generic_values.producers[producer];
			(
				data.file,
				data.node,
				data.kind.clone(),
				data.bindings.clone(),
				data.types.clone(),
				data.methods.clone(),
			)
		};
		let current = self.file;
		self.switch_file(file);
		let saved = self.bindings.replace(bindings);
		let saved_types = self.type_bindings.replace(types_bindings);
		let saved_methods = self.method_bindings.replace(captured_methods);
		let entry = self.generic_entry_in_file(node, kind, reprs, types, methods);
		self.bindings.replace(saved);
		self.type_bindings.replace(saved_types);
		self.method_bindings.replace(saved_methods);
		self.switch_file(current);
		entry
	}

	fn generic_entry_in_file(
		&mut self,
		node: NodeId,
		kind: ProducerKind,
		reprs: &[Repr],
		types: &[TypeId],
		methods: &[GenericMethod],
	) -> Result<PointerValue<'ctx>, Error> {
		if let ProducerKind::ClassAdapter(from, to) = kind {
			let class = self.generic_class(from);
			let index = self.class_instance(
				class,
				reprs.to_vec(),
				types.to_vec(),
				methods.to_vec(),
				node,
			)?;
			let instance = self.instantiate_generic(from, types);
			let given = self.instantiate_generic(to, types);
			let key = format!("generic.{class}.{index}.{}", self.generic_class(to));
			let adapter = self.function_adapter(&key, instance, given, Some(index), node)?;
			let entry = adapter.as_global_value().as_pointer_value();
			return Ok(self.value_entries(entry, self.pointer_type().const_null()));
		}
		let generics = match self.generic_functions.get(&node) {
			Some(info) => info.generics.clone(),
			None => return Err(self.unsupported(node.index(), "this generic function value")),
		};
		let owner = if matches!(kind, ProducerKind::Declaration) {
			self.declaration_owner_params(node)
		} else {
			Vec::new()
		};
		let mut all_types = Vec::new();
		let mut all_reprs = Vec::new();
		let mut all_methods = Vec::new();
		for (position, &param) in owner.iter().enumerate() {
			let ty = self
				.type_bindings
				.borrow()
				.get(&param)
				.copied()
				.ok_or_else(|| {
					self.unsupported(node.index(), "an incomplete generic function owner")
				})?;
			all_types.push(ty);
			all_reprs.push(self.repr_of(ty, node.index())?);
			for (bound, method) in self.method_bindings.borrow().iter() {
				if *bound == param {
					let mut method = self.concrete_method(method.clone());
					method.parameter = position as u16;
					all_methods.push(method);
				}
			}
		}
		all_types.extend_from_slice(types);
		all_reprs.extend_from_slice(reprs);
		all_methods.extend(methods.iter().cloned().map(|mut method| {
			method.parameter += owner.len() as u16;
			method
		}));
		if all_types.len() != generics.len() || all_reprs.len() != generics.len() {
			return Err(self.unsupported(
				node.index(),
				"this generic function's complete argument tuple",
			));
		}
		let (types, reprs, methods) = (
			all_types.as_slice(),
			all_reprs.as_slice(),
			all_methods.as_slice(),
		);
		if !self.instance_allowed(&generics, types) {
			return Ok(self.never_called_entry());
		}
		self.note_instance_types(&generics, types, reprs);
		let declared = self.generic_functions[&node].declaration.is_some();
		let key = match kind {
			ProducerKind::Lambda if !declared => {
				let mut type_bindings = self.type_bindings.borrow().clone();
				type_bindings.extend(generics.iter().copied().zip(types.iter().copied()));
				let saved_types = self.type_bindings.replace(type_bindings);
				let mut selected = self.method_bindings.borrow().clone();
				selected.extend(methods.iter().filter_map(|method| {
					generics
						.get(method.parameter as usize)
						.map(|&param| (param, method.clone()))
				}));
				let saved = self.method_bindings.replace(selected);
				let result = self.lambda_instance(node, reprs);
				self.method_bindings.replace(saved);
				self.type_bindings.replace(saved_types);
				result?
			}
			_ => {
				let values = generics
					.iter()
					.zip(types)
					.filter_map(|(&param, &ty)| {
						self.types().param(param).value.then_some((param, ty))
					})
					.collect();
				self.instance_here(
					node,
					&generics,
					types,
					reprs.to_vec(),
					values,
					methods.to_vec(),
				)?
			}
		};
		let function = self.functions[&key].clone();
		// a lambda reads its environment, a declaration's thunk ignores it
		let thunk = !function.lambda;
		let entry = if thunk {
			self.thunk_of(&function)?
		} else {
			function.value
		};
		self.async_value_entry(&function, entry.as_global_value().as_pointer_value(), thunk)
	}

	/// Whether a generic function declaration produces values like a generic
	/// lambda: its instances read an environment (it captures locals,
	/// `declare_function`), or keep the bindings of the instance around it
	/// (it is local to a generic function, `instance_here`).
	fn produces_like_a_lambda(&mut self, declaration: NodeId) -> bool {
		let Some(lambda) = self
			.generic_functions
			.get(&declaration)
			.map(|info| info.lambda)
		else {
			return false;
		};
		!self.find_captures(lambda).is_empty() || self.inside_generic_function(declaration)
	}

	/// Whether type arguments satisfy the constraints of parameters.
	fn instance_allowed(&self, generics: &[ParamId], types: &[TypeId]) -> bool {
		if generics.len() != types.len() {
			return false;
		}
		let mut complete = self.type_bindings.borrow().clone();
		complete.extend(generics.iter().copied().zip(types.iter().copied()));
		let mut merger = self.types().merger(None);
		let mut bindings = Bindings::default();
		for (param, ty) in complete {
			bindings.params.push(merger.param(param));
			bindings.types.push(merger.ty(ty));
		}
		let mut pairs = Vec::new();
		for (&param, &ty) in generics.iter().zip(types) {
			let constraint = self.types().param(param).constraint;
			if !constraint.is_unset() && constraint != TypeId::UNKNOWN {
				pairs.push((merger.ty(ty), merger.ty(constraint)));
			}
		}
		drop(merger);
		let mut scratch = TypeStore::view(self.types().global());
		pairs.into_iter().all(|(ty, constraint)| {
			let constraint = scratch.substitute(constraint, &bindings);
			scratch.satisfies(ty, constraint)
		})
	}

	/// The entry of an instance a producer never gets called at.
	fn never_called_entry(&self) -> PointerValue<'ctx> {
		let name = "fa.generic_instance_never_called";
		let function = self.module.get_function(name).unwrap_or_else(|| {
			let function = self.module.add_function(
				name,
				self.context.void_type().fn_type(&[], false),
				Some(Linkage::Internal),
			);
			function.set_call_conventions(FAST_CALLING_CONVENTION);
			let builder = self.context.create_builder();
			builder.position_at_end(self.context.append_basic_block(function, "entry"));
			let _ = builder.build_unreachable();
			function
		});
		function.as_global_value().as_pointer_value()
	}

	/// Defines the tables, once every entry is made.
	pub(crate) fn finish_generic_tables(&mut self) -> Result<(), Error> {
		let pointer = self.pointer_type();
		for producer in std::mem::take(&mut self.generic_values.producers) {
			let array = pointer.const_array(&producer.entries);
			let name = producer
				.placeholder
				.get_name()
				.to_string_lossy()
				.to_string();
			let table = self.module.add_global(
				pointer.array_type(producer.entries.len() as u32),
				None,
				&format!("{name}.entries"),
			);
			table.set_initializer(&array);
			table.set_constant(true);
			table.set_linkage(Linkage::Internal);
			producer
				.placeholder
				.as_pointer_value()
				.replace_all_uses_with(table.as_pointer_value());
			unsafe {
				producer.placeholder.delete();
			}
		}
		Ok(())
	}
}

/// The own parameters of a generic function type of a store.
fn scratch_generics(store: &TypeStore, ty: TypeId) -> Vec<ParamId> {
	let TypeKind::Function(sig) = store.kind(ty) else {
		return Vec::new();
	};
	store
		.list_items(store.sig(sig).generics)
		.iter()
		.filter_map(|&generic| match store.kind(generic) {
			TypeKind::Param(param) => Some(param),
			_ => None,
		})
		.collect()
}
