//! Typed event log for checking order and short writes in the unit stream.
use crate::units::save_prim::{Primitive, SaveIo};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Field {
    I32(i32),
    U32(u32),
    U16(u16),
    Bool(bool),
    F32(f32),
    Part(&'static str),
}
#[derive(Default)]
pub(crate) struct Tape {
    pub(crate) log: Vec<Field>,
    pub(crate) fail_at: Option<usize>,
}
impl Tape {
    pub(crate) fn write(&mut self, field: Field) -> i32 {
        self.log.push(field);
        i32::from(self.fail_at == Some(self.log.len()))
    }
}
impl SaveIo for Tape {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        self.write(match field {
            Primitive::WriteI32(v) => Field::I32(v),
            Primitive::WriteU32(v) => Field::U32(v),
            Primitive::WriteU16(v) => Field::U16(v),
            Primitive::WriteBool(v) => Field::Bool(v),
            Primitive::WriteF32(v) => Field::F32(v),
            unexpected => panic!("unexpected read {unexpected:?}"),
        })
    }
}
