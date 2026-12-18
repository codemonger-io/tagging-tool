//! Cost of matching.

use std::ops::Add;

/// Cost of matching.
///
/// `Cost` is contextual.
///
/// To calculate a new `Cost` from an existing one, use [`CostDelta`].
///
/// ## Cost accumulation rules
///
/// All the rules won't affect an infinite `Cost`; see [`Cost::is_infinity`].
///
/// ### CostDelta::Insertions
///
/// Pending insertions accumulate in `pending_insertions` and
/// `consecutive_errors`.
///
/// Insertions immediately following pending deletions are counted as
/// `substitutions`:
/// 1. The smaller of `pending_deletions` and new insertions are added to
///    `substitutions`.
/// 2. The remaining insertions after subtracting the new substitutions are
///    added to `pending_insertions` and `consecutive_errors`.
/// 3. The remaining deletions after subtracting the new substitutions are
///    added to `pending_deletions`.
///
/// `max_consecutive_errors` remembers the maximum value of
/// `consecutive_errors`.
///
/// `Insertions(0)` has no effect.
///
/// ### CostDelta::Deletions
///
/// Pending deletions accumulate in `pending_deletions` and
/// `consecutive_errors`.
///
/// Deletions immediately following pending insertions are counted as
/// `substitutions`:
/// 1. The smaller of `pending_insertions` and new deletions is added to
///    `substitutions`.
/// 2. The remaining deletions after subtracting the new substitutions are
///    added to `pending_deletions` and `consecutive_errors`.
/// 3. The remaining insertions after subtracting the new substitutions are
///    added to `pending_insertions`.
///
/// `max_consecutive_errors` remembers the maximum value of
/// `consecutive_errors`.
///
/// `Deletions(0)` has no effect.
///
/// ### CostDelta::Truncations
///
/// Truncations immediately following pending insertions are counted as
/// `substitutions`:
/// 1. The smaller of `pending_insertions` and truncations is added to
///    `substitutions`.
/// 2. The remaining truncations after subtracting the new substitutions are
///    added to `truncations` and `consecutive_errors`.
/// 3. The remaining insertions after subtracting the new substitutions are
///    added to `insertions`.
///
/// Pending deletions immediately followed by truncations are counted as
/// `truncations`, not `deletions`.
///
/// `max_consecutive_errors` remembers the maximum value of
/// `consecutive_errors`.
///
/// As [`CostDelta::Truncations`] is conclusive, the following fields are reset
/// to zero after updating other fields:
/// - `pending_insertions`
/// - `pending_deletions`
/// - `consecutive_errors`
///
/// ### CostDelta::Match
///
/// `Match` is conclusive.
///
/// `pending_insertions` and `pending_deletions` are added to
/// `insertions` and `deletions`, respectively.
///
/// As [`CostDelta::Match`] is conclusive, the following fields are reset to
/// zero after updating other fields:
/// - `pending_insertions`
/// - `pending_deletions`
/// - `consecutive_errors`
///
/// `max_consecutive_errors` won't be affected.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pending_insertions: usize,
    insertions: usize,
    pending_deletions: usize,
    deletions: usize,
    substitutions: usize,
    truncations: usize,
    consecutive_errors: usize,
    max_consecutive_errors: usize,
}

impl Cost {
    /// Infinite cost.
    pub const INFINITY: Self = Self {
        pending_insertions: usize::MAX,
        insertions: usize::MAX,
        pending_deletions: usize::MAX,
        deletions: usize::MAX,
        substitutions: usize::MAX,
        truncations: usize::MAX,
        consecutive_errors: usize::MAX,
        max_consecutive_errors: usize::MAX,
    };

    /// Number of errors.
    ///
    /// Sum of insertions, deletions, substitutions, truncations, pending
    /// insertions, and pending deletions.
    pub const fn errors(&self) -> usize {
        self.deletions
            .saturating_add(self.insertions)
            .saturating_add(self.substitutions)
            .saturating_add(self.truncations)
            .saturating_add(self.pending_insertions)
            .saturating_add(self.pending_deletions)
    }

    /// Number of deletions including pending ones.
    pub const fn deletions(&self) -> usize {
        self.deletions.saturating_add(self.pending_deletions)
    }

    /// Number of insertions including pending ones.
    pub const fn insertions(&self) -> usize {
        self.insertions.saturating_add(self.pending_insertions)
    }

    /// Number of substitutions.
    pub const fn substitutions(&self) -> usize {
        self.substitutions
    }

    /// Number of truncations.
    pub const fn truncations(&self) -> usize {
        self.truncations
    }

    /// Returns if the cost is infinite.
    pub const fn is_infinity(&self) -> bool {
        self.errors() == usize::MAX
    }
}

impl Add<CostDelta> for Cost {
    type Output = Self;

    fn add(self, delta: CostDelta) -> Self {
        if &self == &Self::INFINITY {
            return self
        }
        match delta {
            CostDelta::Match => Self {
                pending_insertions: 0,
                insertions: self.insertions.saturating_add(self.pending_insertions),
                pending_deletions: 0,
                deletions: self.deletions.saturating_add(self.pending_deletions),
                consecutive_errors: 0,
                ..self
            },
            CostDelta::Deletions(n) => {
                let substitutions = n.min(self.pending_insertions);
                let deletions = n - substitutions;
                let consecutive_errors = self.consecutive_errors.saturating_add(deletions);
                Self {
                    pending_deletions: self.pending_deletions.saturating_add(deletions),
                    pending_insertions: self
                        .pending_insertions
                        .checked_sub(substitutions)
                        .expect("BUG: pending_insertions must be ≥ substitutions"),
                    substitutions: self.substitutions.saturating_add(substitutions),
                    consecutive_errors,
                    max_consecutive_errors: self.max_consecutive_errors.max(consecutive_errors),
                    ..self
                }
            }
            CostDelta::Insertions(n) => {
                let substitutions = n.min(self.pending_deletions);
                let insertions = n - substitutions;
                let consecutive_errors = self.consecutive_errors.saturating_add(insertions);
                Self {
                    pending_insertions: self.pending_insertions.saturating_add(insertions),
                    pending_deletions: self
                        .pending_deletions
                        .checked_sub(substitutions)
                        .expect("BUG: pending_deletions must be ≥ substitutions"),
                    substitutions: self.substitutions.saturating_add(substitutions),
                    consecutive_errors,
                    max_consecutive_errors: self.max_consecutive_errors.max(consecutive_errors),
                    ..self
                }
            }
            CostDelta::Truncations(n) => {
                let substitutions = n.min(self.pending_insertions);
                let insertions = self
                    .pending_insertions
                    .checked_sub(substitutions)
                    .expect("BUG: pending_insertions must be ≥ substitutions");
                let truncations = n - substitutions;
                let consecutive_errors = self.consecutive_errors.saturating_add(truncations);
                Self {
                    pending_insertions: 0,
                    insertions: self.insertions.saturating_add(insertions),
                    pending_deletions: 0,
                    substitutions: self.substitutions.saturating_add(substitutions),
                    truncations: self
                        .truncations
                        .saturating_add(truncations)
                        .saturating_add(self.pending_deletions),
                    consecutive_errors: 0,
                    max_consecutive_errors: self.max_consecutive_errors.max(consecutive_errors),
                    ..self
                }
            }
        }
    }
}

/// Delta to add to a [`Cost`].
#[derive(Clone, Copy, Debug)]
pub enum CostDelta {
    /// Match.
    Match,
    /// Deletions.
    Deletions(usize),
    /// Insertions.
    Insertions(usize),
    /// Truncations.
    Truncations(usize),
}

/// Cost strategy.
#[derive(Clone, Debug)]
pub struct CostStrategy {
    /// Maximum number of consecutive errors.
    ///
    /// [`Cost`] that has consecutive errors more than this value will be
    /// evaluated as infinite cost (`f64::INFINITY`).
    pub max_consecutive_errors: usize,
    /// Arc cost for the tagger.
    pub tagger_arc_cost: f64,
}

impl CostStrategy {
    pub fn with_max_consecutive_errors(max_consecutive_errors: usize) -> Self {
        Self {
            max_consecutive_errors,
            tagger_arc_cost: Self::DEFAULT_TAGGER_ARC_COST,
        }
    }
}

impl Default for CostStrategy {
    fn default() -> Self {
        Self {
            max_consecutive_errors: Self::DEFAULT_MAX_CONSECUTIVE_ERRORS,
            tagger_arc_cost: Self::DEFAULT_TAGGER_ARC_COST,
        }
    }
}

impl CostStrategy {
    /// Default maximum number of consecutive errors.
    ///
    /// The number `3` is chosen to tolerate three errors to allow a
    /// substitution of an article *a* with *the* in English.
    pub const DEFAULT_MAX_CONSECUTIVE_ERRORS: usize = 3;

    /// Default arc cost for the tagger.
    ///
    /// The value was chosen so that the tagger tolerates:
    /// 1. no insertion or substitution in a 3-letter term
    /// 2. up to one insertion or substitution in a 4-letter term
    /// 3. up to two insertions or substitutions in a 7-letter term
    /// 4. up to three insertions or substitutions in a 11-letter term
    ///
    /// Suppose the arc cost is `a`.
    /// An `N`-letter term is represented by `N` distinct symbols and `N - 1`
    /// arcs if there is no match.
    /// If any term has `k` insertions, the cost will be `k`.
    /// If `N`-letter term has `k` insertions, the input is consisted of
    /// `N + k` symbols.
    /// So the total arc cost is `a * (N - 1 + k)`.
    /// To satisfy the conditions above, `a` must be:
    ///
    /// 1. `a*(N-1+k) < k`
    ///    → `a < k/(N-1+k)` for `N=3` and `k=1`
    ///    → `a < 1/3`
    ///    → `a < 0.333...`
    ///
    /// 2. `k < a*(N-1+k)`
    ///    → `k/(N-1+k) < a` for `N=4` and `k=1`
    ///    → `1/4 < a`
    ///    → `0.25 < a`
    ///
    ///    `a*(N-1+k) < k`
    ///    → `a < k/(N-1+k)` for `N=4` and `k=2`
    ///    → `a < 2/5`
    ///    → `a < 0.4`
    ///
    /// 3. `k/(N-1+k) < a` for `N=7` and `k=2`
    ///    → `2/8 < a`
    ///    → `1/4 < a`
    ///    → `0.25 < a`
    ///
    ///    `a < k/(N-1+k)` for `N=7` and `k=3`
    ///    → `a < 3/9`
    ///    → `a < 1/3`
    ///    → `a < 0.333...`
    ///
    /// 4. `a < k/(N-1+k)` for `N=11` and `k=4`
    ///    → `a < 4/14`
    ///    → `a < 0.2857...`
    ///
    ///    `k/(N-1+k) < a` for `N=11` and `k=3`
    ///    → `3/13 < a`
    ///    → `0.2307... < a`
    ///
    /// The value `0.28125` satisfies all the above conditions.
    /// (Also exactly represented by a binary floating-point number.)
    ///
    /// You can calculate the number of tolerated insertions (`k`) in an
    /// `N`-letter term with:
    ///
    /// ```notrust
    /// k = floor(k') where
    /// k' = a * (N - 1 + k')
    /// k' = a * (N - 1) + a * k'
    /// (1 - a) * k' = a * (N - 1)
    /// k' = (a * (N - 1)) / (1 - a)
    /// a = 0.28125
    /// ```
    pub const DEFAULT_TAGGER_ARC_COST: f64 = 0.28125;

    /// Projects a given [`Cost`] to a scalar value.
    #[inline]
    pub fn project(&self, cost: &Cost) -> f64 {
        cost.errors() as f64
    }

    /// Cost cutoff relative to a base minimum cost.
    pub const fn cost_cutoff(&self) -> f64 {
        self.max_consecutive_errors as f64
    }

    /// Returns the number of hops before stopping the ancestry check of
    /// matcher nodes.
    pub const fn max_ancestry_hops(&self) -> usize {
        self.max_consecutive_errors + 1
    }

    /// Returns the arc cost for the tagger.
    ///
    /// This controls the tagger's preference for fillers over actual matches.
    ///
    /// If this cost is zero, the tagger won't produce any match.
    ///
    /// The higher this cost is, the more likely the tagger will produce too
    /// speculative matches that represent only a small portion of the input
    /// text.
    pub const fn tagger_arc_cost(&self) -> f64 {
        self.tagger_arc_cost
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    // Arbitrary Cost.
    impl Arbitrary for Cost {
        type Parameters = ();
        type Strategy = BoxedStrategy<Self>;

        fn arbitrary_with(_: Self::Parameters) -> Self::Strategy {
            (
                any::<usize>(), // pending_insertions
                any::<usize>(), // insertions
                any::<usize>(), // pending_deletions
                any::<usize>(), // deletions
                any::<usize>(), // substitutions
                any::<usize>(), // truncations
                any::<usize>(), // consecutive_errors
                any::<usize>(), // max_consecutive_errors
            ).prop_map(
                |(
                    pending_insertions,
                    insertions,
                    pending_deletions,
                    deletions,
                    substitutions,
                    truncations,
                    consecutive_errors,
                    max_consecutive_errors,
                )| {
                    // consecutive_errors must be ≥:
                    // - pending_insertions
                    // - pending_deletions
                    let consecutive_errors = consecutive_errors
                        .max(pending_insertions)
                        .max(pending_deletions);
                    // max_consecutive_errors must be ≥ consecutive_errors
                    let max_consecutive_errors = max_consecutive_errors
                        .max(consecutive_errors);
                    // either pending_insertions or pending_deletions
                    // should be zero, though does not enforce it here
                    Self {
                        pending_insertions,
                        insertions,
                        pending_deletions,
                        deletions,
                        substitutions,
                        truncations,
                        consecutive_errors,
                        max_consecutive_errors,
                    }
                },
            ).boxed()
        }
    }

    #[test]
    fn test_cost_infinity() {
        let cost = Cost::INFINITY;
        assert!(cost.is_infinity());
        assert_eq!(cost.errors(), usize::MAX);
    }

    #[test]
    fn test_add_cost_delta_deletions() {
        // default → new deletions
        let cost = Cost::default();
        let cost = cost + CostDelta::Deletions(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 2);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 2);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 2);
        assert!(!cost.is_infinity());
        // more deletions
        let cost = cost + CostDelta::Deletions(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 3);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // pending insertions → new deletions → substitutions
        // - pending insertions < new deletions
        let cost = Cost {
            pending_insertions: 2,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 2,
            max_consecutive_errors: 2,
        };
        let cost = cost + CostDelta::Deletions(3);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 1);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // - pending insertions = new deletions
        let cost = Cost {
            pending_insertions: 1,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Deletions(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 1);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 1);
        assert_eq!(cost.max_consecutive_errors, 1);
        assert_eq!(cost.errors(), 1);
        assert!(!cost.is_infinity());
        // - pending insertions > new deletions
        let cost = Cost {
            pending_insertions: 3,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Deletions(2);
        assert_eq!(cost.pending_insertions, 1);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // non-zero base substitutions
        let cost = Cost {
            pending_insertions: 2,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 1,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Deletions(1);
        assert_eq!(cost.pending_insertions, 1);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // insertions, deletions, and truncations should not matter
        let cost = Cost {
            pending_insertions: 0,
            insertions: 1,
            pending_deletions: 0,
            deletions: 2,
            substitutions: 0,
            truncations: 3,
            consecutive_errors: 0,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Deletions(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 1);
        assert_eq!(cost.pending_deletions, 1);
        assert_eq!(cost.deletions, 2);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 3);
        assert_eq!(cost.consecutive_errors, 1);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 7);
        assert!(!cost.is_infinity());
    }

    #[test]
    fn test_add_cost_delta_insertions() {
        // default → new insertions
        let cost = Cost::default();
        let cost = cost + CostDelta::Insertions(2);
        assert_eq!(cost.pending_insertions, 2);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 2);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 2);
        assert!(!cost.is_infinity());
        // more insertions
        let cost = cost + CostDelta::Insertions(1);
        assert_eq!(cost.pending_insertions, 3);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // pending deletions → new insertions → substitutions
        // - pending deletions < new insertions
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 2,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 2,
            max_consecutive_errors: 2,
        };
        let cost = cost + CostDelta::Insertions(3);
        assert_eq!(cost.pending_insertions, 1);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // - pending deletions = new insertions
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 1,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Insertions(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 1);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 1);
        assert_eq!(cost.max_consecutive_errors, 1);
        assert_eq!(cost.errors(), 1);
        assert!(!cost.is_infinity());
        // - pending deletions > new insertions
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 3,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Insertions(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 1);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // non-zero base substitutions
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 2,
            deletions: 0,
            substitutions: 1,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Insertions(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 1);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 3);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // insertions, deletions, and truncations should not matter
        let cost = Cost {
            pending_insertions: 0,
            insertions: 1,
            pending_deletions: 0,
            deletions: 2,
            substitutions: 0,
            truncations: 3,
            consecutive_errors: 0,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Insertions(1);
        assert_eq!(cost.pending_insertions, 1);
        assert_eq!(cost.insertions, 1);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 2);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 3);
        assert_eq!(cost.consecutive_errors, 1);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 7);
        assert!(!cost.is_infinity());
    }

    #[test]
    fn test_add_cost_delta_truncations() {
        // default → new truncations
        let cost = Cost::default();
        let cost = cost + CostDelta::Truncations(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 2);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 2);
        assert!(!cost.is_infinity());
        // more truncations
        let cost = cost + CostDelta::Truncations(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 3);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());

        // pending insertions → truncations → substitutions
        // - pending insertions < truncations
        let cost = Cost {
            pending_insertions: 2,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 2,
            max_consecutive_errors: 2,
        };
        let cost = cost + CostDelta::Truncations(3);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 1);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // - pending insertions = truncations
        let cost = Cost {
            pending_insertions: 1,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Truncations(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 1);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 1);
        assert_eq!(cost.errors(), 1);
        assert!(!cost.is_infinity());
        // - pending insertions > truncations → insertions + substitutions
        let cost = Cost {
            pending_insertions: 3,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Truncations(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 1);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 2);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // - truncations may be zero
        let cost = Cost {
            pending_insertions: 3,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Truncations(0);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 3);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // non-zero base substitutions
        let cost = Cost {
            pending_insertions: 1,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 2,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Truncations(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 3);
        assert_eq!(cost.truncations, 1);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 4);
        assert!(!cost.is_infinity());
        // non-zero base insertions
        let cost = Cost {
            pending_insertions: 3,
            insertions: 2,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Truncations(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 4);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 1);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 5);
        assert!(!cost.is_infinity());

        // pending deletions → truncations → extended truncations
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 3,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Truncations(1);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 4);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 4);
        assert_eq!(cost.errors(), 4);
        assert!(!cost.is_infinity());
        // - truncations may be zero
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 3,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 3,
            max_consecutive_errors: 3,
        };
        let cost = cost + CostDelta::Truncations(0);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 3);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
        // deletions should not matter
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 1,
            deletions: 2,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Truncations(2);
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 2);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 3);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 3);
        assert_eq!(cost.errors(), 5);
        assert!(!cost.is_infinity());
    }

    #[test]
    fn test_add_cost_delta_match() {
        // default → match
        let cost = Cost::default();
        let cost = cost + CostDelta::Match;
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 0);
        assert_eq!(cost.errors(), 0);
        assert!(!cost.is_infinity());

        // pending insertions → match → insertions
        let cost = Cost {
            pending_insertions: 2,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 2,
            max_consecutive_errors: 2,
        };
        let cost = cost + CostDelta::Match;
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 2);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 2);
        assert!(!cost.is_infinity());

        // pending deletions → match → deletions
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 1,
            deletions: 0,
            substitutions: 0,
            truncations: 0,
            consecutive_errors: 1,
            max_consecutive_errors: 1,
        };
        let cost = cost + CostDelta::Match;
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 1);
        assert_eq!(cost.substitutions, 0);
        assert_eq!(cost.truncations, 0);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 1);
        assert_eq!(cost.errors(), 1);
        assert!(!cost.is_infinity());

        // substitutions, and truncations should not matter
        let cost = Cost {
            pending_insertions: 0,
            insertions: 0,
            pending_deletions: 0,
            deletions: 0,
            substitutions: 1,
            truncations: 2,
            consecutive_errors: 2,
            max_consecutive_errors: 2,
        };
        let cost = cost + CostDelta::Match;
        assert_eq!(cost.pending_insertions, 0);
        assert_eq!(cost.insertions, 0);
        assert_eq!(cost.pending_deletions, 0);
        assert_eq!(cost.deletions, 0);
        assert_eq!(cost.substitutions, 1);
        assert_eq!(cost.truncations, 2);
        assert_eq!(cost.consecutive_errors, 0);
        assert_eq!(cost.max_consecutive_errors, 2);
        assert_eq!(cost.errors(), 3);
        assert!(!cost.is_infinity());
    }

    proptest! {
        #[test]
        fn test_add_cost_delta_to_infinity(n in any::<usize>()) {
            assert_eq!(Cost::INFINITY + CostDelta::Insertions(n), Cost::INFINITY);
            assert_eq!(Cost::INFINITY + CostDelta::Deletions(n), Cost::INFINITY);
            assert_eq!(Cost::INFINITY + CostDelta::Truncations(n), Cost::INFINITY);
            assert_eq!(Cost::INFINITY + CostDelta::Match, Cost::INFINITY);
        }

        #[test]
        fn test_add_cost_delta_should_no_overflow(
            cost in any::<Cost>(),
            n in any::<usize>(),
        ) {
            _ = cost + CostDelta::Deletions(n);
            _ = cost + CostDelta::Insertions(n);
            _ = cost + CostDelta::Truncations(n);
            _ = cost + CostDelta::Match;
        }

        #[test]
        fn test_add_cost_delta_deletions_of_zero_should_not_change_cost(cost in any::<Cost>()) {
            let cost_after = cost + CostDelta::Deletions(0);
            assert_eq!(cost_after, cost);
        }

        #[test]
        fn test_add_cost_delta_insertions_of_zero_should_not_change_cost(cost in any::<Cost>()) {
            let cost_after = cost + CostDelta::Insertions(0);
            assert_eq!(cost_after, cost);
        }
    }

    #[test]
    fn test_default_tagger_arc_cost_assumption() {
        fn tolerated_insertions(n: usize) -> usize {
            let a = CostStrategy::DEFAULT_TAGGER_ARC_COST;
            let k_prime = (a * ((n as f64) - 1.0)) / (1.0 - a);
            k_prime.floor() as usize
        }
        assert_eq!(tolerated_insertions(3), 0);
        assert_eq!(tolerated_insertions(4), 1);
        assert_eq!(tolerated_insertions(7), 2);
        assert_eq!(tolerated_insertions(11), 3);
    }
}
