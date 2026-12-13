//! `cargo xtask openings`: the balanced positions of the SPRT tests (ADR 0049). It plays 8 random
//! legal half-moves from the start position with a seeded `SplitMix64` generator, asks `beast-uci`
//! for a depth 8 score of each new position, and keeps a position whose score is within
//! ±50 centipawns, until it has 1000 of them in `xtask/data/sprt.epd`.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use shakmaty::{Chess, Position};

use crate::pgn;
use crate::self_play::build_engine;

/// The file of positions, relative to the workspace root.
pub(crate) const SPRT_OPENINGS: &str = "xtask/data/sprt.epd";

/// The number of positions in [`SPRT_OPENINGS`].
pub(crate) const SPRT_OPENING_COUNT: usize = 1000;

/// The seed of the generator: the ASCII bytes of `beast`.
const SEED: u64 = 0x62_6561_7374;

/// The random half-moves played from the start position.
const PLIES: usize = 8;

/// The depth of the search that scores a position.
const DEPTH: u32 = 8;

/// The greatest score, in centipawns either way, of a kept position.
const MARGIN: i32 = 50;

/// The candidates scored at a time, one engine per thread; the kept positions are taken from them in
/// order, so the result does not depend on the number of threads.
const CHUNK: usize = 256;

/// The most candidates tried before the command gives up.
const MAX_CANDIDATES: usize = 100_000;

pub fn run(root: &Path) -> Result<()> {
    let engine = root.join(build_engine(root)?);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut rng = SplitMix64::new(SEED);
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    let mut tried = 0;
    while kept.len() < SPRT_OPENING_COUNT {
        ensure!(
            tried < MAX_CANDIDATES,
            "only {} balanced positions in {MAX_CANDIDATES} candidates",
            kept.len()
        );
        let mut chunk = Vec::with_capacity(CHUNK);
        while chunk.len() < CHUNK {
            tried += 1;
            if let Some(epd) = candidate(&mut rng)
                && seen.insert(epd.clone())
            {
                chunk.push(epd);
            }
        }
        let scores = score_all(&engine, &chunk, threads)?;
        for (epd, score) in chunk.into_iter().zip(scores) {
            if kept.len() < SPRT_OPENING_COUNT && score.is_some_and(|cp| cp.abs() <= MARGIN) {
                kept.push(epd);
            }
        }
        println!("openings: {} kept of {tried} tried", kept.len());
    }
    let path = root.join(SPRT_OPENINGS);
    let mut text = kept.join("\n");
    text.push('\n');
    std::fs::write(&path, text).with_context(|| format!("failed to write {}", path.display()))?;
    println!("openings: wrote {SPRT_OPENING_COUNT} positions to {SPRT_OPENINGS}");
    Ok(())
}

/// The `SplitMix64` generator of Steele, Lea and Flood: a 64-bit state advanced by a constant and
/// mixed into each output.
#[derive(Clone, Debug)]
pub(crate) struct SplitMix64(u64);

impl SplitMix64 {
    /// A generator whose state starts at `seed`.
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next 64 random bits.
    pub(crate) const fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number below `bound`, which is not 0.
    fn below(&mut self, bound: usize) -> usize {
        // Invariant: a `usize` fits in a `u64` on every supported target, and the remainder is
        // below `bound`, so it fits back.
        let bound = u64::try_from(bound).expect("a usize fits in a u64");
        usize::try_from(self.next() % bound).expect("the remainder is below a usize")
    }
}

/// The position after [`PLIES`] random legal half-moves from the start, as its EPD, or `None` when
/// the game ends on the way or at the end.
fn candidate(rng: &mut SplitMix64) -> Option<String> {
    let mut pos = Chess::default();
    for _ in 0..PLIES {
        let moves = pos.legal_moves();
        if moves.is_empty() {
            return None;
        }
        pos.play_unchecked(moves[rng.below(moves.len())]);
    }
    open(&pos)
}

/// The EPD of `pos`, or `None` when the position ends the game.
fn open(pos: &Chess) -> Option<String> {
    let ends = pos.legal_moves().is_empty() || pos.is_insufficient_material();
    (!ends).then(|| pgn::key(pos))
}

/// The depth [`DEPTH`] scores of `positions` in centipawns, `None` for a mate score, by `threads`
/// engines at once.
fn score_all(engine: &Path, positions: &[String], threads: usize) -> Result<Vec<Option<i32>>> {
    let share = positions.len().div_ceil(threads.max(1));
    std::thread::scope(|scope| {
        let workers: Vec<_> = positions
            .chunks(share)
            .map(|part| {
                scope.spawn(move || -> Result<Vec<Option<i32>>> {
                    let mut uci = Uci::start(engine)?;
                    part.iter().map(|epd| uci.score(epd)).collect()
                })
            })
            .collect();
        let mut scores = Vec::with_capacity(positions.len());
        for worker in workers {
            match worker.join() {
                Ok(part) => scores.extend(part?),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        Ok(scores)
    })
}

/// A running `beast-uci` process.
struct Uci {
    /// The process, waited for when dropped.
    child: Child,
    /// Its input.
    input: ChildStdin,
    /// Its output, line by line.
    output: BufReader<ChildStdout>,
}

impl Uci {
    /// Starts the engine at `path` and waits for `uciok`.
    fn start(path: &Path) -> Result<Self> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .with_context(|| format!("failed to start {}", path.display()))?;
        let input = child.stdin.take().context("no stdin")?;
        let output = BufReader::new(child.stdout.take().context("no stdout")?);
        let mut uci = Self {
            child,
            input,
            output,
        };
        uci.send("uci")?;
        uci.read_until("uciok")?;
        Ok(uci)
    }

    /// The depth [`DEPTH`] score of `epd` from a cleared engine, `None` for a mate score.
    fn score(&mut self, epd: &str) -> Result<Option<i32>> {
        self.send("ucinewgame")?;
        self.send(&format!("position fen {epd}"))?;
        self.send(&format!("go depth {DEPTH}"))?;
        let lines = self.read_until("bestmove")?;
        lines
            .iter()
            .rev()
            .find_map(|line| parse_score(line))
            .with_context(|| format!("no score for `{epd}`"))
            .map(|score| match score {
                Score::Centipawns(cp) => Some(cp),
                Score::Mate => None,
            })
    }

    /// Sends `line`.
    fn send(&mut self, line: &str) -> Result<()> {
        writeln!(self.input, "{line}").context("the engine closed its input")?;
        self.input.flush().context("the engine closed its input")
    }

    /// The lines up to and including the first that starts with `word`.
    fn read_until(&mut self, word: &str) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        loop {
            let mut line = String::new();
            if self.output.read_line(&mut line)? == 0 {
                bail!("the engine stopped before `{word}`");
            }
            let line = line.trim_end().to_owned();
            let done = line.starts_with(word);
            lines.push(line);
            if done {
                return Ok(lines);
            }
        }
    }
}

/// Ends the engine.
impl Drop for Uci {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.wait();
    }
}

/// The score of an `info` line.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Score {
    /// A score in centipawns.
    Centipawns(i32),
    /// A mate, for either side.
    Mate,
}

/// The score of the UCI line `line`, if it is an `info` line with one; the free text of an
/// `info string` has none.
fn parse_score(line: &str) -> Option<Score> {
    let mut words = line.split_whitespace();
    if words.next() != Some("info") {
        return None;
    }
    while let Some(word) = words.next() {
        if word == "string" {
            return None;
        }
        if word == "score" {
            return match (words.next(), words.next()) {
                (Some("cp"), Some(cp)) => cp.parse().ok().map(Score::Centipawns),
                (Some("mate"), Some(_)) => Some(Score::Mate),
                _ => None,
            };
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first outputs for seed 0 are those of the reference implementation.
    #[test]
    fn splitmix64_reference() {
        let mut rng = SplitMix64::new(0);
        assert_eq!(rng.next(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(rng.next(), 0x6E78_9E6A_A1B9_65F4);
        assert_eq!(rng.next(), 0x06C4_5D18_8009_454F);
    }

    /// Candidates repeat for a seed, are legal positions after eight half-moves, and differ between
    /// seeds.
    #[test]
    fn candidates_repeat_for_a_seed() {
        let draw = |seed| {
            let mut rng = SplitMix64::new(seed);
            (0..20)
                .filter_map(|_| candidate(&mut rng))
                .collect::<Vec<_>>()
        };
        let first = draw(SEED);
        assert_eq!(first, draw(SEED));
        assert_ne!(first, draw(SEED + 1));
        assert!(first.len() >= 18, "{first:?}");
        for epd in &first {
            let text = format!("{epd}\n");
            assert!(crate::self_play::parse_openings(&text, 1).is_ok(), "{epd}");
            // Eight half-moves from the start: White to move again.
            assert_eq!(epd.split(' ').nth(1), Some("w"), "{epd}");
        }
    }

    /// A position that ends the game is no candidate: checkmate, stalemate, bare kings.
    #[test]
    fn positions_that_end_the_game() {
        let position = |fen: &str| -> Chess {
            shakmaty::fen::Fen::from_ascii(fen.as_bytes())
                .ok()
                .and_then(|fen| fen.into_position(shakmaty::CastlingMode::Standard).ok())
                .unwrap_or_else(|| panic!("{fen}"))
        };
        for fen in [
            "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3",
            "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
            "8/8/4k3/8/8/8/8/K7 w - - 0 1",
        ] {
            assert_eq!(open(&position(fen)), None, "{fen}");
        }
        assert_eq!(
            open(&Chess::default()).as_deref(),
            Some("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -")
        );
    }

    /// Scores of `info` lines in centipawns and mates; other lines have none.
    #[test]
    fn scores_of_info_lines() {
        assert_eq!(
            parse_score("info depth 8 score cp -12 nodes 900 nps 1 time 2 pv e2e4"),
            Some(Score::Centipawns(-12))
        );
        assert_eq!(
            parse_score("info depth 3 score mate -2 nodes 9 pv h7h8"),
            Some(Score::Mate)
        );
        assert_eq!(parse_score("info string score cp 5"), None);
        assert_eq!(parse_score("bestmove e2e4"), None);
        assert_eq!(parse_score("info depth 1 score cp"), None);
        assert_eq!(parse_score("info depth 1 score lowerbound 5"), None);
    }

    /// The committed set: the positions ADR 0049 asks for.
    #[test]
    fn sprt_openings_file() {
        let text = include_str!("../data/sprt.epd");
        let positions = crate::self_play::parse_openings(text, SPRT_OPENING_COUNT)
            .unwrap_or_else(|e| panic!("{e:#}"));
        assert_eq!(positions.len(), SPRT_OPENING_COUNT);
    }
}
