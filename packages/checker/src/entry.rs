//! An application has one exported entry. Standalone files and scripts run
//! their statements before any exported function. A library only declares names.

use fa_parser::SourceSpan;

use crate::check::Checker;
use crate::checked::{Callee, ExpressionKind, FunctionId, IntegerBase, Type};
use crate::codes;
use crate::scopes::Body;
use crate::syntax;
use crate::values::{BlockValue, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
	Standalone,
	Application,
	Configuration,
	Module,
}

impl<'tree> Checker<'tree> {
	pub fn program_arguments(&mut self, span: SourceSpan) -> Value {
		Value::new(
			ExpressionKind::Arguments,
			self.types.array(Type::String),
			span,
		)
	}

	pub fn complete_entry(
		&mut self,
		body: &mut Body<'tree>,
		block: &mut BlockValue,
		root: usize,
	) -> Option<()> {
		let role = self.modules.role();
		if role == Role::Module {
			return Some(());
		}
		let export = self.modules.exported();
		let span = export.map_or_else(|| self.span(root), |name| name.span());
		if role == Role::Configuration {
			let Some(name) =
				export.filter(|&name| self.global_named(body, self.text(name)) == Some(name))
			else {
				self.error(
					codes::EXPORT_COUNT,
					"A configuration file must export one value",
					span,
				);
				return None;
			};
			let local = self.module_local(body, name)?;
			// The configuration reader takes a snapshot of the exported
			// binding. Other initializers can still observe that binding.
			block.block.result = Some(Box::new(
				self.local_value(body, local, span)?.copied().expression,
			));
			return Some(());
		}
		if let Some(name) = syntax::exported_component(self.tree, root) {
			let component = self.type_named(name)?;
			let shown = self.display_root(body, component, span)?;
			if block.effects.completes {
				block.block.statements.extend(shown.block.statements);
				block.block.result = shown.block.result;
			}
			return Some(());
		}
		let function = export.and_then(|name| {
			self.functions
				.iter()
				.position(|f| f.declaration == name && !f.is_predicate)
		});
		let Some(index) = function else {
			if role == Role::Application {
				self.error(
					codes::ENTRY_SIGNATURE,
					"An application needs an entry: write `export function = () => { … }`, or `export component = { … }`",
					span,
				);
				return None;
			}
			return Some(());
		};
		self.check_function(index);
		let argv = self.program_arguments(span);
		let entry = &self.functions[index];
		let checked = entry.checked.as_ref()?;
		let (ty, errors) = (checked.result, checked.body.errors);
		if !checked.body.requirements.is_empty() {
			self.error(
				codes::ENTRY_REQUIREMENT,
				"The entry function must provide its own requirements",
				span,
			);
			return None;
		}
		let parameters = entry.parameters();
		let takes_arguments = matches!(parameters,[p] if p.value_type==Some(argv.value_type()));
		let integer = Type::Integer(IntegerBase::Integer.whole(self.target));
		if (!parameters.is_empty() && !takes_arguments)
			|| !matches!(ty, Type::Void | Type::Never) && ty != integer
		{
			self.error(
				codes::ENTRY_SIGNATURE,
				"An entry function takes no parameters or an Array<String> and returns Void or Integer",
				span,
			);
			return None;
		}
		let id = FunctionId(index as u32);
		let values: Vec<_> = takes_arguments.then_some(argv).into_iter().collect();
		self.call_clauses(id, body, &values, span, false)?;
		if block.effects.completes {
			body.errors = self.types.union([body.errors, errors]);
			let call = ExpressionKind::Call {
				callee: Callee::Function(id),
				arguments: values.into_iter().map(|value| value.expression).collect(),
			};
			let is_async = self.is_async_function(id);
			(body.is_async, body.waits) = (is_async, is_async);
			let mut call = Value::new(call, ty, span);
			call.effects.completes = ty != Type::Never;
			let invocation = self.awaited(call).into_block();
			block.block.statements.extend(invocation.block.statements);
			block.block.result = invocation.block.result;
		}
		Some(())
	}
}
