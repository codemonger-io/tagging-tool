//! [`MatcherPatternCompiler`] for [`Dictionary`].

use crate::dictionary::{Dictionary, Term};
use crate::matcher::{
    MatcherPattern,
    MatcherPatternCompiler,
    NodeRef,
    builder::MatcherPatternBuilder,
};

impl<S, T> MatcherPatternCompiler<S, T> for Dictionary<S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    fn compile(&self) -> MatcherPattern<S, T> {
        compile(self)
    }
}

// Compiles a matcher pattern from a given dictionary.
fn compile<S, T>(dictionary: &Dictionary<S, T>) -> MatcherPattern<S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    let mut builder = MatcherPatternBuilder::<S, T>::default();
    let terms = add_terms(&mut builder, &dictionary.terms);
    partition_and_build(&mut builder, NodeRef::ROOT, &terms, 0);
    builder.build()
}

// Adds the terms to the builder.
// `terms` must be sorted in ascending order.
fn add_terms<'a, S, T>(
    builder: &mut MatcherPatternBuilder<S, T>,
    terms: impl IntoIterator<Item = &'a Term<S, T>>,
) -> Vec<(usize, Term<S, T>)>
where
    S: Clone + 'a,
    T: Clone + 'a,
{
    terms
        .into_iter()
        .map(|term| builder.add_term(term.clone()))
        .collect()
}

// Partitions `terms` by symbols at `symbol_index` and builds nodes for each
// partition.
// `terms` must be sorted in ascending order of symbols at `symbol_index`.
fn partition_and_build<S, T>(
    builder: &mut MatcherPatternBuilder<S, T>,
    parent: NodeRef,
    terms: &[(usize, Term<S, T>)],
    symbol_index: usize,
)
where
    S: Clone + PartialEq,
    T: Clone,
{
    if terms.is_empty() {
        return;
    }
    // skips terms that ends before symbol_index
    let mut partition_index = terms.partition_point(|(_, term)| term.len() <= symbol_index);
    // partitions terms by symbols at symbol_index
    while partition_index < terms.len() {
        let symbol = terms[partition_index]
            .1
            .symbols
            .get(symbol_index)
            .expect("BUG: symbol at symbol_index must exist");
        let next_partition_index = terms[partition_index..].partition_point(|(_, term)| {
            let other_symbol = term
                .symbols
                .get(symbol_index)
                .expect("BUG: symbol at symbol_index must exist");
            symbol == other_symbol
        }) + partition_index;
        let partition = &terms[partition_index..next_partition_index];

        let term_set_ref = if partition_index == 0 && next_partition_index == terms.len() {
            // partition has the same term set as the parent
            let parent = builder
                .get_node(&parent)
                .expect("BUG: parent node must exist");
            parent.term_set_ref()
        } else {
            // registers a new term set for the partition
            let start = partition
                .first()
                .map(|(i, _)| *i)
                .expect("BUG: partition must not be empty");
            let end = partition
                .last()
                .map(|(i, _)| *i + 1)
                .expect("BUT: partition must not be empty");
            builder.add_term_set(start..end)
        };
        let node = builder.add_symbol_node(parent, symbol.clone(), term_set_ref);
        // recursively partitions the tails of the terms in the partition
        partition_and_build(builder, node, partition, symbol_index + 1);

        partition_index = next_partition_index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;

    use crate::dictionary::{
        IntoTerm as _,
        QuantifiedSymbol,
        SymbolClass,
        char::CharDictionary,
    };

    // also covers some aspects of MatcherPattern.
    #[test]
    fn test_compile() {
        let mut dictionary = CharDictionary::<()>::default();
        dictionary.add_term("halo".into_term());
        dictionary.add_term("hello".into_term());
        dictionary.add_term("hero".into_term());
        dictionary.add_term("zen".into_term());
        dictionary.add_term("zero".into_term());
        // node tree like the following shall be built:
        // ROOT-+-h-+-a---l---o
        //      |   |
        //      |   +-e-+-l---l---o
        //      |       |
        //      |       +-r---o
        //      |
        //      +-z---e-+-n
        //              |
        //              +-r---o
        let pattern = dictionary.compile();
        macro_rules! assert_symbol_nodes {
            ($node_refs:expr, $symbol:expr) => {
                for node_ref in $node_refs.iter() {
                    let node = pattern.get_node(node_ref).unwrap();
                    assert_eq!(
                        *node.get_symbol().unwrap(),
                        QuantifiedSymbol::One(SymbolClass::Exact($symbol)),
                    );
                }
            };
        }
        let h_nodes = pattern.collect_nodes_accepting_symbol(&'h');
        assert_eq!(h_nodes.len(), 1);
        assert_eq!(h_nodes.iter().collect::<HashSet<_>>().len(), 1);
        assert_symbol_nodes!(h_nodes, 'h');
        let a_nodes = pattern.collect_nodes_accepting_symbol(&'a');
        assert_eq!(a_nodes.len(), 1);
        assert_eq!(a_nodes.iter().collect::<HashSet<_>>().len(), 1);
        assert_symbol_nodes!(a_nodes, 'a');
        let l_nodes = pattern.collect_nodes_accepting_symbol(&'l');
        assert_eq!(l_nodes.len(), 3);
        assert_eq!(l_nodes.iter().collect::<HashSet<_>>().len(), 3);
        assert_symbol_nodes!(l_nodes, 'l');
        let o_nodes = pattern.collect_nodes_accepting_symbol(&'o');
        assert_eq!(o_nodes.len(), 4);
        assert_eq!(o_nodes.iter().collect::<HashSet<_>>().len(), 4);
        assert_symbol_nodes!(o_nodes, 'o');
        let e_nodes = pattern.collect_nodes_accepting_symbol(&'e');
        assert_eq!(e_nodes.len(), 2);
        assert_eq!(e_nodes.iter().collect::<HashSet<_>>().len(), 2);
        assert_symbol_nodes!(e_nodes, 'e');
        let r_nodes = pattern.collect_nodes_accepting_symbol(&'r');
        assert_eq!(r_nodes.len(), 2);
        assert_eq!(r_nodes.iter().collect::<HashSet<_>>().len(), 2);
        assert_symbol_nodes!(r_nodes, 'r');
        let n_nodes = pattern.collect_nodes_accepting_symbol(&'n');
        assert_eq!(n_nodes.len(), 1);
        assert_eq!(n_nodes.iter().collect::<HashSet<_>>().len(), 1);
        assert_symbol_nodes!(n_nodes, 'n');
        // no node for a non-existing symbol
        let x_nodes = pattern.collect_nodes_accepting_symbol(&'x');
        assert_eq!(x_nodes.len(), 0);
    }
}
