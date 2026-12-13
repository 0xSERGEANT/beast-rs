//! The options a GUI can set: `Hash`, the size of the transposition table, and `NodesPerMove`,
//! which turns on the node-limited mode (ADR 0044); `Aggression` and `StyleFile`, which set the
//! style (ADR 0059). Names are matched without regard to case, as the UCI description asks.

use std::error::Error;
use std::fmt;
use std::path::PathBuf;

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

/// The aggression level, mapped to `StyleProfile::at_level(value / 100)`.
pub const AGGRESSION: SpinOption = SpinOption {
    name: "Aggression",
    default: 0,
    min: 0,
    max: 100,
};

/// An option whose value is any text, a `string` in UCI terms.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct StringOption {
    /// The name, as the GUI shows it.
    pub name: &'static str,
    /// The value before any `setoption`; empty for none.
    pub default: &'static str,
}

/// The path of a TOML style profile; empty goes back to the profile of `Aggression`.
pub const STYLE_FILE: StringOption = StringOption {
    name: "StyleFile",
    default: "",
};

/// The value an empty string option is shown and may be set as, by the custom of UCI GUIs.
pub const EMPTY: &str = "<empty>";

/// An option of either kind.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EngineOption {
    /// An integer within bounds.
    Spin(SpinOption),
    /// Any text.
    String(StringOption),
}

impl EngineOption {
    /// The name of the option.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Spin(option) => option.name,
            Self::String(option) => option.name,
        }
    }
}

/// Every option, in the order the engine announces them.
pub const ALL: [EngineOption; 4] = [
    EngineOption::Spin(HASH),
    EngineOption::Spin(NODES_PER_MOVE),
    EngineOption::Spin(AGGRESSION),
    EngineOption::String(STYLE_FILE),
];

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
    /// The style file could not be read or is not a valid profile; the style stays as it was.
    StyleFile {
        /// The path as the GUI gave it.
        path: String,
        /// Why the file was refused.
        reason: String,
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
            Self::StyleFile { path, reason } => {
                write!(f, "style file `{path}` refused, style kept: {reason}")
            }
        }
    }
}

/// An error without a source.
impl Error for OptionError {}

/// A new value for one of the options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// A transposition table of this many megabytes.
    Hash(usize),
    /// This many nodes per move, 0 for none.
    NodesPerMove(u64),
    /// This aggression level, 0 to 100.
    Aggression(u8),
    /// The profile of this file, or `None` to go back to the profile of `Aggression`.
    StyleFile(Option<PathBuf>),
}

/// The change that `setoption name <name> value <value>` asks for.
pub(crate) fn parse(name: &str, value: &str) -> Result<Change, OptionError> {
    let option = ALL
        .into_iter()
        .find(|option| option.name().eq_ignore_ascii_case(name.trim()))
        .ok_or_else(|| OptionError::UnknownName(name.to_owned()))?;
    let spin = match option {
        EngineOption::Spin(spin) => spin,
        EngineOption::String(_) => {
            let path = value.trim();
            return Ok(Change::StyleFile(
                (!path.is_empty() && path != EMPTY).then(|| PathBuf::from(path)),
            ));
        }
    };
    let invalid = || OptionError::InvalidValue {
        name: spin.name,
        value: value.to_owned(),
    };
    let number: u64 = value.trim().parse().map_err(|_| invalid())?;
    if !(spin.min..=spin.max).contains(&number) {
        return Err(invalid());
    }
    Ok(match spin {
        HASH => Change::Hash(usize::try_from(number).map_err(|_| invalid())?),
        AGGRESSION => Change::Aggression(u8::try_from(number).map_err(|_| invalid())?),
        _ => Change::NodesPerMove(number),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every option accepts its bounds, by any case of its name.
    #[test]
    fn accepted_values() {
        assert_eq!(parse("Aggression", "0"), Ok(Change::Aggression(0)));
        assert_eq!(parse("aggression", " 100 "), Ok(Change::Aggression(100)));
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
            ("Aggression", "101"),
            ("Aggression", "-1"),
            ("Aggression", "0.5"),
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

    /// A style file is any path, spaces included; empty, blank and `<empty>` go back to the
    /// level.
    #[test]
    fn style_files() {
        assert_eq!(
            parse("StyleFile", "C:/my styles/a.toml"),
            Ok(Change::StyleFile(Some(PathBuf::from(
                "C:/my styles/a.toml"
            ))))
        );
        assert_eq!(
            parse("stylefile", " styles/max.toml "),
            Ok(Change::StyleFile(Some(PathBuf::from("styles/max.toml"))))
        );
        for empty in ["", "  ", "<empty>"] {
            assert_eq!(
                parse("StyleFile", empty),
                Ok(Change::StyleFile(None)),
                "{empty:?}"
            );
        }
        let error = OptionError::StyleFile {
            path: "a.toml".to_owned(),
            reason: "entity not found".to_owned(),
        };
        assert_eq!(
            error.to_string(),
            "style file `a.toml` refused, style kept: entity not found"
        );
    }

    /// The options are announced in their order, and the defaults lie within the bounds.
    #[test]
    fn defaults_are_valid() {
        let names = ALL.map(|option| option.name());
        assert_eq!(names, ["Hash", "NodesPerMove", "Aggression", "StyleFile"]);
        for option in ALL {
            match option {
                EngineOption::Spin(spin) => {
                    assert!((spin.min..=spin.max).contains(&spin.default), "{spin:?}");
                }
                EngineOption::String(string) => assert_eq!(string.default, ""),
            }
        }
        assert_eq!(
            parse("StyleFile", STYLE_FILE.default),
            Ok(Change::StyleFile(None))
        );
    }
}
