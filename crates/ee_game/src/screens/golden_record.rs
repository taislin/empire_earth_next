//! Little-endian C++ fixture fields. Each field starts at its repr(C) offset,
//! skipping padding without interpreting it as Rust data.
pub(super) trait Field: Sized {
    fn decode(bytes: &[u8]) -> Self;
}

macro_rules! scalar {
    ($($ty:ty),*) => { $(
        impl Field for $ty {
            fn decode(bytes: &[u8]) -> Self {
                Self::from_le_bytes(bytes.try_into().expect("truncated fixture field"))
            }
        }
    )* };
}
scalar!(u8, i32, u32, f32, usize);

impl Field for bool {
    fn decode(bytes: &[u8]) -> Self {
        match bytes {
            [0] => false,
            [1] => true,
            _ => panic!("invalid fixture boolean: {bytes:?}"),
        }
    }
}

impl<T: Field, const N: usize> Field for [T; N] {
    fn decode(bytes: &[u8]) -> Self {
        core::array::from_fn(|i| field(bytes, i * core::mem::size_of::<T>()))
    }
}

pub(super) fn field<T: Field>(bytes: &[u8], at: usize) -> T {
    T::decode(&bytes[at..at + core::mem::size_of::<T>()])
}

macro_rules! record {
    ($ty:ident, $bytes:expr, $($field:ident),+ $(,)?) => {{
        let bytes: &[u8] = $bytes;
        assert_eq!(bytes.len(), core::mem::size_of::<$ty>(), concat!("size of ", stringify!($ty)));
        $ty {
            $($field: $crate::screens::golden_record::field(bytes, core::mem::offset_of!($ty, $field))),+
        }
    }};
}
pub(super) use record;

#[test]
#[should_panic(expected = "invalid fixture boolean")]
fn malformed_boolean_is_rejected() {
    let _: bool = field(&[2], 0);
}

#[test]
fn reads_unaligned_scalars_and_float_bits() {
    assert_eq!(field::<i32>(&[9, 255, 255, 255, 255], 1), -1);
    let f: [f32; 2] = field(&[0, 0, 128, 63, 1, 0, 192, 127], 0);
    assert_eq!(f[0].to_bits(), 1.0f32.to_bits());
    assert_eq!(f[1].to_bits(), 0x7fc00001);
}
