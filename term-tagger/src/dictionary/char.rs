//! Dictionary consisting of `char`s.
//!
//! ```
//! use term_tagger::dictionary::char::{CaseInsensitive, CharDictionary};
//!
//! let mut dictionary: CharDictionary<()> = CharDictionary::default();
//! dictionary.add_term(CaseInsensitive("hello"));
//! dictionary.add_term(CaseInsensitive("world"));
//! ```

use crate::dictionary::{
    Dictionary,
    IntoTerm,
    QuantifiedSymbol,
    SymbolClass,
    Term,
};

/// [`Dictionary`] consisting of `char`s.
pub type CharDictionary<T> = Dictionary<char, T>;

/// Conversion from an `str` to a [`Term`].
///
/// No tag is given.
impl IntoTerm<char> for &str {
    type Tag = ();

    fn into_term(self) -> Term<char> {
        let symbols = self
            .chars()
            .map(|c| QuantifiedSymbol::One(SymbolClass::Exact(c)))
            .collect();
        Term {
            symbols,
            tag: (),
        }
    }
}

/// Case-insensitive conversion of a [`Term`].
///
/// `S` is supposed to be a type that implements [`IntoTerm<char, _>`] with
/// any `Tag`.
///
/// [`IntoTerm`] implemented for this type will convert the term into another
/// term that matches the same string but in a case-insensitive way.
/// Only ASCII characters become case-insensitive.
///
/// Each [`SymbolClass::Exact`] will become a [`SymbolClass::Alternative`] with
/// the original character and its case-insensitive counterpart if it exists.
///
/// [`SymbolClass::Alternative`] will be ignored.
pub struct CaseInsensitive<S>(pub S);

impl<S, T> IntoTerm<char> for CaseInsensitive<S>
where
    S: IntoTerm<char, Tag = T>,
{
    type Tag = T;

    fn into_term(self) -> Term<char, Self::Tag> {
        let term = self.0.into_term();
        let symbols = term
            .symbols
            .into_iter()
            .map(|qc| match qc {
                QuantifiedSymbol::One(SymbolClass::Exact(c)) => {
                    QuantifiedSymbol::One(make_ascii_case_insensitive_symbol_class(c))
                }
                QuantifiedSymbol::OneOrMore(SymbolClass::Exact(c)) => {
                    QuantifiedSymbol::OneOrMore(make_ascii_case_insensitive_symbol_class(c))
                }
                qc => qc,
            })
            .collect();
        Term {
            symbols,
            tag: term.tag,
        }
    }
}

// helper function to make a case-insensitive symbol class.
// works only for ASCII characters.
// non-ASCII characters and non-alphabetic characters are returned as is (Exact).
fn make_ascii_case_insensitive_symbol_class(c: char) -> SymbolClass<char> {
    // returns Alternative if the other case exists
    let lower = c.to_ascii_lowercase();
    let upper = c.to_ascii_uppercase();
    if lower != upper {
        SymbolClass::Alternative(upper, lower)
    } else {
        SymbolClass::Exact(c)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn test_string_into_term(s in ".{0,10}") {
            let term = s.into_term();
            assert_eq!(term.tag, ());
            assert_eq!(term.symbols.len(), s.chars().count());
            term.symbols
                .iter()
                .zip(s.chars())
                .for_each(|(qs, c1)| match qs {
                    QuantifiedSymbol::One(SymbolClass::Exact(c2)) => assert_eq!(c1, *c2),
                    _ => panic!("Expected QuantifiedSymbol::One with SymbolClass::Exact"),
                });
        }

        #[test]
        fn test_case_insensitive_into_term(s in ".{0,10}") {
            let lower_s = s.to_ascii_lowercase();
            let upper_s = s.to_ascii_uppercase();
            let term = CaseInsensitive(s.as_str()).into_term();
            assert_eq!(term.tag, ());
            assert_eq!(term.symbols.len(), s.chars().count());
            assert!(term.symbols.iter().zip(lower_s.chars()).all(|(s, c)| s.contains(&c)));
            assert!(term.symbols.iter().zip(upper_s.chars()).all(|(s, c)| s.contains(&c)));
        }

        #[test]
        fn test_case_insensitive_into_term_retaining_tag(
            s in ".{0,10}",
            tag in any::<u128>(),
        ) {
            let raw_term = s.into_term();
            let term = CaseInsensitive(Term {
                symbols: raw_term.symbols,
                tag,
            }).into_term();
            assert_eq!(term.tag, tag);
        }

        #[test]
        fn test_make_ascii_case_insensitive_symbol_class_with_lowercase(
            c in prop::char::range('a', 'z'),
        ) {
            assert!(matches!(
                make_ascii_case_insensitive_symbol_class(c),
                SymbolClass::Alternative(u, l) if u == c.to_ascii_uppercase() && l == c,
            ));
        }

        #[test]
        fn test_make_ascii_case_insensitive_symbol_class_with_uppercase(
            c in prop::char::range('A', 'Z'),
        ) {
            assert!(matches!(
                make_ascii_case_insensitive_symbol_class(c),
                SymbolClass::Alternative(u, l) if u == c && l == c.to_ascii_lowercase(),
            ));
        }

        #[test]
        fn test_make_ascii_case_insensitive_symbol_class_with_non_alphabetic(
            c in prop::char::ranges((&[
                '\x00'..='\x40',
                '\x5B'..='\x60',
                '\x7B'..=char::MAX,
            ]).into()),
        ) {
            assert!(matches!(
                make_ascii_case_insensitive_symbol_class(c),
                SymbolClass::Exact(ch) if ch == c,
            ));
        }
    }
}
