//! The options a GUI can set (ADR 0044): `Hash`, the size of the transposition table, and
//! `NodesPerMove`, which turns on the node-limited mode. Names are matched without regard to
//! case, as the UCI description asks.

use std::error::Error;
use std::fmt;

/// An option whose value is an integer within bounds, a `spin` in UCI terms.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SpinOption {
    /// The name, as the GUI shows it.
    pub name: &'static str,
    /// The value before any `setoption`.
    pub default: u64,
    /// The least value.
    pub min: u64,
    /// The greatest value.
    pub max: u64,
}

/// The size of the transposition table, in megabytes.
pub const HASH: SpinOption = SpinOption {
    name: "Hash",
    default: 16,
    min: 1,
    max: 1024,
};

/// The nodes of every search the `go` request leaves to the engine; 0 keeps the configured time
/// policy.
pub const NODES_PER_MOVE: SpinOption = SpinOption {
    name: "NodesPerMove",
    default: 0,
    min: 0,
    max: 1_000_000_000,
};

/// Every option, in the order the engine announces them.
pub const ALL: [SpinOption; 2] = [HASH, NODES_PER_MOVE];

/// Why a `setoption` was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OptionError {
    /// No option has the name.
    UnknownName(String),
    /// The value is not an integer within the bounds of the option.
    InvalidValue {
        /// The name of the option.
        name: &'static str,
        /// The value that was refused.
        value: String,
    },
}

/// The message for the GUI.
impl fmt::Display for OptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownName(name) => write!(f, "unknown option `{name}`"),
            Self::InvalidValue { name, value } => {
                write!(f, "invalid value `{value}` for option `{name}`")
            }
        }
    }
}

/// An error without a source.
impl Error for OptionError {}

/// A new value for one of the options.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// A transposition table of this many megabytes.
    Hash(usize),
    /// This many nodes per move, 0 for none.
    NodesPerMove(u64),
}

/// The change that `setoption name <name> value <value>` asks for.
pub(crate) fn parse(name: &str, value: &str) -> Result<Change, OptionError> {
    let option = ALL
        .into_iter()
        .find(|option| option.name.eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| OptionError::UnknownName(name.to_owned()))?;
    let invalid = || OptionError::InvalidValue {
        name: option.name,
        value: value.to_owned(),
    };
    let number: u64 = value.trim().parse().map_err(|_| invalid())?;
    if !(option.min..=option.max).contains(&number) {
        return Err(invalid());
    }
    Ok(if option == HASH {
        Change::Hash(usize::try_from(number).map_err(|_| invalid())?)
    } else {
        Change::NodesPerMove(number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both options accept their bounds, by any case of their name.
    #[test]
    fn accepted_values() {
        assert_eq!(parse("Hash", "1"), Ok(Change::Hash(1)));
        assert_eq!(parse("hash", "1024"), Ok(Change::Hash(1_024)));
        assert_eq!(parse("NODESPERMOVE", "0"), Ok(Change::NodesPerMove(0)));
        assert_eq!(
            parse("NodesPerMove", "1000000000"),
            Ok(Change::NodesPerMove(1_000_000_000))
        );
    }

    /// An unknown name, a value outside the bounds, and a value that is not a number are
    /// refused with the name of the option.
    #[test]
    fn refused_values() {
        assert_eq!(
            parse("Threads", "1"),
            Err(OptionError::UnknownName("Threads".to_owned()))
        );
        for (name, value) in [
            ("Hash", "0"),
            ("Hash", "1025"),
            ("Hash", "-5"),
            ("NodesPerMove", "1000000001"),
            ("NodesPerMove", "many"),
        ] {
            let Err(error) = parse(name, value) else {
                panic!("{name} = {value} is accepted");
            };
            assert!(
                matches!(&error, OptionError::InvalidValue { value: v, .. } if v == value),
                "{error:?}"
            );
            assert!(error.to_string().contains(value));
        }
    }

    /// The defaults lie within the bounds.
    #[test]
    fn defaults_are_valid() {
        for option in ALL {
            assert!(
                (option.min..=option.max).contains(&option.default),
                "{option:?}"
            );
        }
    }
}
