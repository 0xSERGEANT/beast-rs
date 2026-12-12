//! [`EvalParams`], the weights of the classical evaluation, and their TOML form (ADR 0031).
//!
//! Every weight is a [`TaperedScore`], written in TOML as `[mg, eg]`. A [`SquareTable`] is written
//! as two boards, `mg` and `eg`, of eight rows from rank 8 down to rank 1, as White sees the
//! board. Every structure rejects unknown keys and requires every key. The default weights are
//! `params/default.toml`, built into the crate.

use std::error::Error;
use std::fmt;

use beast_core::types::{PieceKind, Square, TaperedScore};
use serde::{Deserialize, Serialize};

/// The default weights, `params/default.toml` (ADR 0032).
const DEFAULT: &str = include_str!("../../params/default.toml");

/// Every weight of the classical evaluation.
///
/// [`EvalParams::from_toml`] reads a set of weights and [`EvalParams::to_toml`] writes one;
/// [`EvalParams::default`] is `params/default.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvalParams {
    /// The bonus for the side to move.
    #[serde(with = "pair")]
    pub tempo: TaperedScore,
    /// The piece values and the bishop pair.
    pub material: MaterialParams,
    /// The piece-square tables.
    pub psqt: PsqtParams,
}

impl EvalParams {
    /// Reads weights from TOML text. Every key is required, and an unknown key is an error.
    ///
    /// # Errors
    ///
    /// [`ParamsError`] when the text is not TOML, a key is missing or unknown, or a value has
    /// the wrong shape.
    pub fn from_toml(text: &str) -> Result<Self, ParamsError> {
        toml::from_str(text).map_err(ParamsError)
    }

    /// The weights as TOML text that [`EvalParams::from_toml`] reads back as the same weights.
    ///
    /// # Panics
    ///
    /// Never: every weight is an integer inside tables and arrays, which TOML can always write.
    #[must_use]
    pub fn to_toml(&self) -> String {
        // Invariant: every value is an integer inside tables and arrays, which TOML can always
        // write; the test `written_weights_read_back` checks it.
        toml::to_string(self).expect("the weights are integers in tables and arrays")
    }
}

/// The weights of `params/default.toml`.
impl Default for EvalParams {
    fn default() -> Self {
        // Invariant: the built-in file is valid, which the test `default_weights_are_pesto`
        // checks.
        Self::from_toml(DEFAULT).expect("params/default.toml holds valid weights")
    }
}

/// The piece values, and the bonus for the bishop pair.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialParams {
    /// The value of a pawn.
    #[serde(with = "pair")]
    pub pawn: TaperedScore,
    /// The value of a knight.
    #[serde(with = "pair")]
    pub knight: TaperedScore,
    /// The value of a bishop.
    #[serde(with = "pair")]
    pub bishop: TaperedScore,
    /// The value of a rook.
    #[serde(with = "pair")]
    pub rook: TaperedScore,
    /// The value of a queen.
    #[serde(with = "pair")]
    pub queen: TaperedScore,
    /// The bonus for a side with two or more bishops.
    #[serde(with = "pair")]
    pub bishop_pair: TaperedScore,
}

impl MaterialParams {
    /// The value of a piece of `kind`; zero for the king, which is never captured.
    #[must_use]
    pub const fn value(&self, kind: PieceKind) -> TaperedScore {
        match kind {
            PieceKind::Pawn => self.pawn,
            PieceKind::Knight => self.knight,
            PieceKind::Bishop => self.bishop,
            PieceKind::Rook => self.rook,
            PieceKind::Queen => self.queen,
            PieceKind::King => TaperedScore::ZERO,
        }
    }
}

/// A piece-square table for each piece kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PsqtParams {
    /// The table of pawns.
    pub pawn: SquareTable,
    /// The table of knights.
    pub knight: SquareTable,
    /// The table of bishops.
    pub bishop: SquareTable,
    /// The table of rooks.
    pub rook: SquareTable,
    /// The table of queens.
    pub queen: SquareTable,
    /// The table of kings.
    pub king: SquareTable,
}

impl PsqtParams {
    /// The table of `kind`.
    #[must_use]
    pub const fn table(&self, kind: PieceKind) -> &SquareTable {
        match kind {
            PieceKind::Pawn => &self.pawn,
            PieceKind::Knight => &self.knight,
            PieceKind::Bishop => &self.bishop,
            PieceKind::Rook => &self.rook,
            PieceKind::Queen => &self.queen,
            PieceKind::King => &self.king,
        }
    }
}

/// A value for a piece of White on every square; a piece of Black reads the square mirrored.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "TableForm", into = "TableForm")]
pub struct SquareTable([TaperedScore; 64]);

impl SquareTable {
    /// The value for a piece of White on `sq`.
    #[must_use]
    pub const fn get(&self, sq: Square) -> TaperedScore {
        self.0[sq.index() as usize]
    }
}

/// The TOML form of a [`SquareTable`]: a middlegame and an endgame board, each of eight rows from
/// rank 8 down to rank 1 with files a to h in each row, so the file reads like a board.
///
/// The rows are vectors rather than arrays because the TOML reader fills an array from the first
/// elements of a longer list; [`SquareTable::try_from`] checks that there are exactly eight of
/// eight.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TableForm {
    /// The middlegame values.
    mg: Vec<Vec<i32>>,
    /// The endgame values.
    eg: Vec<Vec<i32>>,
}

/// The values of `board` as eight rows of eight; `None` for any other shape.
fn board(board: Vec<Vec<i32>>) -> Option<[[i32; 8]; 8]> {
    let rows: Vec<[i32; 8]> = board
        .into_iter()
        .map(|row| <[i32; 8]>::try_from(row).ok())
        .collect::<Option<_>>()?;
    <[[i32; 8]; 8]>::try_from(rows).ok()
}

/// The row of the TOML form that holds square `index`, and its column: rank 8 is the first row.
const fn row_and_column(index: usize) -> (usize, usize) {
    (7 - index / 8, index % 8)
}

/// Reads the two boards into a value per square; each must be eight rows of eight integers.
impl TryFrom<TableForm> for SquareTable {
    type Error = &'static str;

    fn try_from(form: TableForm) -> Result<Self, Self::Error> {
        let shape = "each of `mg` and `eg` must be 8 rows of 8 integers";
        let (Some(mg), Some(eg)) = (board(form.mg), board(form.eg)) else {
            return Err(shape);
        };
        let mut values = [TaperedScore::ZERO; 64];
        for (index, value) in values.iter_mut().enumerate() {
            let (row, column) = row_and_column(index);
            *value = TaperedScore::new(mg[row][column], eg[row][column]);
        }
        Ok(Self(values))
    }
}

/// Writes the value per square as two boards.
impl From<SquareTable> for TableForm {
    fn from(table: SquareTable) -> Self {
        let mut mg = [[0; 8]; 8];
        let mut eg = [[0; 8]; 8];
        for (index, value) in table.0.iter().enumerate() {
            let (row, column) = row_and_column(index);
            mg[row][column] = value.mg();
            eg[row][column] = value.eg();
        }
        Self {
            mg: mg.map(Vec::from).to_vec(),
            eg: eg.map(Vec::from).to_vec(),
        }
    }
}

/// The `[mg, eg]` form of a [`TaperedScore`], for `#[serde(with = "pair")]`.
mod pair {
    use beast_core::types::TaperedScore;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Writes `score` as `[mg, eg]`.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "`#[serde(with)]` passes the field by reference"
    )]
    pub(super) fn serialize<S: Serializer>(
        score: &TaperedScore,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        [score.mg(), score.eg()].serialize(serializer)
    }

    /// Reads `[mg, eg]` as a score: a list of exactly two integers. It is read as a vector
    /// because the TOML reader fills an array from the first elements of a longer list.
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<TaperedScore, D::Error> {
        let values = Vec::<i32>::deserialize(deserializer)?;
        let len = values.len();
        let [mg, eg] = <[i32; 2]>::try_from(values)
            .map_err(|_| D::Error::invalid_length(len, &"two integers, [mg, eg]"))?;
        Ok(TaperedScore::new(mg, eg))
    }
}

/// Weights that could not be read: the text is not TOML, a key is missing or unknown, or a value
/// has the wrong shape.
#[derive(Debug)]
pub struct ParamsError(toml::de::Error);

/// Names the problem and where it is in the text.
impl fmt::Display for ParamsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid evaluation weights: {}", self.0)
    }
}

/// The source is the error of the TOML reader.
impl Error for ParamsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use beast_core::types::{File, Rank};

    use super::*;

    /// The square of `file` and `rank`, both `0..8`.
    fn square(file: u8, rank: u8) -> Square {
        // Invariant: the tests pass only coordinates in `0..8`.
        Square::from_coords(
            File::from_index(file).expect("file in 0..8"),
            Rank::from_index(rank).expect("rank in 0..8"),
        )
    }

    /// The default piece values are those of the source that ADR 0032 names.
    #[test]
    fn default_weights_are_pesto() {
        let material = EvalParams::default().material;
        let values = [
            (PieceKind::Pawn, 82, 94),
            (PieceKind::Knight, 337, 281),
            (PieceKind::Bishop, 365, 297),
            (PieceKind::Rook, 477, 512),
            (PieceKind::Queen, 1025, 936),
            (PieceKind::King, 0, 0),
        ];
        for (kind, mg, eg) in values {
            assert_eq!(material.value(kind), TaperedScore::new(mg, eg), "{kind:?}");
        }
    }

    /// The first row of a table is rank 8 and each row runs from file a to h, as on the page that
    /// ADR 0032 names: the knight table starts with -167 on a8, ends with -23 on h1, and the pawn table
    /// holds 178 in the endgame on a7.
    #[test]
    fn tables_read_as_a_board() {
        let psqt = EvalParams::default().psqt;
        assert_eq!(psqt.knight.get(square(0, 7)), TaperedScore::new(-167, -58));
        assert_eq!(psqt.knight.get(square(7, 0)), TaperedScore::new(-23, -64));
        assert_eq!(psqt.pawn.get(square(0, 6)), TaperedScore::new(98, 178));
        assert_eq!(psqt.king.get(square(6, 0)), TaperedScore::new(24, -24));
        for file in 0..8 {
            assert_eq!(psqt.pawn.get(square(file, 0)), TaperedScore::ZERO);
            assert_eq!(psqt.pawn.get(square(file, 7)), TaperedScore::ZERO);
        }
    }

    /// Written weights read back as the same weights.
    #[test]
    fn written_weights_read_back() {
        let params = EvalParams::default();
        let mut changed = params.clone();
        changed.tempo = TaperedScore::new(-3, 7);
        changed.psqt.queen = changed.psqt.rook.clone();
        for params in [params, changed] {
            assert_eq!(EvalParams::from_toml(&params.to_toml()).ok(), Some(params));
        }
    }

    /// An unknown key is an error at the top, in a section, and in a table.
    #[test]
    fn unknown_keys_are_errors() {
        let texts = [
            format!("aggression = [1, 1]\n{DEFAULT}"),
            DEFAULT.replace("[material]\n", "[material]\nking = [0, 0]\n"),
            DEFAULT.replace("[psqt.rook]\n", "[psqt.rook]\nmid = 0\n"),
            format!("{DEFAULT}\n[psqt.archbishop]\nmg = []\n"),
        ];
        for text in texts {
            assert!(EvalParams::from_toml(&text).is_err(), "{text}");
        }
    }

    /// A missing key is an error, not a default.
    #[test]
    fn missing_keys_are_errors() {
        let texts = [
            DEFAULT.replace("tempo = [10, 5]\n", ""),
            DEFAULT.replace("bishop_pair = [25, 50]\n", ""),
            DEFAULT.replace("[psqt.king]", "[psqt.unused]"),
        ];
        for text in texts {
            assert_ne!(text, DEFAULT);
            assert!(EvalParams::from_toml(&text).is_err(), "{text}");
        }
    }

    /// A weight of the wrong shape is an error that names the problem.
    #[test]
    fn misshapen_weights_are_errors() {
        let texts = [
            DEFAULT.replace("tempo = [10, 5]", "tempo = [10]"),
            DEFAULT.replace("tempo = [10, 5]", "tempo = 10"),
            DEFAULT.replace("tempo = [10, 5]", "tempo = [10, 5, 0]"),
            DEFAULT.replace("tempo = [10, 5]", "tempo = [10.5, 5]"),
            DEFAULT.replace("tempo = [10, 5]", "tempo = []"),
            DEFAULT.replacen("    [   0,    0,", "    [   0,    0,    0,", 1),
            DEFAULT.replacen("    [   0,    0,    0,", "    [   0,    0,", 1),
            DEFAULT.replacen(
                "],  # rank 1\n",
                "],  # rank 1\n    [0, 0, 0, 0, 0, 0, 0, 0],\n",
                1,
            ),
            DEFAULT.replacen(
                "    [   0,    0,    0,    0,    0,    0,    0,    0],  # rank 1\n",
                "",
                1,
            ),
            String::from("tempo = "),
        ];
        for text in texts {
            assert_ne!(text, DEFAULT);
            let error = EvalParams::from_toml(&text).expect_err(&text);
            assert!(
                error
                    .to_string()
                    .starts_with("invalid evaluation weights: ")
            );
            assert!(error.source().is_some());
        }
    }
}
