use crate::{
    dictionary::{QuantifiedSymbol, SymbolClass},
    protos::{Error, IntoU64, Serialize},
    protos::matcher_pattern as messages,
};

impl<S> Serialize for QuantifiedSymbol<S>
where
    S: IntoU64 + Copy,
{
    type Message = messages::QuantifiedSymbol;

    fn serialize(&self) -> Result<Self::Message, Error> {
        let mut message = messages::QuantifiedSymbol::default();
        match self {
            QuantifiedSymbol::One(symbol) => {
                message.quantifier = messages::quantified_symbol::Quantifier::ONE.into();
                message.symbol = Some(symbol.serialize()?).into();
            }
            QuantifiedSymbol::OneOrMore(symbol) => {
                message.quantifier = messages::quantified_symbol::Quantifier::ONE_OR_MORE.into();
                message.symbol = Some(symbol.serialize()?).into();
            }
        }
        Ok(message)
    }
}

impl<S> Serialize for SymbolClass<S>
where
    S: IntoU64 + Copy,
{
    type Message = messages::SymbolClass;

    fn serialize(&self) -> Result<Self::Message, Error> {
        let mut message = messages::SymbolClass::default();
        match self {
            SymbolClass::Exact(s) => {
                message.class = messages::symbol_class::Class::Exact(s.into_u64()).into();
            }
            SymbolClass::Alternative(s1, s2) => {
                let mut alternative = messages::AlternativeSymbols::default();
                alternative.first = s1.into_u64();
                alternative.second = s2.into_u64();
                message.class = messages::symbol_class::Class::Alternative(
                    alternative,
                ).into();
            }
        }
        Ok(message)
    }
}

// Deserializes a `QuantifiedSymbol` from a protobuf message.
pub(crate) fn deserialize_quantified_symbol<S>(
    message: messages::QuantifiedSymbol,
    u64_to_symbol: impl Fn(u64) -> Result<S, Error> + Copy,
) -> Result<QuantifiedSymbol<S>, Error> {
    let symbol = match message.symbol.into_option() {
        Some(symbol) => deserialize_symbol_class(symbol, u64_to_symbol)?,
        None => {
            return Err(Error::MalformedInput("missing symbol in QuantifiedSymbol message".to_string()));
        }
    };
    match message.quantifier.enum_value() {
        Ok(messages::quantified_symbol::Quantifier::ONE) => Ok(QuantifiedSymbol::One(symbol)),
        Ok(messages::quantified_symbol::Quantifier::ONE_OR_MORE) => Ok(QuantifiedSymbol::OneOrMore(symbol)),
        Err(id) => Err(Error::MalformedInput(format!("{id} is unknown quantifier for QuantifiedSymbol").to_string()))
    }
}

// Deserializes a `SymbolClass` from a protobuf message.
#[inline]
fn deserialize_symbol_class<S>(
    message: messages::SymbolClass,
    u64_to_symbol: impl Fn(u64) -> Result<S, Error> + Copy,
) -> Result<SymbolClass<S>, Error> {
    match message.class {
        Some(messages::symbol_class::Class::Exact(s)) => u64_to_symbol(s).map(SymbolClass::Exact),
        Some(messages::symbol_class::Class::Alternative(alternative)) => deserialize_alternative_symbols(alternative, u64_to_symbol),
        None => Err(Error::MalformedInput(format!("missing class for SymbolClass")))
    }
}

// Deserializes a given `AlternativeSymbols` message into
// a `SymbolClass::Alternative`.
#[inline]
fn deserialize_alternative_symbols<S>(
    message: messages::AlternativeSymbols,
    u64_to_symbol: impl Fn(u64) -> Result<S, Error>,
) -> Result<SymbolClass<S>, Error> {
    Ok(SymbolClass::Alternative(
        u64_to_symbol(message.first)?,
        u64_to_symbol(message.second)?,
    ))
}

