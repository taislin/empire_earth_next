//! The base image operations return their actual linked image kind so that
//! callers can continue a complex record without rereading its discriminator.
#![cfg(not(test))]

pub use super::dop_file::game::{initialize_copy, ImageSave};
pub use super::dop_more::game::repair_pointers;
