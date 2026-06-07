//! Utilities for property testing.

use proptest::prelude::*;

/// Builds a strategy for generating two distinct random values.
pub fn distinct_2<S>(seed: S) -> impl Strategy<Value = (S::Value, S::Value)>
where
    S: Strategy + Clone,
    S::Value: PartialEq,
{
    (seed.clone(), seed)
        .prop_filter("Values must be distinct", |(v1, v2)| v1 != v2)
}

/// Builds a strategy for generating two ordered distinct random values.
pub fn ordered_distinct_2<S>(
    seed: S,
) -> impl Strategy<Value = (S::Value, S::Value)>
where
    S: Strategy + Clone,
    S::Value: Clone + PartialOrd,
{
    distinct_2(seed)
        .prop_flat_map(|(v1, v2)| Just(order((v1, v2))))
}

/// Orders a pair of values.
#[inline]
fn order<T>((v1, v2): (T, T)) -> (T, T)
where
    T: PartialOrd,
{
    if v1 > v2 {
        (v2, v1)
    } else {
        (v1, v2)
    }
}
