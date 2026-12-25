use std::fmt::{self, Display, Formatter};

/// A construct of the IR that the engine does not generate yet. Level 4 ends without any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl Display for Unsupported {
	fn fmt(&self, output: &mut Formatter<'_>) -> fmt::Result {
		write!(output, "native code does not support {} yet", self.0)
	}
}

pub type Result<T> = std::result::Result<T, Unsupported>;

pub fn unsupported<T>(construct: impl Display) -> Result<T> {
	Err(Unsupported(construct.to_string()))
}
