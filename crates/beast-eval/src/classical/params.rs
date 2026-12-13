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
    /// The weights of mobility.
    pub mobility: MobilityParams,
    /// The weights of the pawn structure.
    pub pawns: PawnParams,
    /// The weights of king safety.
    pub king_safety: KingSafetyParams,
    /// The weights of the initiative terms, all 0 by default (ADR 0055).
    pub initiative: InitiativeParams,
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

/// The weight of one safe square that a knight, a bishop, a rook or a queen attacks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobilityParams {
    /// Per safe square of a knight.
    #[serde(with = "pair")]
    pub knight: TaperedScore,
    /// Per safe square of a bishop.
    #[serde(with = "pair")]
    pub bishop: TaperedScore,
    /// Per safe square of a rook.
    #[serde(with = "pair")]
    pub rook: TaperedScore,
    /// Per safe square of a queen.
    #[serde(with = "pair")]
    pub queen: TaperedScore,
}

impl MobilityParams {
    /// The weight per safe square of a piece of `kind`; zero for pawns and kings, whose mobility
    /// is not counted.
    #[must_use]
    pub const fn per_square(&self, kind: PieceKind) -> TaperedScore {
        match kind {
            PieceKind::Knight => self.knight,
            PieceKind::Bishop => self.bishop,
            PieceKind::Rook => self.rook,
            PieceKind::Queen => self.queen,
            PieceKind::Pawn | PieceKind::King => TaperedScore::ZERO,
        }
    }
}

/// The weights of isolated, doubled and passed pawns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PawnParams {
    /// Per isolated pawn; a penalty, so usually negative.
    #[serde(with = "pair")]
    pub isolated: TaperedScore,
    /// Per pawn with a pawn of its side ahead on its file; a penalty, so usually negative.
    #[serde(with = "pair")]
    pub doubled: TaperedScore,
    /// Per passed pawn, by its rank counted from its own side: ranks 2 to 7.
    #[serde(with = "pairs")]
    pub passed: [TaperedScore; 6],
}

impl PawnParams {
    /// The bonus of a passed pawn on `rank`, counted from its own side, `1..=6` for ranks 2 to 7;
    /// zero for any other rank, where no pawn stands.
    #[must_use]
    pub const fn passed_on(&self, rank: usize) -> TaperedScore {
        if rank >= 1 && rank <= self.passed.len() {
            self.passed[rank - 1]
        } else {
            TaperedScore::ZERO
        }
    }
}

/// The weights of the attack on the enemy king zone and of the pawn shield.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KingSafetyParams {
    /// Per square of the enemy king zone that a knight attacks.
    #[serde(with = "pair")]
    pub knight: TaperedScore,
    /// Per square of the enemy king zone that a bishop attacks.
    #[serde(with = "pair")]
    pub bishop: TaperedScore,
    /// Per square of the enemy king zone that a rook attacks.
    #[serde(with = "pair")]
    pub rook: TaperedScore,
    /// Per square of the enemy king zone that a queen attacks.
    #[serde(with = "pair")]
    pub queen: TaperedScore,
    /// Per pawn of the shield one rank ahead of the king.
    #[serde(with = "pair")]
    pub shield_first: TaperedScore,
    /// Per pawn of the shield two ranks ahead of the king.
    #[serde(with = "pair")]
    pub shield_second: TaperedScore,
    /// The attack weights of the side that [`ClassicalEval::set_own_side`] names, in place of
    /// `knight`, `bishop`, `rook` and `queen`; equal to them by default (ADR 0057).
    ///
    /// [`ClassicalEval::set_own_side`]: super::ClassicalEval::set_own_side
    pub own_attack: AttackWeights,
}

impl KingSafetyParams {
    /// The weight per attacked square of the enemy king zone for a piece of `kind`; zero for
    /// pawns and kings, whose attacks are not counted.
    #[must_use]
    pub const fn per_attack(&self, kind: PieceKind) -> TaperedScore {
        self.attack().per_attack(kind)
    }

    /// The attack weights `knight`, `bishop`, `rook` and `queen` as one set, the weights of a
    /// side other than the own side.
    #[must_use]
    pub const fn attack(&self) -> AttackWeights {
        AttackWeights {
            knight: self.knight,
            bishop: self.bishop,
            rook: self.rook,
            queen: self.queen,
        }
    }
}

/// The weights per square of the enemy king zone that a piece of each kind attacks.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttackWeights {
    /// Per square that a knight attacks.
    #[serde(with = "pair")]
    pub knight: TaperedScore,
    /// Per square that a bishop attacks.
    #[serde(with = "pair")]
    pub bishop: TaperedScore,
    /// Per square that a rook attacks.
    #[serde(with = "pair")]
    pub rook: TaperedScore,
    /// Per square that a queen attacks.
    #[serde(with = "pair")]
    pub queen: TaperedScore,
}

impl AttackWeights {
    /// The weight per attacked square for a piece of `kind`; zero for pawns and kings, whose
    /// attacks are not counted.
    #[must_use]
    pub const fn per_attack(&self, kind: PieceKind) -> TaperedScore {
        match kind {
            PieceKind::Knight => self.knight,
            PieceKind::Bishop => self.bishop,
            PieceKind::Rook => self.rook,
            PieceKind::Queen => self.queen,
            PieceKind::Pawn | PieceKind::King => TaperedScore::ZERO,
        }
    }
}

/// The weights of the initiative terms (ADR 0055), each counted for each side. They are all 0 in
/// the default weights; a style profile writes its own (ADR 0056).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitiativeParams {
    /// Per knight or bishop that is not on a start square of its kind.
    #[serde(with = "pair")]
    pub development: TaperedScore,
    /// Per file at or next to the enemy king without a pawn of the side.
    #[serde(with = "pair")]
    pub open_lines: TaperedScore,
    /// Per pawn of the side on those files, on ranks 4 to 6 counted from its own side.
    #[serde(with = "pair")]
    pub pawn_storm: TaperedScore,
    /// By the number of knights, bishops, rooks and queens of the side that attack the enemy king
    /// zone: 0, 1, 2, 3, and 4 or more.
    #[serde(with = "pairs")]
    pub attackers: [TaperedScore; 5],
}

impl InitiativeParams {
    /// The weight for `count` pieces that attack the enemy king zone; 4 and more share the last.
    #[must_use]
    pub const fn per_attackers(&self, count: usize) -> TaperedScore {
        let last = self.attackers.len() - 1;
        self.attackers[if count < last { count } else { last }]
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

    /// The score of `values`, which must be exactly two integers, `[mg, eg]`.
    pub(super) fn score<E: Error>(values: Vec<i32>) -> Result<TaperedScore, E> {
        let len = values.len();
        let [mg, eg] = <[i32; 2]>::try_from(values)
            .map_err(|_| E::invalid_length(len, &"two integers, [mg, eg]"))?;
        Ok(TaperedScore::new(mg, eg))
    }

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
        score(Vec::<i32>::deserialize(deserializer)?)
    }
}

/// The form of a fixed number of scores, a list of `[mg, eg]` pairs, for
/// `#[serde(with = "pairs")]`.
mod pairs {
    use beast_core::types::TaperedScore;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// Writes `scores` as a list of `[mg, eg]` pairs.
    pub(super) fn serialize<S: Serializer, const N: usize>(
        scores: &[TaperedScore; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let pairs: Vec<[i32; 2]> = scores.iter().map(|s| [s.mg(), s.eg()]).collect();
        pairs.serialize(serializer)
    }

    /// Reads a list of exactly `N` pairs `[mg, eg]`. Vectors again, so that a longer list is an
    /// error rather than cut short.
    pub(super) fn deserialize<'de, D: Deserializer<'de>, const N: usize>(
        deserializer: D,
    ) -> Result<[TaperedScore; N], D::Error> {
        let lists = Vec::<Vec<i32>>::deserialize(deserializer)?;
        let len = lists.len();
        let scores = lists
            .into_iter()
            .map(super::pair::score)
            .collect::<Result<Vec<_>, D::Error>>()?;
        <[TaperedScore; N]>::try_from(scores)
            .map_err(|_| D::Error::invalid_length(len, &"one [mg, eg] pair per rank 2 to 7"))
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

    /// Pawns and kings have no weight for mobility or the king attack, and every other kind has
    /// its own.
    #[test]
    fn weights_per_piece_kind() {
        let params = EvalParams::default();
        for kind in [PieceKind::Pawn, PieceKind::King] {
            assert_eq!(params.mobility.per_square(kind), TaperedScore::ZERO);
            assert_eq!(params.king_safety.per_attack(kind), TaperedScore::ZERO);
        }
        let mobility = &params.mobility;
        let attack = &params.king_safety;
        let kinds = [
            (PieceKind::Knight, mobility.knight, attack.knight),
            (PieceKind::Bishop, mobility.bishop, attack.bishop),
            (PieceKind::Rook, mobility.rook, attack.rook),
            (PieceKind::Queen, mobility.queen, attack.queen),
        ];
        for (kind, square, zone) in kinds {
            assert_eq!(mobility.per_square(kind), square, "{kind:?}");
            assert_eq!(attack.per_attack(kind), zone, "{kind:?}");
        }
    }

    /// By default the own attack weights are the attack weights, every initiative weight is 0,
    /// and four or more attackers share the last weight.
    #[test]
    fn default_initiative_and_own_attack() {
        let params = EvalParams::default();
        assert_eq!(params.king_safety.own_attack, params.king_safety.attack());
        let initiative = &params.initiative;
        let weights = [
            initiative.development,
            initiative.open_lines,
            initiative.pawn_storm,
        ];
        assert!(
            weights
                .into_iter()
                .chain(initiative.attackers)
                .all(|weight| weight == TaperedScore::ZERO)
        );
        let counted = InitiativeParams {
            attackers: [0, 1, 2, 3, 4].map(|n| TaperedScore::new(n, -n)),
            ..initiative.clone()
        };
        for (count, n) in [(0, 0), (1, 1), (3, 3), (4, 4), (5, 4), (16, 4)] {
            assert_eq!(counted.per_attackers(count), TaperedScore::new(n, -n));
        }
    }

    /// Written weights read back as the same weights.
    #[test]
    fn written_weights_read_back() {
        let params = EvalParams::default();
        let mut changed = params.clone();
        changed.tempo = TaperedScore::new(-3, 7);
        changed.psqt.queen = changed.psqt.rook.clone();
        changed.pawns.passed[5] = TaperedScore::new(1, -1);
        changed.king_safety.own_attack.queen = TaperedScore::new(20, 1);
        changed.initiative.open_lines = TaperedScore::new(9, -2);
        changed.initiative.attackers[4] = TaperedScore::new(40, 3);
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
            DEFAULT.replace("[pawns]\n", "[pawns]\nbackward = [0, 0]\n"),
            DEFAULT.replace("[initiative]\n", "[initiative]\nspace = [0, 0]\n"),
            DEFAULT.replace(
                "[king_safety.own_attack]\n",
                "[king_safety.own_attack]\npawn = [0, 0]\n",
            ),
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
            DEFAULT.replace("shield_second = [5, 0]\n", ""),
            DEFAULT.replace("[mobility]", "[unused]"),
            DEFAULT.replace("[initiative]", "[unused]"),
            DEFAULT.replace("pawn_storm = [0, 0]\n", ""),
            DEFAULT.replace("[king_safety.own_attack]", "[king_safety.unused]"),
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
            DEFAULT.replace("passed = [[0, 5], ", "passed = ["),
            DEFAULT.replace("[50, 100]]", "[50, 100], [80, 150]]"),
            DEFAULT.replace("[50, 100]]", "[50, 100, 0]]"),
            DEFAULT.replace(
                "attackers = [[0, 0], [0, 0], [0, 0], [0, 0], [0, 0]]",
                "attackers = [[0, 0], [0, 0], [0, 0], [0, 0]]",
            ),
            DEFAULT.replace(
                "attackers = [[0, 0], [0, 0], [0, 0], [0, 0], [0, 0]]",
                "attackers = [[0, 0], [0, 0], [0, 0], [0, 0], [0, 0], [0, 0]]",
            ),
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
