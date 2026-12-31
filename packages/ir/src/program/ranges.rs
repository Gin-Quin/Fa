use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::Deref;
use std::sync::Mutex;

use fa_parallel::kept;
use rustc_hash::FxHashSet;

use crate::Integer;

/// The integers from `minimum` to `maximum`, bounds included. The types share these bounds, which
/// take more room than all the rest of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range(&'static Bounds);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bounds {
	pub minimum: Integer,
	pub maximum: Integer,
	/// An explicit 64- or 128-bit type keeps its representation through refinement.
	pub wide: bool,
}

static KNOWN: Mutex<BTreeSet<&'static Bounds>> = Mutex::new(BTreeSet::new());
thread_local!(static MET: RefCell<FxHashSet<&'static Bounds>> = RefCell::default());

impl Deref for Range {
	type Target = Bounds;

	fn deref(&self) -> &Bounds {
		self.0
	}
}

const fn signed(minimum: i128, maximum: i128, wide: bool) -> Bounds {
	Bounds {
		minimum: Integer::new(minimum),
		maximum: Integer::new(maximum),
		wide,
	}
}

impl Range {
	pub const INT8: Range = Range(&signed(i8::MIN as i128, i8::MAX as i128, false));
	pub const INT16: Range = Range(&signed(i16::MIN as i128, i16::MAX as i128, false));
	pub const INT32: Range = Range(&signed(i32::MIN as i128, i32::MAX as i128, false));
	/// The integers a JavaScript number holds exactly: the `Integer` of the JavaScript targets.
	pub const INT53: Range = Range(&signed(-((1 << 53) - 1), (1 << 53) - 1, false));
	pub const NATIVE_INTEGER: Range = Range(&signed(i64::MIN as i128, i64::MAX as i128, false));
	pub const INT64: Range = Range(&signed(i64::MIN as i128, i64::MAX as i128, true));
	pub const INT128: Range = Range(&signed(i128::MIN, i128::MAX, true));
	pub const UINT8: Range = Range(&signed(0, u8::MAX as i128, false));
	pub const UINT16: Range = Range(&signed(0, u16::MAX as i128, false));
	pub const UINT32: Range = Range(&signed(0, u32::MAX as i128, false));
	pub const UINT64: Range = Range(&signed(0, u64::MAX as i128, true));
	pub const UINT128: Range = Range(&Bounds {
		minimum: Integer::ZERO,
		maximum: Integer::from_words(0, -1),
		wide: true,
	});

	/// The ranges that have a name in the text form.
	pub const NAMED: [(&'static str, Range); 12] = [
		("Int8", Range::INT8),
		("Int16", Range::INT16),
		("Int32", Range::INT32),
		("Int53", Range::INT53),
		("NativeInteger", Range::NATIVE_INTEGER),
		("Int64", Range::INT64),
		("Int128", Range::INT128),
		("UInt8", Range::UINT8),
		("UInt16", Range::UINT16),
		("UInt32", Range::UINT32),
		("UInt64", Range::UINT64),
		("UInt128", Range::UINT128),
	];

	fn of(minimum: Integer, maximum: Integer, wide: bool) -> Range {
		let bounds = Bounds {
			minimum,
			maximum,
			wide,
		};
		Range(kept(bounds, &KNOWN, &MET))
	}

	pub fn new(minimum: impl Into<Integer>, maximum: impl Into<Integer>) -> Range {
		Range::of(minimum.into(), maximum.into(), false)
	}

	pub fn wide(minimum: Integer, maximum: Integer) -> Range {
		Range::of(minimum, maximum, true)
	}

	/// Bit operations use the full machine word of the destination. The JavaScript
	/// bound on Integer applies after the signed 64-bit operation.
	pub fn bit_width(self) -> Option<u32> {
		match self {
			Self::INT8 | Self::UINT8 => Some(8),
			Self::INT16 | Self::UINT16 => Some(16),
			Self::INT32 | Self::UINT32 => Some(32),
			Self::INT53 | Self::NATIVE_INTEGER | Self::INT64 | Self::UINT64 => Some(64),
			Self::INT128 | Self::UINT128 => Some(128),
			_ => None,
		}
	}

	pub fn contains(self, value: Integer) -> bool {
		self.minimum <= value && value <= self.maximum
	}

	/// Whether every integer of `other` is in this range.
	pub fn includes(self, other: Range) -> bool {
		self.minimum <= other.minimum && other.maximum <= self.maximum
	}
}
