/// The escape of a character inside the quoted string of a composite value, for the six
/// characters that have one.
pub fn escape(character: char) -> Option<&'static str> {
	Some(match character {
		'\\' => "\\\\",
		'"' => "\\\"",
		'\n' => "\\n",
		'\r' => "\\r",
		'\t' => "\\t",
		'\0' => "\\0",
		_ => return None,
	})
}
