//! Edges of the structured IR, including failed calls. Statement numbers
//! are the postorder used by the builder and its diagnostic locations.

use fa_ir::{Block, Callee, Function, Label, Program, Statement, Type};

use super::waits;

pub(super) type Point = usize;
pub(super) type Next = Option<Point>;

#[derive(Clone, Copy, Default)]
pub(super) struct Edges {
	/// An assignment takes effect only on this edge.
	pub success: Next,
	pub other: Next,
	/// The function can end after the statement.
	pub ends: bool,
	/// The statement can end the function by an error, or make it wait.
	pub interrupts: bool,
}

struct Loop {
	label: Label,
	header: Point,
	after: Next,
}

pub(super) struct Flow<'ir> {
	pub steps: Vec<&'ir Statement>,
	/// The statement that runs first.
	pub first: Next,
	pub edges: Vec<Edges>,
	/// The lexical depth of the IR block that declares each local.
	pub depth: Vec<usize>,
}

impl<'ir> Flow<'ir> {
	pub fn new(program: &Program, function: &'ir Function) -> Self {
		let mut flow = Flow {
			steps: Vec::new(),
			first: None,
			edges: Vec::new(),
			depth: vec![0; function.locals.len()],
		};
		flow.collect(&function.body, 0);
		flow.edges.resize(flow.steps.len(), Edges::default());
		let mut graph = Graph {
			program,
			function,
			next: flow.steps.len(),
			edges: &mut flow.edges,
			loops: Vec::new(),
		};
		let first = graph.block(&function.body, None, None);
		assert_eq!(graph.next, 0);
		flow.first = first;
		flow
	}

	fn collect(&mut self, block: &'ir Block, depth: usize) {
		for s in &block.statements {
			match s {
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
					self.collect(first, depth + 1);
					self.collect(second, depth + 1);
				}
				Statement::Loop { body, .. } => self.collect(body, depth + 1),
				Statement::Declare { local, .. }
				| Statement::Borrow { local, .. }
				| Statement::Resolve {
					local,
					rebind: false,
					..
				} => self.depth[local.index()] = depth,
				_ => {}
			}
			self.steps.push(s);
		}
	}
}

struct Graph<'a> {
	program: &'a Program,
	function: &'a Function,
	next: Point,
	edges: &'a mut [Edges],
	loops: Vec<Loop>,
}

impl Graph<'_> {
	fn target(&self, label: Label) -> &Loop {
		self.loops
			.iter()
			.rev()
			.find(|target| target.label == label)
			.expect("enclosing loop")
	}

	fn block(&mut self, block: &Block, mut after: Next, on_failure: Next) -> Next {
		for statement in block.statements.iter().rev() {
			self.next -= 1;
			let here = self.next;
			let mut edges = Edges {
				success: after,
				..Edges::default()
			};
			let mut stops = false;
			match statement {
				Statement::If {
					then_block,
					else_block,
					..
				} => {
					edges.other = self.block(else_block, after, on_failure);
					edges.success = self.block(then_block, after, on_failure);
					edges.ends = edges.other.is_none();
				}
				Statement::Catch { body, handler, .. } => {
					let handler = self.block(handler, after, on_failure);
					edges.success = self.block(body, after, handler);
				}
				Statement::Loop { body, label, .. } => {
					self.loops.push(Loop {
						label: *label,
						header: here,
						after,
					});
					edges.success = self.block(body, Some(here), on_failure);
					self.loops.pop();
				}
				// A jump in a while condition can refer to an enclosing loop.
				Statement::Continue(label) => edges.success = Some(self.target(*label).header),
				Statement::Break(label) => edges.success = self.target(*label).after,
				Statement::Throw(_) => edges.success = on_failure,
				Statement::Return(_) => edges.success = None,
				Statement::Stop { .. } | Statement::AssertionFailed(_) => {
					edges.success = None;
					stops = true;
				}
				_ if let Some(call) = statement.call() => {
					let (fails, returns) = match call.callee {
						Callee::Function(id) => {
							let function = self.program.function(id);
							(function.errors.is_some(), function.result != Type::Never)
						}
						Callee::Indirect(id) => {
							let sig = self.function.signature(id);
							(sig.errors.is_some(), sig.result != Type::Never)
						}
						Callee::Builtin(_) => (false, true),
					};
					if fails {
						edges.other = on_failure;
					}
					if !returns {
						edges.success = None;
						stops = true;
					}
					edges.interrupts =
						fails && on_failure.is_none() || waits(self.program, self.function, call);
				}
				_ => {}
			}
			edges.ends |= edges.success.is_none() && !stops;
			self.edges[here] = edges;
			after = Some(here);
		}
		after
	}
}
