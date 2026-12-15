//! Term dictionary.

use std::cmp::Ordering;
use std::collections::BTreeSet;

pub mod char;
pub mod compiler;
#[cfg(feature = "protobuf")]
pub(crate) mod proto;

/// Dictionary of terms.
///
/// `S` represents the type of symbols constituting terms.
///
/// `T` represents the type of tags associated with terms.
#[derive(Debug, Default)]
pub struct Dictionary<S, T> {
    // sorted in ascending order
    terms: BTreeSet<Term<S, T>>,
    // TODO: how about to apply term boundary constraints per dictionary?
    // adding constraints to individual terms might be too much.
}

impl<S, T> Dictionary<S, T>
where
    S: Ord,
    T: Ord,
{
    /// Adds a term to the dictionary.
    ///
    /// The resulting internal list of terms will be sorted in ascending order.
    ///
    /// Returns `true` if the term is added, `false` if the term is already in
    /// the dictionary.
    ///
    /// Terms with the same symbols but different tags are considered different
    /// terms.
    pub fn add_term(&mut self, term: impl IntoTerm<S, Tag = T>) -> bool {
        let term = term.into_term();
        self.terms.insert(term)
    }
}

/// Term in a dictionary.
///
/// `S` represents the type of symbols constituting a term.
///
/// `T` represents the type of the tag associated with a term.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Term<S, T = ()> {
    symbols: Vec<QuantifiedSymbol<S>>,

    /// Tag associated with the term.
    pub tag: T,
}

impl<S, T> Term<S, T> {
    /// Returns the length of the term in terms of the number of symbols.
    #[inline]
    pub fn len(&self) -> usize {
        self.symbols.len()
    }
}

impl<S, T> Ord for Term<S, T>
where
    S: Ord,
    T: Ord,
{
    #[inline]
    fn cmp(&self, other: &Term<S, T>) -> Ordering {
        match self.symbols.cmp(&other.symbols) {
            Ordering::Equal => self.tag.cmp(&other.tag),
            ord => ord,
        }
    }
}

impl<S, T> PartialOrd for Term<S, T>
where
    S: Ord,
    T: Ord,
{
    #[inline]
    fn partial_cmp(&self, other: &Term<S, T>) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Conversion into a [`Term`].
pub trait IntoTerm<S> {
    /// Tag type.
    type Tag;

    /// Converts into a [`Term`].
    fn into_term(self) -> Term<S, Self::Tag>;
}

impl<S, T> IntoTerm<S> for Term<S, T> {
    type Tag = T;

    #[inline]
    fn into_term(self) -> Term<S, Self::Tag> {
        self
    }
}

impl<S> IntoTerm<S> for Vec<S> {
    type Tag = ();

    #[inline]
    fn into_term(self) -> Term<S, Self::Tag> {
        Term {
            symbols: self
                .into_iter()
                .map(|s| QuantifiedSymbol::One(SymbolClass::Exact(s)))
                .collect(),
            tag: (),
        }
    }
}

/// Wrapper to tag a term with a given value.
///
/// `S` is supposed to be [`IntoTerm`].
///
/// `T` is the type of the tag.
pub struct WithTag<S, T>(pub S, pub T);

impl<S, T, ST, U> IntoTerm<ST> for WithTag<S, T>
where
    S: IntoTerm<ST, Tag = U>,
{
    type Tag = T;

    #[inline]
    fn into_term(self) -> Term<ST, Self::Tag> {
        let term = self.0.into_term();
        Term {
            symbols: term.symbols,
            tag: self.1,
        }
    }
}

/// Class of a symbol constituting a term.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolClass<S> {
    /// Exact symbol.
    Exact(S),
    /// Alternative symbols; e.g., a case-insensitive symbol.
    Alternative(S, S),
}

impl<S> SymbolClass<S>
where
    S: PartialEq,
{
    /// Returns if the symbol class contains a given symbol.
    #[inline]
    pub fn contains(&self, symbol: &S) -> bool {
        match self {
            Self::Exact(s) => s == symbol,
            Self::Alternative(s1, s2) => s1 == symbol || s2 == symbol,
        }
    }
}

impl<S> Ord for SymbolClass<S>
where
    S: Ord,
{
    #[inline]
    fn cmp(&self, other: &SymbolClass<S>) -> Ordering {
        use SymbolClass::*;
        match (self, other) {
            (Exact(s1), Exact(s2)) => s1.cmp(s2),
            (Exact(s1), Alternative(s2, _)) => match s1.cmp(s2) {
                Ordering::Equal => Ordering::Less,
                ord => ord,
            }
            (Alternative(s1, _), Exact(s2)) => match s1.cmp(s2) {
                Ordering::Equal => Ordering::Greater,
                ord => ord,
            }
            (Alternative(s1_0, s1_1), Alternative(s2_0, s2_1)) => {
                [s1_0, s1_1].cmp(&[s2_0, s2_1])
            }
        }
    }
}

impl<S> PartialOrd for SymbolClass<S>
where
    S: Ord,
{
    #[inline]
    fn partial_cmp(&self, other: &SymbolClass<S>) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Quantified symbol(s).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuantifiedSymbol<S> {
    /// Only one symbol.
    One(SymbolClass<S>),
    /// One or more symbols.
    OneOrMore(SymbolClass<S>),
}

impl<S> QuantifiedSymbol<S>
where
    S: PartialEq,
{
    /// Returns if the qunatified symbol contains a given symbol.
    #[inline]
    pub fn contains(&self, symbol: &S) -> bool {
        self.symbol_class().contains(symbol)
    }

    /// Returns the symbol class.
    #[inline]
    pub fn symbol_class(&self) -> &SymbolClass<S> {
        match self {
            Self::One(sc) | Self::OneOrMore(sc) => sc,
        }
    }
}

impl<S> Ord for QuantifiedSymbol<S>
where
    S: Ord,
{
    #[inline]
    fn cmp(&self, other: &QuantifiedSymbol<S>) -> Ordering {
        use QuantifiedSymbol::*;
        match (self, other) {
            (One(sc1), One(sc2)) => sc1.cmp(sc2),
            (One(sc1), OneOrMore(sc2)) => match sc1.cmp(sc2) {
                Ordering::Equal => Ordering::Less,
                ord => ord,
            }
            (OneOrMore(sc1), One(sc2)) => match sc1.cmp(sc2) {
                Ordering::Equal => Ordering::Greater,
                ord => ord,
            }
            (OneOrMore(sc1), OneOrMore(sc2)) => sc1.cmp(sc2),
        }
    }
}

impl<S> PartialOrd for QuantifiedSymbol<S>
where
    S: Ord,
{
    #[inline]
    fn partial_cmp(&self, other: &QuantifiedSymbol<S>) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// Generates arbitrary SymbolClass for property-based testing.
#[cfg(test)]
impl<S> proptest::arbitrary::Arbitrary for SymbolClass<S>
where
    S: proptest::arbitrary::Arbitrary + 'static,
{
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;

    fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
        use proptest::prelude::*;

        prop_oneof![
            any::<S>().prop_map(SymbolClass::Exact),
            any::<(S, S)>().prop_map(|(s1, s2)| SymbolClass::Alternative(s1, s2)),
        ].boxed()
    }
}

// Generates arbitrary QuantifiedSymbol for property-based testing.
#[cfg(test)]
impl<S> proptest::arbitrary::Arbitrary for QuantifiedSymbol<S>
where
    S: proptest::arbitrary::Arbitrary + 'static,
{
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;

    fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
        use proptest::prelude::*;

        prop_oneof![
            any::<SymbolClass<S>>().prop_map(QuantifiedSymbol::One),
            any::<SymbolClass<S>>().prop_map(QuantifiedSymbol::OneOrMore),
        ].boxed()
    }
}

// Generates arbitrary Term for property-based testing.
#[cfg(test)]
impl<S, T> proptest::arbitrary::Arbitrary for Term<S, T>
where
    S: proptest::arbitrary::Arbitrary + 'static,
    T: proptest::arbitrary::Arbitrary + 'static,
{
    type Parameters = ();
    type Strategy = proptest::strategy::BoxedStrategy<Self>;

    fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
        use proptest::prelude::*;

        (
            prop::collection::vec(any::<QuantifiedSymbol<S>>(), 1..10),
            any::<T>(),
        )
            .prop_map(|(symbols, tag)| Self {
                symbols,
                tag,
            })
            .boxed()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn two_distinct_values<T>() -> impl Strategy<Value = (T, T)>
    where
        T: Arbitrary + PartialEq,
    {
        (any::<T>(), any::<T>())
            .prop_filter("Values must be distinct", |(v1, v2)| v1 != v2)
    }

    fn three_distinct_values<T>() -> impl Strategy<Value = (T, T, T)>
    where
        T: Arbitrary + Clone + PartialEq,
    {
        (any::<T>(), any::<T>(), any::<T>())
            .prop_filter(
                "Values must be distinct",
                |(v1, v2, v3)| v1 != v2 && v1 != v3 && v2 != v3,
            )
    }

    // Generates two distinct values (v1, v2) such that v1 < v2.
    fn two_ordered_values<T>() -> impl Strategy<Value = (T, T)>
    where
        T: Arbitrary + Clone + PartialEq + PartialOrd,
    {
        two_distinct_values::<T>()
            .prop_flat_map(|(v1, v2)| Just(order((v1, v2))))
    }

    // Generates three distinct values (v1, v2, v3) such that v1 < v2 < v3.
    fn three_ordered_values<T>() -> impl Strategy<Value = (T, T, T)>
    where
        T: Arbitrary + Clone + PartialEq + PartialOrd,
    {
        three_distinct_values::<T>()
            .prop_flat_map(|(v1, v2, v3)| {
                let (v1, v2) = order((v1, v2));
                let (v2, v3) = order((v2, v3));
                let (v1, v2) = order((v1, v2));
                Just((v1, v2, v3))
            })
    }

    #[inline]
    fn order<T>((v1, v2): (T, T)) -> (T, T)
    where
        T: PartialOrd,
    {
        if v1 < v2 {
            (v1, v2)
        } else {
            (v2, v1)
        }
    }

    // generates two or more (up to 10) sorted terms.
    fn sorted_terms() -> impl Strategy<Value = Vec<Term<char>>> {
        use QuantifiedSymbol::*;
        use SymbolClass::*;
        let terms = vec![
            Term {
                symbols: vec![
                    One(Exact('A')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Exact('A')),
                    One(Exact('B')),
                    One(Exact('C')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Exact('A')),
                    One(Exact('B')),
                    OneOrMore(Exact('C')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Alternative('A', 'a')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Exact('B')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Exact('B')),
                    One(Exact('C')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    OneOrMore(Exact('B')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    OneOrMore(Exact('B')),
                    OneOrMore(Exact('C')),
                    OneOrMore(Exact('D')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    OneOrMore(Alternative('B', 'b')),
                ],
                tag: (),
            },
            Term {
                symbols: vec![
                    One(Exact('Z')),
                ],
                tag: (),
            },
        ];
        let len = terms.len();
        assert!(
            terms
                .iter()
                .zip(terms.iter().skip(1))
                .all(|(t1, t2)| t1 < t2),
        );
        prop::sample::subsequence(terms, 2..=len)
    }

    proptest! {
        #[test]
        fn test_dictionary_add_terms_without_tags(
            terms in sorted_terms().prop_shuffle(),
        ) {
            let mut dictionary = Dictionary::<char, ()>::default();
            for term in terms.iter() {
                assert!(dictionary.add_term(term.clone()));
            }

            // all the terms should be in the dictionary in ascending order.
            assert_eq!(dictionary.terms.len(), terms.len());
            for term in terms.iter() {
                assert!(dictionary.terms.contains(term));
            }
            assert!(
                dictionary
                    .terms
                    .iter()
                    .zip(dictionary.terms.iter().skip(1))
                    .all(|(t1, t2)| t1 < t2),
            );

            // duplicate terms should not be added.
            for term in terms.iter() {
                assert!(!dictionary.add_term(term.clone()));
            }
            assert_eq!(dictionary.terms.len(), terms.len());
            for term in terms.iter() {
                assert!(dictionary.terms.contains(term));
            }
            assert!(
                dictionary
                    .terms
                    .iter()
                    .zip(dictionary.terms.iter().skip(1))
                    .all(|(t1, t2)| t1 < t2),
            );
        }

        #[test]
        fn test_dictionary_add_terms_with_tags(
            terms in sorted_terms().prop_shuffle(),
            (tag1, tag2) in two_distinct_values::<u128>(),
        ) {
            let mut dictionary = Dictionary::<char, u128>::default();
            for term in terms.iter() {
                let tagged_term = Term {
                    symbols: term.symbols.clone(),
                    tag: tag1,
                };
                assert!(dictionary.add_term(tagged_term));
            }
            assert_eq!(dictionary.terms.len(), terms.len());
            // terms with the same symbols but different tags should be able to
            // be added.
            for term in terms.iter() {
                let tagged_term = Term {
                    symbols: term.symbols.clone(),
                    tag: tag2,
                };
                assert!(dictionary.add_term(tagged_term));
            }

            // all the terms should be in the dictionary in ascending order.
            assert_eq!(dictionary.terms.len(), terms.len() * 2);
            for term in terms.iter() {
                assert!(dictionary.terms.contains(&Term {
                    symbols: term.symbols.clone(),
                    tag: tag1,
                }));
                assert!(dictionary.terms.contains(&Term {
                    symbols: term.symbols.clone(),
                    tag: tag2,
                }));
            }
            assert!(
                dictionary
                    .terms
                    .iter()
                    .zip(dictionary.terms.iter().skip(1))
                    .all(|(t1, t2)| t1 < t2),
            );
        }

        #[test]
        fn test_term_len(
            ss in prop::collection::vec(any::<QuantifiedSymbol<char>>(), 0..10),
            tag in any::<u128>(),
        ) {
            assert_eq!(Term { symbols: ss.clone(), tag: () }.len(), ss.len());
            assert_eq!(Term { symbols: ss.clone(), tag }.len(), ss.len());
        }

        #[test]
        fn test_compare_terms(
            ss1 in prop::collection::vec(any::<QuantifiedSymbol<char>>(), 0..10),
            ss2 in prop::collection::vec(any::<QuantifiedSymbol<char>>(), 0..10),
            (v1, v2) in two_ordered_values::<u128>(),
        ) {
            prop_assume!(ss1 != ss2);
            let (ss1, ss2) = order((ss1, ss2));
            let t1 = Term { symbols: ss1.clone(), tag: v1 };
            let t2 = Term { symbols: ss1.clone(), tag: v2 };
            let t3 = Term { symbols: ss2.clone(), tag: v1 };
            assert!(t1 == t1);
            assert!(t1 != t2);
            assert!(t1 < t2);
            assert!(t2 > t1);
            assert!(t1 < t3);
            assert!(t3 > t1);
            assert!(t2 < t3);
            assert!(t3 > t2);

            let t1 = Term { symbols: ss1, tag: () };
            let t2 = Term { symbols: ss2, tag: () };
            assert!(t1 == t1);
            assert!(t1 != t2);
            assert!(t1 < t2);
            assert!(t2 > t1);
        }

        #[test]
        fn test_with_tag_into_term(
            ss in prop::collection::vec(any::<QuantifiedSymbol<char>>(), 0..5),
            t1 in any::<u128>(),
            t2 in "[a-zA-Z]{1,3}",
        ) {
            let tagged = WithTag(
                Term {
                    symbols: ss.clone(),
                    tag: (),
                },
                t1,
            ).into_term();
            assert_eq!(tagged.symbols, ss);
            assert_eq!(tagged.tag, t1);
            let tagged = WithTag(tagged, t2.clone()).into_term();
            assert_eq!(tagged.symbols, ss);
            assert_eq!(tagged.tag, t2);
            let tagged = WithTag(tagged, ()).into_term();
            assert_eq!(tagged.symbols, ss);
            assert_eq!(tagged.tag, ());
        }

        #[test]
        fn test_exact_symbol_class_contains(c in any::<char>()) {
            assert!(SymbolClass::Exact(c).contains(&c));
        }

        #[test]
        fn test_exact_symbol_class_not_contains((c1, c2) in two_distinct_values::<char>()) {
            assert!(!SymbolClass::Exact(c1).contains(&c2));
            assert!(!SymbolClass::Exact(c2).contains(&c1));
        }

        #[test]
        fn test_alternative_symbol_class_contains(
            c1 in any::<char>(),
            c2 in any::<char>(),
        ) {
            let sc = SymbolClass::Alternative(c1, c2);
            assert!(sc.contains(&c1));
            assert!(sc.contains(&c2));
        }

        #[test]
        fn test_alternative_symbol_class_not_contains(
            (c1, c2, c3) in three_distinct_values::<char>(),
        ) {
            assert!(!SymbolClass::Alternative(c1, c2).contains(&c3));
        }

        #[test]
        fn test_compare_exact_symbol_classes(
            (c1, c2) in two_ordered_values::<char>(),
        ) {
            assert!(SymbolClass::Exact(c1) == SymbolClass::Exact(c1));
            assert!(SymbolClass::Exact(c1) != SymbolClass::Exact(c2));
            assert!(SymbolClass::Exact(c1) < SymbolClass::Exact(c2));
            assert!(SymbolClass::Exact(c2) > SymbolClass::Exact(c1));
        }

        #[test]
        fn test_compare_alternative_symbol_classes(
            (c1, c2, c3) in three_ordered_values::<char>(),
        ) {
            use SymbolClass::*;
            assert!(Alternative(c1, c2) == Alternative(c1, c2));
            assert!(Alternative(c1, c2) != Alternative(c2, c1));
            assert!(Alternative(c1, c2) < Alternative(c2, c1));
            assert!(Alternative(c1, c2) < Alternative(c1, c3));
            assert!(Alternative(c2, c1) > Alternative(c1, c2));
            assert!(Alternative(c1, c3) > Alternative(c1, c2));
        }

        #[test]
        fn test_compare_exact_and_alternative_symbol_classes(
            (c1, c2, c3) in three_ordered_values::<char>(),
        ) {
            use SymbolClass::*;
            assert!(Exact(c1) != Alternative(c1, c2));
            assert!(Alternative(c1, c2) != Exact(c1));
            assert!(Exact(c1) < Alternative(c2, c3));
            assert!(Alternative(c2, c3) > Exact(c1));
            assert!(Exact(c2) < Alternative(c2, c3));
            assert!(Exact(c2) < Alternative(c2, c1));
            assert!(Alternative(c2, c3) > Exact(c2));
            assert!(Alternative(c2, c1) > Exact(c2));
        }

        #[test]
        fn test_compare_quantified_symbols((c1, c2) in two_ordered_values::<char>()) {
            use QuantifiedSymbol::*;
            use SymbolClass::*;
            assert!(One(Exact(c1)) == One(Exact(c1)));
            assert!(One(Exact(c1)) != One(Exact(c2)));
            assert!(OneOrMore(Exact(c1)) == OneOrMore(Exact(c1)));
            assert!(OneOrMore(Exact(c1)) != OneOrMore(Exact(c2)));
            assert!(One(Exact(c1)) != OneOrMore(Exact(c1)));
            assert!(OneOrMore(Exact(c1)) != One(Exact(c1)));
            assert!(One(Exact(c1)) < One(Exact(c2)));
            assert!(One(Exact(c2)) > One(Exact(c1)));
            assert!(One(Exact(c1)) < OneOrMore(Exact(c1)));
            assert!(OneOrMore(Exact(c1)) > One(Exact(c1)));
            assert!(OneOrMore(Exact(c1)) < One(Exact(c2)));
            assert!(One(Exact(c2)) > OneOrMore(Exact(c1)));
            assert!(OneOrMore(Exact(c1)) < OneOrMore(Exact(c2)));
            assert!(OneOrMore(Exact(c2)) > OneOrMore(Exact(c1)));
        }
    }
}
