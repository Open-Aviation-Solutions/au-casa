// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's rules for a pilot's logbook, through logbook-shared-kernel's
//! [`LicensingAuthority`], and CASA's information on an entry and on an
//! assessment.
//!
//! It says which entries count, what an aircraft type counts as, which
//! requirements it checks and the pilot's currency against them, CASA's own
//! totals, the questions CASA asks about an entry and an assessment, and
//! the problems with the answers.
//!
//! CASA's information on an entry and on an assessment is not exported: a
//! host reads it through [`LicensingAuthority`], and these keep it so, with
//! the migration of stored information
//! ([`LicensingAuthority::migrate_information`]).
//!
//! ```compile_fail
//! use au_casa::logbook::EntryInformation;
//! ```
//!
//! ```compile_fail
//! use au_casa::logbook::AssessmentInformation;
//! ```

mod approach_types;
mod assessment_information;
mod currency;
mod entry_information;
mod grants;
mod guards;
mod licence_titles;
mod medicals;
mod privileges;
mod questions;
mod ratings_and_endorsements;
mod requirements_for_grant;
mod stored;
mod student_pilot;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod totals;

pub(crate) use assessment_information::{
    AssessedPurpose, AssessmentInformation, CheckOutcome, CheckPurpose, CheckType, PurposeKind,
};
use entry_information::EntryMigrationError;
pub(crate) use entry_information::{EntryInformation, SupervisionRoute};

use std::collections::BTreeSet;

use icao_shared_kernel::{Capacity, MinimumAges};
use logbook_shared_kernel::{
    AircraftCharacteristic, AircraftDescription, Assessment, AuthorityId,
    AuthoritySpecificInformation, AuthorityTotal, Classification, Condition, CurrencyResult,
    DateRange, Entry, EntryField, Expiry, Grant, HeldMedical, LicenceProblem, LicenceTitleId,
    LicenceTitleTerm, LicensingAuthority, Logbook, MedicalCaution, MedicalTerm, MigrationRefused,
    Privilege, PrivilegeId, Problem, ProblemAt, ProblemKind, Questions, RatingRequirement, Record,
    RecordableRequirement, ReferenceNumberTerm, Requirement, RequirementId, RequirementMet,
    RequirementsForGrant, StudentPilotPrivilege, Subject, Term, TermId,
};
use time::Date;

use ratings_and_endorsements::{class_rating_requirement, design_feature_endorsement};

use crate::aircraft::{
    classify, design_features, lacks_water_alighting_gear, AircraftCategory, AircraftClassRating,
};

/// CASA's rules, as the logbook calls them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Casa {
    id: AuthorityId,
}

impl Casa {
    pub fn new() -> Self {
        Self { id: casa() }
    }
}

pub(crate) use crate::casa;

/// CASA's information on an entry, read as it is stored, without the
/// answers to questions that do not apply to the entry, so that no check
/// counts an answer to a question that no longer applies, however the record
/// was saved; `None` when the entry has none, or has information that cannot
/// be read as stored, those answers and all.
pub(crate) fn information(entry: &Entry) -> Option<EntryInformation> {
    let record = Record::Entry(entry);
    let stored = record.information_for(&casa())?;
    EntryInformation::read(stored).ok()?;
    let mut applicable = stored.clone();
    questions::ENTRY.retain_applicable_answers_for(record, &mut applicable);
    // Removing answers from information that reads leaves information that
    // reads.
    EntryInformation::read(&applicable).ok()
}

/// CASA's information on an assessment, read as it is stored, without the
/// answers to questions that do not apply to it (a flight test's or a
/// flight review's own outcome, another check's purposes or ratings, a
/// `licence_level` whose purpose is gone), as for an entry; `None` when the
/// assessment has none, or has information that cannot be read as stored.
/// `entry` is the entry the assessment names.
pub(crate) fn assessment_information(
    assessment: &Assessment,
    entry: &Entry,
) -> Option<AssessmentInformation> {
    let record = Record::Assessment { assessment, entry };
    let stored = record.information_for(&casa())?;
    AssessmentInformation::read(stored).ok()?;
    // Removing answers from information that reads leaves information that
    // reads.
    AssessmentInformation::read(&assessment_information::applicable(stored, record)).ok()
}

/// CASA's information on an assessment, read as it is stored, with every
/// answer, for an assessment whose entry is not at hand; `None` as for
/// [`assessment_information`]. A question on an assessment applies by its
/// other answers only, never by its entry, so the answers that do not apply
/// are a flight test's or a flight review's own outcome, another check's
/// purposes or ratings, and a `licence_level` whose purpose is gone. A reader of those keys must check the purposes as
/// well as the check type.
pub(crate) fn stored_assessment_information(
    assessment: &Assessment,
) -> Option<AssessmentInformation> {
    AssessmentInformation::read(assessment.authority_information.get(&casa())?).ok()
}

impl Default for Casa {
    fn default() -> Self {
        Self::new()
    }
}

impl LicensingAuthority for Casa {
    /// `AU-CASA`.
    fn id(&self) -> &AuthorityId {
        &self.id
    }

    /// A flight counts. A session counts only when CASA's information on it
    /// says it was in an "approved flight simulation training device" (reg
    /// 61.010); a session with no information, or with information that
    /// cannot be read, does not.
    fn counts(&self, entry: &Entry) -> bool {
        match entry.subject() {
            Subject::Flight { .. } => true,
            Subject::Session { .. } => information(entry)
                .is_some_and(|information| information.approved_fstd == Some(true)),
        }
    }

    /// The category (reg 61.015, or reg 61.007(2) for a registered
    /// sailplane), and the class (reg 61.020) where there is one, in that
    /// order; and what it requires: the class's aircraft class rating (reg
    /// 61.735) where there is a class, and then the design feature
    /// endorsement for each of its design features that requires one (reg
    /// 61.755), in its order for the category. Each is in Part 61's words,
    /// with a stable id, and each required is one of
    /// [`ratings_and_endorsements`](LicensingAuthority::ratings_and_endorsements),
    /// under the same id. A class rating's id is its own, not its class's.
    /// A single-engine aeroplane's class rating requirement is met by either
    /// aeroplane class rating, the single-engine one named first (reg
    /// 61.375(4)); every other requirement has the one term. Each requirement is a [`RatingRequirement`], met by holding any one of
    /// its terms.
    ///
    /// A multi-engine aeroplane with centre-line thrust recorded is in the
    /// single-engine class (reg 61.020(2)(a)). The caller passes the
    /// characteristics: a flight's, or, for a session, the
    /// `Simulated::characteristics` of the configuration its device
    /// represented. Gas turbine engine is read from the description; every
    /// other design feature from the characteristic recorded for it. A seaplane or amphibian with neither
    /// float alighting gear nor a floating hull recorded is cautioned to
    /// record the one it has, and nothing is required for either: nothing
    /// is implied from the description.
    fn classify(
        &self,
        aircraft: &AircraftDescription,
        characteristics: &BTreeSet<AircraftCharacteristic>,
    ) -> Option<Classification> {
        let (category, class) = classify(*aircraft, characteristics);
        let mut counts_as = vec![term(category_id(category), category.to_string())];
        counts_as.extend(class.map(|class| term(class_id(class), class_name(class))));
        // TODO(#101): type ratings are not required yet, so a multi-engine
        // helicopter or gyroplane, which has no class, requires no rating.
        let requires = class
            .map(class_rating_requirement)
            .into_iter()
            .chain(
                design_features(category, *aircraft, characteristics)
                    .into_iter()
                    .map(design_feature_endorsement)
                    .map(|term| RatingRequirement { any_of: vec![term] }),
            )
            .collect();
        let cautions = lacks_water_alighting_gear(*aircraft, characteristics)
            .then(|| {
                "It operates on water: record whether it has float alighting gear or a \
                 floating hull, as each requires its own design feature endorsement \
                 (reg 61.755(2)(g), (h))"
                    .to_owned()
            })
            .into_iter()
            .collect();
        Some(Classification {
            counts_as,
            requires,
            cautions,
        })
    }

    /// Annex 1's titles CASA issues, each under its Part 61 name (every one
    /// but the free balloon licence, which CASA does not issue), and the five
    /// national titles, each with its licence's minimum age (regs 61.475(1),
    /// 61.515(1) and 61.580(1)). Each has a stable id. They are in the order a
    /// pilot looks for them: by category (aeroplane, helicopter, gyroplane,
    /// powered-lift aircraft, airship), in each from the recreational to the
    /// air transport pilot licence, and then the glider pilot licence.
    fn licence_titles(&self) -> Vec<LicenceTitleTerm> {
        licence_titles::licence_titles()
    }

    /// The aircraft class ratings, one for each class of reg 61.020(1), the
    /// design feature endorsements, one for each design feature of reg
    /// 61.755, the instrument rating (reg 61.855) and its instrument
    /// endorsements (table 61.890), the private instrument rating (reg
    /// 61.910) and the night VFR rating (reg 61.955), and the flight instructor, simulator
    /// instructor and flight examiner ratings (Subparts 61.T and 61.U), in
    /// that order. Each is
    /// in Part 61's words, with a stable id.
    ///
    /// Not yet every one CASA issues, as the kernel asks: the other
    /// operational ratings, the endorsements other than the design feature
    /// and instrument endorsements, and the type ratings (#101) are not
    /// listed yet.
    fn ratings_and_endorsements(&self) -> Vec<Term> {
        ratings_and_endorsements::ratings_and_endorsements()
    }

    /// The aircraft class ratings of the title's category, those its holder
    /// can be granted (reg 61.750): for an aeroplane title, the single-engine
    /// and the multi-engine one, but only the single-engine one for the
    /// recreational pilot licence (reg 61.750(2)); one for any other category
    /// rating; none for the glider pilot licence.
    fn class_ratings_for(&self, title: &LicenceTitleId) -> Vec<TermId> {
        ratings_and_endorsements::class_ratings_for(title)
    }

    /// A refusal at the instrument rating for each part of table 61.890 that
    /// has none of its instrument endorsements held with it (reg
    /// 61.885(1)(b)(i) and (ii)), reported at the rating the missing
    /// endorsement is required for, whose `report_leaves_out` names what the
    /// report leaves out until the endorsement is recorded; and a warning at a pilot licence's title
    /// for each category with class ratings (reg 61.020(1)) in which none of
    /// that category's class ratings is held (reg 61.375(3)).
    fn licence_problems(
        &self,
        titles: &[LicenceTitleId],
        ratings_and_endorsements: &[TermId],
    ) -> Vec<LicenceProblem> {
        ratings_and_endorsements::licence_problems(titles, ratings_and_endorsements)
    }

    /// One caution when the holder of a commercial or air transport pilot
    /// licence has a class 2 medical certificate in force on `on` and no
    /// class 1 (regs 61.415(1), (2)), naming the air transport pilot licence
    /// when both are held. The date of birth is not read. See
    /// `logbook::medicals`.
    fn medical_cautions(
        &self,
        titles: &[LicenceTitleId],
        medicals: &[HeldMedical],
        on: Date,
        date_of_birth: Date,
    ) -> Vec<MedicalCaution> {
        let _ = date_of_birth;
        medicals::medical_cautions(titles, medicals, on)
    }

    /// For a flight test, each purpose passed gives its grant, in the order
    /// of the purposes, each once: a pilot licence, its title for the
    /// category of the flight's aircraft, as `licence_titles` lists it
    /// (`private-aeroplane`); an aircraft category rating for an existing
    /// pilot licence (reg 61.730(3)), the title of the licence
    /// `licence_level` names in the category the purpose names, whatever the
    /// aircraft's (the owner, on au-casa#115); an aircraft class rating, its
    /// rating; the instrument rating, the private instrument rating, the
    /// night VFR rating and the examiner rating, their ratings (the
    /// examiner rating's being the flight examiner rating, the only one of
    /// reg 61.010's two listed, the owner on au-casa#115); and an
    /// instrument endorsement, the endorsement of table 61.890 it is for.
    /// Nothing where CASA lists no such title (a multi-crew pilot licence in
    /// a helicopter), for the other operational ratings (not listed yet, and
    /// the instructor rating is reg 61.010's term for more than one listed
    /// rating, so it names none), for a category rating whose required
    /// `licence_level` is missing, for a failed
    /// purpose or any other check, or for an assessment whose information
    /// `problems_for` refuses or that has none.
    ///
    /// The aircraft's category is read from the entry, as `problems_for`
    /// reads it, and `classification` is not read. `problems_for` refuses an
    /// assessment whose aircraft can't be placed in a category (reg 61.015),
    /// so such a test grants nothing at all, not only its licence's title.
    ///
    /// The grants alone can leave a licence that `licence_problems` refuses:
    /// a passed instrument rating test grants the rating and only the
    /// instrument endorsements recorded as passed among its purposes, where
    /// reg 61.885(1)(b) needs one of Part 1 and one of Part 2 of table 61.890
    /// with it, so a test recorded without one of each, or with one failed,
    /// leaves the rating without it. That refusal tells the pilot which is
    /// missing (the owner, on au-casa#115).
    fn grants_from(
        &self,
        assessment: &Assessment,
        entry: &Entry,
        classification: Option<&Classification>,
    ) -> Vec<Grant> {
        let _ = classification;
        grants::grants_from(self, assessment, entry)
    }

    /// Annex 1's, as CASA's are the same (regs 61.515(1), 61.580(1),
    /// 61.655(1), 61.700(1) and 61.1540(1)).
    fn minimum_ages(&self) -> MinimumAges {
        licence_titles::minimum_ages()
    }

    /// The class 1 and class 2 medical certificates (reg 67.205), as Annex
    /// 1's classes 1 and 2, in Part 61's words (reg 61.415), each with its
    /// printed expiry date; and the class 5 medical self-declaration (CASA
    /// EX01/24), a national medical with its renewal date and where its limits are, a
    /// text for the pilot that nothing checks a flight against. Not yet every
    /// medical CASA issues or accepts: see `logbook::medicals`.
    fn medicals(&self) -> Vec<MedicalTerm> {
        medicals::medicals()
    }

    /// "ARN", the aviation reference number (reg 61.113(1)(a); regs
    /// 61.1220(3)(a) and 61.1305(3)(a)). CASA's glossary has it "the number
    /// given to a pilot or engineer by CASA which appears on their
    /// licence", and its page on individual ARNs has a person apply for one
    /// in myCASA, and receive it by email, before holding any licence: a
    /// student pilot may fly solo only if they have an ARN (reg
    /// 61.113(1)(a)), so the help says both (au-casa#152). Where an existing
    /// ARN can be looked up is not on either page, so the help does not say.
    fn reference_number(&self) -> Option<ReferenceNumberTerm> {
        Some(ReferenceNumberTerm {
            label: "ARN".to_string(),
            help: "Your aviation reference number is printed on your CASA licence. If you \
                   don't have an ARN yet, apply for one in myCASA, and CASA emails it to you."
                .to_string(),
        })
    }

    /// The DME or GNSS arrival procedure (Table 61.935, item 20), which the checks of
    /// reg 61.870(2) to (4) count as an instrument approach operation: see
    /// `logbook::approach_types`.
    fn approach_types(&self) -> Vec<Term> {
        approach_types::approach_types()
    }

    /// A class 1 or class 2 medical certificate is on any day up to and
    /// including the printed expiry date (reg 67.205(2), (3)), whatever the
    /// privilege, as no step-down from class 1 to class 2 was found in Part
    /// 67. A class 5 medical self-declaration is on any day before its renewal
    /// date, that day not included (CASA EX01/24, ss 7(1)(c), 8(1)(c),
    /// 25(1)(c), 26(1)(c)), and only while the exemption it is used through is:
    /// on none before 9 February 2024 (s 2(a)) or after 8 February 2027 (s
    /// 2(b)); that the record had to be surrendered is not known. The date of
    /// birth is not read. A commercial operation's need for a class 1 (reg
    /// 61.415(1)) is given by `medical_cautions`, not here (au-casa#154). Which
    /// medicals a privilege accepts, so that one only the multi-crew pilot
    /// licence grants needs a class 1, is the privilege's own list
    /// (au-casa#159).
    fn medical_in_force(
        &self,
        held: &HeldMedical,
        privilege: &PrivilegeId,
        on: Date,
        date_of_birth: Date,
    ) -> bool {
        let _ = date_of_birth;
        medicals::medical_in_force(held, privilege, on)
    }

    /// A class 1 or class 2 medical certificate's printed expiry date, as
    /// `medical_in_force` counts that day too; and the earlier of the day
    /// before a class 5 medical self-declaration's renewal date and 8 February
    /// 2027. Each whether it is past or to come. None for a medical in force on
    /// no day up to `on`, as a class 5 is on none before 9 February 2024.
    /// Neither the privilege nor the date of birth is read.
    fn medical_last_day_in_force(
        &self,
        held: &HeldMedical,
        privilege: &PrivilegeId,
        on: Date,
        date_of_birth: Date,
    ) -> Option<Expiry> {
        let _ = (privilege, date_of_birth);
        medicals::last_day_in_force(held, on).map(Expiry::On)
    }

    /// Thirty-one: carrying a passenger by day and at night (reg 61.395(1),
    /// (2)) and night VFR recency (reg 61.965(a)), each a requirement for
    /// its take-offs and one for its landings, instrument recency (reg
    /// 61.870(2), (3) for each category of reg 61.015, (4) to (7), and reg
    /// 61.875), a flight review for each aeroplane class rating (reg
    /// 61.745), the night VFR rating's flight review in an aeroplane and in a
    /// multi-engine aeroplane (reg 61.970(1) and (2)), an instrument
    /// proficiency check for each category and for multi-engine aeroplanes
    /// and helicopters (reg 61.880), and what a test or check included (regs
    /// 61.860(2) and (3), 61.900(2)). Each has a stable id and a name in its
    /// regulation's words.
    fn requirements(&self) -> Vec<Requirement> {
        currency::requirements()
    }

    /// Those whose regulation applies to the holder of a title, rating or
    /// endorsement in `held`: carrying a passenger (reg 61.395) for a title
    /// with the aeroplane category rating, but at night (reg 61.395(2)) only
    /// for one authorised to fly at night: the night VFR rating or the
    /// instrument rating with an aeroplane instrument endorsement, or the
    /// multi-crew or air transport pilot licence with the aeroplane category
    /// rating (table 61.375 item 3, regs 61.865(1) and 61.375(8)), night VFR
    /// recency (reg 61.965) for the night VFR rating with such a title,
    /// instrument recency (regs 61.870(2), (6) and (7) and 61.875) and regs
    /// 61.860(2) and (3) for the instrument rating with an aircraft category
    /// or class instrument endorsement (Part 1 of table 61.890; reg
    /// 61.865(1)), reg 61.870(3) and the instrument proficiency checks for the
    /// instrument endorsements (table 61.890) in their category or
    /// multi-engine class, reg 61.870(4) for the IAP 2D, and regs 61.870(4),
    /// (5) and 61.900(2) for the IAP 3D instrument endorsement, each with a
    /// Part 1 one, a flight review for its aircraft class rating, and the
    /// night VFR rating's flight review (reg 61.970) for the night VFR rating
    /// with a title with the aeroplane category rating ((1)), and with the
    /// multi-engine aeroplane class rating as well ((2)); neither reg 61.965
    /// nor reg 61.970 for a pilot who flies at night on the licence: the
    /// holder of the air transport pilot licence with the aeroplane category
    /// rating (reg 61.375(8)(b)(ii)), or of the multi-crew pilot licence with
    /// it as the only aeroplane licence (reg 61.375(8)(a)(ii)).
    fn requirements_for(&self, held: &BTreeSet<TermId>) -> Vec<Requirement> {
        currency::requirements_for(held)
    }

    /// "By day under the VFR" for each class of aeroplane the pilot may fly
    /// (the single-engine class with either aeroplane class rating, reg
    /// 61.375(4)), or for the aeroplane category with an aeroplane licence
    /// and no class rating; "At night under the VFR" for each of those where
    /// night is authorised (the night VFR rating, the instrument rating with
    /// an aeroplane instrument endorsement, the multi-engine one in a
    /// multi-engine aeroplane, or the multi-crew or air transport pilot
    /// licence with the aeroplane category rating); and "Under the IFR" for
    /// each category with an instrument endorsement of Part 1 of table
    /// 61.890. The VFR privileges' parts are "As pilot in command or
    /// co-pilot" ("As co-pilot" where the only aeroplane licence is the
    /// multi-crew pilot licence, reg 61.635) and "Taking off and landing with
    /// a passenger" (reg 61.395); each "Under the IFR" part is an operation
    /// with requirements of its own. Each part rests only on requirements
    /// that apply to what is held, and one whose own requirement does not
    /// apply is left out (au-casa#129). Each privilege's id is its flight
    /// rules', `|` and its aircraft term's id (`by-day-under-the-vfr|single-engine-aeroplane`,
    /// `under-the-ifr|aeroplane`). Each lists a class 1 and a class 2 medical
    /// certificate, but a class 1 alone where only the multi-crew pilot licence
    /// grants it; one by day under the VFR lists a class 5 medical
    /// self-declaration too, where a private or recreational pilot licence
    /// grants it (au-casa#193).
    fn privileges_for(&self, held: &BTreeSet<TermId>) -> Vec<Privilege> {
        privileges::privileges_for(held)
    }

    /// "Solo flight as a student pilot" (reg 61.112(1)), for a person who
    /// holds no pilot licence, in two parts, each a kind of solo flight reg
    /// 61.1225(5) lists: circuit training, and between an aerodrome and its
    /// flight training area. Both rest on an ARN and an age of at least 15
    /// (reg 61.113(1)), a class 1 or class 2 medical certificate, or a class 5
    /// medical self-declaration, in force (reg 61.114(2), (4); CASA EX01/24, ss 7
    /// and 8), a dual flight check passed within the previous 30 days in
    /// the same type of aircraft and less than 3 hours of solo flight time
    /// since the last one passed (reg 61.115(1)), and each on the operator's
    /// assessment for its kind (reg 61.1225(4)). It always says that a flight
    /// instructor approves and supervises each flight (reg 61.112(1)(c),
    /// (3)). See `logbook::student_pilot`. The holder of a recreational pilot
    /// licence, who can be a student pilot too (reg 61.112(2)), is left out.
    fn student_pilot_privileges(
        &self,
        reference_number: Option<&str>,
        date_of_birth: Option<Date>,
        medicals: &[HeldMedical],
        logbook: &Logbook,
        as_of: Date,
    ) -> Vec<StudentPilotPrivilege> {
        vec![student_pilot::solo_flight(
            self,
            reference_number,
            date_of_birth,
            medicals,
            logbook,
            as_of,
        )]
    }

    /// The requirements for grant of a recreational pilot licence with the
    /// aeroplane category rating (regs 61.475 and 61.160(b)(iii)), for a
    /// person who holds no pilot licence (reg 61.010) and has solo flight time
    /// in an aeroplane by `as_of`; none for any other. In reg 61.475's order
    /// but for the hours, which come after the age: an age of at least 16, 25
    /// hours of flight time as pilot of an aeroplane, including 20 of dual
    /// flight and 5 of solo flight time, the aeronautical knowledge
    /// examination, general English language proficiency, and the flight test.
    /// The completed flight training is no row: `records_cannot_show` gives
    /// it. The reference number and the medicals are not read.
    ///
    /// `held` has CASA's titles alone, so the holder of only another
    /// authority's licence is answered as holding none: a host checks for such
    /// a licence itself. The flight test's `answers` say only that an
    /// assessment is a flight test, so those a host finds by them include
    /// flight tests for other licences and for ratings; the row's `result`
    /// counts only this licence's.
    fn requirements_for_grant(
        &self,
        held: &BTreeSet<TermId>,
        reference_number: Option<&str>,
        date_of_birth: Option<Date>,
        medicals: &[HeldMedical],
        requirements_met: &[RequirementMet],
        logbook: &Logbook,
        as_of: Date,
    ) -> Vec<RequirementsForGrant> {
        let _ = (reference_number, medicals);
        requirements_for_grant::recreational_aeroplane(
            self,
            held,
            date_of_birth,
            requirements_met,
            logbook,
            as_of,
        )
        .into_iter()
        .collect()
    }

    /// The aeronautical knowledge examination for a recreational pilot licence
    /// with the aeroplane category rating (reg 61.475(2)(a)), and general
    /// English language proficiency (reg 61.265). Each has a stable id. Not
    /// yet every one CASA has: the other licences' and ratings' examinations
    /// and aviation English (reg 61.255) are not listed.
    fn recordable_requirements(&self) -> Vec<RecordableRequirement> {
        requirements_for_grant::recordable_requirements()
    }

    /// Each of [`requirements`](LicensingAuthority::requirements)' results
    /// on `as_of`, in the same order, through the kernel's `run` and
    /// `run_assessments`.
    fn currency(&self, as_of: Date, logbook: &Logbook) -> Vec<(RequirementId, CurrencyResult)> {
        currency::currency(self, as_of, logbook)
    }

    /// Aeroplane time, single-engine and multi-engine aeroplane time,
    /// registered sailplane time, simulated flight time, solo flight time
    /// and cross-country flight time, of the entries that count. Solo flight
    /// time is the flights whose pilot was the sole occupant; no rule makes
    /// it count as pilot in command. Cross-country flight time is the
    /// flights CASA's information answers were cross-country flights (reg
    /// 61.010), whatever the capacity; an unanswered flight is not one.
    ///
    /// Each has a stable id. Aeroplane time's is the aeroplane category's,
    /// and each class's is its class's, as `classify` gives them; the two
    /// classes are part of aeroplane time, which comes before them.
    fn totals(&self, logbook: &Logbook, range: DateRange) -> Vec<AuthorityTotal> {
        totals::totals(self, logbook, range)
    }

    /// The questions for CASA's information on an entry, each key of
    /// `EntryInformation`, or on an assessment, each key of
    /// `AssessmentInformation`, at that format's version. Every entry is
    /// asked the same questions, each with the condition on which it
    /// applies, so that the host removes an answer to one that no longer
    /// does: whether the device was an approved flight simulation training
    /// device applies to a session, whether it was a cross-country flight
    /// to a flight, the two guidance operations to an entry
    /// with an approach (a DME or GNSS arrival procedure is recorded as
    /// one), the
    /// route to a pilot in command under supervision, and whether the person
    /// was receiving flight training on the instructor's route.
    fn questions_for(&self, record: Record) -> Questions {
        match record {
            Record::Entry(_) => questions::ENTRY.clone(),
            Record::Assessment { .. } => questions::ASSESSMENT.clone(),
        }
    }

    /// Instructor time and examiner time are asked only of the holders of the
    /// ratings they are the privileges of (reg 61.345), on the entry's date:
    ///
    /// - instructor time of a holder of a flight instructor rating, for a
    ///   flight (reg 61.345(3)(g)), and for a session of a holder of a flight
    ///   instructor rating or a simulator instructor rating (reg 61.345(4)(d));
    /// - examiner time of a holder of a flight examiner rating, for a flight
    ///   (reg 61.345(3)(h)); reg 61.345(4) asks no examiner time for a
    ///   session.
    ///
    /// CASA gives no condition for any other field, so it asks the rest.
    fn entry_fields(&self) -> Vec<(EntryField, Condition)> {
        let holds = |id| Condition::Holds(TermId::new(id));
        vec![
            (
                EntryField::Instructor,
                Condition::Any(vec![
                    holds(ratings_and_endorsements::FLIGHT_INSTRUCTOR_RATING),
                    Condition::All(vec![
                        holds(ratings_and_endorsements::SIMULATOR_INSTRUCTOR_RATING),
                        Condition::Session,
                    ]),
                ]),
            ),
            (
                EntryField::Examiner,
                Condition::All(vec![
                    holds(ratings_and_endorsements::FLIGHT_EXAMINER_RATING),
                    Condition::Flight,
                ]),
            ),
        ]
    }

    /// An entry's information of version 1 or 2 is rewritten as version 3
    /// (`entry_information::migrate_to_version_3`): every answer kept but
    /// `dme_or_gnss_arrivals`, removed when it is absent, `null` or 0, as
    /// version 2 only adds `cross_country_flight` and version 3 only removes
    /// the count; refused as needing an answer (`MigrationRefused::NeedsAnswer`)
    /// when it counts any arrival, naming the key, since version 3 records
    /// each as an approach of CASA's type, which only the pilot can add, so
    /// that the host shows it and no count is dropped without a word (the
    /// owner, on au-casa#153); and as not readable when it does not read as
    /// its version. An assessment's of version 4 is restamped as version 5
    /// (`assessment_information::migrate_from_version_4`): every answer kept,
    /// as version 5 only adds two check types and a question for one of them;
    /// refused as not readable when it does not read as version 4. An older
    /// one goes through each version to it, one step after the other. One of
    /// version 3 is rewritten as version 4
    /// (`assessment_information::migrate_from_version_3`): every applicable
    /// answer kept, as version 4 only adds `licence_level` and a purpose for
    /// each instrument endorsement of table 61.890 in place of version 3's
    /// one, `instrument_endorsement`, for any; and refused as needing an
    /// answer (`MigrationRefused::NeedsAnswer`) when a flight test's purposes
    /// include `instrument_endorsement`, or an aircraft category rating
    /// without `licence_level`, saying what to replace or add under which
    /// key, as only the pilot can say; as not readable when it does not read
    /// as version 3. An
    /// assessment's of version 2 is first rewritten as version 3, a flight
    /// review's outcome moved to the class rating of its entry's aircraft
    /// (`assessment_information::migrate_from_version_2`), and refused as not
    /// readable when it does not read as version 2; one whose aircraft is in
    /// no class is given no ratings, for the pilot to answer. It reads the
    /// class of the real entry the assessment names, so the host must pass
    /// that entry, not a stand-in. Information of the current version (3 of
    /// an entry, 5 of an assessment) gives `Ok(None)` on its version alone,
    /// without its answers read: that is not a check of them, which is
    /// `problems_for`'s. An assessment's of version 1 has no migration, so it
    /// is refused as too old. A version newer than the current is refused as
    /// newer; information with no version or that is not a JSON object, as
    /// not readable.
    fn migrate_information(
        &self,
        record: Record,
        information: &AuthoritySpecificInformation,
    ) -> Result<Option<AuthoritySpecificInformation>, MigrationRefused> {
        let current = self.questions_for(record).version();
        let too_old = |version: u32| {
            MigrationRefused::TooOld(format!(
                "the information is of version {version}, which these rules have no migration from, to version {current}"
            ))
        };
        use assessment_information::{
            migrate_from_version_2, migrate_from_version_3, migrate_from_version_4,
        };
        match (information.version(), record) {
            (None, _) => Err(MigrationRefused::Unreadable(format!(
                "the information holds no version: a JSON object with \"{}\" a whole number is expected",
                AuthoritySpecificInformation::VERSION_KEY
            ))),
            (Some(version), _) if version > current => Err(MigrationRefused::Newer(format!(
                "the information is of version {version}, newer than version {current}, which these rules write"
            ))),
            (Some(version), Record::Assessment { .. }) if version == current => Ok(None),
            (Some(2), Record::Assessment { entry, .. }) => {
                let version_3 = migrate_from_version_2(information, entry)
                    .map_err(|error| MigrationRefused::Unreadable(error.to_string()))?;
                let version_4 = migrate_from_version_3(record, &version_3)?;
                migrate_from_version_4(&version_4).map(Some)
            }
            (Some(3), Record::Assessment { .. }) => {
                let version_4 = migrate_from_version_3(record, information)?;
                migrate_from_version_4(&version_4).map(Some)
            }
            (Some(4), Record::Assessment { .. }) => {
                migrate_from_version_4(information).map(Some)
            }
            (Some(version), Record::Assessment { .. }) => Err(too_old(version)),
            (Some(version), Record::Entry(_)) if version == current => Ok(None),
            (Some(0), Record::Entry(_)) => Err(too_old(0)),
            (Some(_), Record::Entry(_)) => {
                entry_information::migrate_to_version_3(information)
                    .map(Some)
                    .map_err(|error| match error {
                        EntryMigrationError::ArrivalsCounted(_) => {
                            MigrationRefused::NeedsAnswer(error.to_string())
                        }
                        _ => MigrationRefused::Unreadable(error.to_string()),
                    })
            }
        }
    }

    /// Each problem is a refusal, at a question or at the information as a
    /// whole. At the information as a whole are two: information that cannot
    /// be read, and an assessment whose entry's aircraft cannot be placed in
    /// a category, whose information reads but cannot be recorded.
    ///
    /// A refusal at the information as a whole when it cannot be read
    /// (`EntryInformation::read_to_save`,
    /// `AssessmentInformation::read_to_save`), so that the host does not
    /// stamp it as this version and save it: one that is not this format's,
    /// or of another version. Information with no version is information not
    /// saved yet, which the host then stamps; stored information that has
    /// lost its version is refused where it is read
    /// (`EntryInformation::read`), and so counts for nothing.
    ///
    /// And a refusal at `receiving_flight_training` when its answer is yes
    /// where the question applies, on the route of reg 61.095(3) for a pilot
    /// in command under supervision: "the person is not receiving flight
    /// training" (reg 61.095(3)(b)).
    ///
    /// And a refusal at `check_type` of a dual flight check whose entry is
    /// not a flight of dual instruction, a session among them: it is "an
    /// in-flight assessment by a flight instructor" (reg 61.010).
    ///
    /// And a refusal of an assessment, at the information as a whole, when
    /// the aircraft of the entry it names cannot be placed in a category
    /// (reg 61.015): its type, or the type a session's device represented,
    /// has no description, or a session records no type. It says what is
    /// missing and where to record it, in words that read whether the pilot
    /// is saving the assessment or changing its entry. Every check CASA
    /// records is evidence about an aircraft category or class, whatever its
    /// kind; the currency checks still read an assessment saved before this
    /// refusal cautiously. So the entry given with an assessment must be the
    /// one it names, as it would be saved: a stand-in, such as a session
    /// with no type, is refused.
    fn problems_for(
        &self,
        record: Record,
        information: &AuthoritySpecificInformation,
    ) -> Vec<Problem> {
        match record {
            Record::Entry(_) => match EntryInformation::read_to_save(information) {
                Err(error) => vec![unreadable(error.to_string())],
                Ok(answers)
                    if answers.receiving_flight_training == Some(true)
                        && questions::ENTRY
                            .applicable_for(record, Some(information))
                            .iter()
                            .any(|question| {
                                question.key == entry_information::RECEIVING_FLIGHT_TRAINING
                            }) =>
                {
                    vec![Problem {
                        at: ProblemAt::Question(entry_information::RECEIVING_FLIGHT_TRAINING),
                        kind: ProblemKind::Refusal,
                        text: "Supervised by a flight instructor or flight examiner, the flight \
                               is time as pilot in command under supervision only if \"the \
                               person is not receiving flight training\""
                            .into(),
                        regulation: "61.095(3)(b)",
                    }]
                }
                Ok(_) => Vec::new(),
            },
            Record::Assessment { entry, .. } => {
                match AssessmentInformation::read_to_save(information) {
                    Err(error) => Some(unreadable(error.to_string())),
                    Ok(answers) if answers.check_type == Some(CheckType::DualFlightCheck) => {
                        not_dual_flight(entry)
                    }
                    Ok(_) => None,
                }
                .into_iter()
                .chain(unclassified(entry))
                .collect()
            }
        }
    }
}

/// A refusal of a dual flight check whose entry is not a flight of dual
/// instruction (reg 61.010), in words that read whether the pilot is saving
/// the assessment or changing its entry; `None` when it is one.
fn not_dual_flight(entry: &Entry) -> Option<Problem> {
    let dual_flight = matches!(entry.subject(), Subject::Flight { .. })
        && entry.capacity() == Capacity::DualInstruction;
    (!dual_flight).then(|| Problem {
        at: ProblemAt::Question(assessment_information::CHECK_TYPE),
        kind: ProblemKind::Refusal,
        text: "A dual flight check is \"an in-flight assessment by a flight instructor of the \
               competency of a student pilot to conduct a solo training flight\", so its entry \
               must be a flight with dual instruction as the capacity"
            .into(),
        regulation: "61.010",
    })
}

/// A refusal of an assessment whose entry's aircraft cannot be placed in a
/// category (reg 61.015), at the information as a whole, saying what is
/// missing and where to record it; `None` when it can be. Every check CASA
/// records is evidence about an aircraft category or class, so one that
/// cannot be placed is not recorded (pilot-logbook#249).
fn unclassified(entry: &Entry) -> Option<Problem> {
    if guards::category_of(entry).is_some() {
        return None;
    }
    let text = match entry.subject() {
        Subject::Flight { aircraft, .. } => format!(
            "This flight's aircraft can't be placed in a category, as its type, {}, has no \
             description: describe the type, its airframe and its engines, on the entry",
            aircraft.aircraft_type.as_str()
        ),
        Subject::Session {
            simulated: Some(simulated),
            ..
        } => format!(
            "The aircraft this session's device represented can't be placed in a category, as \
             its type, {}, has no description: describe the type, its airframe and its \
             engines, on the entry",
            simulated.aircraft_type.as_str()
        ),
        Subject::Session {
            simulated: None, ..
        } => "The aircraft this session's device represented can't be placed in a category, as \
              the session doesn't record its type: record the type on the entry"
            .to_owned(),
    };
    Some(Problem {
        at: ProblemAt::Information,
        kind: ProblemKind::Refusal,
        text,
        regulation: "61.015",
    })
}

/// A refusal of information that cannot be read, at the information as a
/// whole.
fn unreadable(text: String) -> Problem {
    Problem {
        at: ProblemAt::Information,
        kind: ProblemKind::Refusal,
        text,
        // A stored format's rule, not a regulation's.
        regulation: "",
    }
}

/// One of CASA's terms.
fn term(id: &str, name: impl Into<String>) -> Term {
    Term {
        id: TermId::new(id),
        name: name.into(),
    }
}

/// A category's stable id, which a host may keep: its stored name, as a
/// requirement of reg 61.870(3) has it.
pub(crate) fn category_id(category: AircraftCategory) -> &'static str {
    match category {
        AircraftCategory::Aeroplane => "aeroplane",
        AircraftCategory::Helicopter => "helicopter",
        AircraftCategory::PoweredLift => "powered-lift",
        AircraftCategory::Gyroplane => "gyroplane",
        AircraftCategory::Airship => "airship",
        AircraftCategory::RegisteredSailplane => "registered-sailplane",
    }
}

/// A class's stable id, which a host may keep: its stored name, as a flight
/// review's requirement has it, but for the airship class, whose stored name
/// is the airship category's id.
pub(crate) fn class_id(class: AircraftClassRating) -> &'static str {
    match class {
        AircraftClassRating::SingleEngineAeroplane => "single-engine-aeroplane",
        AircraftClassRating::MultiEngineAeroplane => "multi-engine-aeroplane",
        AircraftClassRating::SingleEngineHelicopter => "single-engine-helicopter",
        AircraftClassRating::PoweredLiftAircraft => "powered-lift-aircraft",
        AircraftClassRating::SingleEngineGyroplane => "single-engine-gyroplane",
        AircraftClassRating::Airship => "airship-class",
    }
}

/// A class as reg 61.020(1) words it.
fn class_name(class: AircraftClassRating) -> &'static str {
    match class {
        AircraftClassRating::SingleEngineAeroplane => "single-engine aeroplane",
        AircraftClassRating::MultiEngineAeroplane => "multi-engine aeroplane",
        AircraftClassRating::SingleEngineHelicopter => "single-engine helicopter",
        AircraftClassRating::PoweredLiftAircraft => "powered-lift aircraft",
        AircraftClassRating::SingleEngineGyroplane => "single-engine gyroplane",
        AircraftClassRating::Airship => "airship",
    }
}
