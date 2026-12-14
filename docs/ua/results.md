# Результати

Цей документ відповідає на дослідницькі питання розділу 1 [проєктного документа](design.md)
експериментами E1–E3 його розділу 12. Прогони — ті, що в
[ADR 0068](decisions/0068-quarter-scale-runs-of-e1-to-e3.md): кожна запланована конфігурація і
кожен суперник, у чверть запланованих партій, 500 на матч в E1 і 250 в E2 та E3, тож інтервали
приблизно вдвічі ширші, ніж у повного плану. Кожне Elo — це Elo конфігурації проти її суперника з
95% інтервалом за пентаноміальною моделлю, а кожна метрика має 95% інтервал за партіями
([ADR 0063](decisions/0063-pentanomial-statistics-and-charts.md)).

## Умови

| Що | Значення |
| --- | --- |
| Рушій | `beast-uci` коміту `c5edd3d`, профілі передано як `StyleFile` |
| Вісь агресивності | від `NEUTRAL` до `MAX` = 1.0, 2.0, 200, 2, true, 50 ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md)) |
| Stockfish | 17.1, пакет Debian `stockfish` 17-1, `UCI_LimitStrength=true`, `UCI_Elo` 2100, 2500 і 2650 ([ADR 0067](decisions/0067-stockfish-levels-of-e3.md)), один потік, 16 МБ хешу |
| Контроль часу | 50 мс на хід (`st=0.05`) із запасом 100 мс |
| Позиції | перші 250 (E1) або 125 (E2, E3) збалансованих позицій `xtask/data/sprt.epd`, кожна двічі зі зміною кольорів |
| Запуск | fastchess 1.8.3, по вісім партій одночасно |
| Машина | AMD Ryzen 7 4800H, 16 логічних процесорів, Windows 11, fastchess у WSL Debian |
| Тривалість | E1 31 хвилина, E2 23 хвилини, E3 21 хвилин, 2026-12-14 |

Метрики рахують лише ходи конфігурації ([ADR 0062](decisions/0062-style-metrics-and-csv.md)):
частка жертв — частка її ходів, чий статичний розмін втрачає більше за пішака, тиск на короля —
середня кількість її коней, слонів, тур і ферзів, що атакують зону ворожого короля після її ходу,
результативність — частка виграних чи програних партій, а довжина — зіграні напівходи. В E1 і E2
рівень 0 завжди суперник, тож його власні метрики там не вимірюються.

## Відтворення

Прогони відтворюються з кореня робочого простору коміту `e44e92f`, з fastchess у
`FASTCHESS` і Stockfish у `STOCKFISH`:

```bash
cargo xtask experiment crates/beast-arena/experiments/e1-quick.toml
cargo xtask experiment crates/beast-arena/experiments/e2-quick.toml
cargo xtask experiment crates/beast-arena/experiments/e3-quick.toml
```

Кожна команда пише `target/arena/<name>/` з PGN кожного матчу, `games.csv`, `metrics.csv`,
`stats.csv`, графіками і `report.html`. Повний план розділу 12 запускається так само на `e1.toml`,
`e2.toml` і `e3.toml`. Сирі дані лишаються поза git; графіки нижче — копії графіків прогонів. З
контролем часу в мілісекундах партії не детерміновані, тож повторний прогін дає інші партії й числа
в межах інтервалів.

## RQ1. Сила вздовж осі агресивності

E1 грає кожним рівнем осі проти рівня 0.

| Рівень | Пари | LL · LD · DD/WL · WD · WW | Рахунок | Elo [95%] |
| --- | --- | --- | --- | --- |
| level-0.25 | 250 | 43 · 39 · 91 · 46 · 31 | 0.483 | −11.8 [−38.5, +14.7] |
| level-0.5 | 250 | 53 · 41 · 93 · 40 · 23 | 0.439 | −42.6 [−69.5, −16.2] |
| level-0.75 | 250 | 53 · 53 · 89 · 28 · 27 | 0.423 | −53.9 [−81.4, −27.1] |
| level-1 | 250 | 77 · 54 · 71 · 30 · 18 | 0.358 | −101.5 [−131.2, −73.1] |

![Elo кожного рівня проти рівня 0](results/e1-elo.svg)

**Відповідь.** Сила стабільно падає зі зростанням агресивності. Рівень 0.25 не відрізнити від
рівня 0: −11.8 з інтервалом, що містить 0; починаючи з рівня 0.5 кожен рівень слабший за рівень 0
за межами свого інтервалу: −42.6 на 0.5 і −53.9 на 0.75, що перекриваються, і −101.5 на 1.0. Значення
−101.5 рівня 1.0 узгоджується з −80.4 калібрування в межах обох інтервалів.

## RQ2. Стиль уздовж осі агресивності

| Рівень | Жертви / хід | Тиск на короля | Результативні | Напівходи |
| --- | --- | --- | --- | --- |
| level-0.25 | 0.0126 [0.0109, 0.0142] | 0.773 [0.743, 0.803] | 0.794 [0.759, 0.829] | 139.4 [134.1, 144.6] |
| level-0.5 | 0.0153 [0.0135, 0.0171] | 0.828 [0.797, 0.859] | 0.786 [0.750, 0.822] | 136.5 [131.3, 141.8] |
| level-0.75 | 0.0134 [0.0119, 0.0148] | 0.850 [0.819, 0.882] | 0.778 [0.742, 0.814] | 134.2 [129.0, 139.4] |
| level-1 | 0.0146 [0.0131, 0.0162] | 0.855 [0.824, 0.886] | 0.812 [0.778, 0.846] | 138.0 [132.5, 143.5] |

![Тиск на короля кожного рівня](results/e1-king-pressure.svg)

![Жертви на хід кожного рівня](results/e1-sacrifice-rate.svg)

![Частка результативних партій кожного рівня](results/e1-decisiveness.svg)

E2 вмикає кожен параметр профілю окремо з його значенням у `MAX` проти рівня 0.

| Лише параметр | Пари | LL · LD · DD/WL · WD · WW | Рахунок | Elo [95%] |
| --- | --- | --- | --- | --- |
| only-initiative-weight | 125 | 17 · 21 · 46 · 26 · 15 | 0.502 | +1.4 [−34.8, +37.6] |
| only-king-attack-scale | 125 | 18 · 15 · 51 · 25 · 16 | 0.512 | +8.3 [−27.8, +44.7] |
| only-sacrifice-see-margin | 125 | 15 · 32 · 39 · 26 · 13 | 0.480 | −13.9 [−49.7, +21.6] |
| only-king-threat-lmr-relief | 125 | 22 · 22 · 41 · 27 · 13 | 0.474 | −18.1 [−55.9, +19.3] |
| only-king-threat-no-futility | 125 | 18 · 23 · 46 · 22 · 16 | 0.490 | −6.9 [−43.8, +29.7] |
| only-contempt | 125 | 14 · 19 · 51 · 21 · 20 | 0.528 | +19.5 [−16.5, +55.9] |

| Лише параметр | Жертви / хід | Тиск на короля | Результативні | Напівходи |
| --- | --- | --- | --- | --- |
| only-initiative-weight | 0.0128 [0.0107, 0.0149] | 0.819 [0.773, 0.865] | 0.716 [0.660, 0.772] | 127.2 [120.6, 133.8] |
| only-king-attack-scale | 0.0127 [0.0109, 0.0145] | 0.841 [0.795, 0.887] | 0.800 [0.750, 0.850] | 138.1 [130.9, 145.2] |
| only-sacrifice-see-margin | 0.0145 [0.0124, 0.0167] | 0.752 [0.711, 0.793] | 0.728 [0.673, 0.783] | 128.4 [122.1, 134.7] |
| only-king-threat-lmr-relief | 0.0140 [0.0119, 0.0161] | 0.691 [0.652, 0.730] | 0.772 [0.720, 0.824] | 134.0 [127.0, 141.0] |
| only-king-threat-no-futility | 0.0137 [0.0099, 0.0174] | 0.738 [0.695, 0.780] | 0.780 [0.729, 0.831] | 138.3 [132.1, 144.5] |
| only-contempt | 0.0124 [0.0106, 0.0143] | 0.738 [0.700, 0.776] | 0.784 [0.733, 0.835] | 145.2 [136.7, 153.7] |

![Elo кожного параметра окремо проти рівня 0](results/e2-elo.svg)

![Тиск на короля кожного параметра окремо](results/e2-king-pressure.svg)

![Жертви на хід кожного параметра окремо](results/e2-sacrifice-rate.svg)

**Відповідь.** Частково. Тиск на короля йде за коефіцієнтом: він зростає на кожному рівні, від 0.773
на 0.25 до 0.855 на 1.0, за межами інтервалу 0.25 починаючи з рівня 0.5, а в E2 він походить від
оцінки: лише `king_attack_scale` дає 0.841, лише `initiative_weight` — 0.819, проти 0.691–0.752 у
параметрів пошуку. Частка жертв на кожному рівні від 0.5 вища, ніж на 0.25, але з рівнем не зростає:
0.0153 на 0.5 і 0.0134 на 0.75. Статичний розмін рахує в кратних 100, тож `sacrifice_see_margin` 50
на рівні 0.25 нічого не змінює, а 100 і 150 на 0.5 і 0.75 діють однаково; в E2 найбільше жертв дають
параметри пошуку, `sacrifice_see_margin` і `king_threat_lmr_relief`. Частка результативних партій за
коефіцієнтом не йде, між 0.778 і 0.812 з інтервалами, що перекриваються, і довжина партії теж.

Жоден параметр окремо не коштує вимірної сили: кожен інтервал E2 містить 0, тоді як усі шість разом
на рівні 1.0 коштують 101.5 Elo, тож втрата походить від спільної дії параметрів, а не від одного з
них. E1 і E2 грають різну кількість позицій, перші 250 і перші 125, тож їхні числа порівнюються лише
приблизно.

## RQ3. Агресивність проти суперників різної сили

E3 грає рівнями 0 і 1.0 проти Stockfish на трьох рівнях.

| Рівень | Stockfish | Пари | LL · LD · DD/WL · WD · WW | Рахунок | Elo [95%] |
| --- | --- | --- | --- | --- | --- |
| level-0 | stockfish-2100 | 125 | 3 · 3 · 33 · 7 · 79 | 0.812 | +254.2 [+205.1, +313.8] |
| level-0 | stockfish-2500 | 125 | 17 · 9 · 53 · 12 · 34 | 0.574 | +51.8 [+11.6, +93.5] |
| level-0 | stockfish-2650 | 125 | 74 · 13 · 33 · 3 · 2 | 0.192 | −249.6 [−305.1, −203.4] |
| level-1 | stockfish-2100 | 125 | 3 · 0 · 35 · 9 · 78 | 0.818 | +261.1 [+213.0, +319.5] |
| level-1 | stockfish-2500 | 125 | 23 · 6 · 56 · 11 · 29 | 0.534 | +23.7 [−17.0, +65.0] |
| level-1 | stockfish-2650 | 125 | 72 · 19 · 30 · 3 · 1 | 0.184 | −258.7 [−312.3, −213.9] |

Вплив агресивності проти кожного суперника — це Elo рівня 1.0 мінус Elo рівня 0:

| Stockfish | Elo рівня 0 | Elo рівня 1.0 | Різниця [95%] |
| --- | --- | --- | --- |
| stockfish-2100 | +254.2 | +261.1 | +6.9 [−69.1, +83.0] |
| stockfish-2500 | +51.8 | +23.7 | −28.1 [−86.1, +29.8] |
| stockfish-2650 | −249.6 | −258.7 | −9.1 [−79.9, +61.7] |

![Elo рівнів 0 і 1.0 проти кожного рівня Stockfish](results/e3-elo.svg)

| Рівень | Stockfish | Жертви / хід | Тиск на короля | Результативні | Напівходи |
| --- | --- | --- | --- | --- | --- |
| level-0 | stockfish-2100 | 0.0236 [0.0201, 0.0271] | 0.882 [0.822, 0.942] | 0.960 [0.936, 0.984] | 87.1 [79.8, 94.4] |
| level-0 | stockfish-2500 | 0.0208 [0.0180, 0.0236] | 0.766 [0.712, 0.820] | 0.908 [0.872, 0.944] | 118.5 [109.1, 127.8] |
| level-0 | stockfish-2650 | 0.0215 [0.0186, 0.0245] | 0.625 [0.584, 0.667] | 0.936 [0.906, 0.966] | 145.2 [134.1, 156.3] |
| level-1 | stockfish-2100 | 0.0221 [0.0190, 0.0252] | 0.994 [0.931, 1.056] | 0.964 [0.941, 0.987] | 86.4 [79.0, 93.8] |
| level-1 | stockfish-2500 | 0.0190 [0.0165, 0.0215] | 0.821 [0.768, 0.874] | 0.932 [0.901, 0.963] | 130.6 [120.4, 140.7] |
| level-1 | stockfish-2650 | 0.0224 [0.0190, 0.0258] | 0.707 [0.662, 0.753] | 0.912 [0.877, 0.947] | 147.6 [137.5, 157.7] |

![Тиск на короля рівнів 0 і 1.0 проти кожного рівня Stockfish](results/e3-king-pressure.svg)

**Відповідь.** На цьому масштабі залежності не видно. Проти кожного рівня Stockfish рівень 1.0
набирає як рівень 0: різниці — +6.9 проти слабшого, −28.1 проти рівного і −9.1 проти сильнішого, і
кожен інтервал містить 0. Проти Stockfish агресивність коштує набагато менше за 101.5 Elo, які
рівень 1.0 втрачає рівню 0 в E1, тож ця втрата частково властива грі проти власного нейтрального
стилю рушія. Стиль при цьому видно: тиск на короля в рівня 1.0 вищий, ніж у рівня 0, проти кожного
суперника, 0.994 проти 0.882, 0.821 проти 0.766 і 0.707 проти 0.625, і для обох рівнів він спадає
зі зростанням сили суперника, тоді як частка жертв лишається між 0.019 і 0.024.

Рівень 0 набирає +51.8 [+11.6, +93.5] проти Stockfish 2500 тут і 0.0 [−31.7, +31.7] у вимірюванні
рівня на перших 200 позиціях; інтервали перекриваються, а E3 грає лише перші 125.

## Покриття

`cargo xtask coverage` вимірює рядки, покриті тестами кожного крейту, без `build.rs` і згенерованого
ним коду, і вимагає 90% для кожного ([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)).
На коміті `e44e92f`:

| Крейт | Рядків | Покрито |
| --- | --- | --- |
| `beast-core` | 4056 | 98.13% |
| `beast-eval` | 1192 | 99.66% |
| `beast-search` | 2272 | 99.38% |
| `beast-style` | 523 | 98.47% |

## Bug-lab

`cargo xtask buglab` наклав кожен із 27 патчів `buglab/`, написаних на коміті `e44e92f`, на чистий
worktree і запустив тести крейту, який він змінює
([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)); кожен патч зламав щонайменше один
тест. Таблиця дає кожен дефект, кількість тестів, що впали, і перші два з них.

| Патч | Дефект | Крейт | Тестів упало | Тести, що його впіймали |
| --- | --- | --- | --- | --- |
| `01-en-passant-captures-nothing` | Взяття на проході б'є фігуру на полі призначення, яке порожнє, а не пішака, що пройшов. | `beast-core` | 2 | `position::make::tests::pawn_moves_and_en_passant`, `position::tests::attacks_after_match_the_made_move` |
| `02-castling-rights-kept-after-rook-capture` | Права на рокіровку не знімаються, коли туру б'ють на її початковому полі. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` і ще 5 |
| `03-castling-rights-kept-after-king-move` | Права на рокіровку не знімаються, коли рухається король чи тура. | `beast-core` | 8 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::castling_moves_the_rook` і ще 6 |
| `04-zobrist-misses-captured-piece` | Ключ не прибирає взяту фігуру. | `beast-core` | 11 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` і ще 9 |
| `05-zobrist-misses-side-to-move` | Ключ не змінюється зі стороною, що ходить. | `beast-core` | 22 | `position::differential::random_games_agree_with_shakmaty`, `position::fen::tests::round_trip_after_the_largest_fullmove_number` і ще 20 |
| `06-zobrist-misses-en-passant-square` | Ключ не додає нове поле взяття на проході. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` і ще 5 |
| `07-zobrist-hashes-pawn-on-promotion` | Ключ додає пішака, а не перетворену фігуру на полі призначення. | `beast-core` | 9 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` і ще 7 |
| `08-promotion-keeps-the-pawn` | Перетворення лишає пішака на останній горизонталі. | `beast-core` | 9 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::promotions` і ще 7 |
| `09-castling-leaves-the-rook` | Рокіровка рухає короля, але лишає туру на її полі. | `beast-core` | 7 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::castling_moves_the_rook` і ще 5 |
| `10-halfmove-clock-kept-on-pawn-move` | Хід пішака не скидає лічильник правила п'ятдесяти ходів. | `beast-core` | 3 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` і ще 1 |
| `11-fullmove-counted-after-white` | Номер ходу зростає після ходу білих, а не чорних. | `beast-core` | 6 | `position::differential::random_games_agree_with_shakmaty`, `position::fen::tests::round_trip_after_the_largest_halfmove_clock` і ще 4 |
| `12-en-passant-square-always-set` | Подвійний крок завжди ставить поле взяття на проході, навіть коли взяття неможливе. | `beast-core` | 12 | `position::differential::random_games_agree_with_shakmaty`, `position::make::tests::pawn_moves_and_en_passant` і ще 10 |
| `13-pin-ignored-for-pieces` | Зв'язані коні, слони, тури й ферзі сходять із лінії зв'язки. | `beast-core` | 5 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::random_games_keep_the_invariants` і ще 3 |
| `14-king-steps-along-the-checking-ray` | Король може відступити вздовж променя далекобійної фігури, бо сам її ще закриває. | `beast-core` | 6 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::move_queries_match_making_the_move` і ще 4 |
| `15-double-check-allows-other-pieces` | Під подвійним шахом можуть ходити не лише король. | `beast-core` | 3 | `kiwipete_to_depth_5`, `position_5_to_depth_5` і ще 1 |
| `16-castling-through-attacked-squares` | Рокіровку дозволено, коли безпечне лише одне поле шляху короля. | `beast-core` | 6 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` і ще 4 |
| `17-castling-through-pieces` | Рокіровку дозволено з фігурами між королем і турою. | `beast-core` | 8 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::castling_conditions` і ще 6 |
| `18-castling-out-of-check` | Рокіровку дозволено під шахом. | `beast-core` | 3 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` і ще 1 |
| `19-pin-ignored-for-pawns` | Зв'язаний пішак ходить чи б'є поза лінією зв'язки. | `beast-core` | 5 | `position::differential::random_games_agree_with_shakmaty`, `position::movegen::tests::move_queries_match_making_the_move` і ще 3 |
| `20-underpromotions-missing` | Перетворення ходом уперед дають ферзя й коня, але не слона й туру. | `beast-core` | 4 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` і ще 2 |
| `21-see-counts-target-twice` | Статичний розмін оцінює фігуру, що б'є, як взяту. | `beast-core` | 8 | `position::see::tests::defended_piece`, `position::see::tests::king_recaptures_an_undefended_square` і ще 6 |
| `22-fen-swaps-side-to-move` | FEN читає `w` як чорних, а `b` як білих. | `beast-core` | 76 | `position::differential::chosen_positions_agree`, `position::differential::random_games_agree_with_shakmaty` і ще 74 |
| `23-two-minors-are-insufficient` | Два коні чи слони будь-яких кольорів вважаються недостатнім матеріалом. | `beast-core` | 2 | `position::differential::chosen_positions_agree`, `position::tests::insufficient_material` |
| `24-piece-square-tables-not-mirrored` | Чорна фігура читає таблицю «фігура — поле» без віддзеркалення. | `beast-eval` | 6 | `classical::psqt::tests::black_reads_the_table_mirrored`, `classical::psqt::tests::pieces_add_their_squares` і ще 4 |
| `25-stalemate-scored-as-mate` | Позиція без легальних ходів програна, навіть коли сторона, що ходить, не під шахом. | `beast-search` | 2 | `driver::tests::roots_without_moves`, `pvs::tests::mates_by_distance` |
| `26-repetition-ignored` | Пошук не оцінює повторення як нічию. | `beast-search` | 1 | `pvs::tests::material_and_repetition` |
| `27-fifty-move-rule-one-move-late` | Правило п'ятдесяти ходів діє на напівхід пізніше. | `beast-search` | 1 | `pvs::tests::fifty_move_rule` |

## Мутаційне тестування

`cargo xtask mutants` запустив `cargo-mutants` 27.1.0 на чотирьох крейтах на коміті `e44e92f`
([ADR 0070](decisions/0070-mutation-testing.md)). Мутант убито, коли під ним падає тест або тести
перевищують таймаут; частка — серед життєздатних мутантів, без тих, що не збираються.

| Крейт | Мутантів | Упіймано | Таймаут | Вижило | Не збираються | Убито | Поріг |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `beast-core` | 1092 | 916 | 26 | 48 | 102 | 95.15% | 85% |
| `beast-eval` | 181 | 107 | 1 | 1 | 72 | 99.08% | 85% |
| `beast-search` | 379 | 292 | 20 | 10 | 57 | 96.89% | лише звіт |
| `beast-style` | 54 | 47 | 0 | 1 | 6 | 97.92% | лише звіт |

Із 60 мутантів, що вижили, 50 еквівалентні — жоден вхід не відрізняє їх від коду, 1
прийнятний, а 9 були прогалинами в тестах, кожну закрито тестом, названим у таблиці; з цими
тестами прогалини теж убито.

| Де | Мутант | Клас | Причина |
| --- | --- | --- | --- |
| `beast-core/src/position.rs:190` | `\|` → `^` у `Position::king_zone` | еквівалентний | король не атакує власного поля, тож множини не перетинаються |
| `beast-core/src/position.rs:302` | `\|` → `^` у `Position::has_insufficient_material` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:301` | `\|` → `^` у `Position::has_insufficient_material` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:309` | `\|` → `^` у `Position::has_insufficient_material` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:350` | `+` → `*` у `Position::game_phase` | прогалина | фаза без коней і слонів або з одним кожного не перевірялась; тепер `game_phase` перевіряє обидві |
| `beast-core/src/position.rs:379` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:380` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:387` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:386` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:385` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:384` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:382` | `\|` → `^` у `Position::attackers` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:405` | `\|` → `^` у `Position::blockers_and_pinners` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:404` | `\|` → `^` у `Position::blockers_and_pinners` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:406` | `\|` → `^` у `Position::blockers_and_pinners` | еквівалентний | об'єднані множини не перетинаються: різні види фігур, пішаки різних кольорів або діагональні й прямі промені |
| `beast-core/src/position.rs:413` | `&` → `\|` у `Position::blockers_and_pinners` | прогалина | жоден тест не мав далекобійної фігури, спрямованої на короля крізь фігуру свого кольору; тепер її має `a_slider_behind_its_own_piece_is_no_pinner` |
| `beast-core/src/position.rs:413` | `&` → `^` у `Position::blockers_and_pinners` | прогалина | жоден тест не мав далекобійної фігури, спрямованої на короля крізь фігуру свого кольору; тепер її має `a_slider_behind_its_own_piece_is_no_pinner` |
| `beast-core/src/position.rs:443` | `\|` → `^` у `Position::en_passant_capture_is_safe` | еквівалентний | поле взяття на проході завжди порожнє, тож додати його виключним «або» — те саме, що додати |
| `beast-core/src/position.rs:459` | `==` → `!=` у `Position::compute_key` | еквівалентний | ключ кожної позиції змінюється на ту саму сталу, тож однакові позиції мають однакові ключі, а інкрементальний ключ збігається |
| `beast-core/src/attacks.rs:62` | `\|` → `^` у `queen_attacks` | еквівалентний | діагональні й прямі промені з одного поля не перетинаються |
| `beast-core/src/bitboard.rs:84` | `<` → `<=` у `Bitboard::between` | еквівалентний | для однакових полів обидва порядки дають ту саму пару, яка повертає порожню множину |
| `beast-core/src/board_state.rs:74` | `\|` → `^` у `BoardState::occupied` | еквівалентний | фігури двох кольорів не перетинаються |
| `beast-core/src/board_state.rs:84` | `\|` → `^` у `BoardState::is_consistent` | еквівалентний | перекриті види фігур роблять кількість полів у виключному «або» меншою за суму так само, як і в об'єднанні |
| `beast-core/src/zobrist.rs:28` | `side` повертає `1` | прийнятний | ключ сторони 1 усе ще розрізняє сторони; гіршає лише розкид ключів, а цього не може зафіксувати жоден тест коректності |
| `beast-core/src/position/movegen.rs:142` | `\|` → `^` у `Position::gives_check` | еквівалентний | початкове й кінцеве поля тури — різні поля |
| `beast-core/src/position/movegen.rs:143` | `^=` → `\|=` у `Position::gives_check` | еквівалентний | тура залишає кут, а кутове поле не лежить між жодними двома іншими полями, тож зайняте воно не закриває жодної лінії |
| `beast-core/src/position/movegen.rs:152` | `^=` → `\|=` у `Position::gives_check` | еквівалентний | фігура не атакувала ворожого короля з початкового поля до ходу, а хід лише додає блокувальника на її лініях, тож не атакує й після |
| `beast-core/src/position/movegen.rs:152` | `^=` → `&=` у `Position::gives_check` | еквівалентний | інші фігури того самого виду не атакували ворожого короля до ходу, а та, що атакує після, робить це по лінії через початкове поле, з якого фігура, лишена там, теж його атакує |
| `beast-core/src/position/movegen.rs:157` | `==` → `!=` у `Position::gives_check` | прогалина | жоден тест не мав рокіровки з ворожим королем на діагоналі нового поля тури; тепер її має `special_checks` |
| `beast-core/src/position/movegen.rs:158` | `^=` → `\|=` у `Position::gives_check` | еквівалентний | тура, лишена в куті, не атакувала ворожого короля до рокіровки, а після неї король стоїть поруч на горизонталі |
| `beast-core/src/position/movegen.rs:167` | `\|` → `^` у `Position::gives_check` | еквівалентний | початкове й кінцеве поля тури — різні поля |
| `beast-core/src/position/movegen.rs:165` | `\|` → `^` у `Position::gives_check` | еквівалентний | початкове й кінцеве поля тури — різні поля |
| `beast-core/src/position/movegen.rs:166` | `\|` → `^` у `Position::gives_check` | еквівалентний | початкове й кінцеве поля тури — різні поля |
| `beast-core/src/position/movegen.rs:167` | `\|` → `^` у `Position::gives_check` | еквівалентний | початкове й кінцеве поля тури — різні поля |
| `beast-core/src/position/movegen.rs:216` | `\|` → `^` у `Position::generate_moves` | еквівалентний | об'єднані множини не перетинаються: свої й ворожі фігури або поля між королем і фігурою, що шахує, і сама ця фігура |
| `beast-core/src/position/movegen.rs:243` | `\|` → `^` у `Position::generate_moves` | еквівалентний | об'єднані множини не перетинаються: свої й ворожі фігури або поля між королем і фігурою, що шахує, і сама ця фігура |
| `beast-core/src/position/see.rs:68` | `\|` → `^` у `Position::see_ge` | еквівалентний | слони чи тури і ферзі — різні види фігур, тож множини не перетинаються |
| `beast-core/src/position/see.rs:69` | `\|` → `^` у `Position::see_ge` | еквівалентний | слони чи тури і ферзі — різні види фігур, тож множини не перетинаються |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` у `Move::pack` | еквівалентний | поля ходу зсунуто в біти, що не перетинаються |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` у `Move::pack` | еквівалентний | поля ходу зсунуто в біти, що не перетинаються |
| `beast-core/src/types/moves.rs:121` | `\|` → `^` у `Move::pack` | еквівалентний | поля ходу зсунуто в біти, що не перетинаються |
| `beast-core/src/types/score.rs:34` | `>` → `>=` у `Score::cp` | еквівалентний | на самій межі обмеження так чи так дає межу |
| `beast-core/src/types/score.rs:36` | `<` → `<=` у `Score::cp` | еквівалентний | на самій межі обмеження так чи так дає межу |
| `beast-core/src/types/square_set.rs:112` | `\|` → `^` у `SquareSet::adjacent_files` | прогалина | жоден тест не мав двох полів на одній вертикалі, чиї заповнення перетинаються; тепер `adjacent_files_cover_whole_neighbouring_files` має здвоєних пішаків |
| `beast-core/src/types/square_set.rs:111` | `\|` → `^` у `SquareSet::adjacent_files` | прогалина | жоден тест не мав двох полів на одній вертикалі, чиї заповнення перетинаються; тепер `adjacent_files_cover_whole_neighbouring_files` має здвоєних пішаків |
| `beast-core/src/types/square_set.rs:113` | `\|` → `^` у `SquareSet::adjacent_files` | прогалина | жоден тест не мав двох полів на одній вертикалі, чиї заповнення перетинаються; тепер `adjacent_files_cover_whole_neighbouring_files` має здвоєних пішаків |
| `beast-core/src/attacks/reference.rs:81` | `\|` → `^` у `jumps` | еквівалентний | зсуви коня чи короля ведуть на різні поля, тож кожне поле додається один раз |
| `beast-core/src/attacks/reference.rs:72` | `\|` → `^` у `queen_attacks` | еквівалентний | діагональні й прямі промені з одного поля не перетинаються |
| `beast-eval/src/classical/params.rs:315` | `<` → `<=` у `InitiativeParams::per_attackers` | еквівалентний | коли `count` дорівнює останньому індексу, обидва беруть останню вагу |
| `beast-search/src/policy.rs:46` | `SearchPolicy::qsearch_see_threshold` повертає `0` | еквівалентний | типова реалізація вже повертає 0 |
| `beast-search/src/policy.rs:61` | `SearchPolicy::allow_null_move` повертає `true` | еквівалентний | типова реалізація вже повертає це значення |
| `beast-search/src/policy.rs:70` | `SearchPolicy::allow_futility` повертає `true` | еквівалентний | типова реалізація вже повертає це значення |
| `beast-search/src/policy.rs:79` | `SearchPolicy::lmr_adjustment` повертає `0` | еквівалентний | типова реалізація вже повертає це значення |
| `beast-search/src/pvs.rs:310` | `/` → `*` у `Search::null_move` | прогалина | жоден тест не фіксував скорочення null-move; тепер це `null_move_depth`, яку перевіряє `null_move_depth_grows_with_a_quarter_of_the_depth` |
| `beast-search/src/qsearch.rs:52` | `>` → `>=` у `Search::qsearch` | еквівалентний | оцінка, що дорівнює alpha, встановлює alpha в те саме значення, і вона лишається нижче beta |
| `beast-search/src/qsearch.rs:75` | `>` → `>=` у `Search::evasions` | еквівалентний | оцінка, що дорівнює alpha, встановлює alpha в те саме значення, і вона лишається нижче beta |
| `beast-search/src/tt.rs:174` | `\|` → `^` у `TranspositionTable::store` | еквівалентний | межа займає два нижні біти, а покоління — біти над ними |
| `beast-search/src/tt.rs:186` | `>` → `>=` у `to_storage` | еквівалентний | оцінка мату ніколи не дорівнює 0, тож перевірка знака однакова з 0 і без |
| `beast-search/src/tt.rs:206` | `>` → `>=` у `from_storage` | еквівалентний | оцінка мату ніколи не дорівнює 0, тож перевірка знака однакова з 0 і без |
| `beast-style/src/profile.rs:265` | `-` → `+` у `rounded_between` | прогалина | кожен профіль іде від нейтрального значення 0, тож інший початок не перевірявся; тепер його перевіряє `rounded_between_starts_from_the_first_value` |

## Обмеження

* Прогони мають чверть запланованих партій, тож різниці менші за приблизно 30 Elo в E1 і 40 Elo в E2
  та E3 лишаються нерозрізненими; повний план відтворюється однією командою на експеримент.
* `MAX` і рівні Stockfish обрано за короткими матчами по 400 партій
  ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md),
  [ADR 0067](decisions/0067-stockfish-levels-of-e3.md)), а рівні виміряно лише проти рівня 0.
* Частка жертв рахує статичний розмін на полі призначення, тож пропускає жертви, яких розмін не
  показує, і рахує ходи, що втрачають матеріал без наміру.
* Інтервал різниці двох значень Elo в RQ3 додає півширини двох незалежних інтервалів у квадратурі —
  наближення симетричного інтервалу.
