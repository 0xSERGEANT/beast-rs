//! The recorded session tests of ADR 0046: every file in `tests/sessions/` is a session with the
//! engine, the lines sent to it (`> `) and the lines it must print (`< `), which the runner replays
//! in this process and compares line by line, without the values of `time` and `nps`.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;

use beast_engine::{Engine, EngineConfig};
use beast_uci::{Command, Event, Session, parse};

/// One line sent to the engine and the lines it must print in answer.
#[derive(Debug, PartialEq, Eq)]
struct Step {
    /// The line sent, without its `> `.
    input: String,
    /// The lines expected before the next line is sent, without their `< `.
    expected: Vec<String>,
}

/// The steps of the session `text`.
fn read_session(text: &str) -> Result<Vec<Step>, String> {
    let mut steps: Vec<Step> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(input) = line.strip_prefix("> ") {
            steps.push(Step {
                input: input.to_owned(),
                expected: Vec::new(),
            });
        } else if let Some(output) = line.strip_prefix("< ") {
            let step = steps
                .last_mut()
                .ok_or_else(|| format!("line {number}: an answer before any input"))?;
            step.expected.push(output.to_owned());
        } else {
            return Err(format!(
                "line {number}: not `> `, `< `, `#` or empty: {line:?}"
            ));
        }
    }
    Ok(steps)
}

/// `line` without the values of `time` and `nps`, which depend on the machine; other lines and
/// the text of an `info string` stay as they are.
fn without_timing(line: &str) -> String {
    if !line.starts_with("info ") || line.starts_with("info string ") {
        return line.to_owned();
    }
    let mut words = line.split(' ');
    let mut kept = Vec::new();
    while let Some(word) = words.next() {
        kept.push(word);
        if word == "time" || word == "nps" {
            words.next();
        }
    }
    kept.join(" ")
}

/// The output of a session, shared between the session that writes it and the runner that reads
/// it.
#[derive(Clone, Default)]
struct Output(Rc<RefCell<Vec<u8>>>);

impl Output {
    /// The lines written since the last call, without timing.
    fn take_lines(&self) -> Vec<String> {
        let bytes = std::mem::take(&mut *self.0.borrow_mut());
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(without_timing)
            .collect()
    }
}

/// Appends to the shared buffer.
impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Checks that a `go` has a node or depth limit, its own or that of `NodesPerMove`.
fn check_limited(command: &Command, nodes_per_move: bool) -> Result<(), String> {
    match command {
        Command::Go(params)
            if params.infinite
                || params.ponder
                || params.movetime.is_some()
                || params.nodes.is_none() && params.depth.is_none() && !nodes_per_move =>
        {
            Err("a `go` without a node or depth limit".to_owned())
        }
        _ => Ok(()),
    }
}

/// Replays `steps` with a new engine; the error names the first step whose answer differs and
/// gives the whole session as the engine played it, ready to be recorded again.
fn replay(steps: &[Step]) -> Result<(), String> {
    let (sender, events) = mpsc::channel();
    let output = Output::default();
    let mut session = Session::new(Engine::new(EngineConfig::default()), output.clone(), sender);
    let mut nodes_per_move = false;
    let mut played = String::new();
    let mut first_error = None;
    for step in steps {
        let command = parse(&step.input);
        if let Some(command) = &command {
            check_limited(command, nodes_per_move).map_err(|e| format!("`{}`: {e}", step.input))?;
            if let Command::SetOption { name, value } = command
                && name.eq_ignore_ascii_case("NodesPerMove")
            {
                nodes_per_move = value.as_deref().is_some_and(|v| v.trim() != "0");
            }
        }
        session
            .handle(Event::Line(step.input.clone()))
            .map_err(|e| e.to_string())?;
        while session.is_searching() {
            let event = events.recv().map_err(|e| e.to_string())?;
            session.handle(event).map_err(|e| e.to_string())?;
        }
        let actual = output.take_lines();
        let _ = writeln!(played, "> {}", step.input);
        for line in &actual {
            let _ = writeln!(played, "< {line}");
        }
        if first_error.is_none() && actual != step.expected {
            first_error = Some(format!(
                "after `> {}`\n  expected: {:?}\n  printed:  {:?}",
                step.input, step.expected, actual
            ));
        }
    }
    match first_error {
        None => Ok(()),
        Some(error) => Err(format!("{error}\nthe session as played:\n{played}")),
    }
}

/// Every session in `tests/sessions/` replays as recorded.
#[test]
fn recorded_sessions() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("sessions");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap_or_else(|e| panic!("{e}")).path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    entries.sort();
    assert!(!entries.is_empty(), "no sessions in {}", dir.display());
    let mut failures = Vec::new();
    for path in &entries {
        let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{e}"));
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let name = name.unwrap_or_default();
        if let Err(error) = read_session(&text).and_then(|steps| replay(&steps)) {
            failures.push(format!("{name}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// A session whose expected output is changed fails, at the step that differs.
#[test]
fn a_changed_answer_fails() {
    let good = "> isready\n< readyok\n> position startpos\n> go depth 1\n< info depth 1 score cp 41 nodes 21 nps time pv d2d4\n< bestmove d2d4\n";
    assert_eq!(read_session(good).and_then(|steps| replay(&steps)), Ok(()));
    for (from, to) in [
        ("< readyok", "< readyok!"),
        ("nodes 21", "nodes 22"),
        ("< bestmove d2d4\n", ""),
        ("> position startpos\n", "> position startpos\n< extra\n"),
    ] {
        let changed = good.replacen(from, to, 1);
        let Err(error) = read_session(&changed).and_then(|steps| replay(&steps)) else {
            panic!("the changed session passes:\n{changed}");
        };
        assert!(error.contains("expected"), "{error}");
    }
}

/// The format: inputs, answers, comments and empty lines; anything else is an error.
#[test]
fn session_format() {
    let steps = read_session("# a comment\n\n> uci\n< uciok\n> isready\n");
    assert_eq!(
        steps,
        Ok(vec![
            Step {
                input: "uci".to_owned(),
                expected: vec!["uciok".to_owned()]
            },
            Step {
                input: "isready".to_owned(),
                expected: Vec::new()
            },
        ])
    );
    assert!(read_session("< uciok\n").is_err());
    assert!(read_session("> uci\nuciok\n").is_err());
}

/// A `go` that is not limited by nodes or depth is refused before it runs.
#[test]
fn unlimited_go_is_refused() {
    for line in [
        "go",
        "go infinite",
        "go movetime 10",
        "go wtime 1000 btime 1000",
        "go ponder depth 2",
    ] {
        let error = read_session(&format!("> {line}\n")).and_then(|steps| replay(&steps));
        assert!(
            error.is_err_and(|e| e.contains("without a node or depth limit")),
            "{line}"
        );
    }
    let limited = "> setoption name NodesPerMove value 50\n> go\n< bestmove";
    let error = read_session(limited).and_then(|steps| replay(&steps));
    assert!(error.is_err_and(|e| e.contains("expected")));
}

/// Timing values are removed from the `info` lines of a search only.
#[test]
fn timing_is_removed() {
    assert_eq!(
        without_timing("info depth 2 score cp 5 nodes 99 nps 99000 time 1 pv d2d4 d7d5"),
        "info depth 2 score cp 5 nodes 99 nps time pv d2d4 d7d5"
    );
    assert_eq!(without_timing("info string time 5"), "info string time 5");
    assert_eq!(without_timing("bestmove e2e4 time"), "bestmove e2e4 time");
}
