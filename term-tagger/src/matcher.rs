//! Fuzzy matching of terms.
//!
//! ## How to process symbols with a matcher
//!
//! 1. Build a term dictionary.
//!
//! 2. Compile a matcher pattern from the dictionary.
//!
//! 3. Start a matcher.
//!
//! 4. Process symbols one by one.
//!
//!    1. Examine the output candidates.
//!
//! ```
//! use term_tagger::cost::CostStrategy;
//! use term_tagger::dictionary::{WithTag, char::{CaseInsensitive, CharDictionary}};
//! use term_tagger::matcher::MatcherPatternCompiler as _;
//!
//! // 1. Build a term dictionary.
//! let mut dictionary = CharDictionary::<&str>::default();
//! dictionary.add_term(WithTag(CaseInsensitive("hello"), "Hello"));
//! dictionary.add_term(WithTag(CaseInsensitive("world"), "World"));
//! dictionary.add_term(WithTag(CaseInsensitive("hello, world"), "Hello, World"));
//!
//! // 2. Compile a matcher pattern from the dictionary.
//! let matcher_pattern = dictionary.compile();
//!
//! // 3. Start a matcher.
//! let mut matcher = matcher_pattern.start(CostStrategy::default());
//!
//! // 4. Process symbols one by one.
//! let input = "Hallo, world!";
//! for symbol in input.chars() {
//!     matcher.process(symbol);
//!
//!     // 4-1. Examine the candidates.
//!     for (i, candidate) in matcher.candidate_term_sets().enumerate() {
//!         println!("Candidate {i}: {candidate:?}");
//!     }
//! }
//! ```
//!
//! ### Starting a matcher with a context
//!
//! Matching mostly happens in a context.
//! Terms in English are often separated by spaces.

use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::rc::Rc;

use crate::cost::{Cost, CostDelta, CostStrategy};
use crate::dictionary::QuantifiedSymbol;

pub mod builder;
#[cfg(feature = "protobuf")]
pub mod proto;

/// Matcher pattern.
///
/// `S` represents the type of input symbols.
///
/// `T` represents the type of tags associated with terms.
pub struct MatcherPattern<S, T> {
    nodes: Vec<NodeBody<S>>,
    term_tags: Vec<TermTag<T>>,
    term_sets: Vec<TermSet>,
}

impl<S, T> MatcherPattern<S, T>
where
    S: PartialEq,
{
    /// Collects all the nodes that can be activated by a given symbol.
    pub fn collect_nodes_accepting_symbol(&self, symbol: &S) -> Vec<NodeRef> {
        self.non_root_nodes()
            .filter(|(_, node)| match node {
                NodeBody::Symbol { symbol: s, .. } => s.contains(symbol),
                _ => false,
            })
            .map(|(i, _)| NodeRef::new(i.try_into().expect("BUG: non-root node index must be > 0")))
            .collect()
    }
}

impl<S, T> MatcherPattern<S, T> {
    /// Number of nodes.
    ///
    /// Available if the `diagnostics` feature is enabled.
    #[cfg(feature = "diagnostics")]
    pub const fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of term sets.
    ///
    /// Available if the `diagnostics` feature is enabled.
    #[cfg(feature = "diagnostics")]
    pub const fn term_set_count(&self) -> usize {
        self.term_sets.len()
    }

    /// Starts a matcher.
    pub fn start(&self, cost_strategy: CostStrategy) -> Matcher<'_, S, T> {
        Matcher::new(self, cost_strategy)
    }

    /// Returns an iterator over non-root nodes with their indices.
    fn non_root_nodes(&self) -> impl Iterator<Item = (usize, &NodeBody<S>)> {
        self.nodes
            .iter()
            .enumerate()
            .skip(1) // skips the root node
    }

    /// Returns the node corresponding to a given node reference.
    ///
    /// `None` if no node corresponds to the reference.
    pub(crate) fn get_node(&self, node_ref: &NodeRef) -> Option<Node<'_, S, T>> {
        self.nodes.get(node_ref.node_index).map(|body| Node {
            pattern: self,
            node_ref: node_ref.clone(),
            body,
        })
    }

    /// Returns the term set corresponding to a given term set reference.
    ///
    /// `None` if no term set corresponds to the reference.
    fn get_term_set(&self, term_set_ref: &TermSetRef) -> Option<&TermSet> {
        self.term_sets.get(term_set_ref.term_set_index)
    }

    /// Iterates over the shortest terms in a given term set.
    ///
    /// `None` if `term_set` exceeds the length of `term_tags`.
    pub fn shortest_terms_in_term_set(
        &self,
        term_set: &TermSet,
    ) -> Option<impl Iterator<Item = &T>> {
        if term_set.term_range.end <= self.term_tags.len() {
            Some(
                term_set
                    .term_range
                    .clone()
                    .map(|term_index| {
                        self.term_tags
                            .get(term_index)
                            .expect("BUG: term_index must be within the bounds, because we have verified the term_range.end does not exceed the length of term_tags")
                    })
                    .filter(|term_tag| term_tag.term_len == term_set.min_term_len)
                    .map(|term_tag| &term_tag.tag)
            )
        } else {
            None
        }
    }
}

/// Body of a node in a matcher pattern.
pub(crate) enum NodeBody<S> {
    /// Root node.
    Root,
    /// Symbol node.
    Symbol {
        symbol: QuantifiedSymbol<S>,
        depth: usize,
        term_set_ref: TermSetRef,
    },
}

impl<S> NodeBody<S> {
    /// Creates a symbol node.
    pub(crate) fn new_symbol(
        symbol: QuantifiedSymbol<S>,
        depth: usize,
        term_set_ref: TermSetRef,
    ) -> Self {
        Self::Symbol {
            symbol,
            depth,
            term_set_ref,
        }
    }

    /// Returns the depth of this node; i.e., the number of transitions from
    /// the root node to this node.
    pub(crate) fn depth(&self) -> usize {
        match self {
            Self::Root => 0,
            Self::Symbol { depth, .. } => *depth,
        }
    }

    /// Returns the reference to the set of terms associated with this node.
    pub(crate) fn term_set_ref(&self) -> TermSetRef {
        match self {
            Self::Root => TermSetRef::ALL,
            Self::Symbol { term_set_ref, .. } => *term_set_ref,
        }
    }
}

/// Node in a matcher pattern.
pub(crate) struct Node<'a, S, T> {
    pattern: &'a MatcherPattern<S, T>,
    node_ref: NodeRef,
    body: &'a NodeBody<S>,
}

impl<'a, S, T> Node<'a, S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    /// Returns the symbol accepted by this node.
    ///
    /// `None` if this node is the root node.
    #[inline]
    pub(crate) fn get_symbol(&self) -> Option<&QuantifiedSymbol<S>> {
        match self.body {
            NodeBody::Root { .. } => None,
            NodeBody::Symbol { symbol, .. } => Some(symbol),
        }
    }

    /// Counts the number of transitions from this node to a given node.
    fn count_transitions_to_node(&self, other: &Node<'a, S, T>) -> Option<usize> {
        if self.node_ref == other.node_ref {
            return Some(0);
        }
        // the term set of a parent node must be a superset of the term set of
        // its child node
        let self_term_set = self
            .pattern
            .get_term_set(&self.body.term_set_ref())
            .expect("BUG: term set must exist");
        let other_term_set = self
            .pattern
            .get_term_set(&other.body.term_set_ref())
            .expect("BUG: term set must exist");
        if self_term_set.contains(other_term_set) {
            other.body.depth().checked_sub(self.body.depth())
        } else {
            None
        }
    }
}

/// Node reference.
///
/// `NodeRef` implements [`PartialOrd`] and [`Ord`] so that the `NodeRef` to
/// a descendant node is always greater than the `NodeRef` to its parent node.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NodeRef {
    node_index: usize,
}

impl NodeRef {
    /// Root node always has index 0.
    pub const ROOT: Self = Self { node_index: 0 };

    /// Creates a node reference with a given index.
    ///
    /// Index 0 is reserved for the root node.
    pub fn new(node_index: NonZeroUsize) -> Self {
        Self { node_index: node_index.get() }
    }
}

impl Ord for NodeRef {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.node_index.cmp(&other.node_index)
    }
}

impl PartialOrd for NodeRef {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Tag of a term.
pub(crate) struct TermTag<T> {
    tag: T,
    term_len: usize,
}

impl<T> TermTag<T> {
    pub(crate) fn new(tag: T, term_len: usize) -> Self {
        Self {
            tag,
            term_len,
        }
    }
}

/// Term set.
#[derive(Clone, Debug)]
pub struct TermSet {
    term_range: Range<usize>,
    min_term_len: usize,
}

impl TermSet {
    /// Empty term set.
    ///
    /// Works as a safe fallback.
    pub const EMPTY: Self = Self {
        term_range: 0..0,
        min_term_len: 0,
    };

    /// Returns if this term set contains a given term set.
    #[inline]
    pub fn contains(&self, other: &TermSet) -> bool {
        self.term_range.start <= other.term_range.start
            && other.term_range.end <= self.term_range.end
    }
}

/// Term set reference.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TermSetRef {
    term_set_index: usize,
}

impl TermSetRef {
    /// Reference to the set of all terms. Always 0.
    pub const ALL: Self = Self { term_set_index: 0 };

    /// Creates a term set reference with a given index.
    ///
    /// Index 0 is reserved for the set of all terms.
    pub fn new(term_set_index: NonZeroUsize) -> Self {
        Self { term_set_index: term_set_index.get() }
    }
}

/// Matcher.
pub struct Matcher<'a, S, T> {
    pattern: &'a MatcherPattern<S, T>,
    cost_strategy: CostStrategy,
    paths: Vec<SharedPath<S>>,
    min_cost: Cost,
}

impl<'a, S, T> Matcher<'a, S, T> {
    /// Initializes a matcher associated with a given pattern and cost strategy.
    fn new(pattern: &'a MatcherPattern<S, T>, cost_strategy: CostStrategy) -> Self {
        let mut paths = Vec::with_capacity(100);
        paths.push(Path::<S>::Root.to_shared());
        Self {
            pattern,
            cost_strategy,
            paths,
            min_cost: Cost::default(),
        }
    }

    /// Number of candidate paths.
    ///
    /// Available if the `diagnostics` feature is enabled.
    #[cfg(feature = "diagnostics")]
    pub const fn path_count(&self) -> usize {
        self.paths.len()
    }
}

impl<'a, S, T> Matcher<'a, S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    /// Processes an input symbol.
    ///
    /// If you want to run multiple matchers in parallel, you should first call
    /// [`MatcherPattern::collect_nodes_accepting_symbol`] and reuse the
    /// collected nodes to update matchers by calling
    /// [`Matcher::update_paths_to_nodes`] directly.
    pub fn process(&mut self, symbol: S) {
        let activated_nodes = self.pattern.collect_nodes_accepting_symbol(&symbol);
        self.update_paths_to_nodes(&activated_nodes);
    }

    /// Updates paths to activated nodes.
    ///
    /// Use [`MatcherPattern::collect_nodes_accepting_symbol`] to collect
    /// activated nodes for a given symbol.
    ///
    /// Call [`Matcher::candidate_term_sets`] to get the candidate term sets.
    ///
    /// This method performs the following steps:
    ///
    /// 1. Calculates the cost cutoff
    ///
    /// 2. Creates new paths by appending the activated nodes to the current
    ///    paths → `transition_paths`
    ///
    /// 3. Applies the cost cutoff to `transition_paths`
    ///
    /// 4. Creates new paths by applying self-transitions to the current paths
    ///    → `self_transition_paths`
    ///
    /// 5. Applies the cost cutoff to `self_transition_paths`
    ///
    /// 6. Merges `transition_paths` and `self_transition_paths`. If there are
    ///    multiple paths reaching the same node, only the one with the lowest
    ///    cost is kept.
    ///
    /// 7. Replaces the current paths with the merged paths.
    ///
    /// 8. Sorts the current paths by `NodeRef`s.
    ///
    /// 9. Updates the minimum cost among the new current paths.
    ///
    /// **CAUTION**: It will cause undefined behavior or panic if
    /// `activated_nodes` is not collected by [`MatcherPattern`] different from
    /// the one associated with this [`Matcher`].
    pub fn update_paths_to_nodes(&mut self, activated_nodes: &[NodeRef]) {
        let cost_cutoff = self.next_cost_cutoff();
        let transition_paths = self
            .paths_to_nodes(activated_nodes)
            .filter(|p| self.project_cost(&p.cost()) <= cost_cutoff)
            .collect::<Vec::<_>>();
        let self_transition_paths = self
            .paths_to_self()
            .filter(|p| self.project_cost(&p.cost()) <= cost_cutoff)
            .collect::<Vec::<_>>();
        self.paths = self.merge_paths(transition_paths, self_transition_paths);
        self.paths.sort_by_key(|path| *path.borrow().node_ref());
        self.update_min_cost();
    }

    // Calculates the cost cutoff for the next update.
    fn next_cost_cutoff(&self) -> f64 {
        self.project_cost(&self.min_cost) + self.cost_strategy.cost_cutoff()
    }

    fn paths_to_nodes(&self, nodes: &[NodeRef]) -> impl Iterator<Item = Path<S>> {
        nodes.iter().flat_map(|node| self.best_path_to_node(node))
    }

    fn best_path_to_node(&self, node_ref: &NodeRef) -> Option<Path<S>> {
        let node = self
            .pattern
            .get_node(node_ref)
            .expect("BUG: activated node must exist");
        let symbol = node
            .get_symbol()
            .expect("BUG: activated node must have a symbol");
        let max_hops = self.cost_strategy.max_ancestry_hops();
        self.paths
            .iter()
            // descendant nodes have indices greater than their parents and
            // paths are sorted by node indices, so we can stop searching when
            // we reach a path with a node index greater than that of the
            // activated node
            .take_while(|path| path.borrow().node_ref() <= node_ref)
            // node should be within `max_hops` deep
            .filter(|path| node.body.depth() <= path.borrow().node_depth() + max_hops)
            .map(|path| {
                let path_node = self
                    .pattern
                    .get_node(&path.borrow().node_ref())
                    .expect("BUG: path node must exist");
                path_node.count_transitions_to_node(&node)
                    .and_then(|num_hops| {
                        if num_hops == 0 {
                            // num_hops=0 means a self-transition, which will be
                            // generally handled as an insertion by
                            // `paths_to_self`. however, a symbol quantified
                            // with `OneOrMore` accepts self-transitions without
                            // any cost
                            match symbol {
                                QuantifiedSymbol::One(_) => None,
                                QuantifiedSymbol::OneOrMore(_) => Some(num_hops)
                            }
                        } else {
                            Some(num_hops)
                        }
                    })
                    .map(|num_hops| (path, num_hops))
            })
            .flatten()
            .map(|(path, num_hops)| {
                let deletions = num_hops.saturating_sub(1);
                Path::new_node(
                    path.clone(),
                    node_ref,
                    node.body.depth(),
                    Some(symbol.clone()),
                    CostDelta::Deletions(deletions),
                )
            })
            .min_by(|a, b| self.compare_costs(&a.cost(), &b.cost()))
    }

    fn paths_to_self(&self) -> impl Iterator<Item = Path<S>> {
        self.paths.iter().map(|path| {
            Path::new_node(
                path.clone(),
                path.borrow().node_ref(),
                path.borrow().node_depth(),
                None,
                CostDelta::Insertions(1),
            )
        })
    }

    fn merge_paths(&self, paths_1: Vec<Path<S>>, mut paths_2: Vec<Path<S>>) -> Vec<SharedPath<S>> {
        let mut merged = Vec::with_capacity(paths_1.len() + paths_2.len());
        let mut paths_2_node_refs = paths_2
            .iter()
            .map(|p| p.node_ref().clone())
            .collect::<Vec<NodeRef>>();
        for path_1 in paths_1.into_iter() {
            // locates a path in `paths_2` reaching the same node as `path_1`
            let node_ref_1 = path_1.node_ref();
            let path_2_index = paths_2_node_refs
                .iter()
                .position(|node_ref_2| node_ref_2 == node_ref_1);
            if let Some(path_2_index) = path_2_index {
                // leaves the lower-cost path
                let path_2 = paths_2.swap_remove(path_2_index);
                _ = paths_2_node_refs.swap_remove(path_2_index);
                let cost_1 = path_1.cost();
                let cost_2 = path_2.cost();
                if self.compare_costs(&cost_1, &cost_2).is_le() {
                    merged.push(path_1.to_shared());
                } else {
                    merged.push(path_2.to_shared());
                }
            } else {
                merged.push(path_1.to_shared());
            }
        }
        merged.extend(paths_2.into_iter().map(|p| p.to_shared()));
        merged
    }

    fn update_min_cost(&mut self) {
        self.min_cost = self
            .paths
            .iter()
            .map(|p| p.borrow().cost())
            .min_by(|a, b| self.compare_costs(a, b))
            .unwrap_or(Cost::INFINITY)
    }

    /// Returns an iterator of current candidate term sets.
    pub fn candidate_term_sets(&self) -> impl Iterator<Item = CandidateTermSet> {
        // 1. lists all the term sets associated with the current paths
        // 2. calculates the minimum cost among them
        // 3. filters the term sets with the minimum cost
        let term_sets = self
            .paths
            .iter()
            .map(|path| self.term_set_of_path(path))
            .collect::<Vec<_>>();
        let min_cost = term_sets
            .iter()
            .min_by(|a, b| self.compare_costs(&a.cost, &b.cost))
            .map_or_else(|| Cost::default(), |ts| ts.cost.clone());
        term_sets
            .into_iter()
            .filter(move |ts| self.compare_costs(&ts.cost, &min_cost).is_le())
    }

    fn term_set_of_path(&self, path: &SharedPath<S>) -> CandidateTermSet {
        let node_body = self
            .pattern
            .get_node(&path.borrow().node_ref())
            .expect("BUG: path node must exist")
            .body;
        let term_set_ref = node_body.term_set_ref();
        let term_set = self
            .pattern
            .get_term_set(&term_set_ref)
            .expect("BUG: term set must exist");
        let truncations = term_set.min_term_len.saturating_sub(node_body.depth());
        CandidateTermSet {
            term_set: term_set.clone(),
            cost: path.borrow().cost() + CostDelta::Truncations(truncations),
        }
    }

    /// Returns the minimum cost.
    #[inline]
    pub(crate) fn minimum_cost(&self) -> &Cost {
        &self.min_cost
    }

    #[inline]
    fn project_cost(&self, cost: &Cost) -> f64 {
        self.cost_strategy.project(cost)
    }

    fn compare_costs(&self, lhs: &Cost, rhs: &Cost) -> Ordering {
        self.project_cost(lhs)
            .partial_cmp(&self.project_cost(rhs))
            .expect("BUG: costs must be comparable")
    }
}

/// Compiler for a matcher pattern.
///
/// `S` represents the type of input symbols.
///
/// `T` represents the type of tags associated with terms.
pub trait MatcherPatternCompiler<S, T> {
    /// Compiles a matcher pattern.
    fn compile(&self) -> MatcherPattern<S, T>;
}

#[derive(Debug)]
enum Path<S> {
    Root,
    Node {
        parent: SharedPath<S>,
        node_ref: NodeRef,
        node_depth: usize,
        symbol: Option<QuantifiedSymbol<S>>,
        cost_delta: CostDelta,
        cached_cost: OnceCell<Cost>,
    },
}

impl<S> Path<S> {
    fn new_node(
        parent: SharedPath<S>,
        node_ref: &NodeRef,
        node_depth: usize,
        symbol: Option<QuantifiedSymbol<S>>,
        cost_delta: CostDelta,
    ) -> Self {
        Self::Node {
            parent,
            node_ref: node_ref.clone(),
            node_depth,
            symbol,
            cost_delta,
            cached_cost: OnceCell::new(),
        }
    }

    #[inline]
    fn cost(&self) -> Cost {
        match self {
            Self::Root => Cost::default(),
            Self::Node {
                parent,
                symbol,
                cost_delta,
                cached_cost,
                ..
            } => *cached_cost.get_or_init(|| {
                let cost = parent.borrow().cost() + *cost_delta;
                if symbol.is_some() {
                    cost + CostDelta::Match
                } else {
                    cost
                }
            }),
        }
    }

    #[inline]
    fn to_shared(self) -> SharedPath<S> {
        Rc::new(RefCell::new(self))
    }

    #[inline]
    fn node_ref(&self) -> &NodeRef {
        match self {
            Self::Root => &NodeRef::ROOT,
            Self::Node { node_ref, .. } => node_ref,
        }
    }

    const fn node_depth(&self) -> usize {
        match self {
            Self::Root => 0,
            Self::Node { node_depth, .. } => *node_depth,
        }
    }
}

type SharedPath<S> = Rc<RefCell<Path<S>>>;

/// Candidate of matching results, a term set with an associated cost.
#[derive(Clone, Debug)]
pub struct CandidateTermSet {
    /// Candidate term set.
    pub term_set: TermSet,
    /// Cost of the path to reach the node associated with the term set, plus
    /// the truncation cost to match the shortest term in the term set.
    pub cost: Cost,
}
