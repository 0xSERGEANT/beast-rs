# Design Doc: beast-rs — шаховий рушій з параметризованим стилем гри

Статус: Accepted

## 1. Контекст і цілі

Проєкт — шаховий рушій на Rust з підтримкою UCI та налаштовуваним стилем гри: від класичного, матеріального, до агресивного, де ініціатива й атака на короля важливіші за матеріал.

Стиль задається коефіцієнтом агресії від 0 до 1, який керує шістьма параметрами оцінки та пошуку. На рівні 0 рушій грає класично. Що вищий рівень, то більша вага динамічних факторів і то менше пошук обрізає ходи, що загрожують королю. Жертву рушій обирає лише тоді, коли пошук підтверджує компенсацію.

Мета роботи — виміряти вплив агресії на силу та манеру гри й довести тестами надійність реалізації. Головний результат — не рейтинг, а відтворюваний експеримент зі статистично обґрунтованими висновками.

**Дослідницькі питання**

1. RQ1. Як змінюється сила рушія зі зростанням коефіцієнта агресії від 0 до 1? Мірою слугує різниця Elo відносно рівня 0 з 95% довірчим інтервалом.
2. RQ2. Чи відображається коефіцієнт агресії в метриках стилю: частоті жертв, тиску на короля та частці результативних партій?
3. RQ3. Чи залежить ефект агресії від сили суперника? Суперником слугує Stockfish, обмежений через `UCI_Elo` на трьох рівнях.

## 2. Межі проєкту

Функціональність поділено на три рівні: MVP, мінімальний набір евристик, nice to have. Перші два обов'язкові й мають критерії завершення; третій виконується лише за наявності часу. Окремо перелічено те, від чого проєкт свідомо відмовляється.

**MVP**

1. **Генерація ходів (Move Generation):** magic bitboards, легальні ходи, збіг з еталонними значеннями perft.
2. **Модель позиції (Position API):** make/unmake з інкрементальним Zobrist, FEN, SEE; бітборди приховані від верхніх шарів.
3. **Базовий пошук (Search):** ітеративне поглиблення, PVS, транспозиційна таблиця, quiescence search, упорядкування ходів (хід із TT, MVV-LVA, killer-ходи, history).
4. **Класична оцінка (Evaluation):** tapered-оцінка з матеріалом, PSQT, мобільністю, пішаковою структурою та безпекою короля; розклад за термами через `EvalTrace`.
5. **Протокол UCI:** базові команди, фіксований час на хід і детермінований режим з лімітом за вузлами.
6. **Тестовий каркас:** perft, диференційний тест з `shakmaty`, proptest, fuzzing, вимірювання покриття та архітектурний тест у CI.

**Критерій завершення.** Рушій стабільно грає партії з будь-якою UCI-сумісною оболонкою без порушень правил та критичних збоїв. Перевіряється серією матчів через `fastchess`.

**Мінімальний набір евристик**

1. **Відсікання та скорочення (Pruning & Reductions):** null-move, futility, LMR і відсікання за SEE у quiescence search. Кожну евристику перевіряє SPRT-матч проти попередньої версії. Саме ці механізми регулює профіль агресії.
2. **Точки впливу стилю (SearchPolicy):** пошук звертається до політики в кожному місці, де відсікає або скорочує гілки.
3. **Терми ініціативи (Initiative Terms):** випередження в розвитку, відкриті лінії до короля суперника, пішаковий наступ, кількість атакувальних фігур.
4. **Профіль агресії (StyleProfile):** шість параметрів (розділ 10); нейтральний профіль відтворює класичний рушій вузол у вузол.
5. **Експериментальна арена (beast-arena):** матчі E1–E3, метрики стилю, Elo з 95% довірчим інтервалом (розділ 12).

**Критерій завершення.** `StylePolicy` з профілем `NEUTRAL` дає ті самі ходи, оцінку й кількість вузлів, що й `ClassicalPolicy`; профіль `MAX` відкалібровано; тестова база досягає цілей розділу 13: покриття від 90%, виявлені мутанти від 85% у `beast-core` і `beast-eval`, щонайменше 25 дефектів у bug-lab.

**Nice to have**

- PEXT як друга реалізація атак.
- Власна дебютна книга (розділ 11).
- Розширення пошуку (наприклад, за шах або атаку на короля) через окремий метод `SearchPolicy::extension`.
- Aspiration windows.
- Налаштування ваг методом Texel tuning.
- Кеш пішакової структури.
- Бот для Lichess.

**Поза межами проєкту (Out of Scope)**

- NNUE та інші нейромережеві оцінки (стиль має задаватися явними параметрами, які можна виміряти; [ADR 0011](decisions/0011-classical-evaluation-without-nnue.md)).
- Багатопотоковий пошук (ламає детермінізм, потрібний тестам і експериментам; [ADR 0010](decisions/0010-single-threaded-deterministic-search.md)).
- Гра проти людей як доказова частина (неможливо набрати статистично значущу кількість партій).
- Chess960 та інші варіанти шахів.

## 3. Архітектурні принципи

Ключова межа в системі — Position API. Код, що розташований вище неї, не оперує ні типом `Bitboard`, ні сирими `u64`, ні таблицями атак. Дотримання цієї межі гарантує компілятор завдяки правилам видимості Rust і поділу на crate, тож вона не залежить від дисципліни розробника.

1. **Односпрямовані залежності.** Кожен шар звертається виключно до публічного інтерфейсу шарів, що лежать нижче. Циклічні залежності між crate неможливі: Cargo їх не допускає.
2. **Межі шарів збігаються з межами crate.** Шари 0–2 об'єднані в crate `beast-core`, а бітборди всередині нього мають видимість `pub(crate)`. Інші crate просто не зможуть їх підключити ([ADR 0001](decisions/0001-layer-boundaries-are-crate-boundaries.md)).
3. **Множина полів як поняття предметної області.** Оцінка й пошук працюють із непрозорим типом `SquareSet`, який підтримує операції над множинами, перебір елементів і доменні зсуви (наприклад, «на одну горизонталь уперед для заданого кольору»). Його внутрішній устрій прихований, тому перехід на інше представлення дошки не потребуватиме змін у верхніх шарах ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).
4. **Розширюваність за допомогою трейтів зі статичною диспетчеризацією.** Пошук узагальнений як `Searcher<E: Evaluator, P: SearchPolicy>`. Мономорфізація усуває накладні витрати, а в тестах можна підставити власні реалізації ([ADR 0003](decisions/0003-static-dispatch-search-knows-only-traits.md)).
5. **Стиль описується даними.** Агресивність визначає структура `StyleProfile`, а не окремі гілки в коді. Нейтральний профіль повинен відтворювати пошук класичного рушія без жодних відмінностей ([ADR 0009](decisions/0009-style-as-data.md)).
6. **Стан передається явно.** Транспозиційна таблиця, history- та killer-таблиці належать контексту пошуку, глобальних змінних немає. Єдиний виняток — незмінні таблиці атак і ключі Zobrist, що генеруються під час збірки.
7. **Відтворюваність.** Пошук однопотоковий, підтримує обмеження за кількістю вузлів і не використовує випадковості без фіксованого seed. У режимі з лімітом за вузлами та з очищеними таблицями пошуку рушій за однакових вхідних даних обирає той самий хід і обходить ту саму кількість вузлів ([ADR 0010](decisions/0010-single-threaded-deterministic-search.md)).
8. **Контроль інваріантів.** Критичні умови (узгодженість представлень дошки, коректність Zobrist) перевіряються через `debug_assert!`, а в тестах ті самі умови сформульовані як властивості для proptest.

**Архітектурний тест.** Граф залежностей між crate перевіряє `cargo xtask arch` у CI ([ADR 0001](decisions/0001-layer-boundaries-are-crate-boundaries.md)).

## 4. Огляд шарів

Рушій розбито на сім crate в межах одного Cargo workspace, і залежності між ними завжди спрямовані згори вниз. Бітборди залишаються приватним шаром усередині `beast-core`, а всі crate вище взаємодіють лише з Position API та доменними типами.

| Crate | Шари | Дозволені залежності | Тип |
| --- | --- | --- | --- |
| `beast-core` | 0–2: доменні типи, бітборди, Position API | — | lib |
| `beast-eval` | 3: оцінка | `beast-core` | lib |
| `beast-search` | 4: пошук | `beast-core`, `beast-eval` (лише трейт) | lib |
| `beast-style` | 5: стратегія | `beast-core`, `beast-eval`, `beast-search` | lib |
| `beast-engine` | 6: корінь композиції | `beast-core`, `beast-eval`, `beast-search`, `beast-style` | lib |
| `beast-uci` | адаптер протоколу | `beast-engine` | lib + bin |
| `beast-arena` | експерименти | `beast-engine`, `beast-core` | bin |

Допоміжний `xtask`, що відповідає за архітектурний тест і запуск bug-lab, розміщено в корені workspace. Він викликається як `cargo xtask` завдяки alias у `.cargo/config.toml`.

```mermaid
%%{init: {"theme": "base", "themeVariables": {"fontSize": "14px", "lineColor": "#64748b", "edgeLabelBackground": "#ffffff"}, "flowchart": {"curve": "basis", "rankSpacing": 40}}}%%
graph TD
    beast_uci["<b>beast-uci</b><br/>адаптер протоколу"]:::adapter
    beast_arena["<b>beast-arena</b><br/>експерименти"]:::adapter
    beast_engine["<b>beast-engine</b><br/>шар 6: корінь композиції"]:::root
    beast_style["<b>beast-style</b><br/>шар 5: стратегія"]:::strategy
    beast_search["<b>beast-search</b><br/>шар 4: пошук"]:::algo
    beast_eval["<b>beast-eval</b><br/>шар 3: оцінка"]:::algo
    beast_core["<b>beast-core</b><br/>шари 0–2: доменні типи, бітборди, Position API"]:::core

    beast_uci --> beast_engine
    beast_arena --> beast_engine
    beast_arena --> beast_core
    beast_engine --> beast_style
    beast_engine --> beast_search
    beast_engine --> beast_eval
    beast_engine --> beast_core
    beast_style --> beast_search
    beast_style --> beast_eval
    beast_style --> beast_core
    beast_search -.->|лише трейт| beast_eval
    beast_search --> beast_core
    beast_eval --> beast_core

    classDef adapter fill:#f3e8ff,stroke:#9333ea,color:#3b0764
    classDef root fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
    classDef strategy fill:#ffedd5,stroke:#ea580c,color:#7c2d12
    classDef algo fill:#dcfce7,stroke:#16a34a,color:#14532d
    classDef core fill:#e2e8f0,stroke:#475569,color:#0f172a
```


Пошук звертається до `beast-eval` виключно через трейт `Evaluator`, а конкретні реалізації поєднує лише `beast-engine`.

```plain
beast-rs/
├── Cargo.toml              # workspace, resolver = "3"
├── .cargo/config.toml      # alias для cargo xtask
├── crates/                 # лише crate рушія
│   ├── beast-core/         # шари 0–2; build.rs генерує magic і Zobrist
│   ├── beast-eval/         # шар 3; feature "classical"
│   ├── beast-search/       # шар 4
│   ├── beast-style/        # шар 5; стратегія & профілі агресії
│   ├── beast-engine/       # шар 6, корінь композиції
│   ├── beast-uci/          # адаптер протоколу: парсер (lib) і бінарник
│   └── beast-arena/        # бінарний crate для експериментів
├── xtask/                  # архітектурний тест, запуск bug-lab
├── fuzz/                   # цілі cargo-fuzz
└── buglab/                 # патчі з інжектованими дефектами
```

## 5. Шар 0 — доменні типи (beast-core)

Описує шахові поняття і нічого не знає про те, як зберігається дошка. Кожне поняття оформлене як newtype або enum: так `Square` неможливо переплутати з довільним `u8`, а некоректне значення неможливо створити.

| Тип | Що позначає | Внутрішнє представлення | Основні операції |
| --- | --- | --- | --- |
| `Color` | колір сторони | enum | `!c`, `forward_rank_delta()` |
| `PieceKind` | тип фігури, від пішака до короля | enum | `value_hint()`, `is_slider()` |
| `Piece` | фігура певного кольору | enum на 12 варіантів | `color()`, `kind()` |
| `Square`, `File`, `Rank` | поле, вертикаль, горизонталь | індекс 0–63 / 0–7 | `from_coords`, `offset(df, dr) -> Option`, `flip_vertical()` |
| `SquareSet` | набір полів | `u64` у приватному полі | `&`, `\|`, `!`, `iter()`, `len()`, `contains()`, `forward(Color)`, `adjacent_files()` |
| `Move` | хід разом із прапорами | `u16` у стиснутому вигляді | `from()`, `to()`, `promotion()`, `kind()`, `to_uci()` |
| `MoveKind` | різновид ходу: звичайний, взяття на проході, рокіровка, перетворення пішака | enum | — |
| `MoveList` | перелік ходів | масив на 256 елементів без виділення пам'яті | `push`, `iter`, `len` |
| `CastlingRights` | доступні рокіровки | 4 біти | `has(Color, Side)`, `remove(...)` |
| `Score` | оцінка в сантипішаках або мат у N ходів | `i32` з окремим діапазоном для матів | `mate_in(ply)`, `is_mate()`, `to_uci()` |
| `Phase` | фаза гри: частка фігур, що лишилися на дошці, від міттельшпілю до ендшпілю | `u8` у діапазоні 0–24 | `MIDGAME`, `ENDGAME`, `value()` |
| `TaperedScore` | пара значень для міттельшпілю та ендшпілю | два `i32` | `+`, `*`, `taper(phase)` |
| `Depth`, `Ply` | глибина пошуку та відстань від кореня | `i32` / `u16` | арифметика без змішування одиниць |

**`SquareSet` у нульовому шарі.** `SquareSet` зберігає швидкість бітбордів, не відкриваючи їх назовні ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).

```
// beast_core::types
#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub struct SquareSet(u64);            // тип публічний, бітова маска приватна

impl SquareSet {
    pub const EMPTY: Self = Self(0);
    pub fn file(f: File) -> Self { … }
    pub fn rank(r: Rank) -> Self { … }
    pub fn contains(self, sq: Square) -> bool { … }
    pub fn len(self) -> u32 { … }
    pub fn iter(self) -> impl Iterator<Item = Square> { … }
    pub fn forward(self, c: Color) -> Self { … }       // зсув на ряд у бік суперника
    pub fn fill_forward(self, c: Color) -> Self { … }  // «тінь» пішаків
    pub fn adjacent_files(self) -> Self { … }
    pub(crate) fn from_bits(bits: u64) -> Self { Self(bits) }
    pub(crate) fn bits(self) -> u64 { self.0 }
}
```

## 6. Шар 1 — представлення дошки (приватне, beast-core)

Єдина частина системи, яка працює з бітбордами напряму. Усі його модулі мають видимість `pub(crate)`, тому поза `beast-core` вони недоступні.

| Модуль | Призначення | Видимість |
| --- | --- | --- |
| `bitboard` | тип `Bitboard(u64)`, зсуви, `pop_lsb`, маски вертикалей і діагоналей | `pub(crate)` |
| `attacks` | атаки коня, короля й пішаків; magic-таблиці для слонів і тур | `pub(crate)` |
| `attacks::reference` | повільна, але очевидно правильна генерація атак обходом променів | тільки `#[cfg(test)]` та feature `reference` |
| `zobrist` | ключі для фігур, прав рокіровки, взяття на проході та черги ходу | `pub(crate)` |
| `board_state` | масиви `by_kind[6]`, `by_color[2]` і mailbox `[Option<Piece>; 64]` | `pub(crate)` |

**Magic bitboards.** Основною реалізацією атак слонів і тур обрано magic bitboards ([ADR 0004](decisions/0004-magic-bitboards-over-pext.md)).

**Генерація таблиць під час збірки.** Magic-числа та ключі Zobrist створює `build.rs` з фіксованим seed та записує в `OUT_DIR`. Оскільки таблиці не змінюються під час роботи, вони не суперечать принципу явного стану. Згенерований код не враховується в метриках покриття; саму логіку генерації винесено в окремий модуль, який підключається і в `build.rs`, і в тести, тож вона тестується як звичайний код.

## 7. Шар 2 — Position API (beast-core)

`Position` — єдина публічна точка доступу до шахових правил. Через неї можна дізнатися, що стоїть на дошці, які ходи зараз легальні та як зміниться позиція після ходу. Усі відповіді повертаються у вигляді типів нульового шару.

```rust
// beast_core::position — публічний API
pub struct Position { /* board_state, history: Vec<StateInfo>, ... — усе приватне */ }

impl Position {
    // Створення та серіалізація
    pub fn startpos() -> Self;
    pub fn from_fen(fen: &str) -> Result<Self, FenError>;
    pub fn to_fen(&self) -> String;
    pub fn parse_uci_move(&self, s: &str) -> Result<Move, MoveParseError>;
    pub fn parse_san(&self, s: &str) -> Result<Move, MoveParseError>;   // розбір PGN у beast-arena

    // Запити про стан
    pub fn side_to_move(&self) -> Color;
    pub fn piece_on(&self, sq: Square) -> Option<Piece>;
    pub fn pieces(&self, c: Color, k: PieceKind) -> SquareSet;
    pub fn occupied_by(&self, c: Color) -> SquareSet;
    pub fn king_square(&self, c: Color) -> Square;
    pub fn castling_rights(&self) -> CastlingRights;
    pub fn key(&self) -> u64;                  // Zobrist, лише для TT і повторень

    // Атаки (семантичні, без бітбордів)
    pub fn attacks_from(&self, sq: Square) -> SquareSet;
    pub fn attackers_to(&self, sq: Square, by: Color) -> SquareSet;
    pub fn checkers(&self) -> SquareSet;
    pub fn pinned(&self, c: Color) -> SquareSet;
    pub fn in_check(&self) -> bool;

    // Ходи
    pub fn generate<G: GenKind>(&self, out: &mut MoveList);  // Captures | Quiets | Evasions | All
    pub fn is_legal(&self, mv: Move) -> bool;  // перевірка ходу з TT/killer
    pub fn gives_check(&self, mv: Move) -> bool;
    pub fn is_capture(&self, mv: Move) -> bool;
    pub fn captured_piece(&self, mv: Move) -> Option<PieceKind>;
    pub fn see_ge(&self, mv: Move, threshold: i32) -> bool;

    // Зміна стану
    pub fn make_move(&mut self, mv: Move);
    pub fn unmake_move(&mut self);
    pub fn make_null(&mut self);
    pub fn unmake_null(&mut self);

    // Правила нічиєї
    pub fn is_repetition(&self, plies_from_root: Ply) -> bool;
    pub fn halfmove_clock(&self) -> u16;
    pub fn has_insufficient_material(&self) -> bool;

    // Для тестів і оцінки
    pub fn mirrored(&self) -> Self;            // дзеркало з обміном кольорів
    pub fn game_phase(&self) -> Phase;
}
```

**Ухвалені рішення**

- Ключ Zobrist доступний як непрозоре `u64` ([ADR 0002](decisions/0002-square-set-and-opaque-zobrist-key.md)).
- Хід скасовується через `make_move` / `unmake_move` із внутрішнім стеком `StateInfo` ([ADR 0005](decisions/0005-make-unmake-with-state-stack.md)).
- Генератор повертає лише легальні ходи, окремо за категоріями: `generate::<Captures>`, `<Quiets>`, `<Evasions>` ([ADR 0006](decisions/0006-legal-move-generation-by-category.md)).
- SEE реалізовано в другому шарі як `see_ge` ([ADR 0007](decisions/0007-see-in-beast-core.md)).

**Інваріанти позиції** (контролюються тестами та `debug_assert!`):

- Пара `make_move(m)` і `unmake_move()` повертає позицію до початкового стану біт у біт, разом із ключем.
- Ключ, оновлений інкрементально через `key()`, збігається з ключем, обчисленим із нуля.
- Бітборди та mailbox описують одну й ту саму розстановку.
- Сторона, яка не має ходу, ніколи не перебуває під шахом.
- Для будь-якої досяжної позиції виконується `from_fen(to_fen(p)) == p`.

## 8. Шар 3 — оцінка позиції (beast-eval)

Реалізована як чиста функція, що залежить лише від `&Position` та набору ваг `EvalParams`. Доступ до позиції вона отримує виключно через Position API і `SquareSet`, тому кожен терм у коді виглядає як шахове правило, а не як набір бітових операцій.

```rust
// beast_eval — публічний API
pub trait Evaluator {
    /// Оцінка з погляду сторони, що ходить.
    fn evaluate(&mut self, pos: &Position) -> Score;
}

pub struct ClassicalEval { params: EvalParams }

impl ClassicalEval {
    pub fn new(params: EvalParams) -> Self;
    pub fn evaluate_traced(&self, pos: &Position) -> (Score, EvalTrace);
}

pub struct EvalParams {          // усі ваги — TaperedScore, серіалізуються в TOML
    pub material: MaterialParams,
    pub psqt: PsqtParams,
    pub mobility: MobilityParams,
    pub pawns: PawnParams,
    pub king_safety: KingSafetyParams,
    pub initiative: InitiativeParams,
    pub tempo: TaperedScore,
}

pub struct EvalTrace { /* (Term, Color, TaperedScore) для кожного терму */ }
```

**Складові оцінки**

| Терм | Що враховує | Значення для дослідження |
| --- | --- | --- |
| Матеріал | вартість фігур і бонус за пару слонів | базовий |
| PSQT | позиційні таблиці для кожного типу фігур | базовий |
| Мобільність | кількість безпечних полів, доступних фігурам | базовий |
| Пішакова структура | ізольовані, здвоєні та прохідні пішаки | базовий |
| Безпека короля | сила атаки на зону короля і стан пішакового прикриття | базовий; ваги змінюються залежно від профілю |
| Ініціатива | випередження в розвитку, відкриті лінії до чужого короля, пішаковий наступ, кількість атакувальних фігур | новий; вмикається профілем |
| Темп | невеликий бонус для сторони, що має хід | базовий |

**`EvalTrace` для тестування.** Метод `evaluate_traced` повертає внесок кожного терму окремо. Це основа для юніт-тестів окремих термів, для перевірки симетрії кожного з них і для можливого налаштування ваг методом Texel tuning у майбутньому.

**Обчислення з нуля.** Оцінка щоразу рахується повністю, без інкрементального оновлення ([ADR 0008](decisions/0008-evaluation-from-scratch.md)).

**Оцінка нейтральна до стилю.** Терми ініціативи нічим не відрізняються від решти: це звичайні складові з власними вагами. Те, як профіль стилю перетворюється на ваги, описано в розділі 10 ([ADR 0009](decisions/0009-style-as-data.md)).

## 9. Шар 4 — пошук (beast-search)

Реалізовано як узагальнений алгоритм, якому не відомі ні бітборди, ні конкретна функція оцінки, ні обраний стиль. Він працює з `Position`, трейтом `Evaluator` і трейтом `SearchPolicy`; через останній стиль впливає на рішення про обрізання та скорочення, а також на оцінку нічиєї.

```rust
// beast_search — публічний API
pub struct Searcher<E: Evaluator, P: SearchPolicy> { /* tt, history, killers, eval, policy */ }

impl<E: Evaluator, P: SearchPolicy> Searcher<E, P> {
    pub fn new(eval: E, policy: P, tt_size_mb: usize) -> Self;
    pub fn search(&mut self, pos: &mut Position, limits: &Limits,
                  stop: &AtomicBool, obs: &mut dyn SearchObserver) -> SearchResult;
    pub fn clear(&mut self);                  // ucinewgame
}

pub struct Limits { pub depth: Option<Depth>, pub nodes: Option<u64>,
                    pub move_time: Option<Duration> }

pub struct SearchResult { pub best: Move, pub ponder: Option<Move>,
                          pub score: Score, pub depth: Depth, pub nodes: u64, pub pv: Vec<Move> }

pub trait SearchObserver {                     // UCI друкує info, beast-arena збирає метрики
    fn on_iteration(&mut self, info: &IterationInfo);
}
```

**Будова пошуку**

| Модуль | Що робить |
| --- | --- |
| `driver` | керує ітеративним поглибленням, стежить за лімітами та прапорцем `stop` |
| `pvs` | negamax із PVS, null-move pruning, futility, LMR, а також перевірки повторень і правила 50 ходів |
| `qsearch` | quiescence search: розглядає взяття та виходи з шаху, відсікає ходи за SEE |
| `tt` | транспозиційна таблиця зі стиснутими записами, заміною на користь більшої глибини та корекцією матових оцінок за ply |
| `ordering` | `MovePicker` видає ходи в порядку: хід із TT → вигідні взяття (MVV-LVA, SEE ≥ 0) → killer-ходи → тихі ходи за history → невигідні взяття |
| `tables` | history- та killer-таблиці |

**SearchPolicy: точка розширення для евристик стилю**

У кожному місці, де пошук вирішує, чи обрізати або скоротити гілку, він звертається до політики. Факти про хід пошук обчислює сам і передає їх уже готовими, тож політиці не потрібно самостійно аналізувати позицію.

```rust
pub struct MoveFacts {
    pub is_capture: bool,
    pub gives_check: bool,
    pub see_non_negative: bool,
    pub hits_king_zone: bool,        // хід атакує зону короля суперника
}

pub trait SearchPolicy {
    fn qsearch_see_threshold(&self, f: &MoveFacts) -> i32 { 0 }
    fn allow_futility(&self, f: &MoveFacts, depth: Depth) -> bool { true }
    fn lmr_adjustment(&self, f: &MoveFacts, depth: Depth) -> i32 { 0 }
    fn draw_score(&self, us: Color) -> Score { Score::DRAW }   // contempt
}

pub struct ClassicalPolicy;                    // усі методи за замовчуванням
impl SearchPolicy for ClassicalPolicy {}
```

Реалізації за замовчуванням відповідають класичному рушію, тому `ClassicalPolicy` не містить жодного коду. Обчислення `MoveFacts` майже нічого не коштує: `is_capture`, `gives_check` і SEE пошук і так рахує, а `hits_king_zone` — це перетин атак фігури з поля призначення із зоною ворожого короля, тобто кілька операцій над `SquareSet`.

**Пошук знає лише трейт.** `beast-search` підключає `beast-eval` без feature `classical`, тож бачить лише трейт `Evaluator` ([ADR 0003](decisions/0003-static-dispatch-search-knows-only-traits.md)).

## 10. Шар 5 — стратегія: стиль і агресія (beast-style)

Логіка стилю зосереджена в окремому crate `beast-style`, розташованому над оцінкою та пошуком. Він перетворює профіль на два результати: набір ваг для `ClassicalEval` і реалізацію `SearchPolicy`. Ні оцінка, ні пошук не мають уявлення про те, що таке «агресія».

```rust
// beast_style — публічний API
#[derive(Clone, Serialize, Deserialize)]
pub struct StyleProfile {
    pub initiative_weight: f32,        // множник термів ініціативи, 0.0 = вимкнено
    pub king_attack_scale: f32,        // множник атаки на чужого короля, 1.0 = базовий
    pub sacrifice_see_margin: i32,     // допустимий мінус SEE для ходів у зону короля, сп
    pub king_threat_lmr_relief: i32,   // на скільки менше скорочувати такі ходи
    pub king_threat_no_futility: bool, // не обрізати такі ходи futility
    pub contempt: i32,                 // штраф за нічию, сп
}

impl StyleProfile {
    pub const NEUTRAL: Self;           // ідентичний класичному рушію
    pub const MAX: Self;               // верхня межа агресії
    pub fn at_level(level: f32) -> Self;            // NEUTRAL → MAX: числа лінійно, булеві з рівня 0.5
    pub fn only(component: Component, level: f32) -> Self;  // для абляції
    pub fn eval_params(&self, base: &EvalParams) -> EvalParams;
}

pub struct StylePolicy { profile: StyleProfile }
impl SearchPolicy for StylePolicy { /* читає MoveFacts і профіль */ }
```

**Як кожен параметр впливає на рушій**

| Параметр | Де діє | Як саме |
| --- | --- | --- |
| `initiative_weight` | оцінка | масштабує ваги `InitiativeParams` |
| `king_attack_scale` | оцінка | масштабує ваги атаки в `KingSafetyParams`, не зачіпаючи власного захисту |
| `sacrifice_see_margin` | пошук | для ходів з `hits_king_zone` поріг у `qsearch_see_threshold` і SEE-обрізанні знижується до `-margin` |
| `king_threat_lmr_relief` | пошук | `lmr_adjustment` послаблює скорочення для ходів, що загрожують королю |
| `king_threat_no_futility` | пошук | `allow_futility` повертає `false` для таких ходів |
| `contempt` | пошук | `draw_score` повертає `-contempt` для власної сторони |

**Одна вісь для основних експериментів, окремі параметри для абляції.** Основні матчі проводяться на рівнях агресії `at_level(0.0, 0.25, 0.5, 0.75, 1.0)`. В абляційних матчах компоненти вмикаються по одному через `only(...)`, щоб оцінити внесок кожного з них.

**Головна вимога до реалізації.** `StylePolicy` з профілем `NEUTRAL` має поводитися точно так само, як `ClassicalPolicy`: на наборі позицій із лімітом за вузлами обирати той самий хід, видавати ту саму оцінку й обходити ту саму кількість вузлів. Цей диференційний тест гарантує, що всі відмінності в експериментах спричинені саме профілем.

Конкретні значення `MAX` поки не визначені; їх буде підібрано короткими матчами.

## 11. Шар 6 — рушій і протокол (beast-engine, beast-uci)

`beast-engine` виконує роль кореня композиції: лише тут вирішується, які саме реалізації — `ClassicalEval`, `StylePolicy`, менеджер часу і, якщо її буде реалізовано, дебютна книга — працюватимуть разом. Підтримку UCI забезпечує crate `beast-uci`: його бібліотечна частина містить парсер команд, а бінарна лише перекладає текстові команди у виклики `beast-engine` і більше ні від чого не залежить.

```rust
// beast_engine — публічний API
pub struct Engine { /* position, searcher, book, options, search thread */ }

impl Engine {
    pub fn new(cfg: EngineConfig) -> Self;
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), OptionError>;
    pub fn new_game(&mut self);
    pub fn set_position(&mut self, fen: Option<&str>, moves: &[&str]) -> Result<(), PositionError>;
    pub fn go(&mut self, req: GoRequest, obs: Box<dyn SearchObserver + Send>) -> SearchHandle;
    pub fn stop(&self);
}

pub struct EngineConfig { pub style: StyleProfile, pub book: BookMode,
                          pub time: TimePolicy, pub hash_mb: usize }

pub enum TimePolicy { FixedPerMove(Duration), Nodes(u64), Depth(Depth) }
```

**Модулі**

| Модуль | Призначення |
| --- | --- |
| `beast_engine::time` | перетворює `GoRequest` і `TimePolicy` на `Limits`. Типово на кожен хід виділяється фіксований час (десятки мілісекунд) незалежно від годинника партії; режим `Nodes` призначений для детермінованих тестів |
| `beast_engine::book` | nice to have (розділ 2): вбудована дебютна книга: шотландська або іспанська партія за білих, Найдорф проти 1.e4 і Грюнфельд проти 1.d4 за чорних. Пошук у книзі ведеться за `Position::key()`; вимикається опцією `OwnBook` |
| `beast_engine::options` | UCI-опції `Hash`, `OwnBook`, `Aggression` (рівень від 0 до 100, відповідає коефіцієнту агресії від 0 до 1), `StyleFile` (шлях до профілю в TOML) і `NodesPerMove` |
| `beast_uci::parser` | розбирає рядки протоколу в `Command`; це чиста функція, яка слугує ціллю для fuzzing |
| `beast_uci::session` | читає stdin, викликає методи `Engine`, виводить `info` і `bestmove` |

**Під час експериментів книга не використовується.** Матчі починаються з набору збалансованих позицій (розділ 12; [ADR 0012](decisions/0012-experiment-methodology.md)).

**Пошук запускається в окремому потоці.** Метод `go` стартує пошук у фоновому потоці й повертає `SearchHandle`, а `stop` встановлює `AtomicBool`. Сам пошук при цьому лишається однопотоковим, тож відтворюваність результатів не порушується.

## 12. Експериментальна інфраструктура (beast-arena)

Бінарний crate `beast-arena` перетворює дослідницькі питання на прогони, які можна будь-коли повторити. Він генерує конфігурації, запускає матчі через `fastchess`, обробляє PGN і обчислює Elo та метрики стилю. `beast-arena` залежить від `beast-engine` і публічного API `beast-core`, тому метрики рахуються за тими самими правилами, за якими рушій грає.

**Етапи одного експерименту**

1. `beast-arena plan` зчитує опис експерименту з TOML і формує конфігурації рушіїв: профілі `StyleProfile`, ліміти та seed.
2. `beast-arena run` запускає `fastchess` на наборі збалансованих стартових позицій; кожну позицію рушії грають двічі, помінявшись кольорами.
3. `beast-arena metrics` переграє PGN через `Position`, обчислює метрики стилю й зберігає їх у CSV.
4. `beast-arena stats` рахує Elo з 95% довірчим інтервалом за пентаноміальною моделлю і будує графіки для звіту ([ADR 0012](decisions/0012-experiment-methodology.md)).

**Метрики стилю** (визначені формально, щоб їх можна було перевірити тестами)

| Метрика | Як обчислюється |
| --- | --- |
| Частота жертв | частка ходів рушія, для яких `see_ge(mv, -100) == false`, тобто ходів, що за статичною оцінкою розмінів втрачають більше ніж пішака (наближення: враховується лише розмін на полі призначення) |
| Тиск на короля | середня кількість власних фігур, що атакують зону ворожого короля, після ходу рушія |
| Результативність | частка партій, що завершилися перемогою або поразкою |
| Тривалість партії | середня кількість півходів до завершення партії |

**План експериментів**

| Експеримент | Питання | Конфігурації | Суперник | Партій на конфігурацію |
| --- | --- | --- | --- | --- |
| E1 — шкала агресії | RQ1, RQ2 | рівні 0.25, 0.5, 0.75 та 1.0 | цей самий рушій на рівні 0 | 2000 |
| E2 — абляція | RQ1, RQ2 | кожен із 6 параметрів окремо, рівень 1.0 | цей самий рушій на рівні 0 | 1000 |
| E3 — сила суперника | RQ3 | рівні 0 та 1.0 | Stockfish з `UCI_Elo` на трьох рівнях | 1000 |

Загалом це близько 20 000 партій. Якщо відводити \~50 мс на хід і грати 8 матчів паралельно, на це піде приблизно 3–5 годин машинного часу, тобто один нічний прогін. Рівні `UCI_Elo` для E3 буде обрано після того, як виміряємо силу базового рушія, щоб суперники були близькими до нього за рівнем. Номінальні рівні Stockfish відкалібровано для довшого контролю часу, тому фактичну силу кожного рівня за 50 мс на хід вимірюємо окремими матчами, а не беремо з номіналу.

**Контроль регресій сили.** Кожну зміну пошуку, що впливає на гру, перевіряє SPRT-матч проти попередньої версії з гіпотезами \[0, 5\] Elo, а рефакторинги без функціональних змін — збіг bench-відбитку (розділ 13; [ADR 0012](decisions/0012-experiment-methodology.md)).

## 13. Тестування за шарами

Межі між шарами водночас є природними точками для тестування: усе, що лежить вище межі, перевіряється через публічний API, а для всього, що нижче, існує власний еталон для порівняння. Ціль покриття (від 90%) застосовується до `beast-core`, `beast-eval`, `beast-search` і `beast-style`. Ціль мутаційного тестування (від 85% виявлених мутантів) — до `beast-core` і `beast-eval`. У пошуку й стилі багато еквівалентних мутантів: зміна константи LMR не ламає жодного тесту на коректність. Тому для цих crate частку виявлених мутантів вимірюють і аналізують у звіті без жорсткого порогу.

| Шар | Підхід | Що саме перевіряється |
| --- | --- | --- |
| 0 — типи | юніт-тести, proptest | кодування й декодування `Move` без втрат; алгебраїчні властивості `SquareSet` (асоціативність, закони де Моргана, збіг `len` із кількістю елементів `iter`) |
| 1 — дошка | диференційне тестування | magic-атаки збігаються з еталонним обходом променів на випадкових розстановках (proptest) |
| 2 — Position | perft | кількість вузлів на еталонних позиціях (початкова, Kiwipete, позиції 3–6 з Chess Programming Wiki) до глибини 5 у кожному запуску CI; глибші прогони (глибина 6) виконуються окремою задачею в release-режимі |
| 2 — Position | диференційне тестування | набір легальних ходів збігається з результатом crate `shakmaty` (dev-dependency) на випадкових партіях |
| 2 — Position | proptest | make/unmake повертає позицію до вихідного стану; інкрементальний ключ дорівнює обчисленому з нуля; FEN зберігається при перетворенні туди й назад |
| 2 — Position | fuzzing (`cargo-fuzz`) | `from_fen`, `parse_uci_move` і `parse_san` не панікують на жодних вхідних даних |
| 3 — оцінка | proptest | `evaluate(p) == evaluate(p.mirrored())` (оцінка з погляду сторони, що ходить, не змінюється при дзеркаленні з обміном кольорів), окремо для кожного терму з `EvalTrace` |
| 3 — оцінка | юніт-тести термів | очікувані знаки та співвідношення на вручну підібраних позиціях |
| 4 — пошук | тестові набори позицій | мати в 1–3 ходи та тактичні позиції з відомим найкращим ходом |
| 4 — пошук | тестові реалізації трейтів | `Evaluator`, що враховує лише матеріал; `SearchPolicy`, яка записує виклики, щоб переконатися, що політику опитують у потрібних місцях |
| 4 — пошук | регресійний bench | фіксований набір позицій із лімітом за вузлами; сумарна кількість вузлів слугує «відбитком» версії |
| 5 — стиль | диференційне тестування | `StylePolicy(NEUTRAL)` ≡ `ClassicalPolicy`: однаковий хід, оцінка й кількість вузлів |
| 6 — UCI | fuzzing і сценарні тести | парсер команд не панікує; записані сесії в режимі за вузлами дають очікуваний вивід (поля часу й швидкості не порівнюються) |
| усі | архітектурний тест | фактичний граф залежностей між crate відповідає дозволеному (розділ 3) |

**Bug-lab.** У каталозі `buglab/` зібрано щонайменше 25 патчів, кожен із яких вносить одну логічну помилку: неправильне взяття на проході, права рокіровки, що не знімаються після взяття тури, хибну pin-маску, пропущене оновлення Zobrist тощо. Скрипт по черзі застосовує патчі до чистої копії коду й запускає тести; кожен патч має призвести до падіння принаймні одного тесту. Таблиця відповідності «дефект → тест, що його виявив» увійде до звіту. Патчі прив'язані до конкретного коміту; якщо після змін у коді патч перестає накладатися, його оновлюють разом із цими змінами.

**Чим bug-lab відрізняється від cargo-mutants.** Мутаційне тестування показує, чи реагують тести на механічні зміни в коді. Bug-lab перевіряє, чи ловлять тести саме ті помилки, які зазвичай трапляються під час розробки шахових рушіїв. Разом ці дві метрики дають повнішу картину якості тестів.

## 14. Зміни після схвалення

- `Ply` обмежено значеннями `0..=255`, тож будь-який `Score` уміщується в `i16` ([ADR 0013](decisions/0013-ply-bound-and-score-representation.md)).
- Позиція допустима, якщо виконує правила [ADR 0018](decisions/0018-valid-position-rules.md): по одному королю в кожної сторони, жодного пішака на першій чи восьмій горизонталі, не більше восьми пішаків і зайвих фігур у кожної сторони, сторона, що не ходить, не під шахом, права на рокіровку й поле взяття на проході узгоджені з дошкою. `from_fen` і перевірка інваріантів застосовують ті самі правила.
- `from_fen` приймає рівно той FEN, який друкує `to_fen`, а обидва лічильники ходів насичуються на 65535, тож `from_fen(to_fen(p)) == p` виконується для кожної позиції; UCI-шар виправляє нестандартні FEN від GUI до виклику `from_fen` ([ADR 0019](decisions/0019-canonical-fen-and-saturating-counters.md)).
- Неправильна пара ходу й скасування, хід, що не починається з фігури сторони, яка ходить, і нульовий хід під шахом панікують у кожній збірці, а не лише через `debug_assert!`; нульовий хід не змінює жодного лічильника ходів ([ADR 0021](decisions/0021-undo-record-and-misuse-checks.md)).
- Position API отримує `is_capture_stage(&self, mv: Move) -> bool`, що істинне рівно для ходів `generate::<Captures>` ([ADR 0023](decisions/0023-captures-category-and-capture-stage.md)).
- `key()` повертає newtype `Key` замість `u64` ([ADR 0024](decisions/0024-zobrist-key-newtype.md)).
- Рушій дотримується Правил шахів FIDE, чинних з 1 січня 2023 року, стандарту PGN від 12 березня 1994 року й опису UCI від квітня 2006 року ([ADR 0027](decisions/0027-reference-standards.md)).
- Цілі fuzz у `fuzz/` збираються nightly-компілятором фіксованої дати, а робочий простір лишається на stable; короткий прогін у CI використовує фіксований seed і фіксовану кількість запусків ([ADR 0028](decisions/0028-fuzzing-toolchain-and-short-run.md)).
- Покриття вимірюється через `cargo-llvm-cov` на stable-компіляторі ([ADR 0029](decisions/0029-coverage-with-cargo-llvm-cov.md)).
- Position API отримує `king_zone(&self, c: Color) -> SquareSet`: поле короля й усі поля, які король атакує, — єдину зону, яку використовують оцінка, пошук і арена ([ADR 0030](decisions/0030-king-zone-in-the-position-api.md)).
- `EvalParams` читається й записується через `serde` і `toml` лише в `beast-eval`; `TaperedScore` записується як `[mg, eg]`, невідомі й відсутні ключі — помилки, а типові ваги лежать у `crates/beast-eval/params/default.toml` ([ADR 0031](decisions/0031-toml-form-of-eval-params.md)).
- Початкові вартості фігур і таблиці «фігура—поле» взято з PeSTO; ваги інших термів починаються з невеликих значень, підібраних вручну ([ADR 0032](decisions/0032-source-of-the-initial-weights.md)).
- Кожен терм оцінки з розділу 8 має точне визначення через Position API ([ADR 0033](decisions/0033-definitions-of-the-evaluation-terms.md)).
- Конфігурацію proptest і генератор випадкових позицій спільно використовують усі крейти через фічу `test-support` у `beast-core` ([ADR 0034](decisions/0034-property-test-support-for-every-crate.md)).
- `SearchResult::best` має тип `Option<Move>`, `None` у корені без легальних ходів; вузол — кожна позиція, до якої доходить пошук, ліміт вузлів точний, а результат — результат останньої завершеної ітерації, причому глибина 1 завершується завжди ([ADR 0035](decisions/0035-search-limits-nodes-and-result.md)).
- Таблиця транспозицій має один запис на 12 байт на слот із 32-бітовою перевіркою ключа й поколінням, а її ходи перед використанням перевіряються через `is_legal` ([ADR 0036](decisions/0036-transposition-table-entries-and-replacement.md)).
- Етапи `MovePicker`, killer-ходи й оновлення history мають точні правила ([ADR 0037](decisions/0037-move-ordering-killers-and-history.md)).
- Нічиї виявляються в кожному вузлі основного пошуку, крім кореня; `draw_score(us)` отримує сторону, що ходить у корені, і береться з протилежним знаком для іншої сторони; quiescence не використовує ні таблиці транспозицій, ні виявлення нічиїх ([ADR 0038](decisions/0038-draws-draw-score-and-quiescence.md)).
- Position API отримує `attacks_after(&self, mv: Move) -> SquareSet` — атаки фігури, що походила, після ходу — для `MoveFacts::hits_king_zone` ([ADR 0039](decisions/0039-attacks-after-a-move-in-the-position-api.md)).
- Регресійний бенч — приклад `beast-search` з `beast-eval` у dev-залежностях, який запускає `cargo xtask bench` ([ADR 0040](decisions/0040-regression-bench-as-an-example.md)).
- `Score` отримує `get(self) -> i32` і `from_raw(value: i32) -> Option<Score>` для значень у межах ±32 000, якими пошук користується для нульових вікон і таблиці транспозицій ([ADR 0041](decisions/0041-raw-value-of-a-score.md)).
- Регресійний бенч шукає кожну позицію до фіксованої глибини 6 замість 50 000 вузлів, бо за точного ліміту вузлів сума однакова для кожної версії ([ADR 0042](decisions/0042-bench-at-a-fixed-depth.md)).
- `EngineConfig` має лише `time` і `hash_mb`, доки `beast-style` і книга не додадуть `style` і `book`; після невдалої `position` у рушія немає позиції, і `go` відповідає `bestmove 0000` ([ADR 0043](decisions/0043-engine-of-the-mvp.md)).
- `TimePolicy` за замовчуванням — `FixedPerMove(50 мс)`, обмежена двадцятою частиною власного годинника; ліміти, які називає `go`, мають перевагу над політикою, `Ponder` не пропонується, а `searchmoves` ігнорується ([ADR 0044](decisions/0044-time-policy-and-go-limits.md)).
- Парсер UCI пропускає невідомі слова, шар UCI виправляє лише FEN без лічильників чи з номером ходу 0, `0000` у `position` — помилка, а сесія відповідає на `isready` під час пошуку ([ADR 0045](decisions/0045-uci-parser-and-session.md)).
- Записані сесії — текстові файли з рядків `>` і `<`, які запускаються в процесі, чекають `bestmove` після кожного `go` і порівнюються без `time` і `nps` ([ADR 0046](decisions/0046-recorded-session-tests.md)).
- `cargo xtask match` грає 20 партій рушія із собою через fastchess v1.8.3-alpha з `FASTCHESS` і оцінює їх, відтворюючи PGN через `shakmaty` ([ADR 0047](decisions/0047-self-play-match-with-fastchess.md)).
- `cargo xtask sprt <base-ref>` перевіряє робочу копію проти `<base-ref>` через fastchess з `tc=8+0.08`, `-sprt elo0=0 elo1=5 alpha=0.05 beta=0.05 model=logistic`, щонайбільше 20 000 партій, оцінюючи кожну партію відтворенням ADR 0047; евристику, тест якої прийняв H0, не комітять ([ADR 0048](decisions/0048-sprt-against-the-previous-version.md)).
- SPRT починається з 1000 позицій `xtask/data/sprt.epd`, які один раз генерує `cargo xtask openings` з 8 випадкових півходів із фіксованим seed і зберігає, коли рушій на глибині 8 оцінює їх у межах ±50 сантипішаків ([ADR 0049](decisions/0049-balanced-positions-for-sprt.md)).
- Очікуваний bench-відбиток зберігається в `crates/beast-search/bench.txt`, з яким порівнює `cargo xtask bench`, а коміт, що змінює гру, називає нову суму як `Bench: <total>` ([ADR 0050](decisions/0050-bench-fingerprint-in-a-file.md)).
- `SearchPolicy` отримує `allow_null_move`, `allow_futility` і `lmr_adjustment` (додається до скорочення), кожен разом зі своєю евристикою; SEE-відсікання в quiescence search, наявне з ADR 0038, власного SPRT не отримує ([ADR 0051](decisions/0051-policy-hooks-for-pruning.md)).
- Null-move діє у вузлах поза головним варіантом без шаху, не після нульового ходу, з фігурою, крім пішаків, на глибині від 3, з beta, що не є матовою оцінкою, і зі статичною оцінкою не меншою за beta, з R = 3 + depth / 4 і без перевірного пошуку ([ADR 0052](decisions/0052-null-move-pruning.md)).
- Futility pruning пропускає тихі ходи без шаху, крім першого, у вузлах поза головним варіантом на глибині 1–3 без шаху, коли статична оцінка плюс 150, 300 або 450 сантипішаків не більша за alpha ([ADR 0053](decisions/0053-futility-pruning.md)).
- Late move reductions скорочують тихі ходи без шаху зі стадії тихих ходів на глибині від 3 на ⌊0.75 + ln d · ln i / 2.25⌋, на одиницю менше в PV-вузлах, плюс поправка політики, в межах [0, d − 2], з повторним пошуком на повну глибину вище alpha ([ADR 0054](decisions/0054-late-move-reductions.md)).
- Терми ініціативи рахують для кожної сторони її коней і слонів не на початкових полях, вертикалі короля суперника й поруч з нею без власного пішака, її пішаків на цих вертикалях на 4–6-й горизонталях і її фігури, що атакують зону короля суперника, за кількістю; кожна вага за замовчуванням дорівнює 0 ([ADR 0055](decisions/0055-initiative-terms.md)).
- `initiative_weight` масштабує еталонні ваги ініціативи з `crates/beast-style/params/initiative.toml`, які `eval_params` записує у ваги, тож стандартні ваги лишаються вагами класичного рушія ([ADR 0056](decisions/0056-reference-initiative-weights.md)).
- `king_attack_scale` масштабує `KingSafetyParams::own_attack`, ваги атаки сторони, яку називає `ClassicalEval::set_own_side`, а рушій ставить її стороною кореня через `Searcher::eval_mut`; атака на власного короля і пішаковий щит зберігають свої ваги ([ADR 0057](decisions/0057-own-king-attack-weights.md)).
- Профіль стилю — таблиця TOML із шести параметрів, що перевіряється як ваги; `MAX` до калібрування — 1.0, 2.0, 200, 2, true і 50, `at_level` обмежує рівень до [0, 1] і округлює цілі до найближчого, а `only` лишає `NEUTRAL` для решти параметрів ([ADR 0058](decisions/0058-style-profile-format-and-levels.md)).
- Опції рушія `Aggression` (від 0 до 100, `at_level(value / 100)`) і `StyleFile` (файл профілю) задають стиль, і вирішує задана останньою; новий профіль очищує таблиці ([ADR 0059](decisions/0059-style-options-of-the-engine.md)).
- `beast-arena` залежить від `beast-core` і `beast-engine`, який реекспортує `StyleProfile` і `Component`; її етапи `plan`, `run`, `metrics` і `stats` передають один одному файли в `target/arena/<name>/`, `run` бере fastchess з `FASTCHESS`, а `cargo xtask experiment <file>` збирає рушій і запускає чотири етапи ([ADR 0060](decisions/0060-arena-crate-and-one-command.md)).
- Експеримент — файл TOML у `crates/beast-arena/experiments/`; кожна конфігурація грає з кожним суперником з перших `games / 2` позицій `xtask/data/sprt.epd`, кожну двічі зі зміною кольорів, при `st=0.05` із запасом 100 мс, профілі передаються як `StyleFile`, а Stockfish грає з `UCI_LimitStrength=true` на тимчасових рівнях `UCI_Elo` 1320, 1600 і 2000, доки їх не виміряють ([ADR 0061](decisions/0061-experiment-format-and-plan.md)).
- Метрики рахують ходи конфігурації від FEN партії, відтвореної через `Position::parse_san`; тиск на короля рахує її коней, слонів, тури й ферзів, що атакують зону ворожого короля, а `metrics` пише `games.csv` на партію і `metrics.csv` на матч ([ADR 0062](decisions/0062-style-metrics-and-csv.md)).
- `stats` складає пари партій за тегом `Round` і пропускає неповні пари, обчислює інтервал рахунку `μ ± 1.96 · σ / √N` пентаноміальної моделі і його логістичне Elo, дає метрикам інтервали за партіями і малює графіки власним SVG ([ADR 0063](decisions/0063-pentanomial-statistics-and-charts.md)).
- `stats` малює кожен графік із заголовком і підзаголовком, рядками, згрупованими за суперником і підписаними конфігурацією, стовпчиками Elo, забарвленими за знаком, і колонкою значень, у світлій і темній темі, і пише `report.html` — самодостатню сторінку з планом, графіками й таблицею та перемикачем Auto, Light і Dark ([ADR 0064](decisions/0064-styled-charts-and-html-report.md)).
- Конфігурація експерименту може дати свій профіль таблицею з шести ключів замість рівня, яку читають так само суворо, як `StyleFile`, для калібрування `MAX` за межами тимчасового ([ADR 0065](decisions/0065-explicit-profiles-in-experiments.md)).
- `MAX` — тимчасовий профіль ADR 0058, 1.0, 2.0, 200, 2, true і 50, який короткі матчі його кратних 0.5, 1, 1.5 і 2 проти рівня 0 залишили як найбільше кратне з Elo не нижче −100, −80.4 ([ADR 0066](decisions/0066-calibration-of-the-max-profile.md)).
- E3 грає проти Stockfish на `UCI_Elo` 2100, 2500 і 2650 замість тимчасових рівнів — виміряних на 50 мс на хід і найближчих до +200, 0 і −200 Elo від рівня 0 ([ADR 0067](decisions/0067-stockfish-levels-of-e3.md)).
- Результати отримано з E1–E3 у чверть їхніх партій, 500, 250 і 250 на матч, у `e1-quick.toml`, `e2-quick.toml` і `e3-quick.toml`, а повні файли зберігають партії розділу 12; відповіді — у [results.md](results.md) ([ADR 0068](decisions/0068-quarter-scale-runs-of-e1-to-e3.md)).
- `cargo xtask coverage` вимагає 90% рядків кожного з `beast-core`, `beast-eval`, `beast-search` і `beast-style`, без `build.rs` і згенерованого ним коду, у CI; `cargo xtask buglab` накладає кожен патч `buglab/` на чистий worktree і вимагає теста крейту, який він змінює, що падає ([ADR 0069](decisions/0069-coverage-threshold-and-bug-lab.md)).
- `cargo xtask mutants` запускає `cargo-mutants` на чотирьох крейтах, вимагає 85% убитих — упійманих чи з таймаутом — серед життєздатних мутантів `beast-core` і `beast-eval`, звітує про `beast-search` і `beast-style`, а кожен мутант, що вижив, класифіковано в результатах ([ADR 0070](decisions/0070-mutation-testing.md)).
