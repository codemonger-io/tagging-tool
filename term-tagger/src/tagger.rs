//! [`Tagger`] orchestrates multiple instances of [`MatcherPattern`] to tag
//! terms in an input.
//!
//! ## How to tag an input text with [`Tagger`]
//!
//! 1. Build a [`Dictionary`](crate::dictionary::Dictionary) that
//!    associates terms with tags.
//!
//! 2. Compile the [`Dictionary`](crate::dictionary::Dictionary) into
//!    a [`MatcherPattern`].
//!
//! 3. Create a [`Tagger`] with the [`MatcherPattern`] and a [`CostStrategy`].
//!
//! 4. Process symbols one by one.
//!
//! 5. Finish tagging and examine the result.
//!
//! ```
//! use term_tagger::cost::CostStrategy;
//! use term_tagger::dictionary::{WithTag, char::{CaseInsensitive, CharDictionary}};
//! use term_tagger::matcher::MatcherPatternCompiler as _;
//! use term_tagger::tagger::Tagger;
//!
//! const INPUT_TEXT: &str = "This is an example of how to use the Tagger.
//! The Tagger processes the input symbols one by one and tags terms in the
//! input according to the given MatcherPattern. The MatcherPattern is compiled
//! from a dictionary of terms. The Tagger runs multiple Matchers in parallel to
//! find the best sequence, path, of terms that matches the input. The Tagger
//! also determines which characters in the input are not part of any term.";
//!
//! // 1. Build a Dictionary that associates terms with tags.
//! let mut dictionary = CharDictionary::<&str>::default();
//! dictionary.add_term(WithTag(CaseInsensitive("tagger"), "TAGGER"));
//! dictionary.add_term(WithTag(CaseInsensitive("matcher"), "MATCHER"));
//! dictionary.add_term(WithTag(CaseInsensitive("matcher pattern"), "MATCHERPATTERN"));
//! dictionary.add_term(WithTag(CaseInsensitive("term"), "TERM"));
//! dictionary.add_term(WithTag(CaseInsensitive("dictionary"), "DICTIONARY"));
//!
//! // 2. Compile the Dictionary into a MatcherPattern.
//! let matcher_pattern = dictionary.compile();
//!
//! // 3. Create a Tagger with the MatcherPattern and a CostStrategy.
//! let mut tagger = Tagger::new(&matcher_pattern, CostStrategy::default());
//!
//! // 4. Process symbols one by one.
//! for c in INPUT_TEXT.chars() {
//!     tagger.process(c);
//! }
//!
//! // 5. Finish tagging and examine the result.
//! let result = tagger.finish();
//! for (i, segment) in result.segments().iter().enumerate() {
//!     println!("segment[{i}], {segment}");
//!     for (j, term) in segment.terms().enumerate() {
//!         println!("  term[{j}]: {term}");
//!     }
//! }
//! ```

use std::cell::{OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use crate::cost::{Cost, CostStrategy};
use crate::matcher::{CandidateTermSet, Matcher, MatcherPattern, NodeRef, TermSet};

/// Tagger.
pub struct Tagger<'a, S, T> {
    pattern: &'a MatcherPattern<S, T>,
    cost_strategy: CostStrategy,
    best_path: SharedCandidatePath<'a>,
    open_paths: Vec<OpenPath<'a, S, T>>,
    symbol_counter: usize,
}

impl<'a, S, T> Tagger<'a, S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    /// Creates a new [`Tagger`] with a given [`MatcherPattern`] and the cost
    /// strategy.
    pub fn new(
        pattern: &'a MatcherPattern<S, T>,
        cost_strategy: CostStrategy,
    ) -> Self {
        Self {
            pattern,
            cost_strategy,
            best_path: CandidatePath::new_root().to_shared(),
            open_paths: Vec::with_capacity(128),
            symbol_counter: 0,
        }
    }

    /// Processes a given symbol.
    ///
    /// 1. Collects nodes, activated nodes, that accept the symbol in the
    ///    pattern.
    /// 2. Starts a fresh instance of the [`MatcherPattern`] as a new open path
    ///    that follows the current best path.
    /// 3. Updates the open paths with the activated nodes.
    /// 4. Updates the best path with the best one among the open paths plus
    ///    an insertion.
    /// 5. Prunes the open paths that are too expensive.
    /// 6. Appends the symbol to the inputs.
    pub fn process(&mut self, symbol: S) {
        let activated_nodes = self.pattern.collect_nodes_accepting_symbol(&symbol);
        self.open_paths.push(OpenPath::new(
            self.pattern.start(self.cost_strategy.clone()),
            self.symbol_counter,
            self.best_path.clone(),
        ));
        for open_path in self.open_paths.iter_mut() {
            open_path.update(&activated_nodes);
        }
        self.best_path = self
            .yield_candidate_paths()
            .chain([CandidatePath::new_filler(self.best_path.clone())])
            .min_by(|a, b| {
                a.cost(&self.cost_strategy)
                    .partial_cmp(&b.cost(&self.cost_strategy))
                    .expect("BUG: cost must be a valid number")
            })
            .expect("BUG: at least one candidate path must exist")
            .to_shared();
        let cutoff = self.calculate_cutoff();
        self.open_paths
            .retain(|path| path.minimum_cost(&self.cost_strategy) < cutoff);
        self.symbol_counter += 1;
    }

    /// Yields candidate paths from the open paths.
    fn yield_candidate_paths<'b>(&'b self) -> impl Iterator<Item = CandidatePath<'a>> + 'b {
        self.open_paths
            .iter()
            .flat_map(|path| {
                path.candidate_term_sets()
                    .into_iter()
                    .map(|term_set| CandidatePath::new_output(
                        term_set,
                        path.range.clone(),
                        path.parent().clone(),
                    ))
            })
    }

    /// Calculates the cutoff cost for pruning.
    #[inline]
    fn calculate_cutoff(&self) -> f64 {
        self.best_path.borrow().cost(&self.cost_strategy) + self.cost_strategy.cost_cutoff()
    }

    /// Finishes tagging and returns the result.
    pub fn finish(self) -> TaggerResult<'a, S, T> {
        TaggerResult {
            segments: self.best_path.borrow().collect_segments(self.pattern),
        }
    }
}

/// Result of tagging.
pub struct TaggerResult<'a, S, T> {
    segments: Vec<Segment<'a, S, T>>,
}

impl<'a, S, T> TaggerResult<'a, S, T> {
    /// Returns the segmented input.
    pub const fn segments(&self) -> &Vec<Segment<'a, S, T>> {
        &self.segments
    }
}

/// Segment of the input.
pub enum Segment<'a, S, T> {
    Filler(&'a MatcherPattern<S, T>, Range<usize>),
    TermSet(&'a MatcherPattern<S, T>, CandidateTermSet, Range<usize>),
}

impl<'a, S, T> Segment<'a, S, T> {
    /// Creates a new single filler segment.
    fn new_filler(matcher_pattern: &'a MatcherPattern<S, T>, start: usize) -> Self {
        Self::Filler(matcher_pattern, start..start + 1)
    }

    /// Creates a new segment that represents a term set.
    fn new_term_set(
        matcher_pattern: &'a MatcherPattern<S, T>,
        term_set: CandidateTermSet,
        range: Range<usize>,
    ) -> Self {
        Self::TermSet(matcher_pattern, term_set, range)
    }

    /// Returns if this segment is a filler.
    #[inline]
    pub fn is_filler(&self) -> bool {
        matches!(self, Self::Filler(_, _))
    }

    /// Iterates over terms in this segment.
    ///
    /// Returns an empty iterator if this segment is a filler.
    pub fn terms(&self) -> impl Iterator<Item = &T> {
        let (matcher_pattern, term_set) = match self {
            Self::Filler(matcher_pattern, _) => (*matcher_pattern, &TermSet::EMPTY),
            Self::TermSet(matcher_pattern, term_set, _) => (*matcher_pattern, &term_set.term_set),
        };
        matcher_pattern.shortest_terms_in_term_set(term_set)
            .expect("BUG: term_set must be valid in the matcher_pattern, because matcher_pattern is associated with this segment and term_set should have been produced by matcher_pattern. and an empty term set should always be safe")
    }

    /// Returns the cost of this segment.
    ///
    /// Returns `None` if this segment is a filler.
    pub fn cost(&self) -> Option<&Cost> {
        match self {
            Self::Filler(_, _) => None,
            Self::TermSet(_, term_set, _) => Some(&term_set.cost),
        }
    }

    /// Returns the range of this segment in the input.
    #[inline]
    pub fn range(&self) -> &Range<usize> {
        match self {
            Self::Filler(_, range) | Self::TermSet(_, _, range) => range,
        }
    }
}

impl<'a, S, T> std::fmt::Display for Segment<'a, S, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Self::Filler(_, range) => write!(f, "Filler({range:?})"),
            Self::TermSet(_, term_set, range) => write!(f, "TermSet({term_set:?}, {range:?})"),
        }
    }
}

/// Candidate path.
struct CandidatePath<'a> {
    /// Parent candidate path. `None` if this is the root.
    parent: Option<SharedCandidatePath<'a>>,
    node: CandidatePathNode,
    cached_cost: OnceCell<f64>,
}

impl<'a> CandidatePath<'a> {
    /// Creates a new root candidate path.
    fn new_root() -> Self {
        Self {
            parent: None,
            node: CandidatePathNode::new_root(),
            cached_cost: OnceCell::new(),
        }
    }

    /// Creates a new candidate path that represents a filler.
    fn new_filler(parent: SharedCandidatePath<'a>) -> Self {
        Self {
            parent: Some(parent),
            node: CandidatePathNode::new_filler(),
            cached_cost: OnceCell::new(),
        }
    }

    /// Creates a new candidate path that represents an output of a term set.
    fn new_output(
        term_set: CandidateTermSet,
        range: Range<usize>,
        parent: SharedCandidatePath<'a>,
    ) -> Self {
        Self {
            parent: Some(parent),
            node: CandidatePathNode::new_output(term_set, range),
            cached_cost: OnceCell::new(),
        }
    }

    /// Wraps this candidate path in a reference-counted cell:
    /// `Rc<RefCell<...>>`.
    fn to_shared(self) -> SharedCandidatePath<'a> {
        Rc::new(RefCell::new(self))
    }

    /// Returns the cost of this candidate path.
    fn cost(&self, cost_strategy: &CostStrategy) -> f64 {
        *self.cached_cost.get_or_init(|| {
            let parent_cost = if let Some(parent) = &self.parent {
                parent.borrow().cost(cost_strategy)
            } else {
                0.0f64
            };
            parent_cost + self.node.cost(cost_strategy) + cost_strategy.tagger_arc_cost()
        })
    }

    /// Collects the segments from this candidate path.
    fn collect_segments<S, T>(
        &self,
        matcher_pattern: &'a MatcherPattern<S, T>,
    ) -> Vec<Segment<'a, S, T>> {
        let segments = if let Some(parent) = &self.parent {
            parent.borrow().collect_segments(matcher_pattern)
        } else {
            vec![]
        };
        self.node.extend_segments(matcher_pattern, segments)
    }
}

/// Shared candidate path.
type SharedCandidatePath<'a> = Rc<RefCell<CandidatePath<'a>>>;

/// Node in a candidate path.
enum CandidatePathNode {
    Root,
    Filler,
    Output(CandidateTermSet, Range<usize>),
}

impl CandidatePathNode {
    /// Creates a new root candidate path node.
    const fn new_root() -> Self {
        Self::Root
    }

    /// Creates a new candidate path node that represents a filler.
    const fn new_filler() -> Self {
        Self::Filler
    }

    /// Creates a new candidate path node that represents an output of a term
    /// set.
    #[inline]
    fn new_output(term_set: CandidateTermSet, range: Range<usize>) -> Self {
        Self::Output(term_set, range)
    }

    /// Returns the cost of this candidate path node.
    fn cost(&self, cost_strategy: &CostStrategy) -> f64 {
        match self {
            // yes, filler itself has no cost
            // however, each filter node incur a filler cost
            Self::Root | Self::Filler => 0.0f64,
            Self::Output(term_set, _) => cost_strategy.project(&term_set.cost),
        }
    }

    /// Extends given segments with this candidate path node.
    fn extend_segments<'a, S, T>(
        &self,
        matcher_pattern: &'a MatcherPattern<S, T>,
        mut segments: Vec<Segment<'a, S, T>>,
    ) -> Vec<Segment<'a, S, T>> {
        match self {
            Self::Root => {},
            Self::Filler => match segments.last_mut() {
                Some(Segment::Filler(_, range)) => range.end += 1,
                Some(Segment::TermSet(_, _, range)) => {
                    let end = range.end;
                    segments.push(Segment::new_filler(matcher_pattern, end));
                }
                None => segments.push(Segment::new_filler(matcher_pattern, 0)),
            },
            Self::Output(term_set, range) => {
                segments.push(Segment::new_term_set(
                    matcher_pattern,
                    term_set.clone(),
                    range.clone(),
                ));
            }
        }
        segments
    }
}

/// Open path associated with a [`Matcher`].
struct OpenPath<'a, S, T> {
    parent: SharedCandidatePath<'a>,
    matcher: Matcher<'a, S, T>,
    range: Range<usize>,
}

impl<'a, S, T> OpenPath<'a, S, T>
where
    S: Clone + PartialEq,
    T: Clone,
{
    /// Creates a new open path.
    fn new(
        matcher: Matcher<'a, S, T>,
        start: usize,
        parent: SharedCandidatePath<'a>,
    ) -> Self {
        Self {
            parent,
            matcher,
            range: start..start,
        }
    }

    /// Returns the parent candidate path of this open path.
    #[inline]
    fn parent(&self) -> &SharedCandidatePath<'a> {
        &self.parent
    }

    /// Returns the minimum cost of this open path.
    fn minimum_cost(&self, cost_strategy: &CostStrategy) -> f64 {
        self.parent.borrow().cost(cost_strategy)
            + cost_strategy.project(self.matcher.minimum_cost())
    }

    /// Updates this open path with given activated nodes.
    fn update(&mut self, activated_nodes: &[NodeRef]) {
        self.matcher.update_paths_to_nodes(activated_nodes);
        self.range.end += 1;
    }

    /// Collects the candidate term sets from this open path.
    #[inline]
    fn candidate_term_sets(&self) -> impl Iterator<Item = CandidateTermSet> {
        self.matcher.candidate_term_sets()
    }
}
