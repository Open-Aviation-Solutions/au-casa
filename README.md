# au-casa

A Rust library of the rules of Australia's Civil Aviation Safety Authority
(CASA) that a pilot's records need, from Part 61 of the Civil Aviation Safety
Regulations 1998 (CASR): the category, class and design features of an
aircraft type, whether a flight simulation training device is recognised, and
the Part 61 licence and category rating for each title of licence that ICAO's
Annex 1 defines, and CASA's rules for a pilot's logbook (its currency checks,
totals and questions).

It is for developers of aviation software, such as logbooks and training
records, who need Part 61's terms and classifications in one place, with the
regulation each one comes from. It builds on
[icao-shared-kernel](https://github.com/Open-Aviation-Solutions/icao-shared-kernel),
which holds the concepts ICAO defines the same way for every State; the rules
that are Australia's alone are kept here.

## Status

Early: a `0.x` release. Take it by a caret range on its minor version (such as `"0.28"`): until `1.0`
a breaking release is a minor version (0.2 stopped re-exporting the aircraft
description types; 0.3 moved to `icao-shared-kernel` 0.5; 0.4 counts every category in reg
61.870's checks and adds reg 61.870(3) for each category; 0.5 moves to logbook-shared-kernel
0.5, counts take-offs and landings separately, and changes CASA's information on an
assessment to its format version 2; 0.6 moves to logbook-shared-kernel 0.6 and words the
flight test's question in Part 61's words, marking a failed outcome as adverse; 0.7 makes CASA's information on an entry and on an assessment crate-private, so a host reads it only through `LicensingAuthority`, and drops the assessment migration with it; 0.8 moves to logbook-shared-kernel 0.8, classifies an aircraft from its recorded characteristics as well as its type's description, giving the design features it requires and an id for each term and total, puts a multi-engine centre-line thrust aeroplane in the single-engine class, and drops the classification override and the public design features, and lists the titles of licence CASA issues, with an id for each, and its minimum ages, through `LicensingAuthority`; 0.9 moves to logbook-shared-kernel 0.9 and icao-shared-kernel 0.6, and classifies a session's type with the characteristics of the configuration its device represented, so a centre-line thrust twin counts as single-engine whether flown or simulated; 0.10 asks whether a flight was a cross-country flight, totals cross-country flight time, and changes CASA's information on an entry to its format version 2, with a migration from version 1; 0.11 counts reg 61.965's 6 months as calendar months and counts only flights, and no simulator session, towards that night VFR recent experience; has a flight review valid to the end of the 24th month after the month it was completed in (reg 61.745(1A)(a)), and one completed within 3 months before the currently valid review expires valid to the end of the 24th month after that expiry (reg 61.745(1A)(b)), where each was counted in days; renews an instrument proficiency check early (reg 61.880(3)(f)) only by an instrument proficiency check, not an operator proficiency check or a flight test; replaces the single instrument proficiency check of reg 61.880 with one for each category and one each for multi-engine aeroplanes and helicopters, each counting the checks in its relevant aircraft; and asks only for the DME or GNSS arrivals not also recorded in the entry's approaches; 0.12 moves to logbook-shared-kernel 0.10, words each requirement and gives its kind, refuses an assessment whose entry's aircraft can't be classified, lists CASA's ratings and endorsements and requires each aircraft's class rating, and makes the superseded entry migration (`logbook::migrate_entry_information_from_version_1`) crate-private; 0.13 moves to logbook-shared-kernel 0.11, answers which requirements apply to the titles, ratings and endorsements a pilot holds (`requirements_for`), and lists table 61.890's instrument endorsements, each with a new id, after the instrument rating in `ratings_and_endorsements`, which moves the private instrument and night VFR ratings after them; 0.14 moves to logbook-shared-kernel 0.12 and gives the take-off and landing requirements of regs 61.395(1) and (2) and 61.965(a) each a set with a name and description, so a host shows one check for each; 0.15 moves to logbook-shared-kernel 0.13 and icao-shared-kernel 0.7, refuses an instrument rating without a Part 1 and Part 2 instrument endorsement (reg 61.885(1)(b)) through `licence_problems`, warns of a licence title in a category with class ratings but no class rating (reg 61.375(3); the multi-crew pilot licence is left out), and adds the requirements of regs 61.860(2), 61.860(3) and 61.900(2); 0.16 moves to logbook-shared-kernel 0.14, lists the flight instructor, simulator instructor and flight examiner ratings, and asks for instructor and examiner time only of their holders (reg 61.345(3)(g), (h), (4)(d)) through `entry_fields`; 0.17 moves to logbook-shared-kernel 0.15 and changes CASA's information on an assessment to its format version 4, with migrations from versions 2 and 3: a flight review records the class ratings it was for, and the night VFR rating's flight review is checked (reg 61.970), and a flight test records a purpose for each instrument endorsement of table 61.890 it was for and, for an aircraft category rating, the level of the licence it was for (reg 61.730(3)); it counts a multi-engine aeroplane class rating's flight review for single-engine aeroplanes (reg 61.375(4)), applies the instrument rating's requirements only with a Part 1 instrument endorsement, lists the privileges of what a pilot holds (`privileges_for`), and says what a passed flight test granted (`grants_from`); 0.23 records a dual flight check (reg 61.010) and an operator's assessment of a student pilot as competent to conduct a solo flight (reg 61.1225(4)(b)(ii)), neither of which counts as a flight review, and changes CASA's information on an assessment to its format version 5, with a migration from version 4 that keeps every answer; 0.24 moves to training-shared-kernel 0.2 and answers on which separate flights each criterion's final standard was met (AC 61-09 2.3.4) through `TrainingAuthority`; 0.25 moves to logbook-shared-kernel 0.21 and answers solo flight as a student pilot, with where the pilot stands against each requirement of regs 61.113 to 61.115 and 61.1225(4) (`student_pilot_privileges`); 0.26 moves to logbook-shared-kernel 0.22 and answers the requirements for grant of a recreational pilot licence (aeroplane), with how far the pilot has got against each (regs 61.475 and 61.160(b)(iii), `requirements_for_grant`; a licence from another authority isn't seen, so a host checks for one, and the flight test's `answers` find a flight test for any licence or rating), and lists the two that the pilot records as met, with a date (`recordable_requirements`); 0.27 moves to logbook-shared-kernel 0.23, lists CASA's class 5 medical self-declaration, which counts for a student pilot's solo flight and for flight by day under the VFR on a private or recreational pilot licence (aeroplane), and answers the last day a medical is in force (`medical_last_day_in_force`); 0.28 moves to training-shared-kernel 0.3, in which a grade of a criterion the lesson plans a standard for still holds that standard, and is refused without it (the new `RecordError::MissingRequired`), while a criterion an instructor added holds none, though an older record's may still hold a level, so `Grade::required` is now an `Option` and an exhaustive match on `RecordError` needs the new variant; 0.28.1 moves to logbook-shared-kernel 0.23.1, lists the titles of licence by category and then by licence, and answers the class ratings that go with a title (`class_ratings_for`); 0.28.2 gives a class 5's limits as a reference to CASA EX01/24), as
[`INSTRUCTIONS.md`, "Releasing"](INSTRUCTIONS.md#releasing) sets out. It takes `icao-shared-kernel` and
[aircraft-type-descriptions](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions)
by caret range; `0.1.0` pinned them exactly (`=0.1.3` and `=0.1.0`), `0.1.1`
takes `^0.1.3` and `^0.1.0`, `0.2.0` takes `^0.2.0` and `^0.1.0`, and `0.3.0`
and `0.4.0` take `^0.5` and `^0.1.0`, with
[logbook-shared-kernel](https://github.com/Open-Aviation-Solutions/logbook-shared-kernel)
at `^0.2`, `0.5.0` takes it at `^0.5`, `0.6.0` and `0.7.0` at `^0.6`, and
`0.8.0` at `^0.8`, `0.9.0` at `^0.9` and `0.10.0` and `0.11.0` at `^0.9.1`, and `0.11.1` at `^0.9.2`, and `0.12.0` at `^0.10.0`, and `0.13.0` at `^0.11.0`, and `0.14.0` at `^0.12.0`, and `0.15.0` at `^0.13.0`, and `0.15.1` at `^0.13.1`, and `0.16.0` at `^0.14.0`, and `0.17.0` at `^0.15.0`, and `0.17.1` at `^0.15.1`, and `0.18.0` at `^0.16.0`, and `0.19.0` at `^0.18.0`, and `0.21.0` to `0.24.0` at `^0.20.0`, and `0.25.0` at `^0.21.0`, and `0.26.0` at `^0.22.0`, and `0.27.0` and `0.28.0` at `^0.23.0`, and `0.28.1` and `0.28.2` at `^0.23.1`; `0.9.0` to `0.14.0` take icao-shared-kernel at `^0.6`, and `0.15.0` to `0.18.0` at `^0.7`, `0.19.0` at `^0.8`, and `0.21.0` to `0.28.2` at `^0.9`.

What is covered:

- **Aircraft classification** (`classify`, and `Casa`'s): an aircraft's
  Part 61 category (reg 61.015, or reg 61.007(2) for a registered
  sailplane), class (reg 61.020) and the design features that require an
  endorsement (reg 61.755), from the description of its type and the
  characteristics recorded for its airframe (logbook-shared-kernel's
  `AircraftCharacteristic`), which vary between airframes of one type.
  Only `Casa::classify` gives the design features, each with a stable id.
  The table of designators is small and grows
  as types are needed; it is kept in
  [aircraft-type-descriptions](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions),
  which this crate depends on, and each row cites its sources. A row checked
  against its type certificate data sheet is `Confidence::Confirmed`; the rest
  are `Confidence::Provisional`.
- **Flight simulation training devices** (`FstdRecognition`,
  `counts_for_part61`): the five kinds of device in reg 61.010's definition of
  a flight simulation training device, including those qualified by a
  recognised foreign State, and whether time on one counts for Part 61.
- **Titles of licence** (`part61_term`): for each of the kernel's Annex 1
  titles of licence, the flight crew licence and aircraft category rating
  CASA issues for it, with the regulations that say so, or that CASA does not
  issue it.
- **National titles** (`NationalTitle`, `IssuedNationalTitle`): the licence and
  category rating pairs Part 61 grants and Annex 1 has no title for, the
  recreational pilot licence and the gyroplane category rating, with what is
  cited for each and the licence's minimum age.
- **A pilot's logbook** (`Casa`): logbook-shared-kernel's `LicensingAuthority`
  for CASA. It says which entries count (a session only in an approved flight
  simulation training device, reg 61.010), what a type counts as, the
  recency and currency requirements of regs 61.395, 61.745, 61.860, 61.870,
  61.875, 61.880, 61.900, 61.965 and 61.970, which of them apply to the titles, ratings and
  endorsements a pilot holds, the privileges those carry, the requirements
  each rests on and the medicals it needs, and the pilot's currency against them,
  what a person with no pilot licence needs for solo flight as a student pilot
  (regs 61.112 to 61.115 and 61.1225(4)), the requirements for grant of a
  recreational pilot licence (aeroplane) and how far such a person has got
  (regs 61.475 and 61.160(b)(iii); a host checks for another authority's licence itself), CASA's own totals, the titles of licence it issues, each with an id, its ratings
  and endorsements (the class ratings, the design feature endorsements, the
  instrument rating and its instrument endorsements, the private instrument
  rating and the night VFR rating), the class ratings that go with each title (reg 61.750), its minimum ages, and the medicals it
  lists (the class 1 and class 2 medical certificates, and the class 5 medical
  self-declaration with where its limits are, until its exemption, CASA EX01/24, ends on 8
  February 2027) with when one is in force and through which day,
  the approach type it declares beyond ICAO's (the DME or GNSS arrival procedure, which
  reg 61.870's checks count as an instrument approach operation),
  and the questions CASA asks about an entry and an assessment, with the
  problems with their answers (such as reg 61.095(3)(b)'s "not receiving
  flight training"). CASA's answers are kept as its information on an entry
  and on an assessment, which a host reads through `LicensingAuthority`, not
  directly.

What is not:

- Storage: no repositories or databases, and no file formats beyond CASA's
  information on an entry and on an assessment (below). Those belong to the
  application using the crate.
- Bindings for other languages, or a WebAssembly interface.

Known not to work:

- A type that
  [aircraft-type-descriptions](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions)
  does not yet describe cannot be classified from its designator alone: the
  host describes it. That table grows in batches; a type is added there, not
  here.
- An aeroplane with two or more engines is put in the multi-engine class
  unless centre-line thrust is recorded for it, though reg 61.020(2)(b) puts
  any prescribed under reg 61.050 in the single-engine class too.

The types serialise with serde, but that JSON is not a stored format that is
promised: it may change between versions, as the API may. CASA's information
on an entry and on an assessment is the exception. From 0.3.0 each is a stored
format: a JSON object whose every key and spelling is mapped by hand, with the
version of its format under `_version` (each has its own). They are read inside
the crate only, through `LicensingAuthority` (0.7). A change to
either is a breaking release, and a consumer that stores them migrates its
stored information with it, through the function au-casa ships for it
(`LicensingAuthority::migrate_information` on `Casa`, from 0.11.1, which also refuses by kind; `logbook::migrate_entry_information_from_version_1`, from 0.10, was superseded by it and is no longer public from 0.12.0). The open
[issues](https://github.com/Open-Aviation-Solutions/au-casa/issues) are the
work still to do.

## What it is not

It is not the regulations. It follows CASR Part 61's terms and cites the
regulation behind each rule, in order to classify and name a pilot's records;
it does not reproduce, replace or interpret the regulations with any
authority. A classification it gives is only as good as the facts about the
type and the characteristics recorded for the aircraft, and a `Provisional` row has
not been checked against its type certificate data sheet. Nothing in it
changes a pilot's own responsibility under the regulations for what they log
and what they fly.

## Usage

Add it from crates.io, with the kernel at a version it accepts. au-casa takes
the kernel at a matching `0.x` minor (au-casa `0.1.x` with kernel `0.1.x`,
`0.2.x` with `0.2.x`, `0.3.x` to `0.8.x` with `0.5.x`, `0.9.x` to `0.14.x` with `0.6.x`, `0.15.x` to `0.17.x` with `0.7.x`, `0.19.x` and `0.20.x` with `0.8.x`, `0.21.x` to `0.28.x` with `0.9.x`); mixing them builds two copies of `LicenceTitle`. From `0.3`, `Casa`
implements logbook-shared-kernel's `LicensingAuthority`, so a consumer takes
that crate at the minor au-casa takes too (`0.2` for au-casa `0.3` and `0.4`, `0.5` for
au-casa `0.5`, `0.6` for `0.6` and `0.7`, `0.8` for `0.8`, `0.9` for `0.9`, and `0.9.1` for `0.10` and `0.11.0`, and `0.9.2` for `0.11.1`, and `0.10` for `0.12`, and `0.11` for `0.13`, and `0.12` for `0.14`, and `0.13` for `0.15.0`, and `0.13.1` for `0.15.1`, and `0.14` for `0.16`, and `0.15` for `0.17`, and `0.21` for `0.25`, and `0.22` for `0.26`, and `0.23` for `0.27` and `0.28.0`, and `0.23.1` for `0.28.1` and `0.28.2`): with another,
`Casa` implements a different trait from the one the consumer names. The
published set is:

```toml
[dependencies]
au-casa = "0.28"
aircraft-type-descriptions = "0.1.2"
icao-shared-kernel = "0.9"
logbook-shared-kernel = "0.23"
```

The `logbook` feature, on by default, builds `Casa` and `classify`, which
name logbook-shared-kernel's types, and so the dependency on that kernel. An
app that keeps no logbook can turn it off, keeping the aircraft categories and
class ratings, the simulator recognition and the titles of licence, and build
no logbook kernel:

```toml
[dependencies]
au-casa = { version = "0.28.0", default-features = false }
```

The `training` feature, off by default, builds `training::Casa`, CASA's rules
for competency-based training through
[training-shared-kernel](https://github.com/Open-Aviation-Solutions/training-shared-kernel)'s
`TrainingAuthority`, over the units of competency and sample syllabuses of
[au-casa-competency-standards](https://github.com/Open-Aviation-Solutions/au-casa-competency-standards).
A consumer takes training-shared-kernel at the minor au-casa takes (`0.1` for
au-casa `0.22` and `0.23`, `0.2` for `0.24` to `0.27`, `0.3` for `0.28`). A training app that keeps no logbook takes it without the logbook's kernel:

```toml
[dependencies]
au-casa = { version = "0.28.0", default-features = false, features = ["training"] }
training-shared-kernel = "0.3"
```

The aircraft description types (`AircraftDescription`, `AirframeKind`,
`EngineType`, `Confidence`) are aircraft-type-descriptions' own, and
au-casa does not re-export them: name them from that crate, taken by a caret
range compatible with au-casa's own dependency on it (the same 0.x minor; see
`Cargo.toml`), so that Cargo builds one copy.

```rust
use std::collections::BTreeSet;

use au_casa::{part61_term, Casa};
use aircraft_type_descriptions::DesignatorTable;
use icao_shared_kernel::{LicenceTitle, PrivateOrCommercialCategory};
use logbook_shared_kernel::{AircraftCharacteristic, LicensingAuthority, Term};

fn main() {
    let c172 = DesignatorTable::packaged()
        .lookup("C172")
        .expect("the table describes the C172")
        .description;
    // This one has a tailwheel, as recorded for the aircraft.
    let recorded = BTreeSet::from([AircraftCharacteristic::TailwheelUndercarriage]);
    let classification = Casa::new()
        .classify(&c172, &recorded)
        .expect("CASA classifies every description");
    let ids = |terms: &[Term]| terms.iter().map(|t| t.id.as_str().to_owned()).collect::<Vec<_>>();
    assert_eq!(
        ids(&classification.counts_as),
        ["aeroplane", "single-engine-aeroplane"]
    );
    // Each requirement is met by holding any one of its terms: either
    // aeroplane class rating meets the single-engine class's (reg 61.375(4)).
    let requires: Vec<_> = classification.requires.iter().map(|r| ids(&r.any_of)).collect();
    assert_eq!(
        requires,
        [
            vec!["single-engine-aeroplane-class-rating", "multi-engine-aeroplane-class-rating"],
            vec!["tailwheel-undercarriage"],
        ]
    );

    let title = LicenceTitle::Private(PrivateOrCommercialCategory::Aeroplane);
    let term = part61_term(title).expect("CASA issues this title");
    assert_eq!(
        term.to_string(),
        "private pilot licence, aeroplane category rating"
    );
}
```

Each rule's rustdoc names the regulation it comes from, and each rule has a
test under `tests/`.

## Other repositories

- **[icao-shared-kernel](https://github.com/Open-Aviation-Solutions/icao-shared-kernel)**
  holds the ICAO concepts this crate builds on: aircraft, licences, flights
  and flight simulation training devices.
- **[aircraft-type-descriptions](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions)**
  holds the table of aircraft types by designator, with each row's sources.
  This crate reads those facts under Part 61.
- A pilot's logbook, not yet public, builds on this crate.

## Reporting a problem, and contributing

Report a problem, or propose a change, in this repository's
[issues](https://github.com/Open-Aviation-Solutions/au-casa/issues).

## Development

Requires a Rust toolchain, a C linker (`build-essential` on Debian/Ubuntu) and
`curl`. The first `make check` downloads
[addlicense](https://github.com/google/addlicense)'s release binary into
`.bin/`, and checks it against the checksum pinned in the `Makefile`.

```sh
make help       # list targets
make dev        # build
make test       # run the test suite
make check      # clippy, format check, licence headers, tests
```

See `INSTRUCTIONS.md` for working conventions and `tasks/` for design history.

## Licence

[Mozilla Public License 2.0](LICENSE). Each source file carries the licence's
notice.
