//! The view of the syntax tree: the only module that matches on `fa_parser::Node`. It turns a
//! node into the shape the checker reads, and names the construct of every node that level 0
//! does not accept.

use fa_parser::nodes::{ComparisonOperator, CompoundOperator, IntegerLiteral, StringPart};
use fa_parser::{Name, Node, SourceSpan, TypedSyntaxTree};

use crate::checked::ArithmeticOperator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOperator {
	And,
	Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationKind {
	Let,
	Mutable,
}

/// A construct of a later level, as the diagnostic names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Later {
	pub construct: &'static str,
	pub level: u8,
}

/// The shape of a node.
pub enum View<'tree> {
	Integer(IntegerLiteral),
	Boolean(bool),
	String(&'tree str),
	Template(&'tree [StringPart]),
	Name(Name),
	/// `(expression)`.
	Group(usize),
	Negate(usize),
	Not(usize),
	/// `a + b + c`, with at least two operands, folded from the left.
	Arithmetic {
		operator: ArithmeticOperator,
		operands: &'tree [usize],
	},
	/// `a == b` or `a != b`.
	Equality {
		is_equal: bool,
		left: usize,
		right: usize,
	},
	/// `a < b <= c`.
	Comparison {
		operands: &'tree [usize],
		operators: &'tree [ComparisonOperator],
	},
	/// `a and b and c`, folded from the left.
	Logic {
		operator: LogicOperator,
		operands: &'tree [usize],
	},
	Call {
		callee: usize,
		arguments: &'tree [usize],
	},
	/// `a.b.c`: the first operand is an expression, the others are names.
	Access(&'tree [usize]),
	If {
		condition: usize,
		then_body: usize,
		/// A block, or an `if` for `else if`.
		else_body: Option<usize>,
	},
	Block(&'tree [usize]),
	Declaration {
		kind: DeclarationKind,
		name: Name,
		type_expression: Option<usize>,
		value: Option<usize>,
	},
	/// `target = value`, or `target += value` with its operator.
	Assignment {
		target: usize,
		operator: Option<CompoundOperator>,
		value: usize,
	},
	While {
		condition: usize,
		body: usize,
	},
	Loop(usize),
	Break(Option<usize>),
	Continue,
	Return(Option<usize>),
	Function(FunctionView<'tree>),
	/// `()`.
	EmptyGroup,
	/// Code the parser could not read: it already reported it.
	Invalid,
	/// `...`, which leaves out code in an example.
	Placeholder,
	Later(Later),
}

/// A function declaration: `function name = (parameters): Result => body`.
pub struct FunctionView<'tree> {
	pub name: Name,
	/// The parameters, when the declaration has the shape of level 0.
	pub signature: Result<SignatureView<'tree>, (Later, SourceSpan)>,
}

pub struct SignatureView<'tree> {
	pub parameters: &'tree [usize],
	pub result_type: Option<usize>,
	pub body: usize,
}

/// A parameter: `name: Type`.
pub enum ParameterView {
	Typed {
		name: Name,
		type_expression: usize,
	},
	Untyped(Name),
	/// A parameter of a later level, with its name when it has one.
	Later(Later, Option<Name>),
	Invalid,
}

const fn later(construct: &'static str, level: u8) -> Later {
	Later { construct, level }
}

/// The node at `index`, or `Invalid` for an index outside the tree.
pub fn node(tree: &TypedSyntaxTree, index: usize) -> &Node {
	tree.nodes.get(index).unwrap_or(&Node::Invalid)
}

pub fn span(tree: &TypedSyntaxTree, index: usize) -> SourceSpan {
	tree.spans
		.get(index)
		.copied()
		.unwrap_or(SourceSpan::new(0, 0))
}

pub fn view(tree: &TypedSyntaxTree, index: usize) -> View<'_> {
	match node(tree, index) {
		Node::Integer(literal) => View::Integer(*literal),
		Node::Boolean(value) => View::Boolean(*value),
		Node::StringLiteral(text) => View::String(text),
		Node::StringTemplate { parts } => View::Template(parts),
		Node::Identifier { name } => View::Name(*name),
		Node::Group { expression } => View::Group(*expression),
		Node::EmptyGroup => View::EmptyGroup,
		Node::Negate { right } => View::Negate(*right),
		Node::Not { right } => View::Not(*right),
		Node::Add { operands } => arithmetic(ArithmeticOperator::Add, operands),
		Node::Subtract { operands } => arithmetic(ArithmeticOperator::Subtract, operands),
		Node::Multiply { operands } => arithmetic(ArithmeticOperator::Multiply, operands),
		Node::Equal { operands } => equality(true, operands),
		Node::NotEqual { operands } => equality(false, operands),
		Node::Comparison {
			operands,
			operators,
		} if operands.len() == operators.len() + 1 => View::Comparison {
			operands,
			operators,
		},
		Node::And { operands } => logic(LogicOperator::And, operands),
		Node::Or { operands } => logic(LogicOperator::Or, operands),
		Node::FunctionCall {
			function,
			parameters,
		} => View::Call {
			callee: *function,
			arguments: parameters,
		},
		Node::Access { operands } if !operands.is_empty() => View::Access(operands),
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
		Node::Block { statements } => View::Block(statements),
		Node::Let {
			name,
			type_expression,
			expression,
		} => declaration(DeclarationKind::Let, *name, *type_expression, *expression),
		Node::Mutable {
			name,
			type_expression,
			expression,
		} => declaration(
			DeclarationKind::Mutable,
			*name,
			*type_expression,
			*expression,
		),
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
		Node::While { expression, body } => View::While {
			condition: *expression,
			body: *body,
		},
		Node::Loop { body } => View::Loop(*body),
		Node::Break { expression } => View::Break(*expression),
		Node::Continue => View::Continue,
		Node::Return { expression } => View::Return(*expression),
		Node::Function {
			name,
			is_async,
			parameters,
			type_expression,
			expression,
			..
		} => View::Function(FunctionView {
			name: *name,
			signature: signature(tree, *is_async, parameters, *type_expression, *expression),
		}),
		Node::Invalid => View::Invalid,
		Node::Placeholder => View::Placeholder,
		other => View::Later(later_construct(other)),
	}
}

fn arithmetic(operator: ArithmeticOperator, operands: &[usize]) -> View<'_> {
	if operands.len() < 2 {
		return View::Invalid;
	}
	View::Arithmetic { operator, operands }
}

fn equality(is_equal: bool, operands: &[usize]) -> View<'_> {
	match operands {
		[left, right] => View::Equality {
			is_equal,
			left: *left,
			right: *right,
		},
		_ => View::Invalid,
	}
}

fn logic(operator: LogicOperator, operands: &[usize]) -> View<'_> {
	if operands.len() < 2 {
		return View::Invalid;
	}
	View::Logic { operator, operands }
}

fn declaration(
	kind: DeclarationKind,
	name: Name,
	type_expression: Option<usize>,
	value: Option<usize>,
) -> View<'static> {
	View::Declaration {
		kind,
		name,
		type_expression,
		value,
	}
}

fn signature<'tree>(
	tree: &'tree TypedSyntaxTree,
	is_async: bool,
	generic_parameters: &[usize],
	function_type: Option<usize>,
	expression: usize,
) -> Result<SignatureView<'tree>, (Later, SourceSpan)> {
	let refuse = |construct, level| Err((later(construct, level), span(tree, expression)));
	if is_async {
		return refuse("an `async` function", 5);
	}
	if !generic_parameters.is_empty() {
		return refuse("a generic function", 2);
	}
	if function_type.is_some() {
		return refuse("a function declared with a function type", 2);
	}
	let Node::ArrowFunction { signature, body } = node(tree, expression) else {
		return refuse("a function declared with another function", 2);
	};
	if signature.is_async {
		return refuse("an `async` function", 5);
	}
	if !signature.generics.is_empty() {
		return refuse("a generic function", 2);
	}
	if signature.errors.is_some() {
		return refuse("`throws`", 1);
	}
	if !signature.requirements.is_empty() {
		return refuse("`requires`", 3);
	}
	if !signature.mutations.is_empty() || !signature.invalidations.is_empty() {
		return refuse("an effect (`mutates`, `invalidates`)", 3);
	}
	Ok(SignatureView {
		parameters: &signature.parameters,
		result_type: signature.return_type_expression,
		body: *body,
	})
}

pub fn parameter(tree: &TypedSyntaxTree, index: usize) -> ParameterView {
	match node(tree, index) {
		Node::Assignment {
			name,
			type_expression,
			expression,
		} => match (node(tree, *name), type_expression, expression) {
			(Node::Identifier { name }, _, Some(_)) => {
				ParameterView::Later(later("a default value of a parameter", 2), Some(*name))
			}
			(Node::Identifier { name }, Some(type_expression), None) => ParameterView::Typed {
				name: *name,
				type_expression: *type_expression,
			},
			(Node::Spread { right }, _, _) => variadic(tree, *right),
			_ => ParameterView::Later(later("a destructured parameter", 2), None),
		},
		Node::Identifier { name } => ParameterView::Untyped(*name),
		Node::Invalid => ParameterView::Invalid,
		Node::Spread { right } => variadic(tree, *right),
		_ => ParameterView::Later(later("a destructured parameter", 2), None),
	}
}

/// `...name: Type`, which the parser reads as a spread of the name.
fn variadic(tree: &TypedSyntaxTree, name: usize) -> ParameterView {
	let name = match node(tree, name) {
		Node::Identifier { name } => Some(*name),
		_ => None,
	};
	ParameterView::Later(later("a variadic parameter", 2), name)
}

/// The construct of a node that level 0 does not accept.
fn later_construct(node: &Node) -> Later {
	match node {
		Node::Number(_) => later("a float", 1),
		Node::BigInteger(_) => later("a big integer", 1),
		Node::Percentage { .. } => later("a percentage", 1),
		Node::Divide { .. } => later("`/`", 1),
		Node::IntegerDivide { .. } => later("`//`", 1),
		Node::Remainder { .. } => later("`%%`", 1),
		Node::Power { .. } => later("`**`", 1),
		Node::List { .. } => later("an array", 1),
		Node::Tuple { .. } | Node::TuplePattern { .. } => later("a tuple", 1),
		Node::Members { .. } | Node::MemberIndex { .. } => later("an object", 1),
		Node::Index { .. } => later("an index `[…]`", 1),
		Node::OptionalAccess { .. } | Node::Optional { .. } | Node::None => later("an optional", 1),
		Node::Fallback { .. } => later("`??`", 1),
		Node::ImplicitMember { .. } => later("an enumeration member", 1),
		Node::When { .. } => later("`when`", 1),
		Node::For {
			is_compile_time: false,
			..
		} => later("a `for` loop", 1),
		Node::WhileLet { .. } => later("`while let`", 1),
		Node::Do { .. } => later("a `do` block", 1),
		Node::Try { .. } => later("`try`", 1),
		Node::Throw { .. } => later("`throw`", 1),
		Node::Catch { .. } => later("`catch`", 1),
		Node::Error => later("`error`", 1),
		Node::Throws { .. } => later("`throws`", 1),
		Node::Assert { .. } => later("`assert`", 1),
		Node::Test {
			is_compile_time: false,
			..
		} => later("a test", 1),
		Node::Type { .. } => later("a type declaration", 1),
		Node::Union { .. } => later("a union", 1),
		Node::Is { .. } => later("`is`", 1),
		Node::IsIn { .. } => later("`is in`", 1),
		Node::Range { .. } => later("a range", 1),
		Node::Assignment { .. } => later("a member declaration", 1),
		Node::GenericApplication { .. } => later("a generic application `<…>`", 2),
		Node::ArrowFunction { .. } => later("a lambda", 2),
		Node::Compose { .. } => later("`then`", 2),
		Node::PartialApplication { .. } => later("`with`", 2),
		Node::Spread { .. } => later("a spread `...`", 2),
		Node::Destructuring { .. }
		| Node::ObjectPattern { .. }
		| Node::ArrayPattern { .. }
		| Node::DestructuredParameter { .. } => later("destructuring", 2),
		Node::Namespace { .. } => later("a namespace", 2),
		Node::ExportValue { .. }
		| Node::ExportFunction { .. }
		| Node::ExportType { .. }
		| Node::ExportNamespace { .. } => later("`export`", 2),
		Node::Parameters { .. } => later("a function type", 2),
		Node::Use { .. } => later("`use`", 3),
		Node::Reuse { .. } => later("`reuse`", 3),
		Node::Copy { .. } => later("`copy`", 3),
		Node::In { .. } | Node::InRelation { .. } | Node::Relation { .. } | Node::Link { .. } => {
			later("a reference type", 3)
		}
		Node::Readonly { .. } => later("`readonly`", 1),
		Node::Requires { .. } | Node::Provide { .. } => later("a requirement", 3),
		Node::Effect { .. } => later("an effect (`mutates`, `invalidates`)", 3),
		Node::Await { .. } => later("`await`", 5),
		Node::Start { .. } => later("`start`", 5),
		Node::State { .. } => later("`state`", 6),
		Node::Derived { .. } => later("`derived`", 6),
		Node::Watch { .. } => later("`watch`", 6),
		Node::Static { .. } => later("`static`", 7),
		Node::If { .. } | Node::For { .. } | Node::Test { .. } => {
			later("compile-time code (`@`)", 7)
		}
		_ => later("this construct", 1),
	}
}
