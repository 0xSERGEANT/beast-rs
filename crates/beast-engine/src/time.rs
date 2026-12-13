//! How a `go` request becomes the [`Limits`] of a search (ADR 0044): limits the request names
//! come first, then the [`TimePolicy`] of the engine, with a fixed budget capped by the clock.

use std::time::Duration;

use beast_core::types::{Color, Depth};
use beast_search::Limits;

/// The fixed time per move of the default policy, the 50 ms per move of the experiments.
const DEFAULT_PER_MOVE: Duration = Duration::from_millis(50);

/// The share of its remaining time that a side spends at most on one move under a fixed budget.
const CLOCK_SHARE: u32 = 20;

/// How the engine limits a search that the `go` request leaves to it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TimePolicy {
    /// A fixed time per move, whatever the clock, but never more than a twentieth of the time the
    /// side has left.
    FixedPerMove(Duration),
    /// A fixed number of nodes per move, the deterministic mode for tests.
    Nodes(u64),
    /// A fixed depth per move.
    Depth(Depth),
}

/// 50 ms per move.
impl Default for TimePolicy {
    fn default() -> Self {
        Self::FixedPerMove(DEFAULT_PER_MOVE)
    }
}

/// What a `go` command asks for. Every field is optional: a request without any searches under
/// the policy of the engine.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GoRequest {
    /// The time White has left.
    pub wtime: Option<Duration>,
    /// The time Black has left.
    pub btime: Option<Duration>,
    /// The deepest iteration to complete.
    pub depth: Option<Depth>,
    /// The most nodes to search.
    pub nodes: Option<u64>,
    /// The exact time to search.
    pub movetime: Option<Duration>,
    /// Search until `stop`.
    pub infinite: bool,
    /// Search the move the GUI expects, until `stop` or `ponderhit`.
    pub ponder: bool,
}

/// The limits of a search for `req` with `us` to move under `policy`.
#[must_use]
pub fn limits(req: &GoRequest, policy: TimePolicy, us: Color) -> Limits {
    if req.infinite || req.ponder {
        return Limits::default();
    }
    if req.depth.is_some() || req.nodes.is_some() || req.movetime.is_some() {
        return Limits {
            depth: req.depth,
            nodes: req.nodes,
            move_time: req.movetime,
        };
    }
    match policy {
        TimePolicy::FixedPerMove(budget) => {
            let clock = match us {
                Color::White => req.wtime,
                Color::Black => req.btime,
            };
            Limits {
                move_time: Some(clock.map_or(budget, |left| budget.min(left / CLOCK_SHARE))),
                ..Limits::default()
            }
        }
        TimePolicy::Nodes(nodes) => Limits {
            nodes: Some(nodes),
            ..Limits::default()
        },
        TimePolicy::Depth(depth) => Limits {
            depth: Some(depth),
            ..Limits::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ms` milliseconds.
    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// The limits of `req` for White under the default policy.
    fn default_limits(req: &GoRequest) -> Limits {
        limits(req, TimePolicy::default(), Color::White)
    }

    /// `infinite` and `ponder` search until `stop`, whatever else the request names.
    #[test]
    fn infinite_and_ponder_have_no_limits() {
        for req in [
            GoRequest {
                infinite: true,
                nodes: Some(10),
                ..GoRequest::default()
            },
            GoRequest {
                ponder: true,
                wtime: Some(ms(1_000)),
                ..GoRequest::default()
            },
        ] {
            assert_eq!(default_limits(&req), Limits::default(), "{req:?}");
        }
    }

    /// Limits named by the request are kept together, and the policy is not used.
    #[test]
    fn named_limits_win() {
        let req = GoRequest {
            depth: Some(Depth::new(4)),
            nodes: Some(5_000),
            wtime: Some(ms(10)),
            ..GoRequest::default()
        };
        let expected = Limits {
            depth: Some(Depth::new(4)),
            nodes: Some(5_000),
            move_time: None,
        };
        assert_eq!(limits(&req, TimePolicy::Nodes(7), Color::White), expected);
        let timed = GoRequest {
            movetime: Some(ms(300)),
            ..GoRequest::default()
        };
        assert_eq!(default_limits(&timed).move_time, Some(ms(300)));
    }

    /// The default policy spends 50 ms, less when its own clock is short, and reads only its
    /// own clock.
    #[test]
    fn fixed_budget_and_its_cap() {
        assert_eq!(
            default_limits(&GoRequest::default()).move_time,
            Some(ms(50))
        );
        let plenty = GoRequest {
            wtime: Some(ms(60_000)),
            btime: Some(ms(100)),
            ..GoRequest::default()
        };
        assert_eq!(default_limits(&plenty).move_time, Some(ms(50)));
        assert_eq!(
            limits(&plenty, TimePolicy::default(), Color::Black).move_time,
            Some(ms(5))
        );
        let short = GoRequest {
            wtime: Some(ms(400)),
            ..GoRequest::default()
        };
        assert_eq!(default_limits(&short).move_time, Some(ms(20)));
        let none_left = GoRequest {
            wtime: Some(Duration::ZERO),
            ..GoRequest::default()
        };
        assert_eq!(default_limits(&none_left).move_time, Some(Duration::ZERO));
    }

    /// The node and depth policies give their limit alone.
    #[test]
    fn node_and_depth_policies() {
        let req = GoRequest {
            wtime: Some(ms(1)),
            ..GoRequest::default()
        };
        assert_eq!(
            limits(&req, TimePolicy::Nodes(1_234), Color::White),
            Limits {
                nodes: Some(1_234),
                ..Limits::default()
            }
        );
        assert_eq!(
            limits(&req, TimePolicy::Depth(Depth::new(3)), Color::Black),
            Limits {
                depth: Some(Depth::new(3)),
                ..Limits::default()
            }
        );
    }
}
