//! [`Engine`]: the position, the options and the searcher of one game, and the thread a search
//! runs on (ADR 0043).

use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use beast_core::position::{FenError, MoveParseError, Position};
use beast_core::types::{Depth, Score};
use beast_eval::{ClassicalEval, EvalParams};
use beast_search::{ClassicalPolicy, SearchObserver, SearchResult, Searcher};

use crate::options::{self, Change, OptionError};
use crate::time::{self, GoRequest, TimePolicy};

/// The searcher the engine plays with: the classical evaluation and policy.
type ClassicalSearcher = Searcher<ClassicalEval, ClassicalPolicy>;

/// How an engine is set up before any option.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct EngineConfig {
    /// The limits of a search that the `go` request leaves to the engine.
    pub time: TimePolicy,
    /// The size of the transposition table, in megabytes.
    pub hash_mb: usize,
}

/// 50 ms per move and a transposition table of 16 MB.
impl Default for EngineConfig {
    fn default() -> Self {
        Self {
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
    /// The searcher, locked by the search thread while it searches.
    searcher: Arc<Mutex<ClassicalSearcher>>,
    /// Set to stop the running search.
    stop: Arc<AtomicBool>,
}

impl Engine {
    /// An engine set up by `cfg`, with the start position.
    #[must_use]
    pub fn new(cfg: EngineConfig) -> Self {
        Self {
            config: cfg,
            position: Some(Position::startpos()),
            nodes_per_move: options::NODES_PER_MOVE.default,
            searcher: Arc::new(Mutex::new(searcher(cfg.hash_mb))),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Sets the option `name` to `value`; waits for a running search.
    ///
    /// # Errors
    ///
    /// [`OptionError`] if no option has the name or the value is outside its bounds.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), OptionError> {
        match options::parse(name, value)? {
            Change::Hash(megabytes) => *self.lock() = searcher(megabytes),
            Change::NodesPerMove(nodes) => self.nodes_per_move = nodes,
        }
        Ok(())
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
    fn lock(&self) -> MutexGuard<'_, ClassicalSearcher> {
        self.searcher.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A searcher with a transposition table of `megabytes`.
fn searcher(megabytes: usize) -> ClassicalSearcher {
    Searcher::new(
        ClassicalEval::new(EvalParams::default()),
        ClassicalPolicy,
        megabytes,
    )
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

    use beast_search::IterationInfo;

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
