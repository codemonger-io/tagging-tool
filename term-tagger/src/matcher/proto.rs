//! Implements serialization and deserialization of [`MatcherPattern`] to
//! and from protobuf messages.
//!
//! This module is available only when the `protobuf` feature is enabled.
//!
//! ## Serialization
//!
//! This module implements [`Serialize`] for [`MatcherPattern`].
//!
//! ```rust
//! use term_tagger::dictionary::{WithTag, char::{CaseInsensitive, CharDictionary}};
//! use term_tagger::matcher::MatcherPatternCompiler as _;
//! use term_tagger::protos::Serialize as _;
//!
//! // Build a matcher pattern.
//! // Note that tags must be convertible to `u64`; e.g., `&str` won't work
//! let mut dictionary = CharDictionary::<u32>::default();
//! dictionary.add_term(WithTag(CaseInsensitive("hello"), 0));
//! dictionary.add_term(WithTag(CaseInsensitive("world"), 1));
//! dictionary.add_term(WithTag(CaseInsensitive("hello, world"), 2));
//! let matcher_pattern = dictionary.compile();
//!
//! // Serialize the matcher pattern to a protobuf message.
//! let message = matcher_pattern.serialize().unwrap();
//! ```
//!
//! ## Deserialization
//!
//! Use [`deserialize_matcher_pattern`] for deserialization.
//!
//! ```rust
//! # use term_tagger::dictionary::{WithTag, char::{CaseInsensitive, CharDictionary}};
//! # use term_tagger::matcher::MatcherPatternCompiler as _;
//! # use term_tagger::protos::Serialize as _;
//! # let mut dictionary = CharDictionary::<u32>::default();
//! # dictionary.add_term(WithTag(CaseInsensitive("hello"), 0));
//! # dictionary.add_term(WithTag(CaseInsensitive("world"), 1));
//! # dictionary.add_term(WithTag(CaseInsensitive("hello, world"), 2));
//! # let matcher_pattern = dictionary.compile();
//! # let message = matcher_pattern.serialize().unwrap();
//! use term_tagger::matcher::proto::deserialize_matcher_pattern;
//! use term_tagger::protos::TryFromU64 as _;
//!
//! let matcher_pattern = deserialize_matcher_pattern(
//!     // somehow prepare a protobuf message for a matcher pattern
//!     message,
//!     // TryFromU64 is implemented for some primitive types
//!     char::try_from_u64,
//!     u32::try_from_u64,
//! )
//!     .unwrap();
//! ```

use crate::{
    dictionary::proto::deserialize_quantified_symbol,
    matcher::{NodeBody, MatcherPattern, TermSet, TermSetRef, TermTag},
    protos::{Error, IntoU64, Serialize, TryFromU64},
    protos::matcher_pattern as messages,
};

impl<S, T> Serialize for MatcherPattern<S, T>
where
    S: IntoU64 + Copy,
    T: IntoU64 + Copy,
{
    type Message = messages::MatcherPattern;

    fn serialize(&self) -> Result<Self::Message, Error> {
        let mut message = messages::MatcherPattern::new();
        // skips the root node at the beginning
        for node in self.nodes.iter().skip(1) {
            message.nodes.push(node.serialize()?);
        }
        for term_tag in &self.term_tags {
            message.term_tags.push(term_tag.serialize()?);
        }
        for term_set in &self.term_sets {
            message.term_sets.push(term_set.serialize()?);
        }
        Ok(message)
    }
}

impl<S> Serialize for NodeBody<S>
where
    S: IntoU64 + Copy,
{
    type Message = messages::NodeBody;

    fn serialize(&self) -> Result<Self::Message, Error> {
        match self {
            NodeBody::Symbol { symbol, depth, term_set_ref } => {
                let mut message = messages::NodeBody::default();
                message.symbol = Some(symbol.serialize()?).into();
                message.depth = *depth as u32;
                message.term_set_ref = term_set_ref.term_set_index as u64;
                Ok(message)
            }
            NodeBody::Root => Err(Error::MalformedInput("root node cannot be serialized".to_string()))
        }
    }
}

impl<T> Serialize for TermTag<T>
where
    T: IntoU64 + Copy,
{
    type Message = messages::TermTag;

    fn serialize(&self) -> Result<Self::Message, Error> {
        let mut message = messages::TermTag::new();
        message.tag = self.tag.into_u64();
        message.term_length = self.term_len as u32;
        Ok(message)
    }
}

impl Serialize for TermSet {
    type Message = messages::TermSet;

    fn serialize(&self) -> Result<Self::Message, Error> {
        let mut message = messages::TermSet::new();
        message.start_index = self.term_range.start as u64;
        message.stop_index = self.term_range.end as u64;
        message.min_term_len = self.min_term_len as u32;
        Ok(message)
    }
}

/// Deserializes a [`MatcherPattern`] from a protobuf message.
///
/// All the symbols and tags are represented as `uint64` (`u64`) in a protobuf
/// message. You need to provide `u64_to_symbol` and `u64_to_tag` functions to
/// convert them back to the original types.
/// You can use [`TryFromU64`] for some primitives.
pub fn deserialize_matcher_pattern<S, T>(
    message: messages::MatcherPattern,
    u64_to_symbol: impl Fn(u64) -> Result<S, Error>,
    u64_to_tag: impl Fn(u64) -> Result<T, Error>,
) -> Result<MatcherPattern<S, T>, Error>
{
    let mut nodes: Vec<NodeBody<S>> = Vec::with_capacity(message.nodes.len() + 1);
    nodes.push(NodeBody::Root); // the first node must be the root node
    for node in message.nodes.into_iter() {
        nodes.push(deserialize_node_body(node, &u64_to_symbol)?);
    }
    let mut term_tags: Vec<TermTag<T>> = Vec::with_capacity(message.term_tags.len());
    for term_tag in message.term_tags.into_iter() {
        term_tags.push(deserialize_term_tag(term_tag, &u64_to_tag)?);
    }
    let mut term_sets: Vec<TermSet> = Vec::with_capacity(message.term_sets.len());
    for term_set in message.term_sets.into_iter() {
        term_sets.push(deserialize_term_set(term_set)?);
    }
    // verifies the data integrity
    for term_set in &term_sets {
        if term_set.term_range.start >= term_tags.len() {
            return Err(Error::MalformedInput(format!("{} is out of bounds for term_tags of length {}", term_set.term_range.start, term_tags.len())));
        }
        if term_set.term_range.end > term_tags.len() {
            return Err(Error::MalformedInput(format!("{} is out of bounds for term_tags of length {}", term_set.term_range.end, term_tags.len())));
        }
    }
    for node in &nodes {
        if let NodeBody::Symbol { term_set_ref, .. } = node {
            if term_set_ref.term_set_index >= term_sets.len() {
                return Err(Error::MalformedInput(format!("{} is out of bounds for term_sets of length {}", term_set_ref.term_set_index, term_sets.len())));
            }
        }
    }
    Ok(MatcherPattern {
        nodes,
        term_tags,
        term_sets,
    })
}

// Deserializes a `NodeBody` from a protobuf message.
#[inline]
fn deserialize_node_body<S>(
    message: messages::NodeBody,
    u64_to_symbol: impl Fn(u64) -> Result<S, Error>,
) -> Result<NodeBody<S>, Error> {
    let symbol = deserialize_quantified_symbol(
        message
            .symbol
            .into_option()
            .ok_or_else(|| Error::MalformedInput("missing symbol in NodeBody".to_string()))?,
        &u64_to_symbol,
    )?;
    Ok(NodeBody::Symbol {
        symbol,
        depth: message.depth as usize,
        term_set_ref: TermSetRef {
            term_set_index: message
                .term_set_ref
                .try_into()
                .map_err(|_| Error::OutOfRangePrimitive(format!("{} for usize", message.term_set_ref)))?,
        },
    })
}

// Deserializes a `TermTag` from a protobuf message.
fn deserialize_term_tag<T>(
    message: messages::TermTag,
    u64_to_tag: impl Fn(u64) -> Result<T, Error>,
) -> Result<TermTag<T>, Error> {
    Ok(TermTag {
        tag: u64_to_tag(message.tag)?,
        term_len: message.term_length as usize,
    })
}

// Deserializes a `TermSet` from a protobuf message.
fn deserialize_term_set(message: messages::TermSet) -> Result<TermSet, Error> {
    let start_index = usize::try_from_u64(message.start_index)?;
    let stop_index = usize::try_from_u64(message.stop_index)?;
    Ok(TermSet {
        term_range: start_index..stop_index,
        min_term_len: message.min_term_len as usize,
    })
}

