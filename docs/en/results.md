# Results

This document answers the research questions of section 1 of the [design doc](design.md) with the
experiments E1 to E3 of its section 12. The runs are those of
[ADR 0068](decisions/0068-quarter-scale-runs-of-e1-to-e3.md): every planned configuration and
opponent, at a quarter of the planned games, 500 per match in E1 and 250 in E2 and E3, so the
intervals are about twice as wide as those of the full plan. Every Elo is that of the
configuration against its opponent, with its 95% interval under the pentanomial model, and every
metric has its 95% interval over the games ([ADR 0063](decisions/0063-pentanomial-statistics-and-charts.md)).

## Setup

| What | Value |
| --- | --- |
| Engine | `beast-uci` of commit `c5edd3d`, the profiles passed as `StyleFile` |
| Aggression axis | `NEUTRAL` to `MAX` = 1.0, 2.0, 200, 2, true, 50 ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md)) |
| Stockfish | 17.1, the Debian package `stockfish` 17-1, `UCI_LimitStrength=true`, `UCI_Elo` 2100, 2500 and 2650 ([ADR 0067](decisions/0067-stockfish-levels-of-e3.md)), one thread, 16 MB of hash |
| Time control | 50 ms per move (`st=0.05`), with a margin of 100 ms |
| Positions | the first 250 (E1) or 125 (E2, E3) balanced positions of `xtask/data/sprt.epd`, each played twice with the colors swapped |
| Runner | fastchess 1.8.3, eight games at once |
| Machine | AMD Ryzen 7 4800H, 16 logical CPUs, Windows 11 with fastchess in WSL Debian |
| Duration | E1 31 minutes, E2 23 minutes, E3 21 minutes, on 2026-12-14 |

The metrics count the moves of the configuration only
([ADR 0062](decisions/0062-style-metrics-and-csv.md)): the sacrifice rate is the share of its moves
whose static exchange loses more than a pawn, the king pressure the mean number of its knights,
bishops, rooks and queens that attack the enemy king zone after its move, the decisiveness the share
of games won or lost, and the length the plies played. Level 0 is only ever the opponent in E1 and
E2, so its own metrics are not measured there.

## Reproduction

The runs reproduce from the workspace root of commit `e44e92f`, with fastchess in
`FASTCHESS` and Stockfish in `STOCKFISH`:

```bash
cargo xtask experiment crates/beast-arena/experiments/e1-quick.toml
cargo xtask experiment crates/beast-arena/experiments/e2-quick.toml
cargo xtask experiment crates/beast-arena/experiments/e3-quick.toml
```

Each writes `target/arena/<name>/` with the PGN of every match, `games.csv`, `metrics.csv`,
`stats.csv`, the charts and `report.html`. The full plan of section 12 runs the same way on
`e1.toml`, `e2.toml` and `e3.toml`. The raw data stays out of git; the charts below are copies of
those of the runs. With a time control in milliseconds the games are not deterministic, so a rerun
gives other games and numbers within the intervals.

## RQ1. Strength along the aggression axis

E1 plays each level of the axis against level 0.

| Level | Pairs | LL · LD · DD/WL · WD · WW | Score | Elo [95%] |
| --- | --- | --- | --- | --- |
| level-0.25 | 250 | 43 · 39 · 91 · 46 · 31 | 0.483 | −11.8 [−38.5, +14.7] |
| level-0.5 | 250 | 53 · 41 · 93 · 40 · 23 | 0.439 | −42.6 [−69.5, −16.2] |
| level-0.75 | 250 | 53 · 53 · 89 · 28 · 27 | 0.423 | −53.9 [−81.4, −27.1] |
| level-1 | 250 | 77 · 54 · 71 · 30 · 18 | 0.358 | −101.5 [−131.2, −73.1] |

![Elo of each level against level 0](results/e1-elo.svg)

**Answer.** The strength falls steadily as the aggression rises. Level 0.25 is not distinguishable
from level 0, −11.8 with an interval that holds 0; from level 0.5 on every level is weaker than
level 0 beyond its interval, −42.6 at 0.5 and −53.9 at 0.75, which overlap, and −101.5 at 1.0. The
−101.5 of level 1.0 agrees with the −80.4 of the calibration within both intervals.

## RQ2. Style along the aggression axis

| Level | Sacrifices / move | King pressure | Decisive | Plies |
| --- | --- | --- | --- | --- |
| level-0.25 | 0.0126 [0.0109, 0.0142] | 0.773 [0.743, 0.803] | 0.794 [0.759, 0.829] | 139.4 [134.1, 144.6] |
| level-0.5 | 0.0153 [0.0135, 0.0171] | 0.828 [0.797, 0.859] | 0.786 [0.750, 0.822] | 136.5 [131.3, 141.8] |
| level-0.75 | 0.0134 [0.0119, 0.0148] | 0.850 [0.819, 0.882] | 0.778 [0.742, 0.814] | 134.2 [129.0, 139.4] |
| level-1 | 0.0146 [0.0131, 0.0162] | 0.855 [0.824, 0.886] | 0.812 [0.778, 0.846] | 138.0 [132.5, 143.5] |

![King pressure of each level](results/e1-king-pressure.svg)

![Sacrifices per move of each level](results/e1-sacrifice-rate.svg)

![Share of decisive games of each level](results/e1-decisiveness.svg)

E2 turns on each parameter of the profile alone at its value in `MAX`, against level 0.

| Parameter alone | Pairs | LL · LD · DD/WL · WD · WW | Score | Elo [95%] |
| --- | --- | --- | --- | --- |
| only-initiative-weight | 125 | 17 · 21 · 46 · 26 · 15 | 0.502 | +1.4 [−34.8, +37.6] |
| only-king-attack-scale | 125 | 18 · 15 · 51 · 25 · 16 | 0.512 | +8.3 [−27.8, +44.7] |
| only-sacrifice-see-margin | 125 | 15 · 32 · 39 · 26 · 13 | 0.480 | −13.9 [−49.7, +21.6] |
| only-king-threat-lmr-relief | 125 | 22 · 22 · 41 · 27 · 13 | 0.474 | −18.1 [−55.9, +19.3] |
| only-king-threat-no-futility | 125 | 18 · 23 · 46 · 22 · 16 | 0.490 | −6.9 [−43.8, +29.7] |
| only-contempt | 125 | 14 · 19 · 51 · 21 · 20 | 0.528 | +19.5 [−16.5, +55.9] |

| Parameter alone | Sacrifices / move | King pressure | Decisive | Plies |
| --- | --- | --- | --- | --- |
| only-initiative-weight | 0.0128 [0.0107, 0.0149] | 0.819 [0.773, 0.865] | 0.716 [0.660, 0.772] | 127.2 [120.6, 133.8] |
| only-king-attack-scale | 0.0127 [0.0109, 0.0145] | 0.841 [0.795, 0.887] | 0.800 [0.750, 0.850] | 138.1 [130.9, 145.2] |
| only-sacrifice-see-margin | 0.0145 [0.0124, 0.0167] | 0.752 [0.711, 0.793] | 0.728 [0.673, 0.783] | 128.4 [122.1, 134.7] |
| only-king-threat-lmr-relief | 0.0140 [0.0119, 0.0161] | 0.691 [0.652, 0.730] | 0.772 [0.720, 0.824] | 134.0 [127.0, 141.0] |
| only-king-threat-no-futility | 0.0137 [0.0099, 0.0174] | 0.738 [0.695, 0.780] | 0.780 [0.729, 0.831] | 138.3 [132.1, 144.5] |
| only-contempt | 0.0124 [0.0106, 0.0143] | 0.738 [0.700, 0.776] | 0.784 [0.733, 0.835] | 145.2 [136.7, 153.7] |

![Elo of each parameter alone against level 0](results/e2-elo.svg)

![King pressure of each parameter alone](results/e2-king-pressure.svg)

![Sacrifices per move of each parameter alone](results/e2-sacrifice-rate.svg)

**Answer.** In part. The king pressure follows the coefficient: it rises at every level, from
0.773 at 0.25 to 0.855 at 1.0, beyond the interval of 0.25 from level 0.5 on, and in E2 it comes
from the evaluation, `king_attack_scale` alone giving 0.841 and `initiative_weight` alone 0.819,
against 0.691 to 0.752 for the search parameters. The sacrifice rate is higher at every level from
0.5 on than at 0.25, but it does not grow with the level: 0.0153 at 0.5 and 0.0134 at 0.75. The
static exchange counts in multiples of 100, so the `sacrifice_see_margin` of 50 at level 0.25 does
nothing and those of 100 and 150 at 0.5 and 0.75 act alike; in E2 the search parameters,
`sacrifice_see_margin` and `king_threat_lmr_relief`, give the most sacrifices. The share of decisive
games does not follow the coefficient, between 0.778 and 0.812 with overlapping intervals, and
neither does the game length.

No parameter alone costs measurable strength: every interval of E2 holds 0, while all six together
at level 1.0 cost 101.5 Elo, so the loss comes from the parameters acting together rather than from
one of them. E1 and E2 play different numbers of positions, the first 250 and the first 125, so
their numbers compare only roughly.

## RQ3. Aggression against opponents of different strength

E3 plays levels 0 and 1.0 against Stockfish at three levels.

| Level | Stockfish | Pairs | LL · LD · DD/WL · WD · WW | Score | Elo [95%] |
| --- | --- | --- | --- | --- | --- |
| level-0 | stockfish-2100 | 125 | 3 · 3 · 33 · 7 · 79 | 0.812 | +254.2 [+205.1, +313.8] |
| level-0 | stockfish-2500 | 125 | 17 · 9 · 53 · 12 · 34 | 0.574 | +51.8 [+11.6, +93.5] |
| level-0 | stockfish-2650 | 125 | 74 · 13 · 33 · 3 · 2 | 0.192 | −249.6 [−305.1, −203.4] |
| level-1 | stockfish-2100 | 125 | 3 · 0 · 35 · 9 · 78 | 0.818 | +261.1 [+213.0, +319.5] |
| level-1 | stockfish-2500 | 125 | 23 · 6 · 56 · 11 · 29 | 0.534 | +23.7 [−17.0, +65.0] |
| level-1 | stockfish-2650 | 125 | 72 · 19 · 30 · 3 · 1 | 0.184 | −258.7 [−312.3, −213.9] |

The effect of aggression against each opponent is the Elo of level 1.0 less that of level 0:

| Stockfish | Elo of level 0 | Elo of level 1.0 | Difference [95%] |
| --- | --- | --- | --- |
| stockfish-2100 | +254.2 | +261.1 | +6.9 [−69.1, +83.0] |
| stockfish-2500 | +51.8 | +23.7 | −28.1 [−86.1, +29.8] |
| stockfish-2650 | −249.6 | −258.7 | −9.1 [−79.9, +61.7] |

![Elo of levels 0 and 1.0 against each Stockfish level](results/e3-elo.svg)

| Level | Stockfish | Sacrifices / move | King pressure | Decisive | Plies |
| --- | --- | --- | --- | --- | --- |
| level-0 | stockfish-2100 | 0.0236 [0.0201, 0.0271] | 0.882 [0.822, 0.942] | 0.960 [0.936, 0.984] | 87.1 [79.8, 94.4] |
| level-0 | stockfish-2500 | 0.0208 [0.0180, 0.0236] | 0.766 [0.712, 0.820] | 0.908 [0.872, 0.944] | 118.5 [109.1, 127.8] |
| level-0 | stockfish-2650 | 0.0215 [0.0186, 0.0245] | 0.625 [0.584, 0.667] | 0.936 [0.906, 0.966] | 145.2 [134.1, 156.3] |
| level-1 | stockfish-2100 | 0.0221 [0.0190, 0.0252] | 0.994 [0.931, 1.056] | 0.964 [0.941, 0.987] | 86.4 [79.0, 93.8] |
| level-1 | stockfish-2500 | 0.0190 [0.0165, 0.0215] | 0.821 [0.768, 0.874] | 0.932 [0.901, 0.963] | 130.6 [120.4, 140.7] |
| level-1 | stockfish-2650 | 0.0224 [0.0190, 0.0258] | 0.707 [0.662, 0.753] | 0.912 [0.877, 0.947] | 147.6 [137.5, 157.7] |

![King pressure of levels 0 and 1.0 against each Stockfish level](results/e3-king-pressure.svg)

**Answer.** No dependence is measurable at this scale. Against every level of Stockfish, level 1.0
scores like level 0: the differences are +6.9 against the weaker one, −28.1 against the even one
and −9.1 against the stronger one, and every interval holds 0. Against Stockfish the aggression
costs much less than the 101.5 Elo it loses to level 0 in E1, so that loss is partly specific to
playing the engine's own neutral style. The style still shows: the king pressure of level 1.0 is
higher than that of level 0 against every opponent, 0.994 against 0.882, 0.821 against 0.766 and
0.707 against 0.625, and for both levels it falls as the opponent grows stronger, while the
sacrifice rate stays between 0.019 and 0.024.

Level 0 scores +51.8 [+11.6, +93.5] against Stockfish 2500 here and 0.0 [−31.7, +31.7] in the
measurement of the level on the first 200 positions; the intervals overlap, and E3 plays only the
first 125.

## Coverage

`cargo xtask coverage` measures the lines covered by the tests of each crate, without `build.rs`
and the code it generates, and requires 90% of each
([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)). At commit `e44e92f`:

| Crate | Lines | Covered |
| --- | --- | --- |
| `beast-core` | 4056 | 98.13% |
| `beast-eval` | 1192 | 99.66% |
| `beast-search` | 2272 | 99.38% |
| `beast-style` | 523 | 98.47% |

## Bug-lab

`cargo xtask buglab` applied each of the 27 patches of `buglab/`, written against commit `e44e92f`,
to a clean worktree and ran the tests of the crate it changes
([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)); every patch made at least one test
fail. The table gives each defect, the number of tests that failed and the first two of them.

| Patch | Defect | Crate | Failed tests | Tests that caught it |
| --- | --- | --- | --- | --- |
| `01-en-passant-captures-nothing` | En passant takes the piece on the destination square, which is empty, instead of the passed pawn. | `beast-core` | 2 | `position::make::tests::pawn_moves_and_en_passant`, `position::tests::attacks_after_match_the_made_move` |
| `02-castling-rights-kept-after-rook-capture` | Castling rights are not revoked when a rook is captured on its start square. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` and 5 more |
| `03-castling-rights-kept-after-king-move` | Castling rights are not revoked when the king or a rook moves. | `beast-core` | 8 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::castling_moves_the_rook` and 6 more |
| `04-zobrist-misses-captured-piece` | The key does not remove the captured piece. | `beast-core` | 11 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` and 9 more |
| `05-zobrist-misses-side-to-move` | The key does not change with the side to move. | `beast-core` | 22 | `position::differential::random_games_agree_with_shakmaty`, `position::fen::tests::round_trip_after_the_largest_fullmove_number` and 20 more |
| `06-zobrist-misses-en-passant-square` | The key does not add a new en passant square. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` and 5 more |
| `07-zobrist-hashes-pawn-on-promotion` | The key adds the pawn rather than the promoted piece on the destination. | `beast-core` | 9 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` and 7 more |
| `08-promotion-keeps-the-pawn` | A promotion leaves a pawn on the last rank. | `beast-core` | 9 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` and 7 more |
| `09-castling-leaves-the-rook` | Castling moves the king but leaves the rook on its square. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::castling_moves_the_rook` and 5 more |
| `10-halfmove-clock-kept-on-pawn-move` | A pawn move does not reset the fifty-move clock. | `beast-core` | 3 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` and 1 more |
| `11-fullmove-counted-after-white` | The fullmove number grows after White's move instead of Black's. | `beast-core` | 6 | `position::differential::random_games_agree_with_shakmaty`, `position::fen::tests::round_trip_after_the_largest_halfmove_clock` and 4 more |
| `12-en-passant-square-always-set` | A double step always sets the en passant square, even when no capture can follow. | `beast-core` | 12 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` and 10 more |
| `13-pin-ignored-for-pieces` | Pinned knights, bishops, rooks and queens move off the pin line. | `beast-core` | 5 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::random_games_keep_the_invariants` and 3 more |
| `14-king-steps-along-the-checking-ray` | The king may step away from a slider along its ray, as the king itself still blocks it. | `beast-core` | 6 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::move_queries_match_making_the_move` and 4 more |
| `15-double-check-allows-other-pieces` | Under a double check pieces other than the king may move. | `beast-core` | 3 | `kiwipete_to_depth_5`, `position_5_to_depth_5` and 1 more |
| `16-castling-through-attacked-squares` | Castling is allowed when only one square of the king's path is safe. | `beast-core` | 6 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` and 4 more |
| `17-castling-through-pieces` | Castling is allowed with pieces between the king and the rook. | `beast-core` | 8 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::castling_conditions` and 6 more |
| `18-castling-out-of-check` | Castling is allowed while in check. | `beast-core` | 3 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` and 1 more |
| `19-pin-ignored-for-pawns` | A pinned pawn pushes or captures off the pin line. | `beast-core` | 5 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::move_queries_match_making_the_move` and 3 more |
| `20-underpromotions-missing` | Pushing promotions offer the queen and the knight but not the bishop and the rook. | `beast-core` | 4 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` and 2 more |
| `21-see-counts-target-twice` | The static exchange values the capturing piece as the captured one. | `beast-core` | 8 | `position::see::tests::defended_piece`, `position::see::tests::king_recaptures_an_undefended_square` and 6 more |
| `22-fen-swaps-side-to-move` | FEN reads `w` as Black and `b` as White. | `beast-core` | 76 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` and 74 more |
| `23-two-minors-are-insufficient` | Two knights or bishops of any colors count as insufficient material. | `beast-core` | 2 | `position::differential::chosen_positions_agree`, `position::tests::insufficient_material` |
| `24-piece-square-tables-not-mirrored` | A black piece reads the piece-square table without mirroring it. | `beast-eval` | 6 | `classical::psqt::tests::black_reads_the_table_mirrored`, `classical::psqt::tests::pieces_add_their_squares` and 4 more |
| `25-stalemate-scored-as-mate` | A position without legal moves is lost even when the side to move is not in check. | `beast-search` | 2 | `driver::tests::roots_without_moves`, `pvs::tests::mates_by_distance` |
| `26-repetition-ignored` | The search does not score a repetition as a draw. | `beast-search` | 1 | `pvs::tests::material_and_repetition` |
| `27-fifty-move-rule-one-move-late` | The fifty-move rule applies one ply late. | `beast-search` | 1 | `pvs::tests::fifty_move_rule` |

## Mutation testing

`cargo xtask mutants` ran `cargo-mutants` 27.1.0 on the four crates at commit `e44e92f`
([ADR 0070](decisions/0070-mutation-testing.md)). A mutant is killed when a test fails or the tests
time out under it; the share is that of the viable mutants, without those that do not build.

| Crate | Mutants | Caught | Timed out | Missed | Unviable | Killed | Threshold |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `beast-core` | 1092 | 916 | 26 | 48 | 102 | 95.15% | 85% |
| `beast-eval` | 181 | 107 | 1 | 1 | 72 | 99.08% | 85% |
| `beast-search` | 379 | 292 | 20 | 10 | 57 | 96.89% | report only |
| `beast-style` | 54 | 47 | 0 | 1 | 6 | 97.92% | report only |

Of the 60 missed mutants, 50 are equivalent, no input tells them from the code, 1 is
acceptable, and 9 were gaps in the tests, each closed by the test named in the table; with those
tests, the gaps are killed too.

| Where | Mutant | Class | Reason |
| --- | --- | --- | --- |
| `beast-core/src/position.rs:190` | `\|` → `^` in `Position::king_zone` | equivalent | the king does not attack its own square, so the two sets are disjoint |
| `beast-core/src/position.rs:302` | `\|` → `^` in `Position::has_insufficient_material` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:301` | `\|` → `^` in `Position::has_insufficient_material` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:309` | `\|` → `^` in `Position::has_insufficient_material` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:350` | `+` → `*` in `Position::game_phase` | gap | a phase without knights and bishops, or with one of each, was not tested; `game_phase` now checks both |
| `beast-core/src/position.rs:379` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:380` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:387` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:386` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:385` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:384` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:382` | `\|` → `^` in `Position::attackers` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:405` | `\|` → `^` in `Position::blockers_and_pinners` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:404` | `\|` → `^` in `Position::blockers_and_pinners` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:406` | `\|` → `^` in `Position::blockers_and_pinners` | equivalent | the sets joined are disjoint: different piece kinds, different colors of pawns, or diagonal and straight rays |
| `beast-core/src/position.rs:413` | `&` → `\|` in `Position::blockers_and_pinners` | gap | no test had a slider aimed at the king through a piece of its own side; `a_slider_behind_its_own_piece_is_no_pinner` now has one |
| `beast-core/src/position.rs:413` | `&` → `^` in `Position::blockers_and_pinners` | gap | no test had a slider aimed at the king through a piece of its own side; `a_slider_behind_its_own_piece_is_no_pinner` now has one |
| `beast-core/src/position.rs:443` | `\|` → `^` in `Position::en_passant_capture_is_safe` | equivalent | the en passant target square is always empty, so adding it by exclusive or is adding it |
| `beast-core/src/position.rs:459` | `==` → `!=` in `Position::compute_key` | equivalent | the key of every position changes by the same constant, so equal positions still have equal keys and the incremental key still matches |
| `beast-core/src/attacks.rs:62` | `\|` → `^` in `queen_attacks` | equivalent | diagonal and straight rays from one square are disjoint |
| `beast-core/src/bitboard.rs:84` | `<` → `<=` in `Bitboard::between` | equivalent | at equal squares both orders give the same pair, which returns the empty set |
| `beast-core/src/board_state.rs:74` | `\|` → `^` in `BoardState::occupied` | equivalent | the pieces of the two colors are disjoint |
| `beast-core/src/board_state.rs:84` | `\|` → `^` in `BoardState::is_consistent` | equivalent | overlapping kinds make the count of the exclusive or smaller than the sum just as they do for the union |
| `beast-core/src/zobrist.rs:28` | `side` returns `1` | acceptable | a side key of 1 still tells the sides apart; only the spread of the keys gets worse, which no correctness test can fix |
| `beast-core/src/position/movegen.rs:142` | `\|` → `^` in `Position::gives_check` | equivalent | the start and end squares of the rook are different squares |
| `beast-core/src/position/movegen.rs:143` | `^=` → `\|=` in `Position::gives_check` | equivalent | the rook leaves a corner, and a corner square stands between no two other squares, so keeping it occupied blocks no line |
| `beast-core/src/position/movegen.rs:152` | `^=` → `\|=` in `Position::gives_check` | equivalent | the piece did not attack the enemy king from its start square before the move, and the move only adds a blocker on its lines, so it does not from there after it |
| `beast-core/src/position/movegen.rs:152` | `^=` → `&=` in `Position::gives_check` | equivalent | the other pieces of the moving kind did not attack the enemy king before the move, and one that does after it attacks along a line through the start square, from which the piece left there attacks it too |
| `beast-core/src/position/movegen.rs:157` | `==` → `!=` in `Position::gives_check` | gap | no test castled with an enemy king on a diagonal of the rook's new square; `special_checks` now has one |
| `beast-core/src/position/movegen.rs:158` | `^=` → `\|=` in `Position::gives_check` | equivalent | the rook left in its corner did not attack the enemy king before castling, and after it the king stands next to it on the rank |
| `beast-core/src/position/movegen.rs:167` | `\|` → `^` in `Position::gives_check` | equivalent | the start and end squares of the rook are different squares |
| `beast-core/src/position/movegen.rs:165` | `\|` → `^` in `Position::gives_check` | equivalent | the start and end squares of the rook are different squares |
| `beast-core/src/position/movegen.rs:166` | `\|` → `^` in `Position::gives_check` | equivalent | the start and end squares of the rook are different squares |
| `beast-core/src/position/movegen.rs:167` | `\|` → `^` in `Position::gives_check` | equivalent | the start and end squares of the rook are different squares |
| `beast-core/src/position/movegen.rs:216` | `\|` → `^` in `Position::generate_moves` | equivalent | the sets joined are disjoint: own and enemy pieces, or the squares between the king and its checker and the checker itself |
| `beast-core/src/position/movegen.rs:243` | `\|` → `^` in `Position::generate_moves` | equivalent | the sets joined are disjoint: own and enemy pieces, or the squares between the king and its checker and the checker itself |
| `beast-core/src/position/see.rs:68` | `\|` → `^` in `Position::see_ge` | equivalent | bishops or rooks and queens are different piece kinds, so the sets are disjoint |
| `beast-core/src/position/see.rs:69` | `\|` → `^` in `Position::see_ge` | equivalent | bishops or rooks and queens are different piece kinds, so the sets are disjoint |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` in `Move::pack` | equivalent | the fields of a move are shifted into disjoint bits |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` in `Move::pack` | equivalent | the fields of a move are shifted into disjoint bits |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` in `Move::pack` | equivalent | the fields of a move are shifted into disjoint bits |
| `beast-core/src/types/score.rs:34` | `>` → `>=` in `Score::cp` | equivalent | at the bound itself the clamp gives the bound either way |
| `beast-core/src/types/score.rs:36` | `<` → `<=` in `Score::cp` | equivalent | at the bound itself the clamp gives the bound either way |
| `beast-core/src/types/square_set.rs:112` | `\|` → `^` in `SquareSet::adjacent_files` | gap | no test had two squares on one file, whose fills overlap; `adjacent_files_cover_whole_neighbouring_files` now has doubled pawns |
| `beast-core/src/types/square_set.rs:111` | `\|` → `^` in `SquareSet::adjacent_files` | gap | no test had two squares on one file, whose fills overlap; `adjacent_files_cover_whole_neighbouring_files` now has doubled pawns |
| `beast-core/src/types/square_set.rs:113` | `\|` → `^` in `SquareSet::adjacent_files` | gap | no test had two squares on one file, whose fills overlap; `adjacent_files_cover_whole_neighbouring_files` now has doubled pawns |
| `beast-core/src/attacks/reference.rs:81` | `\|` → `^` in `jumps` | equivalent | the offsets of a knight or a king reach different squares, so each target is added once |
| `beast-core/src/attacks/reference.rs:72` | `\|` → `^` in `queen_attacks` | equivalent | diagonal and straight rays from one square are disjoint |
| `beast-eval/src/classical/params.rs:315` | `<` → `<=` in `InitiativeParams::per_attackers` | equivalent | at `count` equal to the last index both pick the last weight |
| `beast-search/src/policy.rs:46` | `SearchPolicy::qsearch_see_threshold` returns `0` | equivalent | the default already returns 0 |
| `beast-search/src/policy.rs:61` | `SearchPolicy::allow_null_move` returns `true` | equivalent | the default already returns this value |
| `beast-search/src/policy.rs:70` | `SearchPolicy::allow_futility` returns `true` | equivalent | the default already returns this value |
| `beast-search/src/policy.rs:79` | `SearchPolicy::lmr_adjustment` returns `0` | equivalent | the default already returns this value |
| `beast-search/src/pvs.rs:310` | `/` → `*` in `Search::null_move` | gap | no test fixed the reduction of the null move; it is now `null_move_depth`, tested by `null_move_depth_grows_with_a_quarter_of_the_depth` |
| `beast-search/src/qsearch.rs:52` | `>` → `>=` in `Search::qsearch` | equivalent | a score equal to alpha sets alpha to the value it already has, and it stays below beta |
| `beast-search/src/qsearch.rs:75` | `>` → `>=` in `Search::evasions` | equivalent | a score equal to alpha sets alpha to the value it already has, and it stays below beta |
| `beast-search/src/tt.rs:174` | `\|` → `^` in `TranspositionTable::store` | equivalent | the bound takes the two low bits and the generation the bits above them |
| `beast-search/src/tt.rs:186` | `>` → `>=` in `to_storage` | equivalent | a mate score is never 0, so the sign test is the same with or without 0 |
| `beast-search/src/tt.rs:206` | `>` → `>=` in `from_storage` | equivalent | a mate score is never 0, so the sign test is the same with or without 0 |
| `beast-style/src/profile.rs:265` | `-` → `+` in `rounded_between` | gap | every profile goes from a neutral value of 0, so a start other than 0 was not tested; `rounded_between_starts_from_the_first_value` now tests it |

## Limitations

* The runs have a quarter of the planned games, so differences under about 30 Elo in E1 and 40 Elo
  in E2 and E3 stay unresolved; the full plan reproduces with one command per experiment.
* `MAX` and the Stockfish levels were chosen from short matches of 400 games
  ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md),
  [ADR 0067](decisions/0067-stockfish-levels-of-e3.md)), and the levels were measured against
  level 0 only.
* The sacrifice rate counts the static exchange on the destination square, so it misses sacrifices
  that the exchange does not show and counts moves that lose material without intent.
* The interval of the difference between two Elo values in RQ3 adds the half-widths of the two
  independent intervals in quadrature, an approximation of a symmetric interval.
