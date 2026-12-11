//! Substitution of type parameters and unification (types brief §3.11):
//! instantiating a generic signature or type, and collecting the bindings a
//! call infers.

use rustc_hash::FxHashMap;

use crate::ids::{ListId, NominalId, ParamId, TypeId};
use crate::types::store::TypeStore;
use crate::types::{FieldEntry, FnSig, NominalInfo, ParamSig, TypeFlags, TypeKind};

/// A substitution: type parameters and the types that replace them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings {
	/// The parameters, in declaration order.
	pub params: Vec<ParamId>,
	/// What each one is bound to (`UNSET`: not bound yet).
	pub types: Vec<TypeId>,
	/// Written declarations that supplied these types. They stay separate
	/// from structural identity, which does not include methods.
	pub origins: FxHashMap<ParamId, crate::analysis::WrittenType>,
	/// Methods chosen for constraints, by parameter and requested name.
	pub methods: Vec<(ParamId, crate::analysis::GenericMethod)>,
	/// The expansion of a written alias of a function type
	/// (`Callback<Resource>`): a name for its type, which no generic body
	/// reads, so its parameters own as written.
	pub alias: bool,
}

impl Bindings {
	/// Unbound parameters.
	pub fn new(params: &[ParamId]) -> Self {
		Self {
			params: params.to_vec(),
			types: vec![TypeId::UNSET; params.len()],
			..Default::default()
		}
	}

	/// The binding of a parameter, when it is one of these and bound.
	pub fn get(&self, param: ParamId) -> Option<TypeId> {
		let index = self.params.iter().position(|&p| p == param)?;
		let &ty = self.types.get(index)?;
		(!ty.is_unset()).then_some(ty)
	}

	/// Whether every parameter is bound.
	pub fn complete(&self) -> bool {
		self.types.iter().all(|ty| !ty.is_unset())
	}
}

/// What unification found for a parameter.
#[derive(Clone, Debug, Default)]
pub struct Candidates {
	/// Per parameter (same order as the bindings), the types found, in order.
	pub found: Vec<Vec<TypeId>>,
}

impl TypeStore {
	/// The type with the bound parameters replaced (the unbound ones stay).
	pub fn substitute(&mut self, ty: TypeId, bindings: &Bindings) -> TypeId {
		if !self.flags(ty).contains(TypeFlags::HAS_PARAM) {
			return ty;
		}
		let mut cache = FxHashMap::default();
		self.substitute_in(ty, bindings, &mut cache)
	}

	/// Whether a parameter declared with the type `declared` borrows where
	/// its type is `ty`: a type argument never changes who owns a parameter
	/// of a Fa declaration (a built-in's signature, `Walker::builtin_param`,
	/// says who owns).
	fn borrows_as_declared(&mut self, declared: TypeId, ty: TypeId) -> bool {
		!self.consumes_parameter(declared)
			&& self.consumes_parameter(ty)
			&& !matches!(self.kind(declared), TypeKind::Param(param)
				if self.decl_key_data(self.param(param).owner).module == self.module("prelude"))
	}

	fn substitute_in(
		&mut self,
		ty: TypeId,
		bindings: &Bindings,
		cache: &mut FxHashMap<TypeId, TypeId>,
	) -> TypeId {
		if !self.flags(ty).contains(TypeFlags::HAS_PARAM) {
			return ty;
		}
		if let Some(&done) = cache.get(&ty) {
			return done;
		}
		let result = match self.kind(ty) {
			TypeKind::Param(param) => bindings.get(param).unwrap_or(ty),
			TypeKind::Union(list) => {
				let members = self.list_items(list).to_vec();
				let members: Vec<TypeId> = members
					.into_iter()
					.map(|member| self.substitute_in(member, bindings, cache))
					.collect();
				self.union(&members)
			}
			TypeKind::Tuple(list) => {
				let items = self.list_items(list).to_vec();
				let items: Vec<TypeId> = items
					.into_iter()
					.map(|item| self.substitute_in(item, bindings, cache))
					.collect();
				self.tuple(&items)
			}
			TypeKind::Object(shape) => {
				let nominal = self
					.shape(shape)
					.nominal
					.map(|nominal| self.substitute_nominal(nominal, bindings, cache));
				let fields = self.shape_fields(shape).to_vec();
				let fields: Vec<FieldEntry> = fields
					.into_iter()
					.map(|field| FieldEntry {
						ty: self.substitute_in(field.ty, bindings, cache),
						..field
					})
					.collect();
				let result = match nominal {
					Some(nominal)
						if self.nominal(nominal).kind == crate::types::NominalKind::CStruct =>
					{
						self.object_in_order(&fields, nominal)
					}
					_ => self.object(&fields, nominal),
				};
				if result != ty
					&& !self.orders.contains_key(&result)
					&& let Some(order) = self.field_order(ty)
				{
					let order = order.to_vec();
					self.record_field_order(result, &order);
				}
				// an instance of a named generic type (`Pair<Right, Left>`):
				// the result is named after its arguments substituted
				if result != ty
					&& let Some((name, arguments)) = self.application(ty)
				{
					let name = self.syms.resolve(name).to_string();
					let arguments = self.list_items(arguments).to_vec();
					let arguments: Vec<TypeId> = arguments
						.into_iter()
						.map(|argument| self.substitute_in(argument, bindings, cache))
						.collect();
					let shown: Vec<String> = arguments
						.iter()
						.map(|&argument| self.display(argument))
						.collect();
					self.name_type(
						result,
						&crate::types::display::type_application(&name, &shown),
					);
					self.record_application(result, &name, &arguments);
				}
				result
			}
			TypeKind::Function(sig) => {
				let sig = self.sig(sig);
				let params = self.params(sig.params).to_vec();
				let params: Vec<ParamSig> = params
					.into_iter()
					.map(|param| {
						let ty = self.substitute_in(param.ty, bindings, cache);
						let borrowed = param.borrowed
							|| !bindings.alias && self.borrows_as_declared(param.ty, ty);
						ParamSig {
							ty,
							borrowed,
							..param
						}
					})
					.collect();
				let ret = self.substitute_in(sig.ret, bindings, cache);
				let throws = self.substitute_in(sig.throws, bindings, cache);
				let params = self.param_list(&params);
				// binding its own parameters instantiates a generic function type
				let opened = self.list_items(sig.generics).iter().any(|&generic| {
					matches!(self.kind(generic), TypeKind::Param(param) if bindings.get(param).is_some())
				});
				self.function(FnSig {
					params,
					ret,
					throws,
					generics: if opened { ListId::EMPTY } else { sig.generics },
					..sig
				})
			}
			TypeKind::Collection(kind, item, key) => {
				let item = self.substitute_in(item, bindings, cache);
				let key = self.substitute_in(key, bindings, cache);
				self.collection(kind, item, key)
			}
			TypeKind::Pointer(target) => {
				let target = self.substitute_in(target, bindings, cache);
				self.pointer(target)
			}
			TypeKind::CArray(item, count) => {
				let item = self.substitute_in(item, bindings, cache);
				self.c_array(item, count)
			}
			TypeKind::Iterator(item, path) => {
				let item = self.substitute_in(item, bindings, cache);
				self.intern(TypeKind::Iterator(item, path))
			}
			TypeKind::Ref(target, path) => {
				let target = self.substitute_in(target, bindings, cache);
				self.intern(TypeKind::Ref(target, path))
			}
			TypeKind::Sync(kind, item) => {
				let item = self.substitute_in(item, bindings, cache);
				self.intern(TypeKind::Sync(kind, item))
			}
			TypeKind::Task(result, throws) => {
				let result = self.substitute_in(result, bindings, cache);
				let throws = self.substitute_in(throws, bindings, cache);
				self.intern(TypeKind::Task(result, throws))
			}
			TypeKind::NamedUnion(nominal, mask) => {
				let instance = self.substitute_nominal(nominal, bindings, cache);
				self.named_union(instance, mask)
			}
			TypeKind::Member(nominal, index) => {
				let instance = self.substitute_nominal(nominal, bindings, cache);
				self.member(instance, index)
			}
			// a recursive reference of a generic declaration: the reference
			// of the instance (its target is the declaration's, substituted)
			TypeKind::Rec(rec) => {
				let info = self.rec_info(rec);
				let args = self.list_items(info.args).to_vec();
				let args: Vec<TypeId> = args
					.into_iter()
					.map(|arg| self.substitute_in(arg, bindings, cache))
					.collect();
				let name = self.syms.resolve(info.name).to_string();
				self.recursive_reference(info.key, &name, &args, info.object)
			}
			_ => ty,
		};
		cache.insert(ty, result);
		result
	}

	/// The instance of a generic named union with substituted arguments,
	/// with the data of its members substituted too.
	fn substitute_nominal(
		&mut self,
		nominal: NominalId,
		bindings: &Bindings,
		cache: &mut FxHashMap<TypeId, TypeId>,
	) -> NominalId {
		let info = self.nominal(nominal);
		let args = self.list_items(info.args).to_vec();
		let args: Vec<TypeId> = args
			.into_iter()
			.map(|arg| self.substitute_in(arg, bindings, cache))
			.collect();
		let list = self.list(&args);
		self.nominal_instance(info, list)
	}

	/// The instance of a generic nominal type (a named union) for `args`:
	/// the data of its members are those of the declaration, substituted.
	pub fn nominal_instance(&mut self, info: NominalInfo, args: ListId) -> NominalId {
		let instance = self.intern_nominal(NominalInfo { args, ..info });
		if self.has_payloads(instance) {
			return instance;
		}
		let Some((generic, params)) = self.generic_nominal(info.key) else {
			return instance;
		};
		let count = self.sym_list(info.members).len() as u16;
		let bindings = Bindings {
			params,
			types: self.list_items(args).to_vec(),
			..Default::default()
		};
		// the payloads may name the instance itself (recursive unions)
		self.set_payloads(instance, vec![TypeId::UNSET; count as usize]);
		let payloads: Vec<TypeId> = (0..count)
			.map(|index| {
				let payload = self.payload(generic, index);
				if payload.is_unset() {
					payload
				} else {
					self.substitute(payload, &bindings)
				}
			})
			.collect();
		self.set_payloads(instance, payloads);
		instance
	}

	/// Unifies a declared type that may contain the parameters of `bindings`
	/// with an actual type, collecting the candidate of each parameter.
	pub fn unify(
		&mut self,
		declared: TypeId,
		actual: TypeId,
		bindings: &Bindings,
		out: &mut Candidates,
	) {
		if out.found.len() < bindings.params.len() {
			out.found.resize(bindings.params.len(), Vec::new());
		}
		self.unify_in(declared, actual, bindings, out, 0);
	}

	fn unify_in(
		&mut self,
		declared: TypeId,
		actual: TypeId,
		bindings: &Bindings,
		out: &mut Candidates,
		depth: u32,
	) {
		if depth > 32 || actual.is_unset() || !self.flags(declared).contains(TypeFlags::HAS_PARAM) {
			return;
		}
		match (self.kind(declared), self.kind(actual)) {
			(TypeKind::Param(param), _) => {
				if let Some(index) = bindings.params.iter().position(|&p| p == param)
					&& !matches!(self.kind(actual), TypeKind::Never)
				{
					out.found[index].push(actual);
				}
			}
			(
				TypeKind::Collection(kind, item, key),
				TypeKind::Collection(actual_kind, actual_item, actual_key),
			) if kind == actual_kind => {
				self.unify_in(item, actual_item, bindings, out, depth + 1);
				self.unify_in(key, actual_key, bindings, out, depth + 1);
			}
			(TypeKind::Tuple(a), TypeKind::Tuple(b)) => {
				let (a, b) = (self.list_items(a).to_vec(), self.list_items(b).to_vec());
				for (declared, actual) in a.into_iter().zip(b) {
					self.unify_in(declared, actual, bindings, out, depth + 1);
				}
			}
			(TypeKind::Object(a), TypeKind::Object(b)) => {
				if let (Some(a), Some(b)) = (self.shape(a).nominal, self.shape(b).nominal) {
					let (a, b) = (self.nominal(a), self.nominal(b));
					if a.key == b.key {
						let (a, b) = (
							self.list_items(a.args).to_vec(),
							self.list_items(b.args).to_vec(),
						);
						for (declared, actual) in a.into_iter().zip(b) {
							self.unify_in(declared, actual, bindings, out, depth + 1);
						}
					}
				}
				let declared_fields = self.shape_fields(a).to_vec();
				let actual_fields = self.shape_fields(b).to_vec();
				for field in declared_fields {
					if let Some(other) = actual_fields.iter().find(|other| other.name == field.name)
					{
						self.unify_in(field.ty, other.ty, bindings, out, depth + 1);
					}
				}
			}
			(TypeKind::Object(_), TypeKind::Member(nominal, index)) => {
				let payload = self.payload(nominal, index);
				self.unify_in(declared, payload, bindings, out, depth + 1);
			}
			(TypeKind::Function(a), TypeKind::Function(b)) => {
				let (a, b) = (self.sig(a), self.sig(b));
				let a_params = self.params(a.params).to_vec();
				let b_params = self.params(b.params).to_vec();
				for (declared, actual) in a_params.iter().zip(&b_params) {
					self.unify_in(declared.ty, actual.ty, bindings, out, depth + 1);
				}
				self.unify_in(a.ret, b.ret, bindings, out, depth + 1);
				// the errors of a callback (`WorkerPool.submit`'s `Errors`)
				if self.flags(a.throws).contains(TypeFlags::HAS_PARAM) {
					self.unify_in(a.throws, b.throws, bindings, out, depth + 1);
				}
			}
			(
				TypeKind::NamedUnion(a, _) | TypeKind::Member(a, _),
				TypeKind::NamedUnion(b, _) | TypeKind::Member(b, _),
			) => {
				let (a, b) = (self.nominal(a), self.nominal(b));
				if a.key == b.key {
					let (a, b) = (
						self.list_items(a.args).to_vec(),
						self.list_items(b.args).to_vec(),
					);
					for (declared, actual) in a.into_iter().zip(b) {
						self.unify_in(declared, actual, bindings, out, depth + 1);
					}
				}
			}
			(TypeKind::Union(list), _) => {
				// `Item?` against `Integer?` or `Integer`: the members with parameters
				// take what the other members don't cover
				let members = self.list_items(list).to_vec();
				let actual_members: Vec<TypeId> = self.union_members(&actual).to_vec();
				let fixed: Vec<TypeId> = members
					.iter()
					.copied()
					.filter(|&member| !self.flags(member).contains(TypeFlags::HAS_PARAM))
					.collect();
				let rest: Vec<TypeId> = actual_members
					.into_iter()
					.filter(|&member| !fixed.iter().any(|&fixed| self.satisfies(member, fixed)))
					.collect();
				let open: Vec<TypeId> = members
					.into_iter()
					.filter(|&member| self.flags(member).contains(TypeFlags::HAS_PARAM))
					.collect();
				if let ([open], false) = (open.as_slice(), rest.is_empty()) {
					let rest = self.union(&rest);
					self.unify_in(*open, rest, bindings, out, depth + 1);
				}
			}
			_ => {}
		}
	}
}
