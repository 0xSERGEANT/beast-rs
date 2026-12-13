//! The UCI session (ADR 0045): the lines of the GUI, the reports of the search and its end all
//! arrive as [`Event`]s on one channel, and [`Session`] handles them one at a time, so that it
//! answers `isready` and `stop` while a search runs.

use std::io::{self, BufRead, Write};
use std::sync::mpsc::{self, Sender};
use std::thread;

use beast_engine::options::{ALL, EMPTY, EngineOption};
use beast_engine::{Depth, Engine, GoRequest, IterationInfo, Move, SearchObserver, SearchResult};

use crate::parser::{Command, GoParams, parse, repair_fen};

/// What the session handles next.
#[derive(Clone, Debug)]
pub enum Event {
    /// A line from the GUI.
    Line(String),
    /// The report of a completed iteration of the running search.
    Info(IterationInfo),
    /// The end of the running search.
    Done(SearchResult),
    /// The GUI closed the input, which ends the session as `quit` does.
    Eof,
}

/// Whether the session goes on after an event.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Wait for the next event.
    Continue,
    /// The session is over.
    Quit,
}

/// Sends every report of a search to the session.
struct Reporter(Sender<Event>);

/// Forwards the report; a session that is gone no longer needs it.
impl SearchObserver for Reporter {
    fn on_iteration(&mut self, info: &IterationInfo) {
        let _ = self.0.send(Event::Info(info.clone()));
    }
}

/// The state of one session with a GUI.
#[derive(Debug)]
pub struct Session<W: Write> {
    /// The engine the commands go to.
    engine: Engine,
    /// Where the answers go.
    out: W,
    /// The channel of the session, which the search reports to.
    events: Sender<Event>,
    /// Whether a search is running.
    searching: bool,
    /// Whether the session ends once the running search does.
    quitting: bool,
    /// The commands that wait for the end of the running search, in order: those that change the
    /// position, the options or the tables.
    deferred: Vec<Command>,
}

impl<W: Write> Session<W> {
    /// A session of `engine` that writes to `out` and gets the events of its searches on
    /// `events`, the channel the caller reads from.
    pub const fn new(engine: Engine, out: W, events: Sender<Event>) -> Self {
        Self {
            engine,
            out,
            events,
            searching: false,
            quitting: false,
            deferred: Vec::new(),
        }
    }

    /// Whether a search is running.
    #[must_use]
    pub const fn is_searching(&self) -> bool {
        self.searching
    }

    /// Handles `event` and writes the answers it calls for.
    ///
    /// # Errors
    ///
    /// The error of a write to the output.
    pub fn handle(&mut self, event: Event) -> io::Result<Flow> {
        match event {
            Event::Line(line) => match parse(&line) {
                Some(command) => self.command(command),
                None => Ok(Flow::Continue),
            },
            Event::Info(info) => {
                self.info(&info)?;
                Ok(Flow::Continue)
            }
            Event::Done(result) => self.done(&result),
            Event::Eof => self.command(Command::Quit),
        }
    }

    /// Handles `command`: at once, or after the running search for the commands that change what
    /// the search uses.
    fn command(&mut self, command: Command) -> io::Result<Flow> {
        match command {
            Command::Uci => self.uci()?,
            Command::IsReady => self.line("readyok")?,
            Command::Debug(_) | Command::Register => {}
            Command::Stop | Command::PonderHit => {
                if self.searching {
                    self.engine.stop();
                }
            }
            Command::Quit => {
                if !self.searching {
                    return Ok(Flow::Quit);
                }
                self.quitting = true;
                self.engine.stop();
            }
            Command::Go(params) => {
                if self.searching {
                    self.line("info string go ignored: a search is running")?;
                } else {
                    self.go(&params)?;
                }
            }
            Command::SetOption { .. } | Command::UciNewGame | Command::Position { .. } => {
                if self.searching {
                    self.deferred.push(command);
                } else {
                    self.change(command)?;
                }
            }
        }
        Ok(Flow::Continue)
    }

    /// Applies a command that changes the position, an option or the tables.
    fn change(&mut self, command: Command) -> io::Result<()> {
        let result = match command {
            Command::SetOption { name, value } => self
                .engine
                .set_option(&name, value.as_deref().unwrap_or(""))
                .map_err(|error| error.to_string()),
            Command::UciNewGame => {
                self.engine.new_game();
                Ok(())
            }
            Command::Position { fen, moves } => {
                let fen = fen.map(|fen| repair_fen(&fen));
                let moves: Vec<&str> = moves.iter().map(String::as_str).collect();
                self.engine
                    .set_position(fen.as_deref(), &moves)
                    .map_err(|error| error.to_string())
            }
            _ => Ok(()),
        };
        match result {
            Ok(()) => Ok(()),
            Err(message) => self.line(&format!("info string {message}")),
        }
    }

    /// Identifies the engine and lists its options.
    fn uci(&mut self) -> io::Result<()> {
        self.line(concat!("id name beast-rs ", env!("CARGO_PKG_VERSION")))?;
        self.line("id author the beast-rs authors")?;
        for option in ALL {
            self.line(&match option {
                EngineOption::Spin(spin) => format!(
                    "option name {} type spin default {} min {} max {}",
                    spin.name, spin.default, spin.min, spin.max
                ),
                EngineOption::String(string) => format!(
                    "option name {} type string default {}",
                    string.name,
                    if string.default.is_empty() {
                        EMPTY
                    } else {
                        string.default
                    }
                ),
            })?;
        }
        self.line("uciok")
    }

    /// Starts a search for `params`, whose end arrives as [`Event::Done`].
    fn go(&mut self, params: &GoParams) -> io::Result<()> {
        if !params.searchmoves.is_empty() {
            self.line("info string searchmoves is not supported: every move is searched")?;
        }
        let req = GoRequest {
            wtime: params.wtime,
            btime: params.btime,
            depth: params
                .depth
                .map(|depth| Depth::new(i32::try_from(depth).unwrap_or(i32::MAX))),
            nodes: params.nodes,
            movetime: params.movetime,
            infinite: params.infinite,
            ponder: params.ponder,
        };
        let handle = self.engine.go(req, Box::new(Reporter(self.events.clone())));
        let events = self.events.clone();
        thread::spawn(move || {
            let _ = events.send(Event::Done(handle.join()));
        });
        self.searching = true;
        Ok(())
    }

    /// Prints the report of a completed iteration.
    fn info(&mut self, info: &IterationInfo) -> io::Result<()> {
        let millis = info.elapsed.as_millis();
        let nps = u128::from(info.nodes) * 1000 / millis.max(1);
        let mut line = format!(
            "info depth {} score {} nodes {} nps {nps} time {millis}",
            info.depth.get(),
            info.score.to_uci(),
            info.nodes
        );
        if !info.pv.is_empty() {
            line.push_str(" pv");
            for mv in &info.pv {
                line.push(' ');
                line.push_str(&mv.to_uci());
            }
        }
        self.line(&line)
    }

    /// Prints the move of the finished search, then applies the commands that waited for it.
    fn done(&mut self, result: &SearchResult) -> io::Result<Flow> {
        self.searching = false;
        let mut line = format!(
            "bestmove {}",
            result.best.map_or_else(|| "0000".to_owned(), Move::to_uci)
        );
        if let Some(ponder) = result.ponder {
            line.push_str(" ponder ");
            line.push_str(&ponder.to_uci());
        }
        self.line(&line)?;
        if self.quitting {
            return Ok(Flow::Quit);
        }
        for command in std::mem::take(&mut self.deferred) {
            self.change(command)?;
        }
        Ok(Flow::Continue)
    }

    /// Writes `text` as one line and flushes it, so the GUI sees it at once.
    fn line(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.out, "{text}")?;
        self.out.flush()
    }
}

/// Runs a session of `engine` with the GUI on `input` and `out` until `quit` or the end of
/// `input`. A thread reads `input`, so the session answers while a search runs.
///
/// # Errors
///
/// The error of a write to `out`.
pub fn run(
    input: impl BufRead + Send + 'static,
    out: impl Write,
    engine: Engine,
) -> io::Result<()> {
    let (events, received) = mpsc::channel();
    let reader = events.clone();
    thread::spawn(move || {
        for line in input.lines() {
            let Ok(line) = line else {
                break;
            };
            if reader.send(Event::Line(line)).is_err() {
                return;
            }
        }
        let _ = reader.send(Event::Eof);
    });
    let mut session = Session::new(engine, out, events);
    for event in received {
        if session.handle(event)? == Flow::Quit {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::mpsc::Receiver;

    use beast_engine::EngineConfig;

    use super::*;

    /// A session that writes into memory, and the channel its searches report to.
    struct Harness {
        /// The session under test.
        session: Session<Vec<u8>>,
        /// The events of its searches.
        events: Receiver<Event>,
        /// How much of the output earlier calls already returned.
        read: usize,
    }

    impl Harness {
        /// A session of a new engine with the default configuration.
        fn new() -> Self {
            let (sender, events) = mpsc::channel();
            Self {
                session: Session::new(Engine::new(EngineConfig::default()), Vec::new(), sender),
                events,
                read: 0,
            }
        }

        /// Sends `line` and returns the flow it leaves.
        fn send(&mut self, line: &str) -> Flow {
            self.session
                .handle(Event::Line(line.to_owned()))
                .unwrap_or_else(|e| panic!("{e}"))
        }

        /// Handles the events of the running search until it ends, and returns the last flow.
        fn finish(&mut self) -> Flow {
            let mut flow = Flow::Continue;
            while self.session.is_searching() {
                let event = self.events.recv().unwrap_or_else(|e| panic!("{e}"));
                flow = self.session.handle(event).unwrap_or_else(|e| panic!("{e}"));
            }
            flow
        }

        /// The lines written since the last call.
        fn output(&mut self) -> Vec<String> {
            let text = String::from_utf8_lossy(&self.session.out[self.read..]).into_owned();
            self.read = self.session.out.len();
            text.lines().map(str::to_owned).collect()
        }
    }

    /// The move of a `bestmove` line, which the test knows to be the last line.
    fn best(lines: &[String]) -> String {
        let last = lines.last().unwrap_or_else(|| panic!("no output"));
        let rest = last
            .strip_prefix("bestmove ")
            .unwrap_or_else(|| panic!("{last:?} is not a bestmove"));
        rest.split(' ').next().unwrap_or_default().to_owned()
    }

    /// `uci` identifies the engine without a personal name and lists every option, an empty
    /// string default as `<empty>`; `isready`
    /// answers at once; unknown lines and `debug` are silent.
    #[test]
    fn handshake() {
        let mut h = Harness::new();
        assert_eq!(h.send("uci"), Flow::Continue);
        assert_eq!(
            h.output(),
            [
                format!("id name beast-rs {}", env!("CARGO_PKG_VERSION")),
                "id author the beast-rs authors".to_owned(),
                "option name Hash type spin default 16 min 1 max 1024".to_owned(),
                "option name NodesPerMove type spin default 0 min 0 max 1000000000".to_owned(),
                "option name Aggression type spin default 0 min 0 max 100".to_owned(),
                "option name StyleFile type string default <empty>".to_owned(),
                "uciok".to_owned(),
            ]
        );
        h.send("isready");
        h.send("hello there");
        h.send("debug on");
        h.send("register later");
        assert_eq!(h.output(), ["readyok"]);
    }

    /// A search reports every iteration in UCI form and ends with a legal `bestmove` with its
    /// ponder move.
    #[test]
    fn go_reports_and_moves() {
        let mut h = Harness::new();
        h.send("position startpos moves e2e4");
        h.send("go depth 3");
        h.finish();
        let lines = h.output();
        assert_eq!(lines.len(), 4, "{lines:?}");
        for (depth, line) in lines[..3].iter().enumerate() {
            let prefix = format!("info depth {} score cp ", depth + 1);
            assert!(line.starts_with(&prefix), "{line:?}");
            for word in [" nodes ", " nps ", " time ", " pv "] {
                assert!(line.contains(word), "{line:?}");
            }
        }
        let last = &lines[3];
        assert!(
            last.starts_with("bestmove ") && last.contains(" ponder "),
            "{last:?}"
        );
        let mv = best(&lines);
        let pv_start = lines[2].split(" pv ").nth(1).unwrap_or_default();
        assert!(pv_start.starts_with(&mv), "{lines:?}");
    }

    /// A bad FEN or move is reported, and `go` then answers `bestmove 0000`; so does a mated
    /// root. A FEN without counters is repaired.
    #[test]
    fn no_position_and_repaired_fen() {
        let mut h = Harness::new();
        h.send("position startpos moves e2e4 e2e4");
        assert_eq!(h.output(), ["info string move 2 `e2e4`: illegal move"]);
        h.send("go nodes 100");
        h.finish();
        assert_eq!(h.output(), ["bestmove 0000"]);
        h.send("position fen 8/8/8 w - - 0 1");
        assert!(h.output()[0].starts_with("info string invalid FEN: "));
        h.send("position fen R5k1/5ppp/8/8/8/8/8/6K1 b - -");
        assert_eq!(h.output(), Vec::<String>::new());
        h.send("go depth 2");
        h.finish();
        assert_eq!(h.output(), ["bestmove 0000"]);
        h.send("position fen 6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 0");
        h.send("go depth 2");
        h.finish();
        assert_eq!(best(&h.output()), "a1a8");
    }

    /// `isready` is answered during a search, a second `go` is refused, and `stop` ends an
    /// infinite search with a move.
    #[test]
    fn commands_during_a_search() {
        let mut h = Harness::new();
        h.send("go infinite");
        assert!(h.session.is_searching());
        h.send("isready");
        h.send("go depth 1");
        assert_eq!(
            h.output(),
            ["readyok", "info string go ignored: a search is running"]
        );
        h.send("stop");
        h.finish();
        let lines = h.output();
        assert!(best(&lines).len() >= 4, "{lines:?}");
    }

    /// `go ponder` searches until `ponderhit`.
    #[test]
    fn ponderhit_ends_pondering() {
        let mut h = Harness::new();
        h.send("go ponder");
        thread::sleep(std::time::Duration::from_millis(20));
        assert!(h.session.is_searching());
        h.send("ponderhit");
        h.finish();
        assert_ne!(best(&h.output()), "");
    }

    /// The commands that change what a search uses, sent during a search, apply after its
    /// `bestmove`, so the search answers in the old position and the next one in the new.
    #[test]
    fn position_waits_for_the_search() {
        let mut h = Harness::new();
        h.send("position fen 6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1");
        h.send("go infinite");
        h.send("position fen R5k1/5ppp/8/8/8/8/8/6K1 b - - 1 1");
        h.send("stop");
        h.finish();
        assert_eq!(best(&h.output()), "a1a8");
        h.send("go depth 1");
        h.finish();
        assert_eq!(h.output(), ["bestmove 0000"]);
        // An error of a deferred command comes after the `bestmove` it waited for, and an option
        // sent during an infinite search does not keep `stop` from it.
        h.send("go infinite");
        h.send("position startpos moves e2e5");
        h.send("setoption name Hash value 2");
        h.send("ucinewgame");
        h.send("stop");
        h.finish();
        let lines = h.output();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[0], "bestmove 0000");
        assert_eq!(lines[1], "info string move 1 `e2e5`: illegal move");
    }

    /// Option errors are reported; a good value is silent, and `NodesPerMove` limits a `go`
    /// without limits.
    #[test]
    fn options() {
        let mut h = Harness::new();
        h.send("setoption name Hash value 4");
        h.send("setoption name nodespermove value 300");
        assert_eq!(h.output(), Vec::<String>::new());
        h.send("setoption name Hash value 0");
        h.send("setoption name Threads value 2");
        h.send("setoption name Hash");
        assert_eq!(
            h.output(),
            [
                "info string invalid value `0` for option `Hash`",
                "info string unknown option `Threads`",
                "info string invalid value `` for option `Hash`",
            ]
        );
        h.send("ucinewgame");
        h.send("go");
        h.finish();
        // Only completed iterations are reported, so every report stays below the limit of 300
        // nodes, which the default 50 ms per move would pass.
        let lines = h.output();
        for line in &lines[..lines.len() - 1] {
            let nodes: u64 = line
                .split(" nodes ")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| panic!("{line:?}"));
            assert!(nodes < 300, "{lines:?}");
        }
        assert_ne!(best(&lines), "0000");
    }

    /// `searchmoves` is reported as unsupported, and every move is searched.
    #[test]
    fn searchmoves_is_reported() {
        let mut h = Harness::new();
        h.send("go searchmoves a2a3 depth 1");
        h.finish();
        let lines = h.output();
        assert_eq!(
            lines[0],
            "info string searchmoves is not supported: every move is searched"
        );
    }

    /// `quit` ends an idle session at once, and a searching one after its `bestmove`; so does the
    /// end of the input.
    #[test]
    fn quit_and_end_of_input() {
        let mut h = Harness::new();
        assert_eq!(h.send("quit"), Flow::Quit);
        let mut h = Harness::new();
        h.send("go infinite");
        assert_eq!(h.send("quit"), Flow::Continue);
        assert_eq!(h.finish(), Flow::Quit);
        assert!(
            h.output()
                .last()
                .is_some_and(|line| line.starts_with("bestmove "))
        );
        let mut h = Harness::new();
        assert_eq!(h.session.handle(Event::Eof).ok(), Some(Flow::Quit));
    }

    /// `run` answers the lines of its input in order and ends with it.
    #[test]
    fn run_to_the_end_of_input() {
        let input = Cursor::new("uci\nisready\nposition startpos\ngo depth 2\nisready\n");
        let mut out = Vec::new();
        run(input, &mut out, Engine::new(EngineConfig::default()))
            .unwrap_or_else(|e| panic!("{e}"));
        let text = String::from_utf8_lossy(&out);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines.contains(&"uciok") && lines.contains(&"readyok"),
            "{lines:?}"
        );
        assert!(
            lines
                .last()
                .is_some_and(|line| line.starts_with("bestmove ")),
            "{lines:?}"
        );
    }
}
