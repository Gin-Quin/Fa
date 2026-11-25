impl First {
	#[expect(deprecated, reason = "raw: 3")]
	fn same(&self) {}
}

impl Second {
	#[expect(deprecated, reason = "raw: 3")]
	fn same(&self) {}
}
