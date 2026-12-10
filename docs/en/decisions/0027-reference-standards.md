---
status: accepted
date: 2026-12-10
---

# Editions of the chess rules, PGN and UCI

## Context and Problem Statement

The rules of `Position`, the formats read by `from_fen` and `parse_san`, and the protocol of
`beast-uci` follow documents that have more than one edition: the FIDE Laws of Chess change every
few years, and the PGN and UCI descriptions exist in several versions. The design doc and the ADRs
refer to them without naming an edition, so a test cannot say which text it checks against. Which
edition of each document does the engine follow?

No other options were considered: each document below is the current edition of its text, and the
engine has to follow the rules and formats that GUIs, `fastchess` and other tools use today.

## Decision Drivers

* Every rule a test checks can be traced to one text.
* The engine plays and reads what current tools write.

## Considered Options

* The current edition of each document

## Decision Outcome

Chosen option: "The current edition of each document", because the engine has to agree with the
GUIs and tools it works with:

* **FIDE Laws of Chess**, the edition approved by the FIDE General Assembly on 7 August 2022 and in
  force from 1 January 2023 (FIDE Handbook, section E.01). It defines the moves, castling, en
  passant, promotion, check, a legal position, and the draws by repetition, by the fifty-move and
  seventy-five-move rules, and by a dead position.
* **Standard: Portable Game Notation Specification and Implementation Guide**, revision of
  12 March 1994, coordinated by Steven J. Edwards. It defines SAN, which `parse_san` reads, and FEN,
  which `from_fen` and `to_fen` read and write.
* **Description of the universal chess interface (UCI)**, the version of April 2006 by Stefan
  Meyer-Kahlen. It defines the commands of `beast-uci` and the long algebraic notation that
  `parse_uci_move` reads.

### Consequences

* Good, because a test, a doc comment or an ADR can name the text a rule comes from.
* Neutral, because a new edition of any of these documents is adopted only through a new ADR.

### Confirmation

The changes section of the design doc lists these editions, and the doc comments of `from_fen`,
`to_fen`, `parse_san` and `parse_uci_move` name the document they follow. A review checks that new
rules and formats cite one of them.
