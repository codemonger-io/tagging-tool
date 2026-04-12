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
//! use term_tagger::cost::DefaultCostStrategy;
//! use term_tagger::dictionary::CharDictionary;
//! use term_tagger::matcher::MatcherPatternCompiler as _;
//!
//! // 1. Build a term dictionary.
//! let mut dictionary = CharDictionary::new();
//! dictionary.add_term("hello");
//! dictionary.add_term("world");
//!
//! // 2. Compile a matcher pattern from the dictionary.
//! let matcher_pattern = dictionary.compile();
//!
//! // 3. Start a matcher.
//! let mut matcher = matcher_pattern.start(DefaultCostStrategy::new());
//!
//! // 4. Process symbols one by one.
//! let input = "hallo, world!";
//! for symbol in input.chars() {
//!   matcher.process(symbol);
//!
//!   // 4-1. Examine the output candidates.
//!   let _ = matcher.output_candidates();
//! }
//! ```
//!
//! ### Starting a matcher with a context
//!
//! Matching mostly happens in a context.
//! Terms in English are often separated by spaces.
