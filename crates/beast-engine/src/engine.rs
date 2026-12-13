//! [`Engine`]: the position, the options and the searcher of one game, and the thread a search
//! runs on (ADR 0043).

use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use std::path::Path;

use beast_core::position::{FenError, MoveParseError, Position};
use beast_core::types::{Depth, Score};
use beast_eval::{ClassicalEval, EvalParams};
use beast_search::{SearchObserver, SearchResult, Searcher};
use beast_style::{StylePolicy, StyleProfile};

use crate::options::{self, Change, OptionError};
use crate::time::{self, GoRequest, TimePolicy};

/// The searcher the engine plays with: the classical evaluation under the weights of a profile,
/// and the policy of that profile.
type StyleSearcher = Searcher<ClassicalEval, StylePolicy>;

/// How an engine is set up before any option.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct EngineConfig {
    /// The style the engine starts with, until `Aggression` or `StyleFile` sets another.
    pub style: StyleProfile,
    /// The limits of a search that the `go` request leaves to the engine.
    pub time: TimePolicy,
    /// The size of the transposition table, in megabytes.
    pub hash_mb: usize,
}

/// The classical engine: the neutral style, 50 ms per move and a transposition table of 16 MB.
impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            style: StyleProfile::NEUTRAL,
            time: TimePolicy::default(),
            // Invariant: the default of `Hash` is 16, which fits in any `usize`.
            hash_mb: usize::try_from(options::HASH.default).expect("16 fits in a usize"),
        }
    }
}

/// Why a `position` could not be set up; the engine then has no position (ADR 0043).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PositionError {
    /// The FEN is not valid.
    Fen(FenError),
    /// A move is not a legal move of the position it is played in.
    Move {
        /// The index of the move in the list, from 0.
        index: usize,
        /// The move as the GUI wrote it.
        text: String,
        /// Why the move was refused.
        error: MoveParseError,
    },
}

/// The message for the GUI.
impl fmt::Display for PositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fen(error) => write!(f, "invalid FEN: {error}"),
            Self::Move { index, text, error } => {
                write!(f, "move {} `{text}`: {error}", index + 1)
            }
        }
    }
}

/// The source is the error of `beast-core`.
impl Error for PositionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Fen(error) => Some(error),
            Self::Move { error, .. } => Some(error),
        }
    }
}

/// A search running on its own thread.
#[derive(Debug)]
pub struct SearchHandle(JoinHandle<SearchResult>);

impl SearchHandle {
    /// Waits for the end of the search and returns its result.
    ///
    /// # Panics
    ///
    /// If the search panicked, with its panic.
    #[must_use]
    pub fn join(self) -> SearchResult {
        self.0
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    /// Whether the search has ended, so that [`SearchHandle::join`] returns at once.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.0.is_finished()
    }
}

/// The engine of one GUI session: the position, the options and the searcher.
#[derive(Debug)]
pub struct Engine {
    /// The configuration the engine was made with.
    config: EngineConfig,
    /// The position to search; `None` after a `position` that failed.
    position: Option<Position>,
    /// The nodes per move of the option `NodesPerMove`, 0 for none.
    nodes_per_move: u64,
    /// The size of the transposition table, in megabytes, of the option `Hash`.
    hash_mb: usize,
    /// The level of the option `Aggression`, 0 to 100.
    aggression: u8,
    /// The style the engine plays with.
    style: StyleProfile,
    /// The searcher, locked by the search thread while it searches.
    searcher: Arc<Mutex<StyleSearcher>>,
    /// Set to stop the running search.
    stop: Arc<AtomicBool>,
}

impl Engine {
    /// An engine set up by `cfg`, with the start position.
    ///
    /// # Panics
    ///
    /// Never: the default of `Aggression` is 0, which fits in a `u8`.
    #[must_use]
    pub fn new(cfg: EngineConfig) -> Self {
        Self {
            config: cfg,
            position: Some(Position::startpos()),
            nodes_per_move: options::NODES_PER_MOVE.default,
            hash_mb: cfg.hash_mb,
            // Invariant: the default of `Aggression` is 0, which fits in a `u8`.
            aggression: u8::try_from(options::AGGRESSION.default).expect("0 fits in a u8"),
            style: cfg.style,
            searcher: Arc::new(Mutex::new(searcher(cfg.hash_mb, &cfg.style))),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Sets the option `name` to `value`; waits for a running search. `Aggression` sets the
    /// profile of its level and `StyleFile` the profile of its file, or that of the level when
    /// empty; the option set last decides, and a new profile clears the tables (ADR 0059).
    ///
    /// # Errors
    ///
    /// [`OptionError`] if no option has the name, the value is outside its bounds, or the style
    /// file cannot be read or is not a valid profile; the engine then stays as it was.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), OptionError> {
        match options::parse(name, value)? {
            Change::Hash(megabytes) => {
                self.hash_mb = megabytes;
                *self.lock() = searcher(megabytes, &self.style);
            }
            Change::NodesPerMove(nodes) => self.nodes_per_move = nodes,
            Change::Aggression(level) => {
                self.aggression = level;
                self.set_style(self.leveled());
            }
            Change::StyleFile(None) => self.set_style(self.leveled()),
            Change::StyleFile(Some(path)) => self.set_style(read_style(&path)?),
        }
        Ok(())
    }

    /// The style the engine plays with.
    #[must_use]
    pub const fn style(&self) -> &StyleProfile {
        &self.style
    }

    /// The profile of the level of `Aggression`.
    fn leveled(&self) -> StyleProfile {
        StyleProfile::at_level(f32::from(self.aggression) / 100.0)
    }

    /// Plays with `style` from now on: a searcher of its weights and policy, with empty tables.
    fn set_style(&mut self, style: StyleProfile) {
        self.style = style;
        *self.lock() = searcher(self.hash_mb, &style);
    }

    /// Prepares for a new game: the search tables are cleared, so a search repeats exactly what
    /// it did after the engine was made; waits for a running search.
    pub fn new_game(&mut self) {
        self.lock().clear();
    }

    /// Sets the position to the FEN `fen`, or the start position without one, after the moves
    /// `moves` in UCI notation.
    ///
    /// # Errors
    ///
    /// [`PositionError`] for a FEN or a move that is not valid; the engine then has no position
    /// until a `set_position` succeeds.
    pub fn set_position(&mut self, fen: Option<&str>, moves: &[&str]) -> Result<(), PositionError> {
        self.position = None;
        let mut pos = match fen {
            Some(fen) => Position::from_fen(fen).map_err(PositionError::Fen)?,
            None => Position::startpos(),
        };
        for (index, &text) in moves.iter().enumerate() {
            let mv = pos
                .parse_uci_move(text)
                .map_err(|error| PositionError::Move {
                    index,
                    text: text.to_owned(),
                    error,
                })?;
            pos.make_move(mv);
        }
        self.position = Some(pos);
        Ok(())
    }

    /// Starts a search of the position for `req` on its own thread, which reports every completed
    /// iteration to `obs`. Without a position the search ends at once without a move.
    #[must_use]
    pub fn go(&mut self, req: GoRequest, obs: Box<dyn SearchObserver + Send>) -> SearchHandle {
        self.stop.store(false, Ordering::Relaxed);
        let position = self.position.clone();
        let limits = position
            .as_ref()
            .map(|pos| time::limits(&req, self.policy(), pos.side_to_move()));
        let searcher = Arc::clone(&self.searcher);
        let stop = Arc::clone(&self.stop);
        let mut obs = obs;
        SearchHandle(thread::spawn(move || {
            let (Some(mut pos), Some(limits)) = (position, limits) else {
                return no_move();
            };
            let mut searcher = searcher.lock().unwrap_or_else(PoisonError::into_inner);
            // The side to move at the root is the engine's own side (ADR 0057).
            searcher.eval_mut().set_own_side(Some(pos.side_to_move()));
            searcher.search(&mut pos, &limits, &stop, obs.as_mut())
        }))
    }

    /// Stops the running search, which then returns the result of its last completed iteration.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The policy of a search that the `go` request leaves to the engine.
    const fn policy(&self) -> TimePolicy {
        if self.nodes_per_move > 0 {
            TimePolicy::Nodes(self.nodes_per_move)
        } else {
            self.config.time
        }
    }

    /// The searcher, once no search holds it. A search that panicked leaves it as it was, which
    /// is still a valid searcher.
    fn lock(&self) -> MutexGuard<'_, StyleSearcher> {
        self.searcher.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A searcher of `style`, the default weights changed by the profile and its policy, with a
/// transposition table of `megabytes`.
fn searcher(megabytes: usize, style: &StyleProfile) -> StyleSearcher {
    Searcher::new(
        ClassicalEval::new(style.eval_params(&EvalParams::default())),
        StylePolicy::new(*style),
        megabytes,
    )
}

/// The profile of the file `path`.
///
/// # Errors
///
/// [`OptionError::StyleFile`] with the kind of the I/O error, which reads the same on every
/// system, or the error of the profile on one line, since the GUI reads it as one `info string`.
fn read_style(path: &Path) -> Result<StyleProfile, OptionError> {
    let refused = |reason: &str| OptionError::StyleFile {
        path: path.display().to_string(),
        reason: reason
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    };
    let text = std::fs::read_to_string(path).map_err(|error| refused(&error.kind().to_string()))?;
    StyleProfile::from_toml(&text).map_err(|error| refused(&error.to_string()))
}

/// The result of a search without a position: no move, nothing searched.
fn no_move() -> SearchResult {
    SearchResult {
        best: None,
        ponder: None,
        score: Score::DRAW,
        depth: Depth::ZERO,
        nodes: 0,
        pv: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use beast_core::types::Color;
    use beast_search::IterationInfo;
    use beast_style::Component;

    use super::*;

    /// An observer that keeps nothing.
    struct Quiet;

    /// Ignores the report.
    impl SearchObserver for Quiet {
        fn on_iteration(&mut self, _: &IterationInfo) {}
    }

    /// A request for `nodes` nodes.
    fn nodes(nodes: u64) -> GoRequest {
        GoRequest {
            nodes: Some(nodes),
            ..GoRequest::default()
        }
    }

    /// The result of a search of the engine's position for `req`.
    fn search(engine: &mut Engine, req: GoRequest) -> SearchResult {
        engine.go(req, Box::new(Quiet)).join()
    }

    /// An engine with the default configuration.
    fn engine() -> Engine {
        Engine::new(EngineConfig::default())
    }

    /// A new engine searches the start position.
    #[test]
    fn starts_from_the_start_position() {
        let mut engine = engine();
        let result = search(&mut engine, nodes(2_000));
        assert_eq!(result.nodes, 2_000);
        assert!(
            result
                .best
                .is_some_and(|mv| Position::startpos().is_legal(mv))
        );
    }

    /// Moves are played from the FEN or the start position, and the search answers in the
    /// position they reach.
    #[test]
    fn plays_the_moves() {
        let mut engine = engine();
        let fen = "4k3/8/8/8/8/8/8/R3K3 w Q - 0 1";
        assert_eq!(engine.set_position(Some(fen), &["e1c1", "e8e7"]), Ok(()));
        let mut expected = Position::from_fen(fen).unwrap_or_else(|e| panic!("{e}"));
        for uci in ["e1c1", "e8e7"] {
            let mv = expected
                .parse_uci_move(uci)
                .unwrap_or_else(|e| panic!("{e}"));
            expected.make_move(mv);
        }
        assert_eq!(engine.position.as_ref(), Some(&expected));
        let result = search(&mut engine, nodes(500));
        assert!(result.best.is_some_and(|mv| expected.is_legal(mv)));
        assert_eq!(engine.set_position(None, &["e2e4"]), Ok(()));
        let mut start = Position::startpos();
        start.make_move(
            start
                .parse_uci_move("e2e4")
                .unwrap_or_else(|e| panic!("{e}")),
        );
        assert_eq!(engine.position, Some(start));
    }

    /// A FEN or a move that fails, `0000` included, leaves the engine without a position, and
    /// `go` then answers without a move; the next good `position` restores play.
    #[test]
    fn failed_positions_leave_none() {
        let mut engine = engine();
        let fen = engine.set_position(Some("8/8/8/8/8/8/8/8 w - - 0 1"), &[]);
        assert!(matches!(fen, Err(PositionError::Fen(_))), "{fen:?}");
        assert_eq!(engine.position, None);
        assert_eq!(search(&mut engine, nodes(100)), no_move());
        for (moves, index) in [
            (&["e2e4", "e7e5", "e1e3"][..], 2),
            (&["e2e4", "0000"][..], 1),
        ] {
            assert_eq!(engine.set_position(None, &["e2e4"]), Ok(()));
            let error = engine.set_position(None, moves);
            assert!(
                matches!(&error, Err(PositionError::Move { index: i, text, .. }) if *i == index && text == moves[index]),
                "{error:?}"
            );
            assert_eq!(engine.position, None);
            assert_eq!(search(&mut engine, nodes(100)).best, None);
        }
        assert_eq!(engine.set_position(None, &[]), Ok(()));
        assert!(search(&mut engine, nodes(100)).best.is_some());
    }

    /// A root without a legal move gives no move either.
    #[test]
    fn mate_and_stalemate_give_no_move() {
        let mut engine = engine();
        for fen in [
            "R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1",
            "7k/5Q2/6K1/8/8/8/8/8 b - - 0 1",
        ] {
            assert_eq!(engine.set_position(Some(fen), &[]), Ok(()));
            assert_eq!(search(&mut engine, nodes(100)).best, None, "{fen}");
        }
    }

    /// `stop` ends an infinite search, which still has a move, and the next search is not
    /// stopped by it.
    #[test]
    fn stop_ends_an_infinite_search() {
        let mut engine = engine();
        let handle = engine.go(
            GoRequest {
                infinite: true,
                ..GoRequest::default()
            },
            Box::new(Quiet),
        );
        thread::sleep(Duration::from_millis(50));
        assert!(!handle.is_finished());
        engine.stop();
        let result = handle.join();
        assert!(result.best.is_some());
        assert!(result.depth >= Depth::ONE);
        // The next search starts with the flag cleared and runs to its own limit.
        assert_eq!(search(&mut engine, nodes(5_000)).nodes, 5_000);
    }

    /// The tables carry over from one search to the next, and `new_game` makes the engine repeat
    /// its first search exactly.
    #[test]
    fn new_game_repeats_the_first_search() {
        let mut engine = engine();
        let depth = GoRequest {
            depth: Some(Depth::new(5)),
            ..GoRequest::default()
        };
        let first = search(&mut engine, depth);
        let second = search(&mut engine, depth);
        assert_ne!(first.nodes, second.nodes);
        engine.new_game();
        assert_eq!(search(&mut engine, depth), first);
    }

    /// `NodesPerMove` makes a search the request leaves to the engine node-limited, the request's
    /// own limits still win, and 0 restores the time policy.
    #[test]
    fn nodes_per_move() {
        let mut engine = engine();
        assert_eq!(engine.set_option("NodesPerMove", "3000"), Ok(()));
        assert_eq!(search(&mut engine, GoRequest::default()).nodes, 3_000);
        assert_eq!(search(&mut engine, nodes(700)).nodes, 700);
        assert_eq!(engine.set_option("NodesPerMove", "0"), Ok(()));
        assert_eq!(engine.policy(), TimePolicy::default());
    }

    /// `Hash` makes a new, empty searcher: a search after it repeats that of a new engine.
    #[test]
    fn hash_resizes_and_clears() {
        let mut engine = engine();
        let depth = GoRequest {
            depth: Some(Depth::new(4)),
            ..GoRequest::default()
        };
        let first = search(&mut engine, depth);
        assert_eq!(engine.set_option("Hash", "16"), Ok(()));
        assert_eq!(search(&mut engine, depth), first);
        assert_eq!(engine.set_option("Hash", "1"), Ok(()));
        assert!(search(&mut engine, depth).best.is_some());
        assert!(engine.set_option("Hash", "0").is_err());
        assert!(engine.set_option("Style", "1").is_err());
    }

    /// The path of the test profile `name` in `tests/styles/`.
    fn style_file(name: &str) -> String {
        format!("{}/tests/styles/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    /// A search to depth 5 of a middlegame position.
    fn middlegame(engine: &mut Engine) -> SearchResult {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        assert_eq!(engine.set_position(Some(fen), &[]), Ok(()));
        search(
            engine,
            GoRequest {
                depth: Some(Depth::new(5)),
                ..GoRequest::default()
            },
        )
    }

    /// The engine starts with the style of its configuration, neutral by default.
    #[test]
    fn starts_with_the_configured_style() {
        assert_eq!(engine().style(), &StyleProfile::NEUTRAL);
        let max = Engine::new(EngineConfig {
            style: StyleProfile::MAX,
            ..EngineConfig::default()
        });
        assert_eq!(max.style(), &StyleProfile::MAX);
        assert_eq!(
            max.lock().eval_mut().params(),
            &StyleProfile::MAX.eval_params(&EvalParams::default())
        );
    }

    /// A profile that changes only the search plays with its policy: the evaluation is the
    /// classical one, yet the search differs from the neutral search.
    #[test]
    fn style_reaches_the_search() {
        let neutral = middlegame(&mut engine());
        let only_search = StyleProfile::only(Component::KingThreatLmrRelief, 1.0);
        assert_eq!(
            only_search.eval_params(&EvalParams::default()),
            EvalParams::default()
        );
        let mut relieved = Engine::new(EngineConfig {
            style: only_search,
            ..EngineConfig::default()
        });
        assert_ne!(middlegame(&mut relieved), neutral);
    }

    /// `Hash` keeps the style: the new searcher plays the profile set before it.
    #[test]
    fn hash_keeps_the_style() {
        let mut engine = engine();
        assert_eq!(engine.set_option("Aggression", "100"), Ok(()));
        let first = middlegame(&mut engine);
        assert_eq!(engine.set_option("Hash", "16"), Ok(()));
        assert_eq!(engine.style(), &StyleProfile::MAX);
        assert_eq!(middlegame(&mut engine), first);
    }

    /// `Aggression` sets the profile of its level with empty tables: a search after it repeats
    /// that of a new engine of that profile, and level 0 is the neutral engine again.
    #[test]
    fn aggression_sets_the_level() {
        let mut engine = engine();
        let neutral = middlegame(&mut engine);
        assert_eq!(engine.set_option("Aggression", "100"), Ok(()));
        assert_eq!(engine.style(), &StyleProfile::MAX);
        let aggressive = middlegame(&mut engine);
        let mut max = Engine::new(EngineConfig {
            style: StyleProfile::MAX,
            ..EngineConfig::default()
        });
        assert_eq!(middlegame(&mut max), aggressive);
        assert_ne!(aggressive.nodes, neutral.nodes);
        assert_eq!(engine.set_option("Aggression", "25"), Ok(()));
        assert_eq!(engine.style(), &StyleProfile::at_level(0.25));
        assert_eq!(engine.set_option("Aggression", "0"), Ok(()));
        assert_eq!(engine.style(), &StyleProfile::NEUTRAL);
        assert_eq!(middlegame(&mut engine), neutral);
        assert!(engine.set_option("Aggression", "101").is_err());
        assert_eq!(engine.style(), &StyleProfile::NEUTRAL);
    }

    /// `StyleFile` sets the profile of its file with empty tables, the option set last decides,
    /// and an empty file name goes back to the level of `Aggression`.
    #[test]
    fn style_file_sets_the_profile() {
        let mut engine = engine();
        assert_eq!(engine.set_option("Aggression", "50"), Ok(()));
        let half = middlegame(&mut engine);
        assert_eq!(
            engine.set_option("StyleFile", &style_file("max.toml")),
            Ok(())
        );
        assert_eq!(engine.style(), &StyleProfile::MAX);
        let mut max = Engine::new(EngineConfig {
            style: StyleProfile::MAX,
            ..EngineConfig::default()
        });
        assert_eq!(middlegame(&mut engine), middlegame(&mut max));
        for empty in ["", "<empty>"] {
            assert_eq!(engine.set_option("StyleFile", empty), Ok(()));
            assert_eq!(engine.style(), &StyleProfile::at_level(0.5));
        }
        assert_eq!(middlegame(&mut engine), half);
        assert_eq!(
            engine.set_option("StyleFile", &style_file("max.toml")),
            Ok(())
        );
        assert_eq!(engine.set_option("Aggression", "0"), Ok(()));
        assert_eq!(engine.style(), &StyleProfile::NEUTRAL);
    }

    /// A style file that is missing or not a valid profile is refused with the reason, and the
    /// style and the tables stay as they were.
    #[test]
    fn bad_style_files_keep_the_style() {
        let mut engine = engine();
        assert_eq!(engine.set_option("Aggression", "100"), Ok(()));
        let first = middlegame(&mut engine);
        let second = middlegame(&mut engine);
        assert_ne!(first.nodes, second.nodes);
        for (name, reason) in [
            ("missing.toml", "entity not found".to_owned()),
            (
                "negative_scale.toml",
                "invalid style profile: `king_attack_scale` must not be negative".to_owned(),
            ),
        ] {
            let path = style_file(name);
            assert_eq!(
                engine.set_option("StyleFile", &path),
                Err(OptionError::StyleFile { path, reason })
            );
            assert_eq!(engine.style(), &StyleProfile::MAX);
        }
        let path = style_file("unknown_key.toml");
        let Err(OptionError::StyleFile { reason, .. }) = engine.set_option("StyleFile", &path)
        else {
            panic!("{path} is accepted");
        };
        assert!(reason.starts_with("invalid style profile: "), "{reason}");
        assert!(reason.contains("aggression"), "{reason}");
        assert!(!reason.contains('\n'), "{reason}");
        assert_eq!(engine.style(), &StyleProfile::MAX);
        // The tables were kept: the third search continues from the second.
        assert_ne!(middlegame(&mut engine), first);
        engine.new_game();
        assert_eq!(middlegame(&mut engine), first);
    }

    /// Each search makes the side to move at the root the engine's own side.
    #[test]
    fn root_side_is_the_own_side() {
        let mut engine = engine();
        assert_eq!(engine.lock().eval_mut().own_side(), None);
        assert_eq!(engine.set_position(None, &["e2e4"]), Ok(()));
        let _ = search(&mut engine, nodes(100));
        assert_eq!(engine.lock().eval_mut().own_side(), Some(Color::Black));
        assert_eq!(engine.set_position(None, &[]), Ok(()));
        let _ = search(&mut engine, nodes(100));
        assert_eq!(engine.lock().eval_mut().own_side(), Some(Color::White));
    }

    /// The messages name what went wrong.
    #[test]
    fn error_messages() {
        let mut engine = engine();
        let Err(error) = engine.set_position(None, &["e2e5"]) else {
            panic!("e2e5 is accepted");
        };
        assert_eq!(error.to_string(), "move 1 `e2e5`: illegal move");
        assert!(error.source().is_some());
    }
}
