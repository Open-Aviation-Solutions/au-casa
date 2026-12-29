# au-casa — Working Instructions

CASA (Australia) national aviation regulatory package. Sibling to
[`icao-shared-kernel`](https://github.com/Open-Aviation-Solutions/icao-shared-kernel)
(the ICAO-universal domain), on which it builds. Grew out of the earlier
Python kernel's tasks `0011` (which trimmed CASA-specific fields out of the
kernel `Aircraft`) and `0012` (which specified this package before it
existed), which are not published; this repo is where the CASA-specific
design now lives and evolves.

## Purpose and scope

This package resolves **national** (CASA Part 61) facts that the kernel
deliberately does not carry, because they aren't ICAO-universal (the
kernel's `INSTRUCTIONS.md` keeps a State's own rules out of it). Each module
answers one such question:

- `aircraft` (implemented, task `0001`): CASA category and class (regs
  61.015 and 61.020), from the description of an aircraft's type (the table
  of types in aircraft-type-descriptions) and the characteristics recorded
  for its airframe (logbook-shared-kernel's `AircraftCharacteristic`), and
  the design features that require an endorsement (reg 61.755), which only
  `Casa::classify` gives (au-casa#80). Gas turbine engine is read from the
  description's engine type; every other design feature is the
  characteristic recorded for it, and nothing is implied from the
  description: a seaplane or amphibian with neither float alighting gear
  nor a floating hull recorded is cautioned, not given one. A multi-engine
  centre-line thrust aeroplane is in the single-engine class (reg
  61.020(2)(a), au-casa#13); reg 61.020(2)(b)'s prescribed aeroplanes are
  not read.
- `fstd` (implemented, task `0002`): recognition of a flight simulation
  training device under reg 61.010, and whether a device is one at all
  (`counts_for_part61`). Builds on the `FlightSimulationTrainingDevice` /
  `FstdSession` aggregates in `icao-shared-kernel`. Reg 61.010 defines two
  terms: a "flight simulation training device" (any of five recognised kinds,
  which is what `fstd` models), and an "approved flight simulation training
  device" for a purpose (one such device that, by the definition's
  paragraphs, may be used for that purpose). The recency rules (reg 61.870,
  for one) use the second, so whether a session
  counts for them is `logbook`'s `approved_fstd`, which the pilot records,
  not `counts_for_part61`.
- `licence` (issue #14): for each of the kernel's Annex 1 titles of licence
  (`icao_shared_kernel::LicenceTitle`), whether CASA issues it and, if so, its
  Part 61 term (the flight crew licence and aircraft category rating), with
  citations. A CASA host names and offers titles through it, not by the
  kernel's ICAO names. The `match` is exhaustive on purpose: a title the
  kernel adds is a compile error here, and a decision. The pairs Part 61
  grants that Annex 1 has no title for (the recreational pilot licence, and
  the gyroplane category rating) are `NationalTitle`s (issue #15), listed by
  an exhaustive `match` the same way, each with its licence's minimum age;
  `IssuedNationalTitle` is one held from a date of first issue. They sit
  beside the kernel's titles: a consumer stores them with the licence, keyed
  by its identity, and the kernel stays the source for what Annex 1 can say.
  `Casa` supplies them through `LicensingAuthority::licence_titles`: Annex 1's
  titles CASA issues, each under its Part 61 name, and the `NationalTitle`s
  with their minimum ages, in the order a pilot looks for them (au-casa#198):
  by category, aeroplane first, and in each by licence, recreational first,
  with the glider pilot licence last. Only that list is in this order: nothing
  else au-casa answers goes by it. `minimum_ages` is Annex 1's own table
  (`MinimumAges::default()`), which CASA's regs 61.515(1), 61.580(1),
  61.655(1), 61.700(1) and 61.1540(1) agree with; a test holds each to its
  regulation, so the test fails when au-casa takes up a kernel whose default differs from Part 61 (a consumer resolving a newer kernel patch is not stopped by it).
  `FlightCrewLicence::is_pilot_licence` says which licences are pilot
  licences (reg 61.010), so no caller matches on the licences' names for it.
- `logbook` (au-casa#29): CASA's rules for a pilot's logbook,
  as `Casa`, which implements logbook-shared-kernel's `LicensingAuthority`
  for `AU-CASA`; and CASA's authority-specific information on an entry
  (`EntryInformation`) and on an assessment (`AssessmentInformation`; neither
  is exported, see below: the
  check type of regs 61.745(3) and (3A), and its outcome or, for a flight
  test, which has no outcome of its own, its purposes, each a kind
  (`licence`, `category_rating`, `class_rating`, `operational_rating` or
  `operational_endorsement`: not any endorsement, since reg 61.745(3)(c)
  has a design feature endorsement's flight training completed, not a
  flight test passed) and a value with an outcome of its own, as the
  kernel's `Answer::Choices` stores them, in the order of `CheckPurpose::ALL`, which is part of the
  format; for a flight review, which has no outcome of its own either since
  version 3, the ratings it was for (`flight_review_ratings`, au-casa#131),
  stored as the purposes are, of `CheckPurpose::REVIEWED`: the class ratings
  and the night VFR rating, others added when needed; and, from version 4
  (au-casa#123, au-casa#141), a purpose for each instrument endorsement of
  table 61.890, in its order, of kind `operational_endorsement` and spelt
  by column 1 (`single_engine_aeroplane_instrument_endorsement` …
  `iap_2d_instrument_endorsement`, `iap_3d_instrument_endorsement`), each
  citing its item, in place of version 3's one `instrument_endorsement` for
  any: one flight test is for each endorsement it was for, with its own
  outcome, as an initial instrument rating test is for the rating and at
  least a Part 1 and a Part 2 endorsement (regs 61.885(1)(b), 61.905(2)(c));
  and for a flight test whose purposes include an aircraft category rating,
  which pilot licence it was for (`licence_level`, reg 61.730(3):
  `recreational`, `private`, `commercial` or `air_transport`), a question of
  its own after the purposes, required, applying through the kernel's
  `Condition::Chosen`; and, from version 5 (au-casa#177), two of a student
  pilot's for solo flight, which are not among reg 61.745's checks, so
  neither is taken as a flight review nor affects any requirement: a dual
  flight check (`dual_flight_check`, reg 61.010), and the operator's
  assessment of reg 61.1225(4)(b)(ii) (`operator_solo_flight_assessment`,
  "Operator's assessment as competent to conduct a solo flight", the owner's
  name for it, as Part 61 has only a description), each with an outcome of
  its own, and the second with which kind of solo flight it was for
  (`solo_flight_kind`, reg 61.1225(5): `circuit_training_flight` or
  `flight_training_area_flight`, the other two kinds added when needed), one
  kind to an assessment, so a student assessed for both has two; the checks read an assessment without the answers to questions
  that do not apply to it, as an entry; au-casa#60), two
  stored formats whose every key and spelling is mapped by hand, with no
  derived serde, each under a version of its own (the kernel's reserved key
  `_version`). A stored value is an identifier (`flight_test`,
  `instrument_rating`), and its wording is its choice's label, so a value
  does not change when its wording does. `Casa` says which entries count (`counts`: a session
  only in an approved flight simulation training device, reg 61.010), what
  an aircraft counts as and requires (`classify`: its class's aircraft
  class rating and its design feature endorsements, each a
  `RatingRequirement` met by holding any one of its terms, each term with a
  stable id; a single-engine aeroplane's class rating requirement is met by
  either aeroplane class rating, the single-engine one named first (reg
  61.375(4)), and a type-rated aircraft still requires its class rating until
  #101 (reg 61.375(5)); see "Term ids" below), the ratings and endorsements it issues
  (`ratings_and_endorsements`, in `logbook::ratings_and_endorsements`: the
  class ratings, the design feature endorsements, the instrument rating and
  its instrument endorsements (table 61.890), the private instrument
  and night VFR ratings, and the flight instructor, simulator instructor and
  flight examiner ratings; every term `classify` requires
  is one of them, under the same id. The list is not yet every rating and
  endorsement CASA issues, as the kernel's contract asks: the other
  operational ratings and endorsements, and the type ratings (#101), are
  not listed yet), the problems with what is held under a licence
  (`licence_problems`: a refusal at the instrument rating for each part of
  table 61.890 none of whose instrument endorsements is held with it, reg
  61.885(1)(b)(i) and (ii), reported at the rating rather than at the
  licence, each naming in `report_leaves_out` what the report leaves out
  until the endorsement is recorded: the requirements that apply with a
  stand-in endorsement of the missing part and not without; the private instrument rating's endorsements, table 61.935,
  are not listed, so it is not checked, #113; and a warning at the first
  pilot licence title of each category with class ratings, reg 61.020(1),
  when none of that category's class ratings is held, reg 61.375(3), as a
  type rating may serve instead and is not listed yet, #101; not the
  multi-crew pilot licence, whose holders hold a type rating), which class
  ratings go with one title (`class_ratings_for`, pilot-logbook#682: those of
  its category that its holder can be granted, reg 61.750, so no multi-engine
  aeroplane one with a recreational pilot licence, reg 61.750(2), and both
  aeroplane ones with the multi-crew pilot licence, which (2) names), which entry fields it asks
  (`entry_fields`, au-casa#128: instructor time of a holder of a flight
  instructor rating, or on a session of a holder of a simulator instructor
  rating, regs 61.345(3)(g) and (4)(d); examiner time of a holder of a flight
  examiner rating on a flight, reg 61.345(3)(h), as reg 61.345(4) asks none
  for a session; as conditions on the ratings held that the kernel's
  `entry_field_applies` evaluates), which requirements it checks, each with a
  stable id, a name in its regulation's words, a description of what
  meets it, the noun its events are counted in, the set its
  regulation sets it in (a key, a name and a description, equal on every
  member, which apply together) and its kind (`requirements`; see "Currency
  checks"), which of them apply to what a pilot holds (`requirements_for`), the
  privileges of what is held, each part with the requirements it rests on
  (`privileges_for`, in `logbook::privileges`; see "Privileges"), the
  name for the reference number it knows a pilot by (`reference_number`: "ARN",
  au-casa#152, with where CASA says a pilot gets one: printed on the licence, or
  applied for in myCASA and emailed for a pilot without one, from CASA's
  glossary and its page on individual ARNs, read 6 December 2026; where an
  existing ARN is looked up is not said there, so the help does not say), the
  medicals it lists, when one is in force and through which day (`medicals`,
  `medical_in_force` and `medical_last_day_in_force`, in `logbook::medicals`;
  see "Medicals"), what a passed flight test granted (`grants_from`, in `logbook::grants`,
  au-casa#115: each passed purpose's title, rating or endorsement, by the
  ids `licence_titles` and `ratings_and_endorsements` list it under; a
  licence's title is in the category of the entry's aircraft, read as
  `problems_for` reads it (`guards::category_of`, not the `classification`
  passed), a category rating's (reg 61.730(3)) is `licence_level`'s licence
  in the category the purpose names, an instrument endorsement's is the
  endorsement of table 61.890 it is for, and the examiner rating's is the flight
  examiner rating, the only one of reg 61.010's two listed (the owner, on
  au-casa#115); nothing for a purpose CASA lists no single id for (the
  instructor rating covers the flight and simulator instructor ratings), for
  one missing its required answer, nor for an assessment `problems_for`
  refuses, which includes one whose aircraft can't be placed in a category,
  so such a test grants nothing at all; the purposes are matched
  exhaustively, so a new one does not compile until it says what it grants,
  and a test holds every grant to the two lists. The grants alone can leave
  a licence `licence_problems` refuses: a passed instrument rating test
  grants only the instrument endorsements recorded as passed among its
  purposes, where reg 61.885(1)(b) needs one of each Part of table 61.890,
  so a test recorded without one of each, or with one failed, leaves the
  rating without it, and that refusal tells the pilot what is missing, as
  the owner decided on au-casa#115), the
  pilot's currency against them (`currency`), and CASA's own totals
  (`totals`, over the entries that count, each with a stable id and the
  total it is part of, the classes of aeroplane under aeroplane time; solo
  flight time is the flights whose `sole_occupant` is true, and no rule
  makes solo count as pilot in command; cross-country flight time is the
  flights CASA's information answers were cross-country flights, whatever
  the capacity, as solo flight time is); the questions it asks for its information on an entry and on
  an assessment (`questions_for`, in `logbook::questions`: one for each key
  of the format, every one in the list whatever the record, and one that
  applies only to some records has a kernel `Condition`, never left out,
  so that the host's `retain_applicable_answers_for` removes its
  answer when it saves a record it no longer applies to; the checks read an
  entry's information through `information`, which removes those answers
  too, so an answer already stored to a question that does not apply counts
  for nothing; whether a flight was a cross-country flight
  (`cross_country_flight`, reg 61.010) is asked of a flight
  (`Condition::Flight`, since a session has simulated flight time, not
  flight time), for the whole flight, first of the questions that apply to
  every flight, and is not required: an unanswered flight is not one, and
  the pilot answers it for a flight stored before it was asked; the azimuth
  guidance and course deviation indicator operations apply to an entry that
  records an approach (`Condition::AnyApproach`), a DME or GNSS arrival procedure
  among them, as each operation is "an instrument approach operation", and
  the checks of regs 61.870(6) and (7) count an answer only on an entry with
  an approach they read (not only another authority's type); no
  question asks for a count of DME or GNSS arrivals, which are recorded as
  approaches from version 3, au-casa#153); the approach type it declares
  beyond ICAO's (`approach_types`, in `logbook::approach_types`, au-casa#153,
  pilot-logbook#325): the DME or GNSS arrival procedure (Table 61.935, item 20,
  "Approach – DME or GNSS arrival procedure"), "an instrument approach
  operation" that no ICAO type stands behind, so it has no 2D or 3D class
  of the kernel's; regs 61.870(2) and (3) count it as an instrument
  approach operation and reg 61.870(4) as a 2D one, as they counted the
  arrivals before, with or without an aerodrome, matched on both the
  approach's `authority` and its `id`; reg 61.875(2)(b) counts it as "an
  instrument approach" too, and regs 61.860(2) and 61.900(2) read whether
  it was circled; an approach of another authority's type is read by none
  of these checks, as CASA does not know what it is; and the problems with the
  answers (`problems_for`): information it cannot read, so that the host
  does not stamp and save it, reg 61.095(3)(b)'s "the person is not
  receiving flight training", where that question applies, and an
  assessment whose entry's aircraft cannot be placed in a category, with
  what is missing (its type's description, or a session's type) and where
  to record it, worded to read whether the assessment or its entry is being
  saved: every check CASA records is evidence about an aircraft
  category or class, whatever its kind (au-casa#99, pilot-logbook#249);
  and a dual flight check on an entry that is not a flight of dual
  instruction, a session among them, at `check_type`, as it is "an in-flight
  assessment by a flight instructor" (reg 61.010; the owner, on au-casa#177),
  where the operator's assessment, which reg 61.1225(4) does not say is made
  in flight, is taken on any entry.
  The unclassified aircraft's information reads, but it is still refused at
  the information as a whole, which is not only for information that cannot be read; and
  the entry given with an assessment must be the one it names, as a
  stand-in (a session with no type, say) is refused. Stored information must carry its version
  (`read`); only information about to be saved may lack it
  (`read_to_save`), which is how `problems_for` reads what it is given. A `null` answer is no answer, as an
  absent key is. The currency checks are in `logbook::currency`, which
  also lists the requirements and runs them; see "Currency checks" below.
- `training` (au-casa#170, behind the `training` feature): CASA's rules for
  competency-based training, as `training::Casa`, which implements
  training-shared-kernel's `TrainingAuthority` for `AU-CASA` (pilot-training's
  ADR 0002) over au-casa-competency-standards' data, read at the source
  version asked for. au-casa holds no copy of the data's words: the units of
  competency, the sample syllabuses' lessons, and each syllabus's grading
  scale with which level is its final competency standard are the data
  crate's (ADR 0002, "The grading scale is the course's"). What au-casa adds
  is its reading of them: the competency model's levels, "unit of
  competency" and "element" (MOS 8.5), a unit's range of variables as its
  conditions and its underpinning knowledge as its knowledge, an element's
  lead-in as its description; each sample syllabus's course id (see "Term
  ids"); a lesson's id, its number in the syllabus (`5` for Stalling, the
  owner, on au-casa#170), solo when every criterion it plans is marked `S`
  and dual otherwise, one that plans nothing included (the RPL(A)'s lesson
  12, which has dual hours only); and AC 61-09's assessment types (1.2, 2.3),
  formative, diagnostic and summative, in 2.3's order. A source of the other
  kind is refused as `WrongKind`, and one the data crate does not have, or a
  syllabus with no course id here, as `Unknown`. A test holds every packaged
  syllabus to the kernel's models, as `courses` panics on a lesson that mixes
  `S` with standards, which the kernel's lesson cannot hold. Cargo.toml pins
  au-casa-competency-standards exactly (`=0.1.0`), and the pin is what makes
  those `expect`s (and the ones on the kernel's constructors and the dates)
  safe: the tests vouch for the data being read, so a data crate update is a
  release of au-casa, once the tests pass on it. A sample syllabus with no
  course id is left out of `sources` and refused as `Unknown` by
  `grading_scales` and `courses` alike; the test over every packaged
  syllabus fails on a new one until it has a row.
  `final_standard_met_on_two_flights` is not yet implemented: it gives an
  empty map whatever the records (the owner, on au-casa#170; counting the
  flights of AC 61-09 2.3.4 for a unit is au-casa#172).
  `criteria_final_standard_met` (au-casa#176) answers for each criterion the
  records grade: the separate flights its final standard was met on, by
  training record, and whether that is on two of them. The unit's answer is to
  be built on it, so that the two cannot disagree. How it counts (the owner, on
  pilot-training#98 and au-casa#176):
  - A grade meets the final standard when the standard achieved is the
    `final_standard` of the scale of the course the record cites, read at the
    source version it cites (pilot-training's ADR 0003), never a level written
    in the code.
  - A grade counts by the standard achieved alone, whatever standard it
    required, or none.
  - Records that reference the same `Flight` are one occasion, however many
    they are, and two flights on one day are two.
  - Any two flights count, not the latest two, and a lower grade since takes
    neither away.
  - An item graded more than once on a flight has met it on that flight if any
    of those grades is at the final standard.
  - An assessment of any type counts, formative included: 2.3.4 names none,
    and by 2.3.2 the instructor uses a formative one on every instructional
    flight.
  - A record of no flight time is no flight, so it is no occasion (the owner,
    on pilot-training#51), and is not listed in one. An item graded in it is
    still in the answer, and another record of the same `Flight` that has
    flight time still counts.
  - A solo record holds no grades, so it is no occasion. What counts is how the
    lesson was flown, not how it was planned: a dual record of a lesson planned
    solo counts as any other.
  - A criterion graded and never at the final standard is in the answer with no
    occasions; one never graded is not in it.
  - A dual record whose course source this version does not know, or whose
    course is not that source's, refuses the whole answer, as leaving it out
    could hide a flight.
  - The kernel's only `Subject` is a flight. When it has a session in a flight
    simulation training device, which is to count (the owner, on
    pilot-training#8), the counting needs a case for it: `Subject` is
    `#[non_exhaustive]`, so the compiler will not ask for one.

  An answer for a criterion certifies nothing: 2.3.4 speaks of "a unit or
  element of a standard", and a criterion's answer is only what a unit's is
  counted from.

**The information's readers are crate-private (au-casa#68).** `logbook`
exports only `Casa`; the migration of stored information is
`LicensingAuthority::migrate_information` on it (the function it calls for an
entry's version 1, and its error `EntryMigrationError`, are crate-private from
0.12.0). The readers `EntryInformation` and
`AssessmentInformation`, their read errors (`InformationError` and
`AssessmentInformationError`), `CheckType`, `CheckOutcome`, `CheckPurpose`, `AssessedPurpose`,
`PurposeKind` and `SupervisionRoute` are `pub(crate)`, with no writer outside
the tests. A host reads CASA's information on a record only through
`LicensingAuthority` (`counts`, `questions_for`, `problems_for`, `currency` and
`totals`) and the kernel's `Questions`, as au-casa's own checks do, so that the
compiler, and not only this file, keeps it to the trait: a host that read the
typed information would depend on CASA's stored keys and spellings, which are
the authority's to change, and a second authority could not be added without
it. Before, a host could read and write the format directly; do not re-export
a typed reader to give it that again (`compile_fail` doctests in `logbook`
keep it). A migration is not a reader: it is offered on the kernel's types
(see "Releasing"). Where a host needs something else the trait lacks, add it
to the trait.

**The `logbook` feature (Open-Aviation-Solutions/pilot-training#5).** Everything
that names logbook-shared-kernel's types is built only with the `logbook`
Cargo feature, which is on by default, and the dependency on that kernel is
optional with it: the `logbook` module and `Casa`, and `aircraft`'s Layer B
(`classify`, the design features and the water alighting gear caution),
which takes the kernel's `AircraftCharacteristic`. Without it
(`default-features = false`) the crate has `AircraftCategory`,
`AircraftClassRating`, `fstd` and `licence`, and builds no logbook kernel,
for an app that keeps no logbook (pilot-training, whose ADR 0001 asks it).
The logbook takes the default. Code added outside `logbook` that names the kernel goes behind
the feature too; `make lint` and `make test` run with and without it, so a
build without it that no longer compiles fails `make check`.

**The `training` feature (au-casa#170).** The `training` module, and the
dependencies on training-shared-kernel and au-casa-competency-standards, are
built only with the `training` Cargo feature, which is off by default and
independent of `logbook`: the logbook builds as before, and the training app
takes `default-features = false, features = ["training"]`. The kernel is taken
by a caret range (`^0.3.0`), as the logbook's kernels are (see below), and the
data crate at an exact version (see `training`, above). `make
lint` and `make test` run with the default features, with neither, with
`training` alone and with both.

## Currency checks

- **One module for each regulation**, an `EntryAccumulator` and
  `CurrencyCheck` (or the assessment traits) over the kernel's
  `EventWindow`, in days or calendar months as its regulation counts them.
  Its doc comment quotes the regulation it implements. A validity that
  runs to "the end of the Nth month after the month in which" (the flight
  review, reg 61.745(1A)(a); the instrument proficiency check, reg
  61.880(3)) is not a look-back the kernel's `EventWindow` has, so those
  checks keep their own passes and build their result with the kernel's
  `end_of_nth_month_after` (decided on au-casa#53: the rule stays here
  until another authority needs it). Both also renew early, from the expiry
  of the validity they renew (regs 61.745(1A)(b), 61.880(3)(f): a pass in the 3 months before it, the
  window opening on the 1st of the month; for the flight review every check
  of reg 61.745(3) renews (a flight review only when it was for the class
  rating, "a flight review for the rating", reg 61.745(1), so not one for
  the night VFR rating only; a flight test only when passed for the class
  rating, for an operational rating, or, in a single-engine aeroplane,
  helicopter or gyroplane, for a pilot licence or its category rating,
  which the Part 61 Manual of Standards takes as the class rating's flight
  test, Schedule 5, Appendices L.1 to L.3, clause 1.2, au-casa#69; not
  (3)(c) or (3)(d), which nothing records), for the instrument proficiency check only an
  instrument proficiency check does), and
  share `currency/renewal.rs` for that chaining (au-casa#54).
  Regulations whose checks differ only in their figures, in whether
  they count by night only, and in whether a simulator session counts,
  share one, with a constructor for each that quotes its regulation
  (`take_offs_and_landings`, for regs 61.395(1) and (2) and 61.965(a)).
- **Each sees only the entries `Casa::counts` lets through**: the kernel's
  `run` applies it once, so a check does not repeat it. A check over
  assessments that reads their aircraft, which `run` does not reach, is
  given those entries by its caller (`Casa::currency`) when it is built.
- **An assessment's aircraft is its entry's.** A check over assessments
  that reads it (the flight review) is given the entries, and an assessment
  is in the aircraft of the entry it names (`Assessment::entry`, by its
  `EntryId`); one whose entry is not among them, or is a session's, is
  unclassified and does not count, except that reg 61.970 counts an
  approved session's assessment, in the aircraft its device represented. An assessment's information is read
  with its entry (the kernel's `Record::Assessment`), so the instrument
  proficiency checks, which read a failure's information whether or not
  its entry counts, are given every entry too; one naming no entry of the
  logbook, which a host does not let happen, they read as stored, so that
  its failure still ends them all. The instrument
  proficiency checks read it too (au-casa#58): a pass counts for a check
  when its aircraft is a "relevant aircraft" for it (reg 61.880(9)), so one
  in a multi-engine aeroplane counts for the aeroplane category as well as
  for multi-engine aeroplanes; a failure ends the checks of its aircraft's
  category, the multi-engine one included (reg 61.880(4), read as ending
  both until au-casa#94 settles whether it ends only the kind of check
  failed), and one whose aircraft is not known ends them all. That is the
  one exception to an unclassified assessment not counting: a pilot shown
  current after a failure that could not be placed is the worse error
  (decided on au-casa#93). `problems_for` refuses such a check
  (au-casa#99), so the fallback is for records saved before it did; keep
  it.
- **An unknown type does not count where a category is required.** A check
  that requires a category (`guards::is_category`) needs positive evidence;
  regs 61.870(2) and (4) to (7) require none ("in an aircraft"), so any
  type counts for them. The type is classified
  from the table's description of its designator or, for a designator the
  table does not catalogue, from the description the entry carries, as
  pilot-logbook did; an entry with neither is not of any category.
- **Each requirement has a stable id**, from `logbook::currency`'s
  `CasaRequirement`: the regulation (bare, `61.870(2)`), and for a flight
  review `|` and its class rating's stored name, as pilot-logbook keyed
  them. Reg 61.870(3), which is per category, has one for each of reg
  61.015's five, the regulation, `|` and the category's stored name
  (`61.870(3)|aeroplane`); pilot-logbook had no key for it, so these ids
  originate here. Regs 61.395(1) and (2) and 61.965(a) require take-offs
  and landings, counted separately, so each is two requirements, one for
  its take-offs and one for its landings, with the regulation as its
  `regulation` and the paragraph that requires them as its id
  (`61.395(1)(a)` for the take-offs, `61.395(1)(b)` for the landings,
  `61.965(a)(i)` and `61.965(a)(ii)`); these originate here too
  (au-casa#67). Reg 61.880 has one for each of reg 61.015's categories
  (`61.880|aeroplane`) and one each for its subregulation (2)'s
  multi-engine aeroplanes and helicopters (`61.880|multi-engine-aeroplane`,
  `61.880|multi-engine-helicopter`), with the regulation as its
  `regulation`; it replaced the bare `61.880` in 0.11.0 (au-casa#58). Reg
  61.970(1), which is per category, has one for the aeroplane category only
  (`61.970(1)|aeroplane`), and reg 61.970(2), for multi-engine aeroplanes,
  is bare (`61.970(2)`), each with its subregulation as its `regulation`;
  these originate here (au-casa#131). A
  multi-engine helicopter, which Part 61 does not define, is a helicopter
  with 2 or more engines. A host may keep an id, so changing one is a breaking
  change. A new check is a `CasaRequirement` variant (a `match` on it will
  not compile without its id, name, description, events noun, set, kind
  and regulation), a row of
  `REQUIREMENTS`, and its result paired with that variant in `currency`; a
  test fails until the last two agree.
- **Which requirements apply is CASA's rule** (`requirements_for`,
  au-casa#106, pilot-logbook#240): each `CasaRequirement` applies to the
  holder its regulation names (`applies_to`, an exhaustive `match`, so a new
  requirement does not compile until it says whom it applies to), from the
  ids of the titles, ratings and endorsements held. A requirement in a
  category, which regs 61.395 and 61.965 are here in an aeroplane, applies
  for a title with that category rating, the title being the licence and its
  category rating together (the night VFR rating as well, for reg 61.965);
  the glider pilot licence is not a pilot licence. Reg 61.395(2) (a
  passenger at night) is listed only for a pilot who may fly an aeroplane at
  night too (au-casa#110): the night VFR rating or the instrument rating
  with an aeroplane instrument endorsement (table 61.375 item 3, regs
  61.855(b) and 61.865(1)), or the multi-crew or air transport
  pilot licence with the aeroplane category rating (reg 61.375(8)(a)(ii),
  (b)(ii)); without one it is left out, as reg 61.965 is without the night
  VFR rating, and reg 61.395(1) is unchanged. Reg 61.970(1) applies as reg
  61.965 does, for the night VFR rating with a title with the aeroplane
  category rating, and reg 61.970(2) for such a holder with the multi-engine
  aeroplane class rating as well (the owner, on au-casa#131 and #129).
  Neither reg 61.965 nor reg 61.970 applies to a pilot who flies at night on
  the licence (the owner, on au-casa#129): the holder of the air transport
  pilot licence with the aeroplane category rating (reg 61.375(8)(b)(ii)), or
  of the multi-crew pilot licence with it as the only aeroplane licence, in a
  multi-crew operation (reg 61.375(8)(a)(ii)); a multi-crew pilot licence
  holder with a private or commercial aeroplane licence keeps them. Reg
  61.970 counts a session in any approved flight simulation training device
  as "an approved flight simulator", since a session does not record the
  device's kind, as reg 61.395(2) does; and reads (2)'s "multi-engine
  aeroplane" as the multi-engine class, as reg 61.880(2) is read. The
  instrument rating gives a privilege in a category or an approach only with
  its instrument endorsement (reg 61.865), so reg 61.870(3) and reg 61.880
  apply for the aircraft category and class endorsements held (Part 1 of
  table 61.890), the multi-engine checks for the multi-engine ones only, and
  reg 61.870(4) and (5) for the IAP 2D and IAP 3D instrument endorsements,
  and reg 61.900(2) for the IAP 3D one; regs 61.860(2) and (3), 61.870(2),
  (6) and (7) and 61.875 apply for the rating. Every one of these needs a
  Part 1 endorsement held, as the rating is exercised in no aircraft without
  one (reg 61.865(1); the owner, on au-casa#129): reg 61.870(3) and reg
  61.880 one in their own category or class, the rest any one. Neither the
  rating alone nor an IAP 2D or IAP 3D endorsement alone gives any. The IAP
  3D instrument endorsement held implies the IAP 2D one (item 9 of table
  61.890), so recorded alone it does not give only some of its rows; the
  instrument rating is not implied, as no row needs it. A flight review
  applies for its class rating, except that the single-engine aeroplane one
  ("Flight review for single-engine aeroplanes", id kept) applies to the
  holder of either
  aeroplane class rating and is current through the later of the single-engine
  and multi-engine reviews (regs 61.375(4), 61.745; au-casa#133). The
  decision counts the multi-engine review when that rating is held; au-casa
  counts it whenever found, since `currency` is not told the holdings. Left out:
  aircraft in the single-engine class that need a flight review of their own
  (reg 61.747), and type-rated aircraft whose review counts for the class
  (regs 61.745(3)(d), 61.061). A test holds each to what it applies to, and
  every requirement to some holder.
- **A requirement is shown in CASA's words** (au-casa#96), so that a host
  holds no wording or grouping keyed by CASA's ids. Its `description` says
  what meets it; the texts were pilot-logbook's `REQUIREMENT_WORDING`,
  moved here as the owner reviewed them, and reg 61.870(3)'s the owner's
  on au-casa#96. Its `events` noun, both forms, is given for the take-offs,
  landings and operations regs 61.395, 61.965 and 61.870 count. Its `set`
  is for reg 61.395(1)'s and (2)'s paragraphs and reg 61.965(a)'s: a key (the
  provision that sets them together, `61.395(1)`, `61.965(a)`; the kernel
  calls it opaque, so a host groups by it and does not read it), a name and
  a description in CASA's words (au-casa#109), equal on every member, which
  nothing in the kernel checks and au-casa's test does. A set's members
  apply together, all or none (`applies_to` chooses by kind alone). Its
  kind is recent experience (regs 61.395, 61.870, 61.875 and 61.965) or a
  periodic assessment (regs 61.745, 61.880 and 61.970, and regs 61.860(2) and (3)
  and 61.900(2), met by what a test or check included).
- **The night VFR rating's flight review** (reg 61.970, au-casa#131) counts
  a flight review passed for the night VFR rating, or a flight test passed
  for it (paragraphs (a) and (b)), within the previous 24 calendar months
  (`EventWindow::months`), in an aeroplane or an approved session in a
  device that represented one (subregulation (1)), or in a multi-engine
  aeroplane or such a session (subregulation (2)). Not checked, as regs
  61.745(3B) and 61.395(4)(b) are not: (c), a night VFR endorsement's flight
  test, which needs the date of the rating's flight test; (d), an operator
  proficiency check that covers night VFR operations, which is not recorded
  as covering them; and (e), an operator's training and checking system.
  Nor are categories other than the aeroplane in subregulation (1).
- **What a test or check included** (au-casa#116): regs 61.860(2) and (3)
  and 61.900(2) are read from the approaches and capacities recorded on
  every entry that counts for the flight a passed instrument flight test or
  proficiency check names (`currency/assessed_flights.rs`). "The most
  recent instrument proficiency check" is the latest of the passes reg
  61.880's check counts as one (its `qualifies`: an instrument or operator
  proficiency check, regs 61.860(4) and 61.900(3), or a flight test of reg
  61.880(3)(a) or (b)), and two on that day count if either included the
  approach. A failed check is not one: the owner decided on the latest
  *passed* check. A latest check au-casa cannot read, one in a session
  (pilot-logbook#278) or naming no entry of the logbook, included nothing,
  so it ends regs 61.860(3)(b) and 61.900(2)(b)(i) until #278 records
  assessments on sessions. Reg 61.860(2)(b)'s "instrument proficiency check" is read as for reg
  61.860(3)(b) (the owner, on au-casa#116): a passed one, or a flight test the
  reg 61.880 check counts as one (reg 61.880(3)(a), (b)), but not an operator
  proficiency check. Reg 61.860(2)'s "single-pilot aircraft" is an
  aircraft certificated for one pilot, which nothing recorded gives; it is
  read as reg 61.875's check reads a single-pilot operation, no entry for
  the flight logged as co-pilot, so a single-pilot aircraft flown with a
  co-pilot logged does not count, and one certificated for two crew flown
  with none logged does. Reg 61.860(2) once met, and regs 61.860(3)(b) and
  61.900(2)(b)(i) while the most recent check holds them, are
  `Expiry::Never`. Not checked:
  - the operator's training and checking systems of regs 61.860(3)(c) and
    61.900(2)(c), as reg 61.880(3)(d)'s is not: they are not recorded;
  - reg 61.900(1), an instrument approach operation in IMC with a
    navigation system of a kind the holder has never used: entries do not
    record the navigation system, and it is a once-in-a-career condition;
  - reg 61.900(2)(a), the flight test for the IAP 3D instrument endorsement
    within 12 months: which endorsements a flight test was for are recorded
    from version 4 of the information on an assessment, each a purpose of
    its own (au-casa#123, au-casa#141), but not yet read by the check, and (b)(ii) already counts a passed flight
    test whose flight had a 3D approach, for 15 months.
- **Testing:** each check's unit tests assert its boundaries (the window's
  edge and the expiry, the category guard where it has one, an entry dated after the
  reference date), with entries built by `logbook::test_support` from the
  real table of types. A check over `EventWindow` does not depend on the
  order entries arrive in, by construction (it sorts and filters the whole
  set). A check that decides over the whole set itself, such as one that
  groups a flight's entries, asserts the same result for both orders.

`icao-shared-kernel`, logbook-shared-kernel and aircraft-type-descriptions
are taken by a caret range (`^0.9`, `^0.23.1` and `^0.1.0`), not pinned exactly
(au-casa#24): sibling country crates (nz-caa and the like) depend on them
too, and a consumer such as a logbook imports several at once. Exact pins on
different patches cannot be resolved together; with caret ranges Cargo builds
one copy of each, so the kernel's `LicenceTitle` and the table's `AirframeKind` are the same types in
every crate. A caret range takes up patches but not a minor version, and each
crate releases a change that could alter a classification as a minor version:
the kernel by [its rule](https://github.com/Open-Aviation-Solutions/icao-shared-kernel/blob/main/INSTRUCTIONS.md#consumers), the table by [its rule](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions/blob/main/INSTRUCTIONS.md#releasing). A patch of the
table can still change an answer (a new row, a confidence, a citation). A
minor release is taken by the country crates together. A consumer takes them
from the same source, by a caret range compatible with au-casa's (the same
`0.x` minor), since Cargo builds one copy only within one such range.

Before starting work, check whether any of the three has a newer release
(`cargo search icao-shared-kernel --limit 1`, and the same for
logbook-shared-kernel and aircraft-type-descriptions). A newer patch is taken
up with `cargo update -p <crate>` in the same pull request. A newer minor
version is breaking, and is moved to first, in a pull request of its own,
before the work; it then needs an au-casa minor release of its own, as above.
An issue can settle otherwise: au-casa#29 takes icao-shared-kernel 0.5 and
logbook-shared-kernel 0.2 in the first pull request of its stack, which
releases once, at its end.

## Privileges

`privileges_for` (au-casa#129, logbook-shared-kernel#66) gives the cards the
owner decided on the issue, each named in Part 61's words: "By day under the
VFR" and "At night under the VFR" for each class of aeroplane the pilot may
fly (the single-engine class with either aeroplane class rating, reg
61.375(4)), or for the aeroplane category with an aeroplane licence and no
class rating, until type ratings are listed (#101); and "Under the IFR" for
each category with a Part 1 instrument endorsement. A card's `aircraft` is the
class or category flown, not the rating held. A card's `key` is fixed too, and is the start of its id (`by-day-under-the-vfr`, `at-night-under-the-vfr`, `under-the-ifr`): a host groups the cards of one name by it, not by the name, which can be reworded. At night is through the first
route whose own night requirement applies: the licence, for a pilot who flies
at night on it (the air transport pilot licence, reg 61.375(8)(b)(ii), or the
multi-crew pilot licence as the only aeroplane licence, (8)(a)(ii)), on
nothing more, whatever rating is held too; else the night VFR rating (regs
61.965, 61.970, with an aeroplane licence); else the instrument rating with an
aeroplane endorsement (the multi-engine one for a multi-engine aeroplane; reg
61.880); else the multi-crew pilot licence held with another aeroplane
licence; with no card where none does; with both ratings the night VFR
rating's rules alone, which errs cautiously. The VFR parts are "As pilot in
command or co-pilot" ("As co-pilot" where the only aeroplane licence is the
multi-crew pilot licence, reg 61.635) and "Taking off and landing with a
passenger" (reg 61.395); the IFR parts are the operations with requirements of
their own, each also resting on regs 61.870(2), 61.870(3) and 61.880(1) for
the category. A part rests only on requirements `requirements_for` gives, and
a part whose own requirement does not apply is left out, so a part never rests
on nothing. No card for the design feature endorsements (no requirement), the
private instrument rating (#113), or VFR flight in other categories. A test
holds the kernel's guarantees (point 6 of logbook-shared-kernel#66) for every
combination of what is held that the tests use; add a new combination to it
with a new requirement. A privilege's id
(`at-night-under-the-vfr|multi-engine-aeroplane`) may be kept by a host, so
changing one is breaking. A privilege's id is fixed and is not derived from
its name, so the name can be reworded without changing it.

## Solo flight as a student pilot

`student_pilot_privileges` (au-casa#178, pilot-logbook#551, in
`logbook::student_pilot`) answers for a person with no pilot licence, whom the
host asks about only when none is recorded: one privilege, "Solo flight as a
student pilot" (reg 61.112(1)), with a part for each kind of solo flight the
operator's assessment is recorded for (reg 61.1225(5)(a) and (b)). It gives
each requirement with its result, its regulation as its id
(`61.115(1)(a)`), and for the operator's assessment `|` and the kind of flight
(`61.1225(4)|circuit-training-flight`). A host may keep these ids and the
privilege's (`solo-flight-as-a-student-pilot`), so changing one is breaking,
and none is an id of `requirements` or `privileges_for`. They are not
`CasaRequirement`s, which `requirements_for` and `currency` answer. The
readings, the owner's where au-casa#178 records them:

- **The same type** (reg 61.115(1)(a)) is the same ICAO type designator, so a
  dual flight check counts only for the type it was in. One recorded as `ZZZZ`
  is left out of the kernel's `result` as well as `by_type`, so that the
  requirement is never met with no type listed, and the requirement's note
  says such a check can't be relied on. So is a check on an entry that is not
  dual flight, a session among them, by the rule `problems_for` refuses it by.
  A generic designator, such as `GLID`, covers many types: a check recorded
  under it is counted and listed, as au-casa#178 leaves out only `ZZZZ`, though
  it counts only for the actual type it was in, and the note says it can't be
  relied on.
- **The last check** the 3 hours count from (reg 61.115(1)(b)) is the last
  passed in any type, as the paragraph names none, so one recorded as `ZZZZ`
  starts them again although it does not count for paragraph (a). One in a
  session does not, as it is not a dual flight check ("in-flight", reg
  61.010).
- **Solo flight time** is counted in any aircraft, as CASA's total of it is,
  and from the day of the check, that day included.
- **The 30 days** are the check's own and the 29 after it, as the kernel's
  `EventWindow` counts them for reg 61.395.
- **A later failure ends an earlier pass**, as the owner decided on
  au-casa#178. This goes further than the regulations' words; each
  requirement's note says only to pass another (au-casa#185). A failed dual
  flight check ends a pass in the same type (the same designator) only, and
  ends none when a pass on its entry would not have counted (`ZZZZ`, or not dual flight). A failed operator's
  assessment ends a pass for the same kind of solo flight only, whatever its
  entry, as a pass counts on any. A pass and a failure on one day count as
  failed, as entries on one day have no order. The 3 hours still count from
  the last check passed, whether or not a failure has ended it.
- **A class 5 medical self-declaration** meets the medical requirement (CASA
  EX01/24, ss 7 and 8), by the rule `medical_in_force` answers by, so that a
  host that asks about this privilege is told what the card says; a test holds
  the two and the last day together for every medical listed. What it permits is
  narrower than the privilege (s 10), and nothing checks whether a flight keeps
  to it: the note says to keep within its limits, which a host shows from
  `medicals` (au-casa#193).
- **The operator's assessment** never expires, as reg 61.1225(4) asks for it
  before the first solo flight of its kind.

**A requirement's note** is for the pilot: what to do or what isn't counted,
not why, in about 50 words at most (au-casa#185). The reasons and the
regulation's full conditions go in the doc comment of the requirement's
function, and in the readings above.

Left out: the holder of a recreational pilot licence, who can be a student
pilot too (reg 61.112(2)); the exceptions to the 3 hours (reg 61.115(2) and
(3)), which the note on the 3 hours points to, and the medicals not listed
(see "Medicals"), which the medical's note gives; and
the instructor's approval and supervision (reg 61.112(1)(c), (3)), which
`records_cannot_show` gives.

## Requirements for grant of a licence

`requirements_for_grant` (au-casa#187, pilot-logbook#554, in
`logbook::requirements_for_grant`) answers for one licence, the recreational
pilot licence with the aeroplane category rating (reg 61.475), and only for a
person who holds no pilot licence (reg 61.010, so the holder of a glider pilot
licence alone is answered) and has solo flight time in an aeroplane. A licence
from another authority is not seen, as `held` has CASA's titles alone: the host
checks for one. The readings:

- **The hours** (reg 61.475(2)(d)) are of flights in an aircraft known to be an
  aeroplane: no session, no other category, and no type with no description.
  Flight time as pilot (reg 61.080) is every capacity but the two that a person
  with no pilot licence cannot have: pilot in command under supervision, which
  needs one (reg 61.095(1)(a)), and co-pilot, as reg 61.112(1) authorises them
  to pilot an aircraft only in flight training, on a flight test or solo under
  supervision. Dual flight is, of these, the entries with dual instruction as
  the capacity, and solo flight time those whose pilot was the sole occupant.
  **Known limit:** a touring motor glider operated under Part 91 is an aeroplane
  for Part 61 (reg 61.025), but `classify` puts every glider in the registered
  sailplane category, so its time is not counted, nor is a flight test in one:
  the cautious error.
- **What the pilot records as met** (`recordable_requirements`) does not expire.
  General English language proficiency is dated the day the whole requirement
  was met, not the day of a test: an assessment by CASA or an examiner (reg
  61.265(1)(a)), or the day the head of operations of a Part 141 or 142
  operator, or an instructor they authorise, was satisfied of sufficient
  proficiency after one of the tests in the Part 61 Manual of Standards (reg
  61.265(1)(b), (2)). The requirement's description is shorter, in the owner's
  words (au-casa#189).
- **The flight test** (reg 61.475(2)(c), (3)) is one on a flight in an
  aeroplane, passed for a recreational pilot licence, whatever else it was for.
  A failure ends no pass, unlike a student pilot's checks: that was decided for
  those alone. While none is passed, its note says that a test in a simulator
  isn't counted and to be eligible on the day of the test (regs 61.235 and
  61.240); after that it has no note, unless the dates disagree (au-casa#189).
  One dated before the 16th birthday, or before the day recorded for the
  examination or general English, still meets the row, and its note names the
  dates that don't agree (regs 61.235 and 61.240), as the records can't tell a
  test held too early from a mistyped date (the architect, on au-casa#187). The
  same day raises nothing. The note is about the last test that counts, so a
  later one with no such doubt settles it. The hours by the day of the test are
  not worked out. Its `answers` say only that it is a flight test, as the
  licence is stored with its outcome, so a host that finds assessments by them
  finds a flight test for another licence too.

A requirement's id is its regulation (the first, where it gives two:
`61.160(b)(iii)` for general English) and, for a requirement of one category of
aircraft, `|` and the category's id (`61.475(2)(d)|aeroplane`): another
category's licence has the same regulation, and the kernel has one id mean one
result. The ids of what the pilot records are in "Term ids".

`records_cannot_show` is in the owner's words, and gives the completed flight
training (reg 61.475(2)(b)), a requirement for grant with no row. The rule for a
requirement's note, above, is for these too. Left out: other categories, and
recognition of a sport aviation body's pilot certificate (reg 61.480).

## Medicals

`medicals` (au-casa#155, logbook-shared-kernel#67) lists, as the owner
decided on the issue, the class 1 and class 2 medical certificates (Part
67, reg 67.205), as Annex 1's classes 1 and 2, each named as Part 61 names it
("class 1 medical certificate", reg 61.415(1)(a); "class 2 medical
certificate", reg 61.415(2)) and asking for its printed expiry date alone; and
the class 5 medical self-declaration (au-casa#193; see "The class 5", below).
Not listed yet: the Basic Class 2 (CASA EX11/25, repealed at the end of 31
January 2028), the recreational aviation medical practitioner's certificate
(reg 61.405), the medical exemption (reg 61.040) and the overseas medical
certificate (reg 61.300); the class 3 is for air traffic controllers. A pilot
who holds only one of those sees no privilege allowed, the cautious error.

`medical_in_force` holds a class 1 or class 2 medical certificate in force on
any day up to and including its printed expiry date: it "remains in force for
the period set out in the certificate" (reg 67.205(2), (3)), and a current
one is one in force (reg 61.010, "current"). An extension (regs 67.215,
67.220) is recorded as the new expiry date. No step-down from class 1 to class
2 was found in Part 67, so neither the privilege nor the date of birth is
read. Part 67 is not in pilot-logbook's `docs/part61/`: its readings are
from that repository's `docs/medical-certificates-by-authority.md`.

`medical_last_day_in_force` gives the last of those days, and
`medical_in_force` is worked out from it, so that the two cannot disagree.

Every privilege lists a class 1 or a class 2, any one of them (regs
61.405(1)(a), 61.410(1)(a)), and the privileges are not split by operation
(the owner, on au-casa#154): a commercial, multi-crew or air transport pilot
licence holder needs a class 1 (reg 61.415(1)), and a class 2 is enough only
for a commercial or air transport pilot licence holder in an activity a
private pilot licence would authorise (reg 61.415(2)). So `medical_cautions`
(logbook-shared-kernel 0.18, `logbook::medicals`) gives one caution, in
CASA's words, when the titles held (any category rating, the gyroplane's included) include a commercial or air transport
pilot licence's and a class 2 is in force on `on` with no class 1: "To exercise
your CPL's other privileges, you need a class 1 medical certificate. Your class
2 medical certificate covers only what a private pilot licence would
authorise.", naming "ATPL" when both licences are held. The text does not
cite its regulation: the caution's `regulation` field (`61.415(2)`) does, once,
and a host shows the two together as it does a licence problem's, before the
text's last full stop (au-casa#173), so the sentence the field supports, the
class 2 one, comes last. A text that comes with a `regulation` field leaves
that regulation out of its words and ends with the sentence that regulation
supports, so that a host adds it once, in the right place (a cross-reference to another regulation, as
in a requirement's description, is part of the sentence and stays). Which
medicals count is `medical_in_force`'s rule (CASA's own, up to the printed
expiry), applied to every medical the host passes; the date of birth is not
read. Not handled: a recreational aviation medical practitioner's certificate
(reg 61.415(3)), until it is listed as a medical; a medical exemption (reg
61.415(1)(b)), as exemptions are not listed as medicals; the multi-crew pilot
licence alone (au-casa#159), whose need for a class 1 is shown through the
privileges, not by this caution.

**The exception (au-casa#159):** a privilege that only the multi-crew pilot
licence grants, in the privilege's category, lists a class 1 alone
(`class_1_only`): reg 61.415(1) has it need a class 1, and a class 2 serves
only a holder of a commercial or air transport pilot licence (reg 61.415(2))
or a private or recreational pilot licence (regs 61.405, 61.410) for what
that licence grants. The category is the aeroplane's for the VFR privileges
and the privilege's own for the IFR. The recreational pilot licence grants
nothing at night, under the IFR or in a multi-engine aeroplane (regs 61.460,
61.975(1)(a), 61.885(1)(a)), so with it those privileges still list a class 1
alone. It is the privileges that name the medicals that satisfy them, and
`medical_in_force` is given a medical and a privilege, not the licences held,
so the rule is in `privileges_for` (`Held::medicals_in`), not in
`medical_in_force`. **Known gap:** which rating grants a privilege within a licence is not read,
so a private or commercial pilot licence held with the multi-crew pilot
licence but without a night VFR or instrument rating still counts as granting
the night privilege, which only the multi-crew pilot licence then grants (reg
61.375(8)(a)(ii)), and it lists a class 2.

**The class 5 (au-casa#193):** CASA's "record of class 5 medical
self-declaration" is used through an exemption, CASA EX01/24 (F2024L00136,
read on the Federal Register of Legislation on 26 December 2026), whose
sections these are:

- **Its days.** In force before its renewal date, that day not included (ss
  7(1)(c), 8(1)(c), 25(1)(c), 26(1)(c)), and only while the exemption is: from 9
  February 2024 to the end of 8 February 2027 (s 2), that day included, whatever
  the renewal date. The end of a day is by the legal time where the flight is
  (Acts Interpretation Act 1901, s 37; Legislation Act 2003, s 13(1)(a)), so
  the host asks about the flight's local day. After it, a class 5 isn't counted
  until a replacement is registered (the owner, on au-casa#179); the day is
  `CLASS_5_LAST_DAY`, for au-casa#192 to change, and the texts a pilot reads are
  written from it; its comment names the documentation to change by hand.
- **Its limits** (ss 28(1), 28(2), 28(3) and 10) are one text for the pilot, in
  the owner's words (au-casa#193), the same for a licence holder and a student
  pilot. Before them, as no other pilot lifts it, is what it is for: the
  privileges of a private or recreational pilot licence in a single-pilot
  operation (ss 25(1), 26(1)), or a student pilot's solo flight (ss 7(1), 8(1)),
  with no passengers (reg 61.113(2)). Another pilot at the controls lifts the
  limits only for a holder using the licence (s 28(3)), never for a student
  pilot (s 10) or on a flight test (s 20). It also says to carry a copy of the
  record (ss 14(1), 32(1)) and when it ends. For the rest it points to the
  exemption, as the owner decided: flight tests (ss 15, 16, 20), correcting
  lenses (ss 13, 23, 31), and when to surrender the record (ss 11, 21, 29).
- **Which privileges list it.** Those by day under the VFR, where a private or
  recreational pilot licence is itself held in the aeroplane category (ss 25,
  26), the recreational one in no multi-engine aeroplane, as it does not
  authorise that (reg 61.460). Not at night or under the IFR, which another
  pilot at the controls can make lawful (s 28(3)), a fact of the flight that no
  privilege considers; nor on a commercial, multi-crew or air transport pilot
  licence alone (the owner, on au-casa#179). It counts for a student pilot's solo flight (ss 7, 8).
- **The caution** above is the same beside a class 5, which does nothing for a
  commercial or air transport pilot licence, and is not given for a class 5
  alone.
- **Known limits:** nothing checks whether a flight keeps to its limits. Having
  to surrender the record, which ends the exemption (ss 11(2), 29(2)), and
  impairment (ss 12, 30) are not recorded (pilot-logbook#370). The least age of
  16 (s 5) is CASA's to check when it gives the record. The day CASA gave the
  record is not asked for, so a day before it reads as in force. An applicant's
  flight test on one (ss 15, 16) is not checked, as no medical is for a test.

A medical's id is its name, Part 61's or its exemption's, in lower case joined
by `-` (`class-1-medical-certificate`, `class-2-medical-certificate`,
`class-5-medical-self-declaration`), and a host
keeps it, so changing one is breaking.

## Term ids

`Casa::classify`, `Casa::ratings_and_endorsements` and `Casa::totals` give
each term a logbook-shared-kernel `TermId`, which a host may keep (pilot-logbook stores them), so once
released an id does not change; a name may. Each is mapped by hand
(`category_id` and `class_id` in `logbook`, `DesignFeature::id`; a test
holds the first two to the stored names):

- A category's is its stored name, as a requirement of reg 61.870(3) has it
  (`aeroplane`, `powered-lift`, `registered-sailplane`).
- A class's is its stored name, as a flight review's requirement has it
  (`single-engine-aeroplane`), but for the airship class, `airship-class`,
  since `airship` is the category's.
- A design feature's is pilot-logbook's stored spelling of it
  (`tailwheel-undercarriage`, `floatplane` for an aeroplane's float
  alighting gear, `float-alighting-gear` for a helicopter's,
  `gas-turbine-engine`).
- A rating or endorsement that `classify` requires has the same term in
  `ratings_and_endorsements`, so a host matches a held one by equal ids. An
  aircraft class rating has an id of its own, so that no id names two
  things (the owner, on au-casa#100): its class's id followed by
  `-class-rating` (`single-engine-aeroplane-class-rating`), but for the
  airship class rating, `airship-class-rating`, as the airship class's id
  already ends in `-class`. Its name is Part 61's for the rating
  ("single-engine aeroplane class rating"); the class's own term in
  `counts_as` and the totals keeps the class's id and name. A design
  feature endorsement has its design feature's id. A test holds that no
  listed id is a class's or a category's. An operational rating's id, and an
  instrument endorsement's (table 61.890, au-casa#106), and the pilot
  instructor ratings' and the flight examiner rating's (au-casa#128), is its Part 61 name
  in lower case joined by `-` (`instrument-rating`, `private-instrument-rating`,
  `night-vfr-rating`, `flight-instructor-rating`,
  `single-engine-aeroplane-instrument-endorsement`,
  `iap-2d-instrument-endorsement`). A test lists them all.
- A title of licence's (`licence_titles`, in `logbook::licence_titles`) is
  its licence's name and its category rating's, joined by `-`, which is how
  pilot-logbook spells a stored title's pair, so its own titles read without
  a migration (`recreational-aeroplane`, `private-gyroplane`;
  `air-transport-aeroplane`, `multi-crew-aeroplane`; `glider` alone, as it has
  no category rating). The category's is `category_id`'s. A host stores the
  ids of the national titles, so they do not change; a test lists them all.
- A total that is a category's or a class's time has that term's id; the
  others are `simulated-flight-time`, `solo-flight-time` and
  `cross-country-flight-time`.
- An approach type's (`approach_types`) is its Part 61 name in lower case
  joined by `-`: `dme-or-gnss-arrival-procedure`, named "DME or GNSS arrival procedure"
  (the owner, on au-casa#153: Part 61's term exactly, with no "approach"
  added, as a host shows it among the approach types). A host
  stores it on an entry's approach, so it does not change.
- What the pilot records as met (`recordable_requirements`, in
  `logbook::requirements_for_grant`): an examination's is its title of licence's
  id and `-aeronautical-knowledge-examination`
  (`recreational-aeroplane-aeronautical-knowledge-examination`), and general
  English's its name in lower case joined by `-`
  (`general-english-language-proficiency`). A host stores them with the dates,
  and one that is not listed is ignored, so they do not change.

The training kernel's ids (`training`) are kept by a host as well, in every
enrolment and training record:

- An assessment type's is its name in AC 61-09 1.2 in lower case joined by
  `-` (`formative-assessment`, `diagnostic-assessment`,
  `summative-assessment`).
- A sample syllabus's course's is kept by hand in `training::COURSE_IDS`,
  one row for each syllabus version: CASA's sample, version-free, and the
  same across the sample's versions (`casa-sample-rpl-a-part-141`, the owner,
  on au-casa#170). A school's own courses are to come from its data
  repository, under ids it chooses.

## Reading Part 61 for licences and category ratings

Division 61.L.2 does not list which aircraft category ratings each licence can
carry. Reg 61.730 grants a category rating on meeting the requirements for
"the pilot licence with the aircraft category rating", so the pairs are those
each licence's Subpart (61.H to 61.K) gives aeronautical experience
requirements for. A pair cites those requirements and, for the multi-crew
and air transport pilot licences, also the privileges regulation that names
the category (regs 61.635 and 61.665). Some pairs appear only in the
requirements for applicants who have not completed an integrated training
course (Divisions 61.H.3 and 61.I.3); CASA still issues them. The glider pilot licence is a flight crew licence but not a pilot
licence (reg 61.010), and a glider is not a category of aircraft (reg 61.015),
so it carries no category rating (Subpart 61.Z).

The recreational pilot licence is the exception to reading the pairs from
the regulations: reg 61.475 grants it with "the associated aircraft category
rating", naming none. Its pairs are those the Part 61 Manual of Standards has
standards for (Schedule 1, Section G, Appendices G.1 to G.3: aeroplane,
helicopter and gyroplane), each cited with reg 61.475. Appendix G.4, the
airship, is reserved, and there is no appendix for a powered-lift aircraft
(decided on issue #15).

**One part of `aircraft` is not national, and is not here.** `AircraftDescription`
and the `designator -> description` table (Layer A) are the same for any
country, so they live in
[aircraft-type-descriptions](https://github.com/Open-Aviation-Solutions/aircraft-type-descriptions)
(au-casa#7), which this crate depends on by a compatible range (see above). It
is the vocabulary for aircraft facts shared by the country crates, as the
kernel is for `AircraftType` and `LicenceTitle`, so au-casa does not wrap,
redefine or re-export its types (`AircraftDescription`, `AirframeKind`,
`EngineType` and `Confidence`): a consumer names them from that crate. Only Layer B, the derivation to CASA category/class/design
features, is regulatory interpretation, and it is what stays here. A type is
added to the table there, not here; a type the table lacks is
classified from the description the host gives for it until it is.

## Conventions

- **Stateless capabilities only.** This package provides pure derivation
  functions and value objects — no repository protocols, no persistence, no
  identity-keyed storage. Per the Dependency Inversion Principle, storage of
  any consumer-specific data (e.g. the characteristics recorded for an
  aircraft) belongs
  to the consuming application that owns that data's lifecycle, not here —
  the same reasoning that kept repository protocols out of
  `icao-shared-kernel`.
- **No vendored ICAO-copyrighted data.** The table of types, and how it is
  sourced, is aircraft-type-descriptions' to say (and it sources US public
  domain data).
- **The MPL notice heads each file** in `src/`, `tests/`, the `Makefile`,
  `Cargo.toml` and `.github/workflows/` (the licence's Exhibit A, in that
  file's comment syntax); `make license-add` adds it to each tracked file
  that has none (so `git add` a new file first). `make license-check`, part
  of `make check`, runs `addlicense -check` over the tracked files, which
  fails on a Rust, TOML or YAML file with no licence header, though it does
  not check that the header is the MPL's wording. Neither covers the
  `Makefile`, which addlicense does not recognise.
- **Regulatory terms only**: names and terminology must be verifiable against
  CASA Part 61 (or the specific regulation cited).
- **Discuss before implementing**: a design decision is discussed in an issue
  first, and the issue records what was decided. `tasks/archived/` holds the
  earlier design notes (`NNNN-*.md`), kept as history; tasks `0001` and `0002`
  cite tasks of the earlier Python kernel that are not published.

## Releasing

Released to crates.io as the kernel is, from `main` only. Bump `version` in
`Cargo.toml` in a pull request, and merge it: that is the release. On each
push to `main`, the Release workflow (`.github/workflows/release.yml`) asks
crates.io whether `Cargo.toml`'s version is there yet. When it is not, it runs
`make check`, publishes it through trusted publishing (no crates.io token is
kept in the repository), and tags the commit `v<version>`. Don't push version
tags by hand: nothing runs on them.

Only `main` can release. The publishing job runs in the `release` environment,
which GitHub allows only on `main`, and crates.io's trusted publisher accepts
only that environment; `main` changes only through a pull request with CI
passing.

CASA's information on an entry and on an assessment (`EntryInformation`,
`AssessmentInformation`) are stored formats: a host stores them in its
records, though it cannot read them (see above). A change to either, to a
key, a spelling, or what an answer means, is breaking: it bumps that format's
`VERSION`, is released as a breaking release, and ships with a migration of
the data repository's stored information.

The migration is in two parts (decided on au-casa#60, and kept on #68). au-casa
ships a public, tested function that rewrites one record's stored
information from the previous version to the new one, taking and returning
the kernel's `AuthoritySpecificInformation`, so that it needs no reader to be
public. It refuses, with the reason, what it cannot rewrite without
guessing, so that the pilot fills it in by hand. `migrate_information`
gives `Ok(None)` for information already of the new version, on the version
alone, so the migration can be run again. It knows the format, and nothing
of where a host keeps its records. The page runs it on the pilot's
confirmation (pilot-logbook#247), reading older records through it and
rewriting them then, with no data repository branch.

`Casa` offers the migration through the kernel's
`LicensingAuthority::migrate_information` (au-casa#88, in 0.11.1), for an
entry and for an assessment, and refuses by the kernel's kinds: newer than the
current version, older than every migration kept (version 0 of an entry; any
version before 2 of an assessment, as none is kept) and not readable
(information with no version, that is not an object, of version 1 or 2 of an
entry or version 2, 3 or 4 of an assessment that does not read). Version 1 or 2
of an entry is refused as needing an answer (`MigrationRefused::NeedsAnswer`)
when it counts any DME or GNSS arrival. Version 2 or 3
of an assessment is refused as needing an answer
(`MigrationRefused::NeedsAnswer`) when it is a flight test whose purposes
include `instrument_endorsement`, which is to be replaced by a purpose for
each instrument endorsement the test was for, or when its purposes include
an aircraft category rating without `licence_level`. Version 3 of an
entry or version 5 of an assessment gives `Ok(None)` on its version alone, without its answers read (`Ok(None)` is not a
check of them, which is `problems_for`'s: the owner's decision on
logbook-shared-kernel#45).

The migrations so far are `entry_information::migrate_to_version_3`
(au-casa#153), from version 1 or 2 of the information on an entry to version
3, which removed `dme_or_gnss_arrivals`: it restamps the version and keeps
every answer but the count, which it removes when it is absent, `null` or 0,
and refuses a positive count as needing an answer, naming the key, so that
the host shows it and no count is dropped without a word (the decision on
au-casa#153 named `Unreadable`, but a host takes that for damaged information
and leaves the entry out without showing why, which is the silent loss the
decision was to prevent), since version 3 records each arrival as an
approach of CASA's type, which a migration of the information cannot add (the
owner, on au-casa#153: pilot-logbook converts none, as the owner's logbook
stores no count, so the host reads no key of CASA's, and au-casa#68 has no
exception). Version 1, which version 2 only added `cross_country_flight` to,
goes straight to version 3; its migration to version 2 was
`entry_information::migrate_from_version_1` (au-casa#86, public in 0.10.0 to
0.11.1 as `logbook::migrate_entry_information_from_version_1`, crate-private
from 0.12.0), which this one replaces. `assessment_information::migrate_from_version_2` (au-casa#131)
rewrites the information on an assessment from version 2 to version 3,
which asks what a flight review was for: a flight review's outcome is moved
to the class rating of its entry's aircraft (`flight_review_ratings`), so
that it is taken as a class rating review only, and counts for no night VFR
rating review until the pilot says otherwise (the owner's decision); one
with no outcome, or whose aircraft is in no class, is restamped with no
ratings, for the pilot to answer, and counts for nothing until then, as
nothing else is guessed. Every other answer and check is kept. An
assessment's migration reads the real entry it names, so the host passes
that entry, not a stand-in. `assessment_information::migrate_from_version_3`
(au-casa#123, au-casa#141) rewrites it from version 3 to version 4, which
added `licence_level` and replaced the one purpose `instrument_endorsement`
with a purpose for each instrument endorsement of table 61.890: it restamps
the version and keeps every answer but a `licence_level` where it does not
apply, and the purpose `instrument_endorsement` on a check that is not a
flight test, which are dropped; and it refuses a flight test whose purposes
include `instrument_endorsement`, or an aircraft category rating without
`licence_level`, as only the pilot can say which endorsements or which
licence (the owner's decisions on au-casa#123 and au-casa#141). `assessment_information::migrate_from_version_4` (au-casa#177) only restamps
version 4 as version 5, with every answer kept, as version 5 added two check
types and `solo_flight_kind`, and changed what no answer means; what it added
is refused as not readable at an older version. Versions 2 and 3 go through
each version to version 5, one step after the other. Version 3's refusal
is the kernel's `MigrationRefused::NeedsAnswer` (logbook-shared-kernel
0.15.0), whose message says what to replace or add, under which key, and
lists the spellings it takes; the pilot changes the stored information as it
stands, still at its old version, so versions 2 and 3 are read with
`licence_level`, and the answer is kept on the way. No key for which
instrument endorsement is read at version 2 or 3: none was ever stored (the
owner, on au-casa#141). pilot-logbook cannot yet rewrite a migrated assessment's information,
so it cannot take up a release with this migration until
Open-Aviation-Solutions/pilot-logbook#299 is done. An earlier one, `AssessmentInformation::migrate_from_version_1`
(run by pilot-logbook#206's `make migrate-assessment-purposes`), was removed
in 0.7.0: it was written over the typed reader, which is no longer public, and
the data repository was past it. It is in the history before 0.7.0.

While on `0.x`, a breaking release bumps the minor version (`0.2.0`) and a
compatible one the patch, as the kernel's do (decided on au-casa#24).
Breaking includes a change to the API; a change to the Part 61 reading
that changes an existing designator's category, class or design features, or
a title of licence's Part 61 term; and a requirement added or removed, or a
change to what makes an existing one current. Consumers take au-casa by a
caret range on the current minor (such as `^0.14.0`), so a `cargo update` takes up patches but not a breaking release,
which they move to on purpose.

## Commands

```sh
make test           # cargo test, with and without the logbook and training features
make lint           # cargo clippy -- -D warnings, with and without them
make fmt            # cargo fmt
make license-add    # add the MPL notice where a tracked file has none
make license-check  # addlicense -check over the tracked files
make check          # lint + fmt check + licence headers + test
```
