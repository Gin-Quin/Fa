//! The view of the syntax tree: the only module that matches on `fa_parser::Node`. A group
//! disappears here, before anything classifies the node. Forms reserved for a
//! later language level carry the name of the feature and its level.

use std::collections::HashSet;

use fa_parser::nodes::{
	CompoundOperator, ContractKind, DeclarationKind, EffectKind, IntegerLiteral, PatternField,
	StringPart, TestModifier, WhenBranch,
};
use fa_parser::{Name, Node, SourceSpan, TypedSyntaxTree};

use crate::checked::{ArithmeticOperator, ComparisonOperator, FieldMode, Target, TestMode, Type};
use crate::scopes::{Body, LocalKind, LocalState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOperator {
	And,
	Or,
}

/// A construct of a later level, as the diagnostic names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Later {
	pub construct: &'static str,
	pub level: u8,
}

pub const fn later(construct: &'static str, level: u8) -> Later {
	Later { construct, level }
}

/// A field name, an item read with its index, or the call after a member or function value.
#[derive(Clone, Copy)]
pub enum Step {
	Field(usize),
	Call(usize),
	Item { index: usize, node: usize },
}

impl Step {
	/// The node whose span ends the step.
	pub fn end(self) -> usize {
		match self {
			Step::Field(name) | Step::Call(name) => name,
			Step::Item { node, .. } => node,
		}
	}
}

pub struct For {
	pub pattern: Option<usize>,
	pub index: Option<Name>,
	pub iterable: usize,
	pub body: usize,
	/// The arguments of `parallel`.
	pub parallel: Option<Box<[usize]>>,
}

pub struct Range {
	pub start: Option<usize>,
	pub end: Option<usize>,
	pub inclusive: bool,
	pub span: SourceSpan,
}

/// The syntax shared by a literal range loop, a slice and a range value.
pub fn range(tree: &TypedSyntaxTree, index: usize) -> Option<Range> {
	let index = ungrouped(tree, index);
	let Node::Range {
		start,
		end,
		inclusive,
	} = node(tree, index)
	else {
		return None;
	};
	Some(Range {
		start: *start,
		end: *end,
		inclusive: *inclusive,
		span: span(tree, index),
	})
}

pub enum View<'tree> {
	Integer(IntegerLiteral),
	BigInteger(Name),
	Float(f64),
	Percentage(usize),
	Boolean(bool),
	String(&'tree str),
	/// `none`.
	None,
	ErrorType,
	Template(&'tree [StringPart]),
	Name(Name),
	ImplicitMember(Name),
	Enumeration(&'tree [usize]),
	Fields(&'tree [usize]),
	/// `Union { … }`, or `Errors { … }` when its members are errors.
	NamedUnion {
		members: &'tree [usize],
		are_errors: bool,
	},
	/// `T?`, a type.
	Optional(usize),
	Union(&'tree [usize]),
	/// `value is pattern`, or `value is not pattern` when `negated`.
	Is {
		value: usize,
		pattern: usize,
		negated: bool,
	},
	/// `value is in collection`, where the collection can be a pattern with a range.
	IsIn {
		value: usize,
		collection: usize,
		negated: bool,
	},
	Range(Range),
	Copy(usize),
	Negate(usize),
	Not(usize),
	/// `a + b + c`, folded from the left.
	Arithmetic {
		operator: ArithmeticOperator,
		operands: &'tree [usize],
	},
	/// `a < b <= c`, and `a == b` as a chain of one.
	Comparison {
		operands: &'tree [usize],
		operators: Vec<ComparisonOperator>,
	},
	/// `a and b and c`, folded from the left.
	Logic {
		operator: LogicOperator,
		operands: &'tree [usize],
	},
	/// `a ?? b ?? c`, folded from the left.
	Fallback(&'tree [usize]),
	Compose(&'tree [usize]),
	Partial {
		function: usize,
		arguments: &'tree [usize],
	},
	Call {
		callee: usize,
		arguments: &'tree [usize],
	},
	/// `a.b.c`: the first operand is an expression, the others are names.
	Access(&'tree [usize]),
	List(&'tree [usize]),
	/// `(a, b)`, or `a, b` without its parentheses.
	Tuple {
		items: &'tree [usize],
		is_grouped: bool,
	},
	/// `target[index]`.
	Index {
		target: usize,
		index: usize,
	},
	/// `left?.a.b?.c`: the steps of a chain from a `?.` to the end of the written path, each
	/// step said safe when `?.` comes before it.
	SafeAccess {
		left: usize,
		steps: Vec<(bool, Step)>,
	},
	/// `{ … }`: an object literal, or an object type where a type is written.
	Object(&'tree [usize]),
	/// `Point { … }`: an object literal after its type.
	TypedObject {
		type_name: usize,
		members: &'tree [usize],
	},
	If {
		condition: usize,
		then_body: usize,
		/// A block, or an `if` for `else if`.
		else_body: Option<usize>,
	},
	When {
		subject: usize,
		branches: &'tree [WhenBranch],
	},
	Block(&'tree [usize]),
	Declaration {
		/// `Let`, `Mutable`, `State` or `Derived`.
		kind: LocalKind,
		name: Name,
		type_expression: Option<usize>,
		value: Option<usize>,
	},
	Provide {
		ty: usize,
		value: usize,
	},
	Use {
		name: Name,
		type_expression: Option<usize>,
		source: usize,
		mutable: bool,
	},
	Reuse {
		name: Name,
		source: usize,
	},
	Destructuring {
		try_span: Option<SourceSpan>,
		kind: DeclarationKind,
		pattern: usize,
		value: usize,
	},
	/// `target = value`, or `target += value` with its operator.
	Assignment {
		target: usize,
		operator: Option<CompoundOperator>,
		value: usize,
	},
	For(For),
	While {
		binding: Option<Name>,
		condition: usize,
		body: usize,
	},
	Loop(usize),
	/// `do { … }`.
	Do(usize),
	Break(Option<usize>),
	Continue,
	Return(Option<usize>),
	Test {
		name: usize,
		mode: TestMode,
		/// Written `@test`: the compiler runs it.
		is_compiled: bool,
		body: usize,
	},
	/// `assert condition`.
	Assert(usize),
	/// `try` and the code it covers.
	Try(usize),
	Catch {
		left: usize,
		name: Name,
		handler: usize,
	},
	/// `throw error`.
	Throw(usize),
	/// `await` and the call or the task it waits for.
	Await(usize),
	/// `start` and the call or the `do` block it runs in the background.
	Start(usize),
	/// `watch { … }`.
	Watch,
	/// `static name = value`.
	Static {
		name: Name,
		type_expression: Option<usize>,
		value: usize,
	},
	/// `@if`, whose condition chooses the branch that the program keeps.
	StaticIf {
		condition: usize,
		then_body: usize,
		/// A block, or an `@if` for `@else if`.
		else_body: Option<usize>,
	},
	/// `@for`, which repeats its body once for each item of a constant.
	StaticFor(For),
	/// `type Name = value`, with its generic parameters.
	TypeDeclaration {
		name: Name,
		parameters: &'tree [usize],
		value: usize,
	},
	/// `property name: Type = default`, in a component.
	Property {
		name: Name,
		is_mutable: bool,
		type_expression: usize,
		default: Option<usize>,
	},
	/// `mount { … }`, in a component.
	Mount,
	/// `render { … }`, in a component.
	Render(usize),
	/// A function declaration, read by [`signature`].
	Function {
		name: Name,
		is_predicate: bool,
	},
	/// `()`.
	EmptyGroup,
	/// `...`, which leaves out code in an example.
	Placeholder,
	/// A known form outside the context in which it has a meaning.
	Misplaced,
	/// Code the parser could not read: it already reported it.
	Invalid,
}

/// Whether a body's last expression checks the function result at its own
/// branches, block result, or `break` values.
pub fn forwards_result(tree: &TypedSyntaxTree, mut index: usize) -> bool {
	loop {
		match view(tree, index) {
			View::Try(covered) => index = covered,
			View::If { .. }
			| View::Catch { .. }
			| View::When { .. }
			| View::Do(_)
			| View::Loop(_) => return true,
			_ => return false,
		}
	}
}

/// Whether the node is a statement, which never gives the value of a block. An `if` chain
/// without a last `else` is one.
pub fn is_statement(tree: &TypedSyntaxTree, mut index: usize) -> bool {
	loop {
		match view(tree, index) {
			View::If {
				else_body: Some(else_body),
				..
			}
			| View::StaticIf {
				else_body: Some(else_body),
				..
			} => index = else_body,
			View::Try(covered) => index = covered,
			View::If { .. }
			| View::StaticIf { .. }
			| View::StaticFor(_)
			| View::Static { .. }
			| View::Declaration { .. }
			| View::Use { .. }
			| View::Provide { .. }
			| View::Reuse { .. }
			| View::Destructuring { .. }
			| View::Assignment { .. }
			| View::For(_)
			| View::While { .. }
			| View::Loop(_)
			| View::Break(_)
			| View::Continue
			| View::Return(_)
			| View::Test { .. }
			| View::Assert(_)
			| View::TypeDeclaration { .. }
			| View::Property { .. }
			| View::Mount
			| View::Render(_)
			| View::Function { .. } => return true,
			_ => return false,
		}
	}
}

/// Whether an item of a list literal is code that adds items one by one: a `for`, or a
/// condition with a branch that adds none or several.
pub fn chooses_items(tree: &TypedSyntaxTree, mut index: usize) -> bool {
	loop {
		match view(tree, index) {
			View::For(_) | View::StaticFor(_) => return true,
			View::If {
				then_body,
				else_body,
				..
			}
			| View::StaticIf {
				then_body,
				else_body,
				..
			} => match else_body {
				Some(_) if branch_chooses_items(tree, then_body) => return true,
				Some(else_body) => match view(tree, else_body) {
					View::If { .. } | View::StaticIf { .. } => index = else_body,
					_ => return branch_chooses_items(tree, else_body),
				},
				None => return true,
			},
			View::When { branches, .. } => {
				return (branches.iter()).any(|branch| branch_chooses_items(tree, branch.value));
			}
			_ => return false,
		}
	}
}

fn branch_chooses_items(tree: &TypedSyntaxTree, index: usize) -> bool {
	let last = match view(tree, index) {
		View::Block(statements) => statements.last().copied(),
		_ => Some(index),
	};
	last.is_some_and(|last| spread(tree, last).is_some() || chooses_items(tree, last))
}

/// Whether the last expression of a block gives an item of a list literal.
pub fn gives_item(tree: &TypedSyntaxTree, index: usize) -> bool {
	chooses_items(tree, index) || !is_statement(tree, index)
}

/// The cleanup function of a `watch` block: a lambda that is its last expression.
pub fn cleanup(tree: &TypedSyntaxTree, body: usize) -> Option<usize> {
	match view(tree, body) {
		View::Block([.., last]) if lambda(tree, *last) => Some(*last),
		_ => None,
	}
}

pub fn identifier(tree: &TypedSyntaxTree, index: usize) -> Option<Name> {
	match node(tree, index) {
		Node::Identifier { name } => Some(unmarked(tree, *name)),
		_ => None,
	}
}

pub fn node(tree: &TypedSyntaxTree, index: usize) -> &Node {
	tree.nodes.get(index).unwrap_or(&Node::Invalid)
}

pub fn span(tree: &TypedSyntaxTree, index: usize) -> SourceSpan {
	tree.spans
		.get(index)
		.copied()
		.unwrap_or(SourceSpan::new(0, 0))
}

/// Only a module, including a standalone program, can declare an export.
pub fn module(tree: &TypedSyntaxTree, index: usize) -> &[usize] {
	match node(tree, index) {
		Node::Module { statements } => statements,
		_ => &[],
	}
}

/// The file provides the name. The keyword gives the declaration its location.
pub fn export(tree: &TypedSyntaxTree, index: usize) -> Option<Name> {
	match node(tree, index) {
		Node::ExportValue { .. }
		| Node::ExportFunction { .. }
		| Node::ExportType { .. }
		| Node::ExportNamespace { .. }
		| Node::Component { name: None, .. }
		| Node::Predicate { name: None, .. } => {
			let start = span(tree, index).start;
			Some(Name::new(start, start + "export".len()))
		}
		_ => None,
	}
}

/// A `watch` block has no name either.
pub fn watch(tree: &TypedSyntaxTree, index: usize) -> Name {
	let start = span(tree, index).start;
	Name::new(start, start + "watch".len())
}

/// The statements of a component, given its declaration.
pub fn component(tree: &TypedSyntaxTree, index: usize) -> Option<&[usize]> {
	let Node::Component { body, .. } = node(tree, index) else {
		return None;
	};
	match node(tree, *body) {
		Node::Block { statements } => Some(statements),
		_ => Some(&[]),
	}
}

/// The component that a file exports.
pub fn exported_component(tree: &TypedSyntaxTree, root: usize) -> Option<Name> {
	let components = module(tree, root)
		.iter()
		.filter(|&&index| component(tree, index).is_some());
	components.filter_map(|&index| export(tree, index)).next()
}

/// Names written in an expression, for finding forward references among
/// standalone declarations. Field names do not refer to module declarations.
pub fn identifiers(tree: &TypedSyntaxTree, index: usize) -> Vec<Name> {
	names_within(tree, index, scoped_children)
}

/// Names written in an expression, also those of the fields and of the members of other files.
pub fn every_name(tree: &TypedSyntaxTree, index: usize) -> Vec<Name> {
	names_within(tree, index, |tree, index| {
		node(tree, index).children().collect()
	})
}

fn names_within(
	tree: &TypedSyntaxTree,
	index: usize,
	children: impl Fn(&TypedSyntaxTree, usize) -> Vec<usize>,
) -> Vec<Name> {
	let mut result = Vec::new();
	let mut pending = vec![index];
	while let Some(index) = pending.pop() {
		match node(tree, index) {
			Node::Identifier { name } => result.push(unmarked(tree, *name)),
			_ => pending.extend(children(tree, index)),
		}
	}
	result
}

/// The children whose names are looked up in the scope, unlike the name of a field.
pub fn scoped_children(tree: &TypedSyntaxTree, index: usize) -> Vec<usize> {
	match node(tree, index) {
		Node::Access { operands } | Node::OptionalAccess { operands } => {
			operands.first().copied().into_iter().collect()
		}
		Node::Members { items } | Node::MemberIndex { members: items, .. } => {
			let parts = items.iter().map(|&item| match member(tree, item) {
				Member::Field {
					type_expression,
					value,
					..
				} => [type_expression, value],
				_ => [Some(item), None],
			});
			parts.flatten().flatten().collect()
		}
		other => other.children().collect(),
	}
}

/// These declarations share a block's lexical names but do not allocate locals.
pub fn block_declaration(tree: &TypedSyntaxTree, index: usize) -> Option<Name> {
	match view(tree, index) {
		View::TypeDeclaration { name, .. }
		| View::Static { name, .. }
		| View::Function {
			name,
			is_predicate: true,
		} => Some(name),
		_ => None,
	}
}

/// The type of a field that is a side of a relation.
pub struct RelationSide {
	pub collection: usize,
	pub kind: SideKind,
	pub shape: SideShape,
}

/// How many elements a side has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideShape {
	/// `(…)?`
	Optional,
	/// Always one element, which nothing can promise.
	Required,
	/// `Pool<…>`: each element once, in no order.
	Pool,
	/// `Array<…>`: in order, and the same element can be there twice.
	Array,
}

impl SideShape {
	pub fn is_many(self) -> bool {
		matches!(self, Self::Pool | Self::Array)
	}
}

pub enum SideKind {
	/// `Item in collection`.
	Direct { item: usize },
	/// `collection->field`, or `in collection->field` when that field is a pool.
	Reverse { field: Name, is_inside: bool },
}

/// `(Item in items)?`, `Pool<Item in items>`, `Array<Item in items>`, `(items->field)?`,
/// `Pool<items->field>` or `Pool<in items->field>`.
pub fn relation_side(tree: &TypedSyntaxTree, index: usize) -> Option<RelationSide> {
	let (named, shape) = match view(tree, index) {
		View::Optional(inner) => (inner, SideShape::Optional),
		_ => match generic_type(tree, index) {
			Some((name, &[item])) => match tree.name(name) {
				"Pool" => (item, SideShape::Pool),
				"Array" => (item, SideShape::Array),
				_ => return None,
			},
			Some(_) => return None,
			None => (index, SideShape::Required),
		},
	};
	let named = ungrouped(tree, named);
	let (relation, is_inside) = match node(tree, named) {
		Node::In { left, right } => {
			return Some(RelationSide {
				collection: ungrouped(tree, *right),
				kind: SideKind::Direct { item: *left },
				shape,
			});
		}
		Node::InRelation { right } => (ungrouped(tree, *right), true),
		_ => (named, false),
	};
	let Node::Relation { left, right } = node(tree, relation) else {
		return None;
	};
	Some(RelationSide {
		collection: ungrouped(tree, *left),
		kind: SideKind::Reverse {
			field: identifier(tree, ungrouped(tree, *right))?,
			is_inside,
		},
		shape,
	})
}

/// Only the outer reference annotation on a binding describes its owner.
pub fn reference_type(tree: &TypedSyntaxTree, index: usize) -> Option<(usize, usize)> {
	match node(tree, ungrouped(tree, index)) {
		Node::In { left, right } => Some((*left, *right)),
		_ => None,
	}
}

pub enum Alias {
	Name(Name),
	Pattern(usize),
}

pub fn alias(tree: &TypedSyntaxTree, index: usize) -> Option<(Alias, usize)> {
	match node(tree, index) {
		Node::Use {
			name,
			type_expression: None,
			expression,
			is_mutable: false,
		} => Some((Alias::Name(*name), *expression)),
		Node::Destructuring {
			kind: DeclarationKind::Use,
			pattern,
			expression,
		} => Some((Alias::Pattern(*pattern), *expression)),
		_ => None,
	}
}

/// A namespace and the declarations or tests inside it.
pub fn namespace(tree: &TypedSyntaxTree, index: usize) -> Option<(Name, &[usize])> {
	let (name, expression) = match node(tree, index) {
		Node::Namespace { name, expression } => (*name, *expression),
		Node::ExportNamespace { expression } => (export(tree, index)?, *expression),
		_ => return None,
	};
	let Node::Members { items } = node(tree, expression) else {
		return None;
	};
	Some((name, items))
}

pub fn lambda(tree: &TypedSyntaxTree, index: usize) -> bool {
	matches!(node(tree, ungrouped(tree, index)), Node::ArrowFunction { signature, .. } if !signature.is_type)
}

/// Whether the type of a function is written somewhere in this type or this parameter.
pub fn holds_function_type(tree: &TypedSyntaxTree, index: usize) -> bool {
	let node = node(tree, index);
	matches!(node, Node::ArrowFunction { signature, .. } if signature.is_type)
		|| node
			.children()
			.any(|child| holds_function_type(tree, child))
}

/// Whether an error can leave the code: nothing else lets one out.
pub fn may_throw(tree: &TypedSyntaxTree, index: usize) -> bool {
	let node = node(tree, index);
	matches!(node, Node::Try { .. } | Node::Throw { .. })
		|| node.children().any(|child| may_throw(tree, child))
}

/// Whether the code starts a task.
pub fn starts_task(tree: &TypedSyntaxTree, index: usize) -> bool {
	let node = node(tree, index);
	matches!(node, Node::Start { .. }) || node.children().any(|child| starts_task(tree, child))
}

/// The names that the parameters of a lambda declare.
pub fn lambda_names(tree: &TypedSyntaxTree, index: usize) -> Vec<Name> {
	let Node::ArrowFunction { signature, .. } = node(tree, ungrouped(tree, index)) else {
		return Vec::new();
	};
	let names = |&index: &usize| match parameter(tree, index) {
		Parameter::Typed { name, .. } | Parameter::Untyped(name) => vec![name],
		Parameter::Destructured { pattern, .. } => binding_names(tree, pattern),
		_ => Vec::new(),
	};
	signature.parameters.iter().flat_map(names).collect()
}

/// The expression inside any number of parentheses.
pub fn ungrouped(tree: &TypedSyntaxTree, mut index: usize) -> usize {
	while let Node::Group { expression } = node(tree, index) {
		index = *expression;
	}
	index
}

/// The function that a renderer calls to give the value of an element.
pub const RENDER: &str = "@render";

/// The function that a renderer calls to display an element.
pub const DISPLAY: &str = "@display";

/// The functions that belong to the renderers. Only the library calls those after the first two, to
/// manage the instances on a display. A program can call its own `create` with `@create(…)`.
pub const RENDERERS: [&str; 6] = [
	RENDER,
	DISPLAY,
	"@displayKey",
	"@displayCreate",
	"@displayUpdate",
	"@displayBegin",
];

/// How the library makes a task wait for another one: the first gives a ticket, the second waits
/// with it, and the third ends this wait.
pub const TICKETS: [&str; 3] = ["@taskTicket", "@taskPark", "@taskWake"];

/// The mark of a type whose copies share their contents, and the function that opens them.
pub const CELL: &str = "@Cell";
pub const CONTENTS: &str = "@contents";

/// The functions that the compiler writes for each type, and the default of a field: only the
/// library calls them.
pub const DERIVED: [&str; 3] = ["@derivedRead", "@derivedWrite", "@derivedDefault"];

/// The mark of a function of C.
pub const EXTERN: &str = "@extern";

/// The mark of a function that the platform gives to the standard library.
pub const PLATFORM: &str = "@platform";

/// Whether a name has the mark of the operations of the compiler.
pub fn is_marked(text: &str) -> bool {
	text.starts_with('@')
		&& text != EXTERN
		&& text != PLATFORM
		&& !RENDERERS.contains(&text)
		&& !TICKETS.contains(&text)
		&& text != CELL
		&& text != CONTENTS
		&& !DERIVED.contains(&text)
}

/// Whether a type is written `CStruct { … }`.
pub fn is_c_structure(tree: &TypedSyntaxTree, index: usize) -> bool {
	has_name_before_fields(tree, index, "CStruct")
}

/// Whether a type is written `@Cell { … }` or `Worker { … }`: its copies share their contents.
pub fn is_cell(tree: &TypedSyntaxTree, index: usize) -> bool {
	has_name_before_fields(tree, index, CELL) || is_worker(tree, index)
}

/// The name of a type whose methods run one at a time.
pub const WORKER: &str = "Worker";

/// Whether a type is written `Worker { … }`. A program can give this name to a type of its own,
/// whose values have neither a function nor a field with a type between their braces.
pub fn is_worker(tree: &TypedSyntaxTree, index: usize) -> bool {
	let declares = |&index: &usize| match member(tree, index) {
		Member::Field {
			type_expression, ..
		} => type_expression.is_some(),
		_ => matches!(view(tree, index), View::Function { .. }),
	};
	has_name_before_fields(tree, index, WORKER)
		&& matches!(node(tree, ungrouped(tree, index)), Node::MemberIndex { members, .. }
			if members.iter().any(declares))
}

pub fn has_name_before_fields(tree: &TypedSyntaxTree, index: usize, expected: &str) -> bool {
	let Node::MemberIndex { target, .. } = node(tree, ungrouped(tree, index)) else {
		return false;
	};
	matches!(node(tree, *target), Node::Identifier { name } if tree.name(*name) == expected)
}

/// The name that `@extern("name")` gives, or `@platform("name")`.
pub fn outside_name<'tree>(
	tree: &'tree TypedSyntaxTree,
	index: usize,
	mark: &str,
) -> Option<&'tree str> {
	let View::Call { callee, arguments } = view(tree, index) else {
		return None;
	};
	let is_marked = matches!(view(tree, callee), View::Name(name) if tree.name(name) == mark);
	match *arguments {
		[name] if is_marked && let View::String(text) = view(tree, name) => Some(text),
		_ => None,
	}
}

/// The name, the type and the arguments of a call of one of these functions.
pub fn derived_call(tree: &TypedSyntaxTree, index: usize) -> Option<(&str, usize, &[usize])> {
	let Node::FunctionCall {
		function,
		parameters: arguments,
	} = node(tree, ungrouped(tree, index))
	else {
		return None;
	};
	let (name, &[ty]) = generic_type(tree, *function)? else {
		return None;
	};
	let name = tree.name(name);
	DERIVED.contains(&name).then_some((name, ty, arguments))
}

/// The name without the mark of the operations of the compiler.
fn unmarked(tree: &TypedSyntaxTree, name: Name) -> Name {
	match is_marked(tree.name(name)) {
		true => Name::new(name.start as usize + 1, name.end as usize),
		false => name,
	}
}

/// The marked name of a call that the compiler runs, like `@name(…)`, `@name<…>(…)` or
/// `@folder.name(…)`.
pub fn evaluated(tree: &TypedSyntaxTree, index: usize) -> Option<usize> {
	let Node::FunctionCall { function, .. } = node(tree, ungrouped(tree, index)) else {
		return None;
	};
	let function = application(tree, *function).map_or(*function, |(target, _)| target);
	let function = ungrouped(tree, function);
	let first = match node(tree, function) {
		Node::Access { operands } => *operands.first()?,
		_ => function,
	};
	matches!(node(tree, first), Node::Identifier { name } if is_marked(tree.name(*name)))
		.then_some(first)
}

/// Whether the last branch of an `@if` has no condition.
pub fn has_last_else(tree: &TypedSyntaxTree, mut index: usize) -> bool {
	while let View::StaticIf { else_body, .. } = view(tree, index) {
		let Some(other) = else_body else {
			return false;
		};
		index = other;
	}
	true
}

/// The paths written in a file, in the order of the source, each one with the name that a `use` gives
/// to its end. The code that an `@if` drops from the program names nothing.
pub fn paths(
	tree: &TypedSyntaxTree,
	file: usize,
	target: Target,
) -> Vec<(Option<Name>, Vec<Name>)> {
	let mut paths = Vec::new();
	let mut pending = vec![file];
	while let Some(index) = pending.pop() {
		let mut children = Vec::new();
		match node(tree, index) {
			Node::If {
				is_compile_time: true,
				condition,
				then_body,
				else_body,
			} => {
				children.push(*condition);
				match tests_target(tree, *condition, target) {
					Some(true) => children.push(*then_body),
					Some(false) => children.extend(*else_body),
					None => {}
				}
			}
			// Nothing says yet which turns there are.
			Node::For {
				is_compile_time: true,
				..
			} => {}
			node => {
				match node {
					Node::Identifier { .. } | Node::Access { .. } => {
						paths.push((None, path_names(tree, index)))
					}
					Node::Use {
						name, expression, ..
					} => paths.push((Some(*name), path_names(tree, *expression))),
					Node::Destructuring {
						kind: DeclarationKind::Use,
						pattern,
						expression,
					} => each_binding(
						tree,
						*pattern,
						&path_names(tree, *expression),
						&mut |name, path| {
							paths.push((Some(name), path.to_vec()));
						},
					),
					_ => {}
				}
				node.for_each_child(|child| children.push(child));
			}
		}
		pending.extend(children.into_iter().rev());
	}
	paths
}

/// What `std.build.target is "native"` gives for this target, or nothing for another condition.
fn tests_target(tree: &TypedSyntaxTree, condition: usize, target: Target) -> Option<bool> {
	let Node::Is {
		left,
		right,
		negated,
	} = node(tree, ungrouped(tree, condition))
	else {
		return None;
	};
	let Node::StringLiteral(text) = node(tree, *right) else {
		return None;
	};
	let names = path_names(tree, *left)
		.into_iter()
		.map(|name| tree.name(name));
	names
		.eq(["std", "build", "target"])
		.then_some((text == target.name()) != *negated)
}

/// The marked names that no call of the compiler needs.
pub fn misplaced_marks(tree: &TypedSyntaxTree) -> Vec<usize> {
	if !tree.source.contains('@') {
		return Vec::new();
	}
	let nodes = 0..tree.nodes.len();
	let is_marked = |&index: &usize| matches!(node(tree, index), Node::Identifier { name } if is_marked(tree.name(*name)));
	let called: HashSet<_> = (nodes.clone())
		.filter_map(|index| evaluated(tree, index))
		.collect();
	(nodes.filter(is_marked))
		.filter(|index| !called.contains(index))
		.collect()
}

/// A single name or a group in a Fields declaration or a key set.
pub fn flag(tree: &TypedSyntaxTree, index: usize) -> Option<(Name, Option<&[usize]>)> {
	let (index, children) = match node(tree, index) {
		Node::MemberIndex { target, members } => (*target, Some(members.as_slice())),
		_ => (index, None),
	};
	let Node::Identifier { name } = node(tree, index) else {
		return None;
	};
	Some((*name, children))
}

/// The braces can denote a key set when the surrounding type calls for one.
pub fn key_set(tree: &TypedSyntaxTree, index: usize) -> bool {
	matches!(node(tree, ungrouped(tree, index)), Node::Members { items } if items.iter().all(|&item| flag(tree, item).is_some()))
}

pub fn view(tree: &TypedSyntaxTree, written: usize) -> View<'_> {
	let index = ungrouped(tree, written);
	match node(tree, index) {
		Node::Integer(literal) => View::Integer(*literal),
		Node::BigInteger(text) => View::BigInteger(*text),
		Node::ImplicitMember { name } => View::ImplicitMember(*name),
		Node::Number(value) => View::Float(*value),
		Node::Percentage { value } => View::Percentage(*value),
		Node::Boolean(value) => View::Boolean(*value),
		Node::StringLiteral(text) => View::String(text),
		Node::None => View::None,
		Node::Error => View::ErrorType,
		Node::Optional { value } => View::Optional(*value),
		Node::Union { operands } => View::Union(operands),
		Node::Is {
			left,
			right,
			negated,
		} => View::Is {
			value: *left,
			pattern: *right,
			negated: *negated,
		},
		Node::IsIn {
			left,
			right,
			negated,
		} => View::IsIn {
			value: *left,
			collection: *right,
			negated: *negated,
		},
		Node::Range { .. } => View::Range(range(tree, index).unwrap()),
		Node::StringTemplate { parts } => View::Template(parts),
		Node::Identifier { name } => View::Name(unmarked(tree, *name)),
		Node::EmptyGroup => View::EmptyGroup,
		Node::Provide {
			type_expression,
			expression,
		} => View::Provide {
			ty: *type_expression,
			value: *expression,
		},
		Node::Use {
			name,
			type_expression,
			expression,
			is_mutable,
		} => View::Use {
			name: *name,
			type_expression: *type_expression,
			source: *expression,
			mutable: *is_mutable,
		},
		Node::Reuse { name, expression } => View::Reuse {
			name: *name,
			source: *expression,
		},
		Node::Copy { right } => View::Copy(*right),
		Node::Negate { right } => View::Negate(*right),
		Node::Not { right } => View::Not(*right),
		Node::Add { operands } => arithmetic(ArithmeticOperator::Add, operands),
		Node::Subtract { operands } => arithmetic(ArithmeticOperator::Subtract, operands),
		Node::Multiply { operands } => arithmetic(ArithmeticOperator::Multiply, operands),
		Node::Divide { operands } => arithmetic(ArithmeticOperator::Divide, operands),
		Node::IntegerDivide { operands } => arithmetic(ArithmeticOperator::FloorDivide, operands),
		Node::Remainder { operands } => arithmetic(ArithmeticOperator::FloorRemainder, operands),
		Node::Power { operands } => arithmetic(ArithmeticOperator::Power, operands),
		Node::Equal { operands } => equality(ComparisonOperator::Equal, operands),
		Node::NotEqual { operands } => equality(ComparisonOperator::NotEqual, operands),
		Node::Comparison {
			operands,
			operators,
		} if operands.len() == operators.len() + 1 => View::Comparison {
			operands,
			operators: operators
				.iter()
				.map(|operator| ordering(*operator))
				.collect(),
		},
		Node::And { operands } if operands.len() >= 2 => View::Logic {
			operator: LogicOperator::And,
			operands,
		},
		Node::Or { operands } if operands.len() >= 2 => View::Logic {
			operator: LogicOperator::Or,
			operands,
		},
		Node::Fallback { operands } if operands.len() >= 2 => View::Fallback(operands),
		Node::Compose { operands } => View::Compose(operands),
		Node::PartialApplication {
			function,
			arguments,
		} => View::Partial {
			function: *function,
			arguments,
		},
		Node::FunctionCall { .. }
		| Node::Access { .. }
		| Node::Index { .. }
		| Node::OptionalAccess { .. }
			if let Some(view) = safe_access(tree, index) =>
		{
			view
		}
		Node::FunctionCall {
			function,
			parameters,
		} => View::Call {
			callee: *function,
			arguments: parameters,
		},
		Node::Access { operands } if !operands.is_empty() => View::Access(operands),
		Node::List { items } => View::List(items),
		Node::Tuple { items } => View::Tuple {
			items,
			is_grouped: index != written,
		},
		Node::Index { target, index } => View::Index {
			target: *target,
			index: *index,
		},
		Node::Members { items } => View::Object(items),
		Node::MemberIndex { target, members } => match node(tree, *target) {
			Node::Identifier { name } if tree.name(*name) == "Fields" => View::Fields(members),
			Node::Identifier { name } if tree.name(*name) == "Enum" => View::Enumeration(members),
			Node::Identifier { name } if matches!(tree.name(*name), "Union" | "Errors") => {
				View::NamedUnion {
					members,
					are_errors: tree.name(*name) == "Errors",
				}
			}
			_ if is_c_structure(tree, index) || is_cell(tree, index) => View::Object(members),
			_ => View::TypedObject {
				type_name: *target,
				members,
			},
		},
		Node::If {
			is_compile_time: false,
			condition,
			then_body,
			else_body,
		} => View::If {
			condition: *condition,
			then_body: *then_body,
			else_body: *else_body,
		},
		Node::If {
			is_compile_time: true,
			condition,
			then_body,
			else_body,
		} => View::StaticIf {
			condition: *condition,
			then_body: *then_body,
			else_body: *else_body,
		},
		Node::Static {
			name,
			type_expression,
			expression,
		} => View::Static {
			name: *name,
			type_expression: *type_expression,
			value: *expression,
		},
		Node::When {
			expression,
			branches,
		} => View::When {
			subject: *expression,
			branches,
		},
		Node::Block { statements } => View::Block(statements),
		Node::Destructuring {
			kind,
			pattern,
			expression,
		} => View::Destructuring {
			try_span: None,
			kind: *kind,
			pattern: *pattern,
			value: *expression,
		},
		Node::ExportValue {
			is_mutable,
			type_expression,
			expression,
		} => View::Declaration {
			kind: if *is_mutable {
				LocalKind::Mutable
			} else {
				LocalKind::Let
			},
			name: export(tree, index).expect("an export has a source location"),
			type_expression: *type_expression,
			value: Some(*expression),
		},
		Node::Let {
			name,
			type_expression,
			expression,
		} => View::Declaration {
			kind: LocalKind::Let,
			name: *name,
			type_expression: *type_expression,
			value: *expression,
		},
		Node::Mutable {
			name,
			type_expression,
			expression,
		} => View::Declaration {
			kind: LocalKind::Mutable,
			name: *name,
			type_expression: *type_expression,
			value: *expression,
		},
		Node::State {
			name,
			type_expression,
			expression,
		} => View::Declaration {
			kind: LocalKind::State,
			name: *name,
			type_expression: *type_expression,
			value: *expression,
		},
		Node::Derived {
			name,
			type_expression,
			expression,
		} => View::Declaration {
			kind: LocalKind::Derived,
			name: *name,
			type_expression: *type_expression,
			value: *expression,
		},
		Node::Watch { .. } => View::Watch,
		Node::Assignment {
			name,
			type_expression: None,
			expression: Some(value),
		} => View::Assignment {
			target: *name,
			operator: None,
			value: *value,
		},
		Node::CompoundAssignment {
			operator,
			target,
			expression,
		} => View::Assignment {
			target: *target,
			operator: Some(*operator),
			value: *expression,
		},
		Node::For {
			is_compile_time,
			parallel,
			pattern,
			index,
			iterable,
			body,
		} => {
			let source = For {
				pattern: *pattern,
				index: *index,
				iterable: *iterable,
				body: *body,
				parallel: parallel.clone(),
			};
			match is_compile_time {
				true => View::StaticFor(source),
				false => View::For(source),
			}
		}
		Node::WhileLet {
			pattern,
			expression,
			body,
		} => {
			let Node::Identifier { name } = node(tree, *pattern) else {
				return View::Invalid;
			};
			View::While {
				binding: Some(*name),
				condition: *expression,
				body: *body,
			}
		}
		Node::While { expression, body } => View::While {
			binding: None,
			condition: *expression,
			body: *body,
		},
		Node::Loop { body } => View::Loop(*body),
		Node::Do { body } => View::Do(*body),
		Node::Break { expression } => View::Break(*expression),
		Node::Continue => View::Continue,
		Node::Return { expression } => View::Return(*expression),
		Node::Assert { right } => View::Assert(*right),
		Node::Test {
			name,
			body,
			modifier,
			is_compile_time,
		} => View::Test {
			is_compiled: *is_compile_time,
			name: *name,
			body: *body,
			mode: match modifier {
				None => TestMode::Run,
				Some(TestModifier::Skip) => TestMode::Skip,
				Some(TestModifier::Only) => TestMode::Only,
			},
		},
		Node::Try { right } => match node(tree, *right) {
			Node::Destructuring {
				kind,
				pattern,
				expression,
			} => View::Destructuring {
				try_span: Some(span(tree, index)),
				kind: *kind,
				pattern: *pattern,
				value: *expression,
			},
			_ => View::Try(*right),
		},
		Node::Catch {
			expression,
			error_name,
			handler,
		} => View::Catch {
			left: *expression,
			name: *error_name,
			handler: *handler,
		},
		Node::Throw { right } => View::Throw(*right),
		Node::Await { right } => View::Await(*right),
		Node::Start { right } => View::Start(*right),
		// It declares the type of its elements: see `component`.
		Node::Component { name, .. } => View::TypeDeclaration {
			name: name.unwrap_or_else(|| export(tree, index).unwrap()),
			parameters: &[],
			value: index,
		},
		Node::Property {
			is_mutable,
			name,
			type_expression,
			expression,
		} => View::Property {
			name: *name,
			is_mutable: *is_mutable,
			type_expression: *type_expression,
			default: *expression,
		},
		Node::Mount { .. } => View::Mount,
		Node::Render { body } => View::Render(*body),
		Node::Type {
			name,
			parameters,
			expression,
			..
		} => View::TypeDeclaration {
			name: *name,
			parameters,
			value: *expression,
		},
		Node::ExportFunction { .. } | Node::Predicate { name: None, .. } => View::Function {
			name: export(tree, index).unwrap(),
			is_predicate: matches!(node(tree, index), Node::Predicate { .. }),
		},
		Node::ExportType {
			parameters,
			expression,
			..
		} => View::TypeDeclaration {
			name: export(tree, index).unwrap(),
			parameters,
			value: *expression,
		},
		Node::Function { name, .. } => View::Function {
			name: *name,
			is_predicate: false,
		},
		Node::Predicate {
			name: Some(name), ..
		} => View::Function {
			name: *name,
			is_predicate: true,
		},
		Node::Invalid => View::Invalid,
		Node::Placeholder => View::Placeholder,
		_ => View::Misplaced,
	}
}

/// Keep a chain together from its first safe access. A later guard applies to the actual
/// return type of the preceding method. Parentheses end the chain.
fn safe_access(tree: &TypedSyntaxTree, index: usize) -> Option<View<'_>> {
	if !has_safe_access(tree, index) {
		return None;
	}
	let mut steps = Vec::new();
	let mut current = index;
	let mut guarded = None;
	loop {
		match node(tree, current) {
			Node::FunctionCall { function, .. } => {
				steps.push((false, Step::Call(current)));
				current = match node(tree, *function) {
					Node::GenericApplication { target, .. } => *target,
					_ => *function,
				};
			}
			Node::Access { operands } if !operands.is_empty() => {
				let names = operands[1..].iter().rev();
				steps.extend(names.map(|&name| (false, Step::Field(name))));
				current = operands[0];
			}
			Node::Index { target, index } => {
				let index = *index;
				steps.push((
					false,
					Step::Item {
						index,
						node: current,
					},
				));
				current = *target;
			}
			Node::OptionalAccess { operands } if operands.len() >= 2 => {
				let names = operands[1..].iter().rev();
				steps.extend(names.map(|&name| (true, Step::Field(name))));
				current = operands[0];
				guarded = Some((current, steps.len()));
			}
			_ => break,
		}
	}
	let (left, length) = guarded?;
	steps.truncate(length);
	steps.reverse();
	Some(View::SafeAccess { left, steps })
}

/// Whether a chain has a safe access. Each view of a call or of a path asks it, and few have one.
fn has_safe_access(tree: &TypedSyntaxTree, mut index: usize) -> bool {
	loop {
		index = match node(tree, index) {
			Node::FunctionCall { function, .. } => match node(tree, *function) {
				Node::GenericApplication { target, .. } => *target,
				_ => *function,
			},
			Node::Access { operands } if !operands.is_empty() => operands[0],
			Node::Index { target, .. } => *target,
			Node::OptionalAccess { operands } => return operands.len() >= 2,
			_ => return false,
		};
	}
}

/// Explicit type arguments and ordinary arguments of a call in a guarded chain.
pub fn step_arguments(tree: &TypedSyntaxTree, index: usize) -> Option<(&[usize], &[usize])> {
	let Node::FunctionCall {
		function,
		parameters,
	} = node(tree, index)
	else {
		return None;
	};
	let explicit = application(tree, *function).map_or(&[][..], |(_, args)| args);
	Some((explicit, parameters))
}

/// The root of a place, before its first field or item: `line` in `line.ends[1].x`.
pub fn place_root(tree: &TypedSyntaxTree, mut index: usize) -> usize {
	loop {
		index = match view(tree, index) {
			View::Access(operands) => operands[0],
			View::Index { target, .. } => target,
			_ => return ungrouped(tree, index),
		};
	}
}

/// A generic application may name a declaration in another module.
pub fn application(tree: &TypedSyntaxTree, index: usize) -> Option<(usize, &[usize])> {
	match node(tree, ungrouped(tree, index)) {
		Node::GenericApplication { target, arguments } => Some((*target, arguments)),
		_ => None,
	}
}

pub fn generic_parameter(
	tree: &TypedSyntaxTree,
	index: usize,
) -> Option<(Name, Option<usize>, Option<usize>)> {
	match node(tree, index) {
		Node::Identifier { name } => Some((*name, None, None)),
		Node::Assignment {
			name,
			type_expression,
			expression,
		} => Some((identifier(tree, *name)?, *type_expression, *expression)),
		_ => None,
	}
}

pub fn function_generics(tree: &TypedSyntaxTree, index: usize) -> &[usize] {
	let expression = match node(tree, ungrouped(tree, index)) {
		Node::Function { expression, .. }
		| Node::ExportFunction { expression, .. }
		| Node::Predicate { expression, .. } => *expression,
		_ => index,
	};
	match node(tree, ungrouped(tree, expression)) {
		Node::ArrowFunction { signature, .. } => &signature.generics,
		_ => &[],
	}
}

/// `Name<arguments>`, a generic type applied to its arguments, like `Array<Integer>`.
pub fn generic_type(tree: &TypedSyntaxTree, index: usize) -> Option<(Name, &[usize])> {
	let Node::GenericApplication { target, arguments } = node(tree, ungrouped(tree, index)) else {
		return None;
	};
	Some((identifier(tree, ungrouped(tree, *target))?, arguments))
}

/// `base where condition`, a type limited to the values that meet a condition.
pub fn refinement(tree: &TypedSyntaxTree, index: usize) -> Option<(usize, usize)> {
	match node(tree, ungrouped(tree, index)) {
		Node::Refinement { base, condition } => Some((*base, *condition)),
		_ => None,
	}
}

/// Whether an expression holds a test with `is` or `is in`.
pub fn has_test(tree: &TypedSyntaxTree, index: usize) -> bool {
	let is_test = matches!(node(tree, index), Node::Is { .. } | Node::IsIn { .. });
	is_test
		|| node(tree, index)
			.children()
			.any(|child| has_test(tree, child))
}

/// Whether a type declaration only gives another name to a type, like `type Shade = Color`.
pub fn names_type(tree: &TypedSyntaxTree, index: usize) -> bool {
	matches!(
		node(tree, ungrouped(tree, index)),
		Node::Identifier { .. } | Node::Access { .. } | Node::GenericApplication { .. }
	)
}

/// Expressions whose type is requested inside an annotation.
pub fn type_operands(tree: &TypedSyntaxTree, index: usize) -> Vec<usize> {
	let mut operands = Vec::new();
	let mut pending = vec![index];
	while let Some(index) = pending.pop() {
		if let Some((name, [argument])) = generic_type(tree, index)
			&& tree.name(name) == "Type"
		{
			operands.push(*argument);
		} else {
			pending.extend(node(tree, index).children());
		}
	}
	operands
}

/// An argument written as `name = value`. Keep the value's own source position.
pub fn supplied_argument(tree: &TypedSyntaxTree, index: usize) -> Option<(Name, usize)> {
	let Node::Assignment {
		name,
		type_expression: None,
		expression: Some(value),
	} = node(tree, ungrouped(tree, index))
	else {
		return None;
	};
	let Node::Identifier { name } = node(tree, ungrouped(tree, *name)) else {
		return None;
	};
	Some((*name, *value))
}

/// A named argument of a generic type, including its value when it is an integer literal.
pub fn named_argument(
	tree: &TypedSyntaxTree,
	index: usize,
) -> Option<(Name, Option<IntegerLiteral>)> {
	let (name, value) = supplied_argument(tree, index)?;
	match node(tree, ungrouped(tree, value)) {
		Node::Integer(literal) => Some((name, Some(*literal))),
		_ => Some((name, None)),
	}
}

fn arithmetic(operator: ArithmeticOperator, operands: &[usize]) -> View<'_> {
	if operands.len() < 2 {
		return View::Invalid;
	}
	View::Arithmetic { operator, operands }
}

fn equality(operator: ComparisonOperator, operands: &[usize]) -> View<'_> {
	if operands.len() != 2 {
		return View::Invalid;
	}
	View::Comparison {
		operands,
		operators: vec![operator],
	}
}

fn ordering(operator: fa_parser::nodes::ComparisonOperator) -> ComparisonOperator {
	use fa_parser::nodes::ComparisonOperator as Syntax;
	match operator {
		Syntax::LessThan => ComparisonOperator::Less,
		Syntax::LessThanOrEqual => ComparisonOperator::LessOrEqual,
		Syntax::GreaterThan => ComparisonOperator::Greater,
		Syntax::GreaterThanOrEqual => ComparisonOperator::GreaterOrEqual,
	}
}

pub fn is_arrow(tree: &TypedSyntaxTree, index: usize) -> bool {
	matches!(
		node(tree, ungrouped(tree, index)),
		Node::ArrowFunction { .. }
	)
}

/// A function declaration with its clauses, each kind in source order.
pub struct Signature<'tree> {
	pub is_async: bool,
	pub requirements: Vec<usize>,
	pub mutations: Vec<usize>,
	pub invalidations: Vec<usize>,
	pub parameters: &'tree [usize],
	pub result_type: Option<usize>,
	/// The type written after `throws`.
	pub errors: Option<usize>,
	pub preconditions: Vec<(SourceSpan, usize)>,
	pub postconditions: Vec<(SourceSpan, usize)>,
	pub body: usize,
}

impl Signature<'_> {
	/// The code before the body.
	pub fn written(&self) -> Vec<usize> {
		let clauses = self.preconditions.iter().chain(&self.postconditions);
		let mut written = self.parameters.to_vec();
		written.extend([self.result_type, self.errors].into_iter().flatten());
		written.extend(clauses.map(|&(_, clause)| clause));
		written
	}
}

/// The annotation and right side of a declaration with a separate function value.
pub fn function_expression(tree: &TypedSyntaxTree, index: usize) -> Option<(Option<usize>, usize)> {
	let (annotation, parameters, expression) = match node(tree, index) {
		Node::Function {
			type_expression,
			parameters,
			expression,
			..
		}
		| Node::ExportFunction {
			type_expression,
			parameters,
			expression,
			..
		} => (*type_expression, parameters, *expression),
		_ => return None,
	};
	if !parameters.is_empty() || annotation.is_none() && lambda(tree, expression) {
		return None;
	}
	Some((annotation, expression))
}

/// A declaration with a fixed, directly written signature.
pub fn plain_signature(tree: &TypedSyntaxTree, index: usize) -> Option<Signature<'_>> {
	if !function_generics(tree, index).is_empty() {
		return None;
	}
	specialized_signature(tree, index)
}

impl Signature<'_> {
	/// The function without parameters that a block, a `derived` value or a default stands for.
	pub fn of_body(body: usize) -> Self {
		Signature {
			is_async: false,
			requirements: Vec::new(),
			mutations: Vec::new(),
			invalidations: Vec::new(),
			parameters: &[],
			result_type: None,
			errors: None,
			preconditions: Vec::new(),
			postconditions: Vec::new(),
			body,
		}
	}
}

/// Nothing when the right side needs checking as a function value.
pub fn specialized_signature(tree: &TypedSyntaxTree, index: usize) -> Option<Signature<'_>> {
	let expression = match node(tree, ungrouped(tree, index)) {
		Node::Do { body } => {
			return Some(Signature {
				is_async: true,
				..Signature::of_body(*body)
			});
		}
		Node::Watch { body } | Node::Mount { body } => return Some(Signature::of_body(*body)),
		Node::Derived { expression, .. } => return expression.map(Signature::of_body),
		Node::ArrowFunction { .. } => &index,
		_ if function_expression(tree, index).is_some() => return None,
		Node::Function { expression, .. }
		| Node::ExportFunction { expression, .. }
		| Node::Predicate { expression, .. } => expression,
		_ => unreachable!("only a function or predicate declaration has a signature"),
	};
	let arrow = node(tree, ungrouped(tree, *expression));
	let Node::ArrowFunction { signature, body } = arrow else {
		return None;
	};
	let (mut preconditions, mut postconditions) = (Vec::new(), Vec::new());
	for &clause in &signature.clauses {
		if let Node::ContractClause { kind, condition } = node(tree, clause) {
			let clauses = match kind {
				ContractKind::Where => &mut preconditions,
				ContractKind::Ensures => &mut postconditions,
			};
			clauses.push((span(tree, clause), *condition));
		}
	}
	let mut requirements = signature.requirements.clone();
	let mut mutations = signature.mutations.clone();
	let mut invalidations = signature.invalidations.clone();
	let mut errors = signature.errors;
	let mut result_type = signature.return_type_expression;
	// An `@typeToSchema(…)` holds a type where the parser expects a value.
	let has_effects = matches!(
		node(tree, *body),
		Node::Throws { .. } | Node::Effect { .. } | Node::Requires { .. }
	);
	if signature.is_type || has_effects {
		let mut result = *body;
		loop {
			match node(tree, result) {
				Node::Throws {
					signature,
					errors: declared,
				} => {
					errors = Some(*declared);
					result = *signature;
				}
				Node::Effect {
					signature,
					kind,
					paths,
				} => {
					match kind {
						EffectKind::Mutates => mutations.extend_from_slice(paths),
						EffectKind::Invalidates => invalidations.extend_from_slice(paths),
					}
					result = *signature;
				}
				Node::Requires {
					signature,
					requirements: items,
				} => {
					requirements.extend_from_slice(items);
					result = *signature;
				}
				_ => break,
			}
		}
		result_type = Some(result);
	}
	Some(Signature {
		is_async: signature.is_async || declares_async(tree, index),
		requirements,
		mutations,
		invalidations,
		parameters: &signature.parameters,
		preconditions,
		postconditions,
		result_type,
		errors,
		body: *body,
	})
}

/// Whether the declaration starts with `async function`.
pub fn declares_async(tree: &TypedSyntaxTree, index: usize) -> bool {
	matches!(
		node(tree, index),
		Node::Function { is_async: true, .. } | Node::ExportFunction { is_async: true, .. }
	)
}

/// `Task<T>`, or `Task<T> throws E`: the result and the errors.
pub fn task_type(tree: &TypedSyntaxTree, index: usize) -> Option<(&[usize], Option<usize>)> {
	let (task, errors) = match node(tree, ungrouped(tree, index)) {
		Node::Throws { signature, errors } => (*signature, Some(*errors)),
		_ => (index, None),
	};
	let (name, arguments) = generic_type(tree, task)?;
	(tree.name(name) == "Task").then_some((arguments, errors))
}

/// The first construct outside the condition language. A pattern of a later level that a clause
/// does not refuse still gets its ordinary later-level refusal when the expression is checked.
pub fn refused_in_contract<'signature>(
	tree: &TypedSyntaxTree,
	body: &Body,
	index: usize,
	integer_constant: impl Fn(usize, &str) -> bool,
	is_constant: impl Fn(usize) -> bool,
	observed_field: impl Fn(&[usize]) -> bool,
	predicate_parameters: impl Fn(usize) -> Option<&'signature [LocalState<'signature>]>,
) -> Option<SourceSpan> {
	let expression = |index| node(tree, ungrouped(tree, index));
	let parameter_type = |name| body.local(body.lookup(tree.name(name))?)?.value_type;
	let optional = |name| parameter_type(name).is_some_and(Type::is_optional);
	let marker = |index| {
		let Node::FunctionCall {
			function,
			parameters,
		} = expression(index)
		else {
			return false;
		};
		parameters.len() == 1
			&& matches!(
				expression(*function),
				Node::Identifier { name } if matches!(tree.name(*name), "old" | "new")
			)
	};
	let tests_none = |value, pattern| {
		matches!(expression(pattern), Node::None)
			&& (matches!(expression(value), Node::Identifier { name } if optional(*name))
				|| marker(value))
	};
	let is_constant = |index| is_constant(ungrouped(tree, index));
	let is_number = |index| matches!(expression(index), Node::Integer(_)) || is_constant(index);
	let is_term = |index| {
		let named = matches!(
			expression(index),
			Node::Identifier { .. } | Node::Access { .. }
		);
		// Both operands are visited below to check member access.
		named || is_number(index)
	};
	let offset = |operands: &[usize], addition: bool| {
		let &[left, right] = operands else {
			return false;
		};
		(marker(left) || is_term(left)) && is_number(right)
			|| addition && is_number(left) && (marker(right) || is_term(right))
	};
	let mut pending = vec![index];
	while let Some(index) = pending.pop() {
		match expression(index) {
			Node::FunctionCall { .. } if body.access.observations.ensures && marker(index) => {}
			Node::Is { left, right, .. } if tests_none(*left, *right) => {}
			Node::Equal { operands } | Node::NotEqual { operands }
				if matches!(operands.as_slice(), &[left, right]
					if tests_none(left, right) || tests_none(right, left)) => {}
			Node::Identifier { name } => {
				// Leave an unknown name to the ordinary name diagnostic.
				if let Some(value_type) = parameter_type(*name)
					&& !matches!(value_type, Type::Integer(_) | Type::Boolean)
				{
					return Some(span(tree, index));
				}
			}
			Node::Access { operands } if is_constant(index) || observed_field(operands) => {}
			Node::Access { operands }
				if let &[base, field] = operands.as_slice()
					&& let Node::Identifier { name } = expression(base)
					&& let Node::Identifier { name: field } = expression(field)
					&& (integer_constant(base, tree.name(*field))
						|| parameter_type(*name)
							.is_some_and(|ty| ty.has_count(tree.name(*field)))) => {}
			Node::Integer(_) | Node::Boolean(_) => {}
			Node::FunctionCall {
				function,
				parameters,
			} => {
				let Some(expected) = predicate_parameters(*function) else {
					return Some(span(tree, index));
				};
				// Pass a parameter through unchanged. A union passes only its position.
				// Leave extra arguments to the argument count diagnostic.
				for (position, &argument) in parameters.iter().enumerate().rev() {
					let (target, argument) = match supplied_argument(tree, argument) {
						Some((name, value)) => (
							expected
								.iter()
								.find(|parameter| parameter.name == tree.name(name)),
							value,
						),
						None => (expected.get(position), argument),
					};
					let target = target.and_then(|local| local.value_type);
					match expression(argument) {
						Node::Identifier { name } if !optional(*name) => {}
						Node::Identifier { .. } | Node::None
							if target.is_none_or(Type::is_optional) => {}
						_ => pending.push(argument),
					}
				}
			}
			Node::Not { right } => pending.push(*right),
			Node::And { operands }
			| Node::Or { operands }
			| Node::Comparison { operands, .. }
			| Node::Equal { operands }
			| Node::NotEqual { operands } => pending.extend(operands.iter().rev()),
			Node::Add { operands } if offset(operands, true) => pending.extend(operands),
			Node::Subtract { operands } if offset(operands, false) => pending.extend(operands),
			// The comparisons that a pattern stands for, on a name read once.
			test @ (Node::Is { left, right, .. } | Node::IsIn { left, right, .. })
				if matches!(expression(*left), Node::Identifier { .. })
					&& (matches!(test, Node::Is { .. }) || tree.has_range(*right)) =>
			{
				pending.push(*left);
				for alternative in tree.alternatives(*right) {
					match pattern(tree, alternative) {
						Pattern::Type => return Some(span(tree, alternative)),
						Pattern::Range(bounds) => {
							pending.extend(bounds.iter().map(|bound| match *bound {
								Bound::Start(index) | Bound::End(index, _) => index,
							}))
						}
						_ => pending.push(alternative),
					}
				}
			}
			Node::Invalid => {}
			_ => return Some(span(tree, index)),
		}
	}
	None
}

/// A member of an object literal or of an object type: `name = value`, `name: Type` or
/// `name: Type = value`, a spread `...source`, or a refusal. The shorthand `name` is
/// `name = name`: the name is its own value.
pub enum Member {
	Field {
		mode: FieldMode,
		name: Name,
		type_expression: Option<usize>,
		value: Option<usize>,
	},
	Spread(usize),
	NotField,
	Invalid,
}

pub fn member(tree: &TypedSyntaxTree, index: usize) -> Member {
	let (index, mode) = match node(tree, index) {
		Node::Readonly { right } => (*right, FieldMode::Readonly),
		_ => (index, FieldMode::Plain),
	};
	match node(tree, index) {
		Node::Assignment {
			name,
			type_expression,
			expression,
		} => match node(tree, *name) {
			Node::Identifier { name } => field(mode, *name, *type_expression, *expression),
			Node::Invalid => Member::Invalid,
			_ => Member::NotField,
		},
		Node::Identifier { name } => field(mode, *name, None, Some(index)),
		Node::State {
			name,
			type_expression,
			expression,
		} if mode == FieldMode::Plain => field(FieldMode::State, *name, *type_expression, *expression),
		Node::Spread { right } if mode == FieldMode::Plain => Member::Spread(*right),
		Node::Invalid => Member::Invalid,
		_ => Member::NotField,
	}
}

fn field(
	mode: FieldMode,
	name: Name,
	type_expression: Option<usize>,
	value: Option<usize>,
) -> Member {
	Member::Field {
		mode,
		name,
		type_expression,
		value,
	}
}

/// A binding after a declaration keyword, within a pattern, or after `as`.
pub enum BindingPattern<'tree> {
	Name(Name),
	Object(&'tree [PatternField], Option<usize>),
	Tuple(&'tree [usize]),
	Array(&'tree [usize], Option<usize>),
	Invalid,
}

pub fn binding_pattern(tree: &TypedSyntaxTree, index: usize) -> BindingPattern<'_> {
	match node(tree, ungrouped(tree, index)) {
		Node::Identifier { name } => BindingPattern::Name(*name),
		Node::ObjectPattern { fields, rest } => BindingPattern::Object(fields, *rest),
		Node::TuplePattern { items } | Node::Tuple { items } => BindingPattern::Tuple(items),
		Node::ArrayPattern { items, rest } => BindingPattern::Array(items, *rest),
		_ => BindingPattern::Invalid,
	}
}

/// Whether the pattern can run the code of a default.
pub fn has_defaults(tree: &TypedSyntaxTree, pattern: usize) -> bool {
	let has_defaults = |&pattern: &usize| has_defaults(tree, pattern);
	match binding_pattern(tree, pattern) {
		BindingPattern::Object(fields, _) => fields
			.iter()
			.any(|field| field.default.is_some() || field.nested.iter().any(has_defaults)),
		BindingPattern::Tuple(items) | BindingPattern::Array(items, _) => {
			items.iter().any(has_defaults)
		}
		BindingPattern::Name(_) | BindingPattern::Invalid => false,
	}
}

/// Names in binding order, including nested fields and rest bindings.
pub fn binding_names(tree: &TypedSyntaxTree, pattern: usize) -> Vec<Name> {
	let mut names = Vec::new();
	each_binding(tree, pattern, &[], &mut |name, _| names.push(name));
	names
}

/// Visits each name that a pattern binds, with the names that lead to its value: those of the
/// source, then the fields.
fn each_binding(
	tree: &TypedSyntaxTree,
	pattern: usize,
	source: &[Name],
	visit: &mut impl FnMut(Name, &[Name]),
) {
	let rest = match binding_pattern(tree, pattern) {
		BindingPattern::Name(name) => return visit(name, source),
		BindingPattern::Object(fields, rest) => {
			for field in fields {
				let source = [source, &[field.name]].concat();
				match field.nested {
					Some(nested) => each_binding(tree, nested, &source, visit),
					None => visit(field.alias.unwrap_or(field.name), &source),
				}
			}
			rest
		}
		BindingPattern::Tuple(items) => {
			(items.iter()).for_each(|&item| each_binding(tree, item, source, visit));
			None
		}
		BindingPattern::Array(items, rest) => {
			(items.iter()).for_each(|&item| each_binding(tree, item, source, visit));
			rest
		}
		BindingPattern::Invalid => None,
	};
	if let Some(rest) = rest {
		each_binding(tree, rest, source, visit);
	}
}

/// The names that a statement gives to parts of other values, each one with all the names that
/// lead to them.
pub fn aliases(tree: &TypedSyntaxTree, index: usize) -> Vec<(Name, Vec<Name>)> {
	let (patterns, expression) = match node(tree, index) {
		Node::Use {
			name, expression, ..
		}
		| Node::Reuse { name, expression } => {
			return vec![(*name, every_name(tree, *expression))];
		}
		Node::Destructuring {
			kind: DeclarationKind::Use | DeclarationKind::MutableUse,
			pattern,
			expression,
		} => (vec![*pattern], expression),
		Node::For {
			pattern, iterable, ..
		} => (pattern.iter().copied().collect(), iterable),
		Node::When {
			expression,
			branches,
		} => {
			let patterns = branches.iter().filter_map(|branch| branch.binding);
			(patterns.collect(), expression)
		}
		_ => return Vec::new(),
	};
	let source = every_name(tree, *expression);
	let mut found = Vec::new();
	for pattern in patterns {
		each_binding(tree, pattern, &source, &mut |name, source| {
			found.push((name, source.to_vec()))
		});
	}
	found
}

/// The names of a path, none for another expression. The first one is looked up in the scope.
pub fn path_names(tree: &TypedSyntaxTree, index: usize) -> Vec<Name> {
	let names = |operands: &[usize]| {
		let names = operands
			.iter()
			.map_while(|&operand| identifier(tree, ungrouped(tree, operand)));
		names.collect()
	};
	match node(tree, index) {
		Node::Identifier { .. } => names(&[index]),
		Node::Access { operands } => names(operands),
		_ => Vec::new(),
	}
}

/// A named parameter, an anonymous object type, or a pattern with its type.
pub enum Parameter {
	Destructured {
		pattern: usize,
		type_expression: usize,
	},
	Anonymous(usize),
	Typed {
		name: Name,
		type_expression: usize,
		default: Option<usize>,
	},
	Untyped(Name),
	MissingType,
	Invalid,
}

pub fn spread(tree: &TypedSyntaxTree, index: usize) -> Option<usize> {
	match node(tree, ungrouped(tree, index)) {
		Node::Spread { right } => Some(*right),
		_ => None,
	}
}

pub fn variadic(tree: &TypedSyntaxTree, index: usize) -> bool {
	match node(tree, index) {
		Node::Assignment { name, .. } => spread(tree, *name).is_some(),
		Node::Spread { .. } => true,
		_ => false,
	}
}

pub fn parameter(tree: &TypedSyntaxTree, mut index: usize) -> Parameter {
	while let Node::Spread { right } = node(tree, index) {
		index = *right;
	}
	match node(tree, index) {
		Node::DestructuredParameter {
			pattern,
			type_expression,
		} => Parameter::Destructured {
			pattern: *pattern,
			type_expression: *type_expression,
		},
		Node::Members { items: members }
			if members.iter().any(|&item| identifier(tree, item).is_some()) =>
		{
			Parameter::MissingType
		}
		Node::Members { .. } => Parameter::Anonymous(index),
		Node::Assignment {
			name,
			type_expression,
			expression,
		} => match (
			node(tree, spread(tree, *name).unwrap_or(*name)),
			type_expression,
			expression,
		) {
			(Node::Identifier { name }, Some(type_expression), _) => Parameter::Typed {
				name: *name,
				type_expression: *type_expression,
				default: *expression,
			},
			(Node::Identifier { name }, None, _) => Parameter::Untyped(*name),
			_ => Parameter::MissingType,
		},
		Node::Identifier { name } => Parameter::Untyped(*name),
		Node::Invalid => Parameter::Invalid,
		_ => Parameter::MissingType,
	}
}

/// A range bound can contain a block that changes a mutable subject.
/// A conservative check here allows the subject to be saved before any test.
pub fn pattern_may_write(tree: &TypedSyntaxTree, index: usize) -> bool {
	let mut pending = vec![index];
	while let Some(index) = pending.pop() {
		let item = node(tree, index);
		if matches!(
			item,
			Node::Assignment { .. } | Node::CompoundAssignment { .. }
		) {
			return true;
		}
		item.for_each_child(|child| pending.push(child));
	}
	false
}

#[derive(Clone, Copy)]
pub enum Bound {
	Start(usize),
	End(usize, bool),
}

pub enum Pattern {
	Type,
	ImplicitMember(Name),
	Member(usize),
	None,
	Literal,
	Range(Vec<Bound>),
	Tuple,
	Invalid,
}

pub fn pattern(tree: &TypedSyntaxTree, index: usize) -> Pattern {
	match node(tree, index) {
		Node::Percentage { value }
			if matches!(node(tree, *value), Node::Integer(_) | Node::Number(_)) =>
		{
			Pattern::Literal
		}
		Node::Integer(_)
		| Node::BigInteger(_)
		| Node::Boolean(_)
		| Node::Number(_)
		| Node::StringLiteral(_) => Pattern::Literal,
		Node::Range {
			start,
			end,
			inclusive,
		} => {
			let lower = start.map(Bound::Start);
			let upper = end.map(|index| Bound::End(tree.pattern_item(index), *inclusive));
			Pattern::Range(lower.into_iter().chain(upper).collect())
		}
		Node::Tuple { .. } | Node::Parameters { .. } => Pattern::Tuple,
		Node::None => Pattern::None,
		Node::ImplicitMember { name } => Pattern::ImplicitMember(*name),
		Node::Access { operands } if let &[first, _, ..] = operands.as_slice() => {
			Pattern::Member(first)
		}
		Node::Identifier { .. }
		| Node::GenericApplication { .. }
		| Node::Refinement { .. }
		| Node::Optional { .. }
		| Node::Error
		| Node::Members { .. } => Pattern::Type,
		Node::Access { .. } => Pattern::Invalid,
		_ => Pattern::Invalid,
	}
}
