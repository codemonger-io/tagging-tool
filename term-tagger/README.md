# term-tagger

`term-tagger` is the core library for the Tagging Tool.

## Terminology

### Symbol

The smallest unit that constitutes terms.
It is unnecessary to be a character (`char`).

### String or Text

A sequence of symbols.

### Term

A string that has a special meaning.

### Tag

An identifier associated with a term or a set of terms.

### Filler

A string that does not constitute terms.
It fills gaps between terms.

### Cost strategy

A cost strategy determines how many errors are allowed to match a text with terms.

## Components

It consists of three major components:
- Dictionary
- Matcher
- Tagger

### Dictionary

A Dictionary is a collection of terms.
It maps terms to tags.

### Matcher

A Matcher translates a text into a term in a Dictionary.
It chooses a term out of the Dictionary, that minimizes the Levenshtein distance to the text.
It produces the tag associated with the chosen term.

A Matcher utilizes a cost strategy to prune candidate terms while it processes symbols.

### Tagger

A Tagger translates a text into a sequence of terms.
It runs multiple Matchers in parallel and chooses the best sequence of Matchers.
It fills gaps between Matchers with fillers.
It produces a sequence of tags and fillers.

A Tagger utilizes a cost strategy to balance Matchers and fillers.

## Example

Here are steps to tag an input text with `Tagger`:

1. Build a `Dictionary` that associates terms with tags

2. Compile the `Dictionary` into a `MatcherPattern`

3. Create a `Tagger` with the `MatcherPattern` and a `CostStrategy`

4. Process symbols one by one

5. Finish tagging and examine the result

```rs
use term_tagger::cost::CostStrategy;
use term_tagger::dictionary::{WithTag, char::{CaseInsensitive, CharDictionary}};
use term_tagger::matcher::MatcherPatternCompiler as _;
use term_tagger::tagger::Tagger;

const INPUT_TEXT: &str = "This is an example of how to use the Tagger.
The Tagger processes the input symbols one by one and tags terms in the
input according to the given MatcherPattern. The MatcherPattern is compiled
from a dictionary of terms. The Tagger runs multiple Matchers in parallel to
find the best sequence, path, of terms that matches the input. The Tagger
also determines which characters in the input are not part of any term.";

// 1. Build a Dictionary that associates terms with tags.
let mut dictionary = CharDictionary::<&str>::default();
dictionary.add_term(WithTag(CaseInsensitive("tagger"), "TAGGER"));
dictionary.add_term(WithTag(CaseInsensitive("matcher"), "MATCHER"));
dictionary.add_term(WithTag(CaseInsensitive("matcher pattern"), "MATCHERPATTERN"));
dictionary.add_term(WithTag(CaseInsensitive("term"), "TERM"));
dictionary.add_term(WithTag(CaseInsensitive("dictionary"), "DICTIONARY"));

// 2. Compile the Dictionary into a MatcherPattern.
let matcher_pattern = dictionary.compile();

// 3. Create a Tagger with the MatcherPattern and a CostStrategy.
let mut tagger = Tagger::new(&matcher_pattern, CostStrategy::default());

// 4. Process symbols one by one.
for c in INPUT_TEXT.chars() {
    tagger.process(c);
}

// 5. Finish tagging and examine the result.
let result = tagger.finish();
for (i, segment) in result.segments().iter().enumerate() {
    println!("segment[{i}], {segment}");
    for (j, term) in segment.terms().enumerate() {
        println!("  terms[{j}]: {term}");
    }
}
```

## API Documentation

You can find the [API documentation](https://codemonger-io.github.io/tagging-tool/term_tagger/) hosted on GitHub Pages.

## Details

**TBD**
