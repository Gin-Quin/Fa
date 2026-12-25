use std::fmt::{self, Display, Formatter};

/// A construct of the IR without a native form: the rounded integers of JavaScript, or types that no
/// earlier stage should have let through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl Display for Unsupported {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "the native generator refused {}", self.0)
	}
}

pub type Result<T> = std::result::Result<T, Unsupported>;

pub fn unsupported<T>(construct: impl Display) -> Result<T> {
	Err(Unsupported(construct.to_string()))
}
