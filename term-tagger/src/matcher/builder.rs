//! Builder of [`MatcherPattern`].

use std::ops::Range;

use crate::dictionary::{QuantifiedSymbol, Term};
use crate::matcher::{
    NodeBody,
    NodeRef,
    MatcherPattern,
    TermSet,
    TermSetRef,
    TermTag,
};

/// Builder of [`MatcherPattern`].
///
/// Each term is decomposed into a sequence of symbol nodes. The builder
/// compresses terms into a tree of symbol nodes ([`NodeBody`]) where each node
/// tells what symbols can follow and what terms can match at the node and its
/// descendants. Here is an example of a node tree with the terms "halo",
/// "hello", "hero", "zen", and "zero":
///
/// ```text
/// (ROOT) -+- h -+- a - l - o
///         |     |
///         |     +- e -+- l - l - o
///         |           |
///         |           +- r - o
///         |
///         +- z - e -+- n
///                   |
///                   +- r - o
/// ```
pub struct MatcherPatternBuilder<S, T> {
    nodes: Vec<NodeBody<S>>,
    term_tags: Vec<TermTag<T>>,
    term_sets: Vec<TermSet>,
}

impl<S, T> Default for MatcherPatternBuilder<S, T> {
    fn default() -> Self {
        let mut nodes = Vec::with_capacity(1000);
        nodes.push(NodeBody::Root);
        Self {
            nodes,
            term_tags: Vec::with_capacity(100),
            term_sets: Vec::with_capacity(100),
        }
    }
}

impl<S, T> MatcherPatternBuilder<S, T>
where
    T: Clone,
{
    /// Adds a given term.
    ///
    /// A sequential index starting from 0 is assigned to the term.
    /// Duplicate terms are allowed, and each occurrence is assigned a
    /// different index.
    ///
    /// As a set of terms is represented as a range of term indices, you have
    /// to be careful about the order of addition, so that candidate terms at
    /// any node can be represented as a contiguous range of term indices. This
    /// can be achieved by sorting the terms in advance and adding them in
    /// sorted order.
    pub fn add_term(&mut self, term: Term<S, T>) -> (usize, Term<S, T>) {
        let index = self.term_tags.len();
        self.term_tags.push(TermTag::new(term.tag.clone(), term.len()));
        (index, term)
    }

    /// Adds a given term set represented as a range of term indices.
    ///
    /// A sequential index starting from 1 is assigned to the term set.
    /// Index 0 is reserved for the set of all terms.
    ///
    /// If a term set with the same term range is already in the builder,
    /// returns the index of the one in the builder.
    ///
    /// Panics if `term_range` is empty or the end of `term_range` exceeds the
    /// number of terms in the builder.
    pub fn add_term_set(
        &mut self,
        term_range: Range<usize>,
    ) -> TermSetRef {
        assert!(!term_range.is_empty());
        assert!(term_range.end <= self.term_tags.len());
        let term_set_index = self
            .term_sets
            .iter()
            .position(|ts| ts.term_range == term_range);
        let term_set_index = match term_set_index {
            Some(i) => i,
            None => {
                let term_set_index = self.term_sets.len();
                let min_term_len = self
                    .term_tags[term_range.clone()]
                    .iter()
                    .map(|tag| tag.term_len)
                    .min()
                    .expect("BUG: term range must not be empty");
                self.term_sets.push(TermSet {
                    term_range,
                    min_term_len,
                });
                term_set_index
            }
        };
        // 0 is reserved for the set of all terms
        let term_set_index = term_set_index + 1;
        TermSetRef::new(term_set_index.try_into().expect("BUG: term set index must be > 0"))
    }

    /// Adds a symbol node.
    ///
    /// Assigns a sequential index starting from 1 to the node.
    /// Index 0 is reserved for the root node.
    ///
    /// The depth of the node will be one deeper than the parent node.
    ///
    /// Panics if `parent_ref` is invalid.
    pub fn add_symbol_node(
        &mut self,
        parent_ref: NodeRef,
        symbol: QuantifiedSymbol<S>,
        term_set_ref: TermSetRef,
    ) -> NodeRef {
        let node_index = self.nodes.len();
        let parent_node = self
            .get_node(&parent_ref)
            .expect("BUG: parent node must exist");
        self.nodes.push(NodeBody::new_symbol(
            symbol,
            parent_node.depth() + 1,
            parent_ref,
            term_set_ref,
        ));
        NodeRef::new(node_index.try_into().expect("BUG: node index must be > 0"))
    }

    /// Builds a [`MatcherPattern`].
    pub fn build(self) -> MatcherPattern<S, T> {
        MatcherPattern {
            nodes: self.nodes,
            // prepends the set of all terms
            term_sets: [TermSet {
                term_range: 0..self.term_tags.len(),
                min_term_len: self
                    .term_tags
                    .iter()
                    .map(|tag| tag.term_len)
                    .min()
                    .expect("BUG: terms must not be empty"),
            }].into_iter().chain(self.term_sets).collect(),
            term_tags: self.term_tags,
        }
    }

    /// Returns the [`NodeBody`] corresponding to a given [`NodeRef`].
    pub(crate) fn get_node(&self, node_ref: &NodeRef) -> Option<&NodeBody<S>> {
        self.nodes.get(node_ref.node_index)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use crate::dictionary::{IntoTerm as _, SymbolClass, Term, WithTag};
    use crate::proptest::ordered_distinct_2;

    use super::*;

    #[test]
    fn test_add_term_set() {
        // one term
        let mut builder = MatcherPatternBuilder::<char, u64>::default();
        builder.add_term(WithTag("halo", 1u64).into_term());
        assert_eq!(builder.term_tags.len(), 1);
        let term_set_0_1 = builder.add_term_set(0..1);
        assert_eq!(term_set_0_1, TermSetRef::new(1.try_into().unwrap()));
        assert_eq!(builder.add_term_set(0..1), term_set_0_1);
        assert_eq!(builder.term_sets.len(), 1);

        // five terms
        let mut builder = MatcherPatternBuilder::<char, u64>::default();
        builder.add_term(WithTag("halo", 1u64).into_term());
        builder.add_term(WithTag("hello", 2u64).into_term());
        builder.add_term(WithTag("hero", 3u64).into_term());
        builder.add_term(WithTag("zen", 4u64).into_term());
        builder.add_term(WithTag("zero", 5u64).into_term());
        assert_eq!(builder.term_tags.len(), 5);
        let term_set_0_3 = builder.add_term_set(0..3);
        assert_eq!(term_set_0_3, TermSetRef::new(1.try_into().unwrap()));
        let term_set_0_1 = builder.add_term_set(0..1);
        assert_eq!(term_set_0_1, TermSetRef::new(2.try_into().unwrap()));
        let term_set_1_3 = builder.add_term_set(1..3);
        assert_eq!(term_set_1_3, TermSetRef::new(3.try_into().unwrap()));
        let term_set_1_2 = builder.add_term_set(1..2);
        assert_eq!(term_set_1_2, TermSetRef::new(4.try_into().unwrap()));
        let term_set_2_3 = builder.add_term_set(2..3);
        assert_eq!(term_set_2_3, TermSetRef::new(5.try_into().unwrap()));
        let term_set_3_5 = builder.add_term_set(3..5);
        assert_eq!(term_set_3_5, TermSetRef::new(6.try_into().unwrap()));
        let term_set_3_4 = builder.add_term_set(3..4);
        assert_eq!(term_set_3_4, TermSetRef::new(7.try_into().unwrap()));
        let term_set_4_5 = builder.add_term_set(4..5);
        assert_eq!(term_set_4_5, TermSetRef::new(8.try_into().unwrap()));
        assert_eq!(builder.term_sets.len(), 8);
        assert_eq!(builder.add_term_set(0..3), term_set_0_3);
        assert_eq!(builder.add_term_set(0..1), term_set_0_1);
        assert_eq!(builder.add_term_set(1..3), term_set_1_3);
        assert_eq!(builder.add_term_set(1..2), term_set_1_2);
        assert_eq!(builder.add_term_set(2..3), term_set_2_3);
        assert_eq!(builder.add_term_set(3..5), term_set_3_5);
        assert_eq!(builder.add_term_set(3..4), term_set_3_4);
        assert_eq!(builder.add_term_set(4..5), term_set_4_5);
    }

    #[test]
    fn test_add_symbol_node() {
        // builds the example node tree

        // adds terms and term sets
        let mut builder = MatcherPatternBuilder::<char, u64>::default();
        builder.add_term(WithTag("halo", 1u64).into_term());
        builder.add_term(WithTag("hello", 2u64).into_term());
        builder.add_term(WithTag("hero", 3u64).into_term());
        builder.add_term(WithTag("zen", 4u64).into_term());
        builder.add_term(WithTag("zero", 5u64).into_term());
        assert_eq!(builder.term_tags.len(), 5);
        let term_set_0_3 = builder.add_term_set(0..3);
        let term_set_0_1 = builder.add_term_set(0..1);
        let term_set_1_3 = builder.add_term_set(1..3);
        let term_set_1_2 = builder.add_term_set(1..2);
        let term_set_2_3 = builder.add_term_set(2..3);
        let term_set_3_5 = builder.add_term_set(3..5);
        let term_set_3_4 = builder.add_term_set(3..4);
        let term_set_4_5 = builder.add_term_set(4..5);
        assert_eq!(builder.term_sets.len(), 8);

        // adds ()-[h]
        let node_ref_1 = builder.add_symbol_node(
            NodeRef::ROOT,
            QuantifiedSymbol::One(SymbolClass::Exact('h')),
            term_set_0_3,
        );
        assert_eq!(node_ref_1, NodeRef::new(1.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_1).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('h')),
                depth: 1,
                parent_ref,
                term_set_ref,
            } if *parent_ref == NodeRef::ROOT && *term_set_ref == term_set_0_3,
        ));
        // adds ()-h-[a]
        let node_ref_2 = builder.add_symbol_node(
            node_ref_1,
            QuantifiedSymbol::One(SymbolClass::Exact('a')),
            term_set_0_1,
        );
        assert_eq!(node_ref_2, NodeRef::new(2.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_2).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('a')),
                depth: 2,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_1 && *term_set_ref == term_set_0_1,
        ));
        // adds ()-h-a-[l]
        let node_ref_3 = builder.add_symbol_node(
            node_ref_2,
            QuantifiedSymbol::One(SymbolClass::Exact('l')),
            term_set_0_1,
        );
        assert_eq!(node_ref_3, NodeRef::new(3.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_3).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('l')),
                depth: 3,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_2 && *term_set_ref == term_set_0_1,
        ));
        // adds ()-h-a-l-[o]
        let node_ref_4 = builder.add_symbol_node(
            node_ref_3,
            QuantifiedSymbol::One(SymbolClass::Exact('o')),
            term_set_0_1,
        );
        assert_eq!(node_ref_4, NodeRef::new(4.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_4).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('o')),
                depth: 4,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_3 && *term_set_ref == term_set_0_1,
        ));
        // adds ()-h-[e]
        let node_ref_5 = builder.add_symbol_node(
            node_ref_1,
            QuantifiedSymbol::One(SymbolClass::Exact('e')),
            term_set_1_3,
        );
        assert_eq!(node_ref_5, NodeRef::new(5.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_5).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('e')),
                depth: 2,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_1 && *term_set_ref == term_set_1_3,
        ));
        // adds ()-h-e-[l]
        let node_ref_6 = builder.add_symbol_node(
            node_ref_5,
            QuantifiedSymbol::One(SymbolClass::Exact('l')),
            term_set_1_2,
        );
        assert_eq!(node_ref_6, NodeRef::new(6.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_6).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('l')),
                depth: 3,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_5 && *term_set_ref == term_set_1_2,
        ));
        // adds ()-h-e-l-[l]
        let node_ref_7 = builder.add_symbol_node(
            node_ref_6,
            QuantifiedSymbol::One(SymbolClass::Exact('l')),
            term_set_1_2,
        );
        assert_eq!(node_ref_7, NodeRef::new(7.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_7).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('l')),
                depth: 4,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_6 && *term_set_ref == term_set_1_2,
        ));
        // adds ()-h-e-l-l-[o]
        let node_ref_8 = builder.add_symbol_node(
            node_ref_7,
            QuantifiedSymbol::One(SymbolClass::Exact('o')),
            term_set_1_2,
        );
        assert_eq!(node_ref_8, NodeRef::new(8.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_8).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('o')),
                depth: 5,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_7 && *term_set_ref == term_set_1_2,
        ));
        // adds ()-h-e-[r]
        let node_ref_9 = builder.add_symbol_node(
            node_ref_5,
            QuantifiedSymbol::One(SymbolClass::Exact('r')),
            term_set_2_3,
        );
        assert_eq!(node_ref_9, NodeRef::new(9.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_9).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('r')),
                depth: 3,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_5 && *term_set_ref == term_set_2_3,
        ));
        // adds ()-h-e-r-[o]
        let node_ref_10 = builder.add_symbol_node(
            node_ref_9,
            QuantifiedSymbol::One(SymbolClass::Exact('o')),
            term_set_2_3,
        );
        assert_eq!(node_ref_10, NodeRef::new(10.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_10).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('o')),
                depth: 4,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_9 && *term_set_ref == term_set_2_3,
        ));
        // adds ()-[z]
        let node_ref_11 = builder.add_symbol_node(
            NodeRef::ROOT,
            QuantifiedSymbol::One(SymbolClass::Exact('z')),
            term_set_3_5,
        );
        assert_eq!(node_ref_11, NodeRef::new(11.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_11).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('z')),
                depth: 1,
                parent_ref,
                term_set_ref,
            } if *parent_ref == NodeRef::ROOT && *term_set_ref == term_set_3_5,
        ));
        // adds ()-z-[e]
        let node_ref_12 = builder.add_symbol_node(
            node_ref_11,
            QuantifiedSymbol::One(SymbolClass::Exact('e')),
            term_set_3_5,
        );
        assert_eq!(node_ref_12, NodeRef::new(12.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_12).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('e')),
                depth: 2,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_11 && *term_set_ref == term_set_3_5,
        ));
        // adds ()-z-e-[n]
        let node_ref_13 = builder.add_symbol_node(
            node_ref_12,
            QuantifiedSymbol::One(SymbolClass::Exact('n')),
            term_set_3_4,
        );
        assert_eq!(node_ref_13, NodeRef::new(13.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_13).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('n')),
                depth: 3,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_12 && *term_set_ref == term_set_3_4,
        ));
        // adds ()-z-e-[r]
        let node_ref_14 = builder.add_symbol_node(
            node_ref_12,
            QuantifiedSymbol::One(SymbolClass::Exact('r')),
            term_set_4_5,
        );
        assert_eq!(node_ref_14, NodeRef::new(14.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_14).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('r')),
                depth: 3,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_12 && *term_set_ref == term_set_4_5,
        ));
        // adds ()-z-e-r-[o]
        let node_ref_15 = builder.add_symbol_node(
            node_ref_14,
            QuantifiedSymbol::One(SymbolClass::Exact('o')),
            term_set_4_5,
        );
        assert_eq!(node_ref_15, NodeRef::new(15.try_into().unwrap()));
        assert!(matches!(
            builder.get_node(&node_ref_15).unwrap(),
            NodeBody::Symbol {
                symbol: QuantifiedSymbol::One(SymbolClass::Exact('o')),
                depth: 4,
                parent_ref,
                term_set_ref,
            } if *parent_ref == node_ref_14 && *term_set_ref == term_set_4_5,
        ));
    }

    proptest! {
        #[test]
        fn test_add_term_with_sequential_indices(
            terms in prop::collection::vec(any::<Term<char, u64>>(), 1..10),
        ) {
            let mut builder = MatcherPatternBuilder::default();
            for (i, term) in terms.clone().into_iter().enumerate() {
                let (j, registered_term) = builder.add_term(term.clone());
                assert_eq!(j, i);
                assert_eq!(registered_term, term);
            }
            // duplicate terms
            for (i, term) in terms.clone().into_iter().enumerate() {
                let (j, registered_term) = builder.add_term(term.clone());
                assert_eq!(j, terms.len() + i);
                assert_eq!(registered_term, term);
            }
        }

        #[test]
        fn test_add_term_set_of_random_range(
            // up to 5 terms, and a random range within the number of terms
            (n, r) in (1usize..=5usize)
                .prop_flat_map(|n| (
                    Just(n),
                    ordered_distinct_2(0..=n).prop_map(|(s, e)| s..e),
                )),
        ) {
            const TERM_STRS: [&str; 5] = [
                "halo",
                "hello",
                "hero",
                "zen",
                "zero",
            ];
            let mut builder = MatcherPatternBuilder::<char, usize>::default();
            for i in 0..n {
                builder.add_term(WithTag(TERM_STRS[i], i).into_term());
            }
            assert_eq!(builder.term_tags.len(), n);

            let term_set_ref = builder.add_term_set(r.clone());
            assert_eq!(term_set_ref, TermSetRef::new(1.try_into().unwrap()));
            assert_eq!(builder.add_term_set(r), term_set_ref);
            assert_eq!(builder.term_sets.len(), 1);
        }
    }
}
