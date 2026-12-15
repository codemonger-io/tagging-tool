//! Term tagger library.

pub mod cost;
pub mod dictionary;
pub mod matcher;
#[cfg(feature = "protobuf")]
pub mod protos;
pub mod tagger;

#[cfg(test)]
pub(crate) mod proptest;
