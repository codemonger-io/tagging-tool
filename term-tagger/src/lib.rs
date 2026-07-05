//! Term tagger library.

pub mod cost;
pub mod dictionary;
pub mod matcher;
pub mod tagger;

#[cfg(test)]
pub(crate) mod proptest;
