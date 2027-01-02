//! Runs what a check asks for on the interpreter: see `design/compile-time.md`.

use fa_checker::{
	Answer, Answers, Data, Diagnostic, MAXIMUM_NESTING, MAXIMUM_VALUES, SourceMap, too_large,
};
use fa_interpreter::{Evaluated, Evaluation, Failure, evaluate_test};
use fa_ir::Type;
use fa_parallel::in_parallel;

use crate::{InternalError, validate};

/// Adds the answers of these questions to the others, or gives the errors of the code that they
/// run.
pub(crate) fn answer(
	checked: &fa_checker::Program,
	questions: &[u64],
	file: &str,
	source_map: &SourceMap,
	answers: &mut Answers,
) -> Result<Vec<Diagnostic>, InternalError> {
	let program = match fa_lowering::lower(checked, file, source_map) {
		Ok(program) => program,
		Err(errors) => return Ok(errors),
	};
	validate(&program, None, file, true)?;
	let found = in_parallel(0..questions.len(), |index| run(&program, index));
	answers.extend(questions.iter().copied().zip(found));
	Ok(Vec::new())
}

fn run(program: &fa_ir::Program, index: usize) -> Answer {
	let failure = |code, message| Answer::Failure(code, message);
	let read = |value: Option<Evaluated>| {
		let mut left = MAXIMUM_VALUES;
		value.map_or(Ok(Data::None), |value| {
			data(value, MAXIMUM_NESTING, &mut left)
		})
	};
	match evaluate_test(program, index, read) {
		Ok(Ok(data)) => Answer::Value(data),
		Ok(Err((code, message))) => failure(code, message),
		Err(Failure::Thrown(error)) => failure("META005", error.to_string()),
		Err(Failure::Stopped(message)) => failure("META013", message.to_string()),
		Err(Failure::Limit(message)) => failure("META003", message.to_string()),
	}
}

/// Reads a value whose parts nest at most `depth` times, and that holds at most `left` others.
fn data(value: Evaluated, depth: usize, left: &mut usize) -> Result<Data, (&'static str, String)> {
	if depth == 0 || *left == 0 {
		return Err(("META003", too_large(depth == 0)));
	}
	*left -= 1;
	let mut part = |value| data(value, depth - 1, left);
	let not_data = || ("META015", "The compiler can only keep data".to_owned());
	Ok(match value.evaluation().ok_or_else(not_data)? {
		Evaluation::None => Data::None,
		Evaluation::Boolean(value) => Data::Boolean(value),
		Evaluation::Integer(number) => Data::Integer(number),
		Evaluation::BigInteger(number) => Data::BigInteger(number.clone()),
		// The sign of a NaN depends on the processor.
		Evaluation::Float(number) if number.is_nan() => Data::Float(f64::NAN.to_bits()),
		Evaluation::Float(number) => Data::Float(number.to_bits()),
		Evaluation::Text(text) => {
			let text = String::from_utf16(text);
			let message = "The compiler can't keep a text that holds half of a character";
			Data::String(text.map_err(|_| ("META015", message.to_owned()))?)
		}
		Evaluation::Flags(bits) => Data::Flags(bits),
		Evaluation::Items(Type::Bytes, items) => {
			let bytes = items.into_iter().map(|item| {
				let byte = item.integer().and_then(|number| u8::try_from(number).ok());
				byte.ok_or_else(not_data)
			});
			Data::Bytes(bytes.collect::<Result<_, _>>()?)
		}
		Evaluation::Items(ty, items) => {
			let items = items.into_iter().map(part).collect::<Result<_, _>>()?;
			match ty {
				Type::Set(_) => Data::Set(items),
				Type::Map(_) => Data::Map(items),
				_ => Data::Items(items),
			}
		}
		Evaluation::Fields(fields) => {
			let fields = fields.into_iter();
			let fields = fields.map(|(name, value, _)| Ok((name.to_owned(), part(value)?)));
			Data::Fields(fields.collect::<Result<_, _>>()?)
		}
		Evaluation::Member(tag, value) => {
			let value = value.map(part).transpose()?;
			Data::Member(tag.to_owned(), value.map(Box::new))
		}
	})
}
