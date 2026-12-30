//! The errors about the places that tasks and observers use, where the source writes them.

use std::collections::HashSet;

use fa_checker::{Diagnostic, SourceMap, codes};
use fa_ir::{Callee, PathStep, Place};

use super::super::notes::Site;
use super::super::places;
use super::code::{Code, Root, Spot, Step};
use super::{Access, Problem, Refusal};

pub(super) fn errors(
	codes: &[Code<'_>],
	refusals: &[Vec<Refusal>],
	sites: &[Option<Vec<Site>>],
	map: &SourceMap,
) -> Result<(), Vec<Diagnostic>> {
	let mut errors = Vec::new();
	let mut seen = HashSet::new();
	for ((code, refusals), sites) in codes.iter().zip(refusals).zip(sites) {
		let Some(sites) = sites else {
			if refusals.is_empty() {
				continue;
			}
			return Err(Vec::new());
		};
		for refusal in refusals {
			let error = error(codes, code, refusal, sites, map);
			if seen.insert((error.span.start, error.code)) {
				errors.push(error);
			}
		}
	}
	errors.sort_by_key(|error| error.span.start);
	if errors.is_empty() {
		Ok(())
	} else {
		Err(errors)
	}
}

fn error(
	codes: &[Code<'_>],
	code: &Code<'_>,
	refusal: &Refusal,
	sites: &[Site],
	map: &SourceMap,
) -> Diagnostic {
	let site = &sites[refusal.point];
	let input = refusal.input.and_then(|input| site.input(input));
	let used = input.map_or_else(|| site.span(), |input| input.span);
	let began = sites[refusal.began].span();
	// The program doesn't write the names of the library.
	let file = &code.function.file;
	let is_written = map.file_position(file, used.start).0 == file;
	let spot = refusal.spot.as_ref().filter(|_| is_written);
	let name = spot.map(|spot| name(codes, code, spot));
	let name = name.filter(|name| name != places::UNNAMED);
	let place = name.map(|name| format!("`{name}`"));
	let temporary = refusal.spot.as_ref().map(|spot| temporary(code, spot));
	let temporary = temporary.unwrap_or(Temporary::Value);
	let began_at = &code.flow.steps[refusal.began];
	// The task of a component uses its places as an observer does.
	let is_followed = refusal.access.is_observer() && began_at.start().is_none();
	let observation = began_at.observation();
	let is_derived = observation.is_some_and(|observation| observation.is_derived);
	let observer = match is_derived {
		true => "`derived` value",
		false => "`watch` block",
	};
	let line = map.file_position("", began.start).1 + 1;
	// What the call shows can come from another function than the one that runs.
	let of_a_type = match code.flow.steps[refusal.point].callee() {
		Some(Callee::Indirect(local)) if code.closure(&local.into()).is_none() => {
			". A function that is called through a value counts as any function with the same parameters"
		}
		_ => "",
	};
	let (number, message) = match refusal.problem {
		Problem::Used if is_followed => {
			let place = place.unwrap_or("This value".to_owned());
			let message = format!(
				"{place} moves, but the {observer} of line {line} still reads it. Give a copy of {place}"
			);
			(codes::MOVED_VALUE, message)
		}
		Problem::Renamed => {
			let place = place.unwrap_or("This name".to_owned());
			let message = format!(
				"{place} names another slice here, but the `watch` block of line {line} still reads the first one. Give another name (`use`) to the new slice"
			);
			(codes::OBSERVER_ESCAPE, message)
		}
		Problem::Copied => {
			let place = place.unwrap_or("This value".to_owned());
			let message = format!(
				"The function changes {place} in a copy while it waits, and the {observer} of line {line} reads it meanwhile: the parameter has another type or is variadic. Give {place} to a parameter of its own, of the same type"
			);
			(codes::ARGUMENT_ALIAS, message)
		}
		Problem::Unseen => {
			let place = place.unwrap_or("this value of a module".to_owned());
			let message = format!(
				"The function changes {place} in a copy while it waits, and other tasks could read it meanwhile: the parameter has another type or is variadic. Give {place} to a parameter of its own, of the same type"
			);
			(codes::ARGUMENT_ALIAS, message)
		}
		Problem::Outlived if is_followed => {
			let message = match place {
				// The element that a component receives has no name.
				Some(place) if place == "`%instance`" => {
					"A `watch` block reads this property, and is kept where it can last longer than the component".to_owned()
				}
				Some(place) if is_parameter(code, refusal) => format!(
					"This {observer} reads {place}, which belongs to the caller, and is kept where the caller can't see it"
				),
				Some(place) => format!(
					"This {observer} reads {place}, which can end before it. Declare {place} before the place that keeps the subscription"
				),
				None => match temporary {
					Temporary::Function => format!(
						"This {observer} comes from a function that is only lent to a call. Create it where you keep it"
					),
					Temporary::Slice => format!(
						"This {observer} reads a slice that ends with the statement. Name the slice first with `use`"
					),
					Temporary::Value => format!(
						"This {observer} reads a value that ends with the statement. Declare the value first with `let`"
					),
				},
			};
			(codes::OBSERVER_ESCAPE, message)
		}
		Problem::Removed => {
			let is_derived = refusal
				.spot
				.as_ref()
				.is_some_and(|spot| code.is_derived(spot.root));
			let place = place.unwrap_or("this value".to_owned());
			let message = match is_derived {
				true => format!(
					"This `watch` block would keep the present value of {place}, which is computed again after a change. Read {place} inside the block, or give a function that reads it"
				),
				false => format!(
					"This `watch` block reads a part of {place}, which a change of {place} can take away. Give the whole value, and select the part inside the block"
				),
			};
			(codes::OBSERVER_ESCAPE, message)
		}
		Problem::Rewritten => {
			let place = place.unwrap_or("this value".to_owned());
			let message = format!(
				"The `watch` block or the event handler of line {line} could change {place} while a task uses it. Give a copy (`copy value`) to the task"
			);
			(codes::ARGUMENT_ALIAS, message)
		}
		Problem::Used => {
			let place = place.unwrap_or("This value".to_owned());
			let (verb, limit) = match refusal.access {
				Access::Change => ("changed", "you use it"),
				_ => ("read", "you change it"),
			};
			let message = format!(
				"{place} may be {verb} by the task of line {line}. Await or cancel the task before {limit}"
			);
			(codes::ARGUMENT_ALIAS, message)
		}
		Problem::Outlived => {
			let message = match place {
				Some(place) if is_parameter(code, refusal) => format!(
					"The task uses {place}, which belongs to the caller, and is kept where the caller can't see it. Give it a value that it owns"
				),
				Some(place) => format!(
					"The task uses {place}, which can end before it. Declare {place} before the place that keeps the task"
				),
				None => match temporary {
					Temporary::Function => "The task calls a function that ends with this statement. Start a function declared outside, or await the call",
					_ => "The task uses a value that ends with this statement. Declare the value first with `let`",
				}
				.to_owned(),
			};
			(codes::TASK_ESCAPE, message)
		}
		Problem::Hidden => match is_followed {
			true => (
				codes::OBSERVER_ESCAPE,
				"This function leaves a `watch` block that reads one of its parameters, where the code that calls it can't see it. Read a value around the function instead".to_owned(),
			),
			false => (
				codes::TASK_ESCAPE,
				"This function leaves a task that uses one of its parameters, where the code that calls it can't see it. Give the task a value that it owns".to_owned(),
			),
		},
		Problem::Converted => {
			let place = place.unwrap_or("this value".to_owned());
			let (user, number) = match is_followed {
				true => ("The `watch` block", codes::OBSERVER_ESCAPE),
				false => ("The task", codes::TASK_ESCAPE),
			};
			let message = format!(
				"{user} uses {place} after the call, which only lends a copy: the parameter has another type or is variadic. Give a value of the same type to a parameter of its own"
			);
			(number, message)
		}
		Problem::Shared => {
			let place = place.unwrap_or("a value of a module".to_owned());
			let message = format!(
				"The task of this call uses {place}, which other tasks could change meanwhile. Give a copy, or let the task read the value itself"
			);
			(codes::ARGUMENT_ALIAS, message)
		}
		Problem::RoundChange => {
			let place = place.unwrap_or("this value".to_owned());
			let message = format!(
				"The rounds of this `for parallel` run at the same time and share {place}: a round only changes its own item, like `items[index]`, or a shared value, like an `AtomicInteger`"
			);
			(codes::PARALLEL_CHANGE, message)
		}
		Problem::RoundCallee => {
			let place = place.unwrap_or("a value of a module".to_owned());
			let message = format!(
				"The rounds of this `for parallel` run at the same time, and what they call here can change {place}. A function that is called through a value counts as any function with the same parameters. Call a function that changes nothing"
			);
			(codes::PARALLEL_CHANGE, message)
		}
		Problem::RoundRead => {
			let place = place.unwrap_or("this value".to_owned());
			let message = format!(
				"Another round of this `for parallel` can change {place} at the same time. Read a copy made before the loop, or write the results in another array{of_a_type}"
			);
			(codes::PARALLEL_CHANGE, message)
		}
		Problem::RoundName => (
			codes::PARALLEL_CHANGE,
			"The rounds of this `for parallel` share this name, which `reuse` would change for all of them. Declare it inside the loop with `use`".to_owned(),
		),
		Problem::RoundSignal => (
			codes::PARALLEL_CHANGE,
			format!("A round of a `for parallel` can't change a `state` value, which `watch` blocks and `derived` values follow. Change it after the loop{of_a_type}"),
		),
		Problem::RoundThread => (
			codes::PARALLEL_ROUND,
			"The rounds of a `for parallel` run on several threads, and this uses the tasks, the `watch` blocks or the `derived` values of a single one. Do it before or after the loop".to_owned(),
		),
		Problem::RoundFunction => {
			let place = place.unwrap_or("a value outside".to_owned());
			let message = format!(
				"This function changes {place}, and a `for parallel` calls it from several rounds at the same time. Return a value instead, or change a shared value, like an `AtomicInteger`"
			);
			(codes::PARALLEL_CHANGE, message)
		}
		Problem::Failing => {
			let message = "This function can fail, and a task or a round of a `for parallel` calls it, where nothing receives the error. Handle the error inside this function, or declare it in the type of the parameter with `throws`";
			(codes::UNHANDLED_ERROR, message.to_owned())
		}
		Problem::Detached => {
			let place = place.unwrap_or("a value of this function".to_owned());
			let message = format!(
				"A task that nothing keeps can't use {place}. Keep the task and await it, or give it a value that it owns"
			);
			(codes::DETACHED_LOAN, message)
		}
	};
	// The start is the code to change when the task leaves the scope of a place.
	let (span, other, label) = match refusal.problem {
		Problem::Copied | Problem::Renamed => (used, began, "It reads the value here"),
		Problem::Used if is_followed => (used, began, "It reads the value here"),
		Problem::Outlived if is_followed => (began, used, "Its subscription leaves here"),
		Problem::Removed => (began, used, "This changes the value"),
		Problem::RoundRead => (used, began, "The other round changes it here"),
		Problem::Rewritten => (used, began, "This code runs while the task waits"),
		Problem::Used
		| Problem::Converted
		| Problem::Failing
		| Problem::Shared
		| Problem::Unseen
		| Problem::RoundChange
		| Problem::RoundName
		| Problem::RoundCallee
		| Problem::RoundSignal
		| Problem::RoundThread
		| Problem::RoundFunction
		| Problem::Hidden => (used, began, "The task starts here"),
		Problem::Outlived => (began, used, "The task leaves here"),
		Problem::Detached => (used, began, "The task inside it starts here"),
	};
	let error = Diagnostic::error(message, span).with_code(number);
	if refusal.began == refusal.point || span == other {
		return error;
	}
	error.with_related(other, label)
}

/// What a place without a name holds.
enum Temporary {
	Function,
	Slice,
	Value,
}

fn temporary(code: &Code<'_>, spot: &Spot) -> Temporary {
	match spot.root {
		Root::Local(local) if code.closure(&local.into()).is_some() => Temporary::Function,
		Root::Local(local) if code.is_slice(&local.into()) => Temporary::Slice,
		_ => Temporary::Value,
	}
}

fn is_parameter(code: &Code<'_>, refusal: &Refusal) -> bool {
	matches!(refusal.spot, Some(Spot { root: Root::Local(local), .. }) if code.is_lent(local))
}

fn name(codes: &[Code<'_>], code: &Code<'_>, spot: &Spot) -> String {
	let (function, local) = match spot.root {
		Root::Local(local) => (code.function, local),
		Root::Module(module) => {
			let found = [code].into_iter().chain(codes).find_map(|code| {
				let local = code.name_of(module)?;
				let is_named = !code.function.local(local).is_temporary();
				is_named.then_some((code.function, local))
			});
			match found {
				Some(found) => found,
				None => return places::UNNAMED.to_owned(),
			}
		}
	};
	let path = spot.path.iter().map_while(|step| match step {
		Step::Field(position) if !code.is_derived(spot.root) => Some(PathStep::Position(*position)),
		_ => None,
	});
	let place = Place {
		local,
		path: path.collect(),
	};
	places::name(function, &place)
}
