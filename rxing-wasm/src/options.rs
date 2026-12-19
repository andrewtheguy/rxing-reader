//! Reading the options object, apart from JavaScript.
//!
//! The bindings turn the object into pairs of a key and a [`Value`]; what the pairs mean is
//! decided here, where it can be tested without a JavaScript engine.

use std::fmt;
use std::num::NonZeroUsize;

use rxing_reader::{Binarizer, DecodeOptions};

/// The value of a property, as far as the options care.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    /// `undefined`: the same as leaving the option out.
    Undefined,
    /// `true` or `false`.
    Boolean(bool),
    /// A number, including NaN and the infinities.
    Number(f64),
    /// A string.
    String(String),
    /// Anything else: `null`, an object, a function, ...
    Other,
}

/// Why an options object was turned down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OptionsError {
    /// The options are not a plain object.
    NotAnObject,
    /// There is no option of this name.
    UnknownOption(String),
    /// An option has a value of the wrong type.
    WrongType {
        /// The name of the option.
        option: &'static str,
        /// What its value has to be.
        expected: &'static str,
    },
    /// `binarizer` names no binarizer.
    UnknownBinarizer(String),
    /// `max_symbols` is not a whole number of at least one.
    InvalidMaxSymbols,
}

impl fmt::Display for OptionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnObject => f.write_str("options must be an object"),
            Self::UnknownOption(name) => write!(f, "unknown option \"{name}\""),
            Self::WrongType { option, expected } => write!(f, "{option} must be {expected}"),
            Self::UnknownBinarizer(name) => write!(
                f,
                "binarizer must be \"{HYBRID}\" or \"{GLOBAL_HISTOGRAM}\", not \"{name}\""
            ),
            Self::InvalidMaxSymbols => f.write_str("max_symbols must be a positive integer"),
        }
    }
}

impl std::error::Error for OptionsError {}

const HYBRID: &str = "hybrid";
const GLOBAL_HISTOGRAM: &str = "global_histogram";

/// Builds the options from the properties of an options object.
///
/// Properties that are `undefined` are skipped. A later property of the same name wins,
/// though an object has none.
pub(crate) fn parse<K: AsRef<str>>(
    properties: impl IntoIterator<Item = (K, Value)>,
) -> Result<DecodeOptions, OptionsError> {
    let mut options = DecodeOptions::default();
    for (key, value) in properties {
        let key = key.as_ref();
        // unknown names are turned down even when undefined: they are likely misspelt
        let set: fn(DecodeOptions, Value) -> Result<DecodeOptions, OptionsError> = match key {
            "try_harder" => |options, value| Ok(options.try_harder(boolean("try_harder", &value)?)),
            "try_invert" => |options, value| Ok(options.try_invert(boolean("try_invert", &value)?)),
            "binarizer" => |options, value| Ok(options.binarizer(binarizer(value)?)),
            "binarizer_fallback" => |options, value| {
                Ok(options.binarizer_fallback(boolean("binarizer_fallback", &value)?))
            },
            "max_symbols" => |options, value| Ok(options.max_symbols(Some(max_symbols(&value)?))),
            _ => return Err(OptionsError::UnknownOption(key.to_owned())),
        };
        if value != Value::Undefined {
            options = set(options, value)?;
        }
    }
    Ok(options)
}

fn boolean(option: &'static str, value: &Value) -> Result<bool, OptionsError> {
    match *value {
        Value::Boolean(value) => Ok(value),
        _ => Err(OptionsError::WrongType {
            option,
            expected: "a boolean",
        }),
    }
}

fn binarizer(value: Value) -> Result<Binarizer, OptionsError> {
    let Value::String(name) = value else {
        return Err(OptionsError::WrongType {
            option: "binarizer",
            expected: "a string",
        });
    };
    match name.as_str() {
        HYBRID => Ok(Binarizer::Hybrid),
        GLOBAL_HISTOGRAM => Ok(Binarizer::GlobalHistogram),
        _ => Err(OptionsError::UnknownBinarizer(name)),
    }
}

fn max_symbols(value: &Value) -> Result<NonZeroUsize, OptionsError> {
    let Value::Number(number) = *value else {
        return Err(OptionsError::WrongType {
            option: "max_symbols",
            expected: "a number",
        });
    };
    if !number.is_finite() || number.fract() != 0.0 || number < 1.0 {
        return Err(OptionsError::InvalidMaxSymbols);
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a positive whole number, and one beyond `usize` is as good as the largest"
    )]
    let limit = number as usize;
    NonZeroUsize::new(limit).ok_or(OptionsError::InvalidMaxSymbols)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;

    use rxing_reader::{Binarizer, DecodeOptions};

    use super::{OptionsError, Value, parse};

    fn one(key: &str, value: Value) -> Result<DecodeOptions, OptionsError> {
        parse([(key, value)])
    }

    #[test]
    fn no_properties_give_the_default_options() {
        assert_eq!(parse::<&str>([]), Ok(DecodeOptions::default()));
    }

    #[test]
    fn every_option_is_read() {
        let default = DecodeOptions::default();
        assert_eq!(
            one("try_harder", Value::Boolean(true)),
            Ok(default.try_harder(true))
        );
        assert_eq!(
            one("try_invert", Value::Boolean(true)),
            Ok(default.try_invert(true))
        );
        assert_eq!(
            one("binarizer_fallback", Value::Boolean(true)),
            Ok(default.binarizer_fallback(true))
        );
        assert_eq!(
            one("binarizer", Value::String("global_histogram".to_owned())),
            Ok(default.binarizer(Binarizer::GlobalHistogram))
        );
        assert_eq!(
            one("binarizer", Value::String("hybrid".to_owned())),
            Ok(default.binarizer(Binarizer::Hybrid))
        );
        assert_eq!(
            one("max_symbols", Value::Number(3.0)),
            Ok(default.max_symbols(NonZeroUsize::new(3)))
        );
        // false is a value like any other
        assert_eq!(one("try_harder", Value::Boolean(false)), Ok(default));
    }

    #[test]
    fn options_combine() {
        let parsed = parse([
            ("max_symbols", Value::Number(1.0)),
            ("try_invert", Value::Boolean(true)),
            ("binarizer", Value::String("global_histogram".to_owned())),
            ("try_harder", Value::Boolean(true)),
            ("binarizer_fallback", Value::Boolean(true)),
        ]);
        let expected = DecodeOptions::default()
            .try_harder(true)
            .try_invert(true)
            .binarizer(Binarizer::GlobalHistogram)
            .binarizer_fallback(true)
            .max_symbols(NonZeroUsize::new(1));
        assert_eq!(parsed, Ok(expected));
    }

    #[test]
    fn undefined_is_the_same_as_absent() {
        for key in [
            "try_harder",
            "try_invert",
            "binarizer",
            "binarizer_fallback",
            "max_symbols",
        ] {
            assert_eq!(one(key, Value::Undefined), Ok(DecodeOptions::default()));
        }
    }

    #[test]
    fn unknown_options_are_turned_down() {
        for key in ["tryHarder", "try_harder ", "", "TRY_HARDER", "max"] {
            for value in [Value::Boolean(true), Value::Undefined] {
                assert_eq!(
                    one(key, value),
                    Err(OptionsError::UnknownOption(key.to_owned()))
                );
            }
        }
        // also after valid ones
        let parsed = parse([
            ("try_harder", Value::Boolean(true)),
            ("use_hybrid_binarizer", Value::Boolean(true)),
        ]);
        assert_eq!(
            parsed,
            Err(OptionsError::UnknownOption(
                "use_hybrid_binarizer".to_owned()
            ))
        );
    }

    #[test]
    fn values_of_the_wrong_type_are_turned_down() {
        let wrong_for_boolean = [
            Value::Number(1.0),
            Value::String("true".to_owned()),
            Value::Other,
        ];
        for key in ["try_harder", "try_invert", "binarizer_fallback"] {
            for value in wrong_for_boolean.clone() {
                let Err(OptionsError::WrongType { option, expected }) = one(key, value) else {
                    panic!("{key} took a value that is no boolean");
                };
                assert_eq!((option, expected), (key, "a boolean"));
            }
        }
        for value in [Value::Boolean(true), Value::Number(0.0), Value::Other] {
            assert_eq!(
                one("binarizer", value),
                Err(OptionsError::WrongType {
                    option: "binarizer",
                    expected: "a string"
                })
            );
        }
        for value in [
            Value::Boolean(true),
            Value::String("1".to_owned()),
            Value::Other,
        ] {
            assert_eq!(
                one("max_symbols", value),
                Err(OptionsError::WrongType {
                    option: "max_symbols",
                    expected: "a number"
                })
            );
        }
    }

    #[test]
    fn unknown_binarizers_are_turned_down() {
        for name in ["Hybrid", "global", "", "global-histogram", "hybrid "] {
            assert_eq!(
                one("binarizer", Value::String(name.to_owned())),
                Err(OptionsError::UnknownBinarizer(name.to_owned()))
            );
        }
    }

    #[test]
    fn max_symbols_is_a_positive_integer() {
        for number in [
            0.0,
            -0.0,
            -1.0,
            0.5,
            1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(
                one("max_symbols", Value::Number(number)),
                Err(OptionsError::InvalidMaxSymbols),
                "{number}"
            );
        }

        for (number, limit) in [
            (1.0, 1),
            (2.0, 2),
            (1000.0, 1000),
            // more than any `usize` holds
            (1e300, usize::MAX),
        ] {
            assert_eq!(
                one("max_symbols", Value::Number(number)),
                Ok(DecodeOptions::default().max_symbols(NonZeroUsize::new(limit)))
            );
        }
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let message = |error: OptionsError| error.to_string();
        assert_eq!(
            message(OptionsError::NotAnObject),
            "options must be an object"
        );
        assert_eq!(
            message(OptionsError::UnknownOption("tryHarder".to_owned())),
            "unknown option \"tryHarder\""
        );
        assert_eq!(
            message(OptionsError::WrongType {
                option: "try_invert",
                expected: "a boolean"
            }),
            "try_invert must be a boolean"
        );
        assert_eq!(
            message(OptionsError::UnknownBinarizer("otsu".to_owned())),
            "binarizer must be \"hybrid\" or \"global_histogram\", not \"otsu\""
        );
        assert_eq!(
            message(OptionsError::InvalidMaxSymbols),
            "max_symbols must be a positive integer"
        );
    }
}
