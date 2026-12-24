// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a licence requires before it is granted, and how far the pilot has
//! got, for logbook-shared-kernel's
//! [`LicensingAuthority::requirements_for_grant`](logbook_shared_kernel::LicensingAuthority::requirements_for_grant):
//! the recreational pilot licence with the aeroplane category rating (regs
//! 61.475 and 61.160(b)(iii)), as the owner decided on au-casa#187 and
//! pilot-logbook#554.
//!
//! The regulations are quoted from CASR compilation 103 (F2026C01047).
//!
//! The ids are stable, as a host may keep them, and it stores a
//! [`RecordableRequirement`]'s. A requirement's is its regulation (the first,
//! where it gives two) and, where it is for one category of aircraft, `|` and
//! the category, as another category's licence has the same regulation with
//! another result. None is the id of one of `requirements` or
//! `student_pilot_privileges`.

use std::collections::BTreeSet;

use icao_shared_kernel::FlightDuration;
use logbook_shared_kernel::{
    AuthoritySpecificInformation, Logbook, PilotDetail, RecordableRequirement,
    RecordableRequirementKind, RequirementForGrant, RequirementId, RequirementMet,
    RequirementResult, RequirementsForGrant, RequirementsForGrantId, TermId,
};
use serde_json::json;
use time::Date;

use super::assessment_information::CHECK_TYPE;
use super::guards::is_aircraft_of_category;
use super::licence_titles::holds_pilot_licence;
use super::student_pilot::{birthday, is_at_least, never_expiring, Assessed};
use super::totals::aeroplane_flight_time;
use super::{AssessedPurpose, Casa, CheckOutcome, CheckPurpose, CheckType};
use crate::aircraft::AircraftCategory;

/// "Must be at least 16" (reg 61.475(1)).
const MINIMUM_AGE_YEARS: i32 = 16;
/// "At least 25 hours of flight time as pilot" (reg 61.475(2)(d)).
const FLIGHT_TIME_HOURS: i64 = 25;
/// "At least 20 hours of dual flight" (reg 61.475(2)(d)(i)).
const DUAL_FLIGHT_HOURS: i64 = 20;
/// "At least 5 hours of solo flight time" (reg 61.475(2)(d)(ii)).
const SOLO_FLIGHT_HOURS: i64 = 5;

/// The aeronautical knowledge examination: its title of licence's id, as
/// each licence and category rating has an examination of its own.
const EXAMINATION: &str = "recreational-aeroplane-aeronautical-knowledge-examination";
const GENERAL_ENGLISH: &str = "general-english-language-proficiency";

const EXAMINATION_REGULATION: &str = "61.475(2)(a)";
const GENERAL_ENGLISH_REGULATION: &str = "61.160(b)(iii), 61.265";

/// What the pilot records as met, with a date.
pub(super) fn recordable_requirements() -> Vec<RecordableRequirement> {
    vec![
        RecordableRequirement::new(
            TermId::new(EXAMINATION),
            RecordableRequirementKind::Examination,
            "Aeronautical knowledge examination for a recreational pilot licence (aeroplane)",
            EXAMINATION_REGULATION,
        ),
        RecordableRequirement::new(
            TermId::new(GENERAL_ENGLISH),
            RecordableRequirementKind::LanguageProficiency,
            "General English language proficiency",
            GENERAL_ENGLISH_REGULATION,
        ),
    ]
}

/// The requirements for grant of a recreational pilot licence with the
/// aeroplane category rating, with where the pilot stands on `as_of`; `None`
/// for the holder of a pilot licence, or with no solo flight time in an
/// aeroplane by then (the owner, on pilot-logbook#554).
///
/// The completed flight training (reg 61.475(2)(b)) has no row, and the words
/// for it are the owner's.
pub(super) fn recreational_aeroplane(
    casa: &Casa,
    held: &BTreeSet<TermId>,
    date_of_birth: Option<Date>,
    requirements_met: &[RequirementMet],
    logbook: &Logbook,
    as_of: Date,
) -> Option<RequirementsForGrant> {
    let completed = aeroplane_flight_time(casa, logbook, as_of);
    if holds_pilot_licence(held) || completed.solo.total_minutes() == 0 {
        return None;
    }
    // The first day it was met, by `as_of`.
    let met_on = |id| {
        requirements_met
            .iter()
            .filter(|met| met.id.as_str() == id && met.date <= as_of)
            .map(|met| met.date)
            .min()
    };
    let recorded = |id| RequirementResult::recordable(TermId::new(id), met_on(id));
    let needed_by_the_test = [
        (
            "your 16th birthday",
            birthday(MINIMUM_AGE_YEARS, date_of_birth),
        ),
        ("the examination", met_on(EXAMINATION)),
        ("general English", met_on(GENERAL_ENGLISH)),
    ];
    let requirements = vec![
        age(date_of_birth, as_of),
        hours(
            "61.475(2)(d)",
            "61.475(2)(d)|aeroplane",
            "Flight time as pilot of an aeroplane",
            "At least 25 hours of flight time as pilot of an aeroplane, including at least 20 \
             hours of dual flight and at least 5 hours of solo flight time",
            completed.as_pilot,
            FLIGHT_TIME_HOURS,
        )
        .with_note("Simulator sessions and flights in other aircraft categories are not counted."),
        hours(
            "61.475(2)(d)(i)",
            "61.475(2)(d)(i)|aeroplane",
            "Dual flight in an aeroplane",
            "At least 20 hours of dual flight in an aeroplane, included in the 25 hours of \
             flight time",
            completed.dual,
            DUAL_FLIGHT_HOURS,
        ),
        hours(
            "61.475(2)(d)(ii)",
            "61.475(2)(d)(ii)|aeroplane",
            "Solo flight time in an aeroplane",
            "At least 5 hours of solo flight time in an aeroplane, as its sole occupant, \
             included in the 25 hours of flight time",
            completed.solo,
            SOLO_FLIGHT_HOURS,
        ),
        RequirementForGrant::new(
            RequirementId::new("61.475(2)(a)|aeroplane"),
            "Aeronautical knowledge examination",
            "The aeronautical knowledge examination for a recreational pilot licence and the \
             aeroplane category rating, passed",
            EXAMINATION_REGULATION,
            recorded(EXAMINATION),
        ),
        // Reg 61.265(1) and (2): the applicant must have been assessed by CASA
        // or an examiner as meeting the general English language proficiency
        // standard; or satisfy the head of operations of a Part 141 or 142
        // operator, or an instructor they authorise, that they have completed
        // one of the tests in the Part 61 Manual of Standards and have
        // sufficient proficiency. The date recorded is then the day that person
        // was satisfied, not the day of the test.
        RequirementForGrant::new(
            RequirementId::new("61.160(b)(iii)"),
            "General English language proficiency",
            "Assessed by CASA or an examiner, or accepted by a Part 141 or 142 operator after an \
             approved test.",
            GENERAL_ENGLISH_REGULATION,
            recorded(GENERAL_ENGLISH),
        ),
        flight_test(&Assessed::by(as_of, logbook), &needed_by_the_test),
    ];
    Some(RequirementsForGrant::new(
        RequirementsForGrantId::new("recreational-aeroplane"),
        "Recreational pilot licence (aeroplane)",
        "61.475",
        "You must also complete the flight training for the licence (reg 61.475(2)(b)). Before \
         the flight test, your training provider must certify in writing that you've met the \
         requirements for it (reg 61.235(2)(aa)).",
        requirements,
    ))
}

/// Reg 61.475(1): the applicant "must be at least 16".
fn age(date_of_birth: Option<Date>, as_of: Date) -> RequirementForGrant {
    RequirementForGrant::new(
        RequirementId::new("61.475(1)"),
        "At least 16 years old",
        "At least 16 years old to be granted the licence",
        "61.475(1)",
        RequirementResult::Pilot {
            detail: PilotDetail::DateOfBirth,
            met: is_at_least(MINIMUM_AGE_YEARS, date_of_birth, as_of),
        },
    )
}

/// One of reg 61.475(2)(d)'s minimums, each "of an aircraft of the category
/// for which the associated aircraft category rating is sought". What counts
/// is in `totals::AeroplaneFlightTime`: a type of no known category does not,
/// as elsewhere (`guards`).
fn hours(
    regulation: &'static str,
    id: &str,
    name: &str,
    description: &str,
    completed: FlightDuration,
    required_hours: i64,
) -> RequirementForGrant {
    RequirementForGrant::new(
        RequirementId::new(id),
        name,
        description,
        regulation,
        RequirementResult::FlightTime {
            completed,
            required: FlightDuration::new(required_hours * 60).expect("not negative"),
        },
    )
}

/// Reg 61.475(2)(c): the applicant has "passed the flight test mentioned in
/// the Part 61 Manual of Standards for a recreational pilot licence and the
/// associated aircraft category rating", which "must be conducted in an
/// aircraft" (subregulation (3)). So a test counts on a flight in an aeroplane,
/// passed for that licence, whatever else it was for; a session does not.
///
/// One passed never expires, and one failed, before or after, ends nothing:
/// the regulation asks only that it was passed.
///
/// An applicant not eligible to take the test when they took it (reg 61.235)
/// is "taken not to have passed" it (reg 61.240). The records can show a doubt
/// of that, where the test is dated before a day in `needed`, but not whether
/// the test was early or a date is wrong. So the test still counts, and the
/// note names the dates (the architect, on au-casa#187). The hours by the day
/// of the test (reg 61.235(2)(a)(iv)) are not worked out.
///
/// The note says to be eligible only while no test is passed, as it speaks of
/// a test to come (au-casa#189).
///
/// `answers` says only that an assessment is a flight test: which licence it
/// was for is stored with that purpose's outcome, so naming the licence would
/// name a pass too, and miss a test that was also for a class rating.
fn flight_test(assessed: &Assessed, needed: &[(&str, Option<Date>)]) -> RequirementForGrant {
    let purpose = AssessedPurpose {
        purpose: CheckPurpose::RecreationalPilotLicence,
        outcome: CheckOutcome::Passed,
    };
    let passed: Vec<_> = assessed
        .assessments
        .iter()
        .filter(|(_, entry, information)| {
            information.check_type == Some(CheckType::FlightTest)
                && information.check_purposes.contains(&purpose)
                && is_aircraft_of_category(entry, AircraftCategory::Aeroplane)
        })
        .map(|&(assessment, _, _)| assessment)
        .collect();
    let dates: Vec<_> = passed.iter().map(|test| test.date).collect();
    RequirementForGrant::new(
        RequirementId::new("61.475(2)(c)|aeroplane"),
        "Flight test",
        "The flight test for a recreational pilot licence and the aeroplane category rating, \
         passed in an aeroplane",
        "61.475(2)(c)",
        RequirementResult::Assessment {
            result: never_expiring(passed.into_iter(), assessed.as_of),
            by_type: Vec::new(),
            answers: AuthoritySpecificInformation::new(json!({
                CHECK_TYPE: CheckType::FlightTest.as_str(),
            })),
        },
    )
    .with_note(match early_test_note(&dates, needed) {
        Some(note) => note,
        None if dates.is_empty() => {
            "A test in a simulator isn't counted. You must be eligible for the test on the day \
             you take it, or you're taken not to have passed (regs 61.235 and 61.240)."
                .to_owned()
        }
        None => "A test in a simulator isn't counted.".to_owned(),
    })
}

/// The note when the last of the flight tests `passed` is dated before a day in
/// `needed`, each with its name. The last is the one to look at: when it is
/// before none of them it settles the matter, and when it is before one, so is
/// every earlier test. The words say which tests count, as another may be
/// recorded that does not (in a simulator, or for another licence, say).
fn early_test_note(passed: &[Date], needed: &[(&str, Option<Date>)]) -> Option<String> {
    let test = *passed.iter().max()?;
    let later: Vec<String> = needed
        .iter()
        .filter_map(|&(name, day)| Some((name, day.filter(|&day| test < day)?)))
        .map(|(name, day)| format!("{name} ({})", in_words(day)))
        .collect();
    let (last, others) = later.split_last()?;
    let (named, check) = if others.is_empty() {
        (last.clone(), "both dates")
    } else {
        (format!("{} and {last}", others.join(", ")), "each date")
    };
    let which = if passed.len() > 1 { "last " } else { "" };
    Some(format!(
        "The {which}flight test you passed for this licence in an aeroplane is dated {}, before \
         {named}. You must be eligible on the day of the test, or you're taken not to have \
         passed (regs 61.235 and 61.240). Check {check}.",
        in_words(test)
    ))
}

/// A date as a note gives it: "1 December 2026".
fn in_words(date: Date) -> String {
    format!("{} {} {}", date.day(), date.month(), date.year())
}

#[cfg(test)]
mod tests {
    use icao_shared_kernel::Capacity;
    use logbook_shared_kernel::{
        CurrencyResult, EntryId, EntryParts, Expiry, LicensingAuthority, Record, Subject,
    };
    use rstest::rstest;
    use time::macros::date;
    use time::Duration;

    use super::*;
    use crate::logbook::test_support::{
        aeroplane, assessed, entry, flight_test, flown, informed, sailplane, simulated,
        unclassified,
    };
    use crate::logbook::{casa, currency, AssessmentInformation, EntryInformation};

    const TODAY: Date = date!(2026 - 12 - 23);
    const AGE: &str = "61.475(1)";
    const FLIGHT_TIME: &str = "61.475(2)(d)|aeroplane";
    const DUAL: &str = "61.475(2)(d)(i)|aeroplane";
    const SOLO: &str = "61.475(2)(d)(ii)|aeroplane";
    const EXAM: &str = "61.475(2)(a)|aeroplane";
    const ENGLISH: &str = "61.160(b)(iii)";
    const TEST: &str = "61.475(2)(c)|aeroplane";

    fn ago(days: i64) -> Date {
        TODAY - Duration::days(days)
    }

    /// A made-up applicant's records.
    #[derive(Default)]
    struct Applicant {
        held: BTreeSet<TermId>,
        born: Option<Date>,
        met: Vec<RequirementMet>,
        logbook: Logbook,
    }

    impl Applicant {
        /// One with a minute of solo flight time in an aeroplane, and no more.
        fn soloed() -> Self {
            let mut applicant = Self::default();
            applicant.log(1, solo(aeroplane("e", ago(9))));
            applicant
        }

        /// Every requirement met today, the hours exactly.
        fn ready() -> Self {
            let mut applicant = Self {
                born: Some(date!(2010 - 12 - 23)),
                ..Self::default()
            };
            applicant.log(20 * 60, dual(aeroplane("e", ago(30))));
            applicant.log(5 * 60, solo(aeroplane("e", ago(20))));
            applicant.record(EXAMINATION, 10);
            applicant.record(GENERAL_ENGLISH, 9);
            applicant.tested(aeroplane("e", ago(0)), 0, &[RPL_PASSED]);
            applicant
        }

        fn log(&mut self, minutes: i64, parts: EntryParts) -> String {
            let id = format!("e{}", self.logbook.entries.len());
            self.logbook.entries.push(entry(EntryParts {
                id: EntryId::new(&id),
                flight_time: FlightDuration::new(minutes).unwrap(),
                ..parts
            }));
            id
        }

        fn record(&mut self, id: &str, days_ago: i64) {
            let met = RequirementMet::new(TermId::new(id), ago(days_ago));
            self.met.push(met);
        }

        /// An assessment on an entry of no flight time.
        fn assess(&mut self, on: EntryParts, days_ago: i64, information: AssessmentInformation) {
            let id = self.log(0, on);
            self.logbook
                .assessments
                .push(assessed(&id, ago(days_ago), &id, information));
        }

        fn tested(
            &mut self,
            on: EntryParts,
            days_ago: i64,
            purposes: &[(CheckPurpose, CheckOutcome)],
        ) {
            self.assess(on, days_ago, flight_test(purposes));
        }

        fn answered(&self) -> Vec<RequirementsForGrant> {
            Casa::new().requirements_for_grant(
                &self.held,
                None,
                self.born,
                &[],
                &self.met,
                &self.logbook,
                TODAY,
            )
        }

        fn rows(&self) -> Vec<RequirementForGrant> {
            let mut answered = self.answered();
            assert_eq!(answered.len(), 1);
            answered.remove(0).requirements
        }

        fn row(&self, id: &str) -> RequirementForGrant {
            let row = self.rows().into_iter().find(|row| row.id.as_str() == id);
            row.unwrap_or_else(|| panic!("{id}"))
        }

        fn not_met(&self) -> Vec<String> {
            self.rows()
                .into_iter()
                .filter(|row| !row.result.is_met())
                .map(|row| row.id.as_str().to_owned())
                .collect()
        }

        /// The minutes completed: as pilot, dual and solo.
        fn minutes(&self) -> [i64; 3] {
            [FLIGHT_TIME, DUAL, SOLO].map(|id| {
                let RequirementResult::FlightTime { completed, .. } = self.row(id).result else {
                    panic!("{id} is flight time's");
                };
                completed.total_minutes()
            })
        }

        fn date(&self, id: &str) -> Option<Date> {
            let RequirementResult::Recordable { date, .. } = self.row(id).result else {
                panic!("{id} is recorded");
            };
            date
        }

        fn test(&self) -> (CurrencyResult, AuthoritySpecificInformation) {
            let RequirementResult::Assessment {
                result,
                by_type,
                answers,
            } = self.row(TEST).result
            else {
                panic!("an assessment's");
            };
            assert_eq!(by_type, []);
            (result, answers)
        }
    }

    const RPL_PASSED: (CheckPurpose, CheckOutcome) =
        (CheckPurpose::RecreationalPilotLicence, CheckOutcome::Passed);

    fn dual(parts: EntryParts) -> EntryParts {
        EntryParts {
            capacity: Capacity::DualInstruction,
            ..parts
        }
    }

    fn solo(mut parts: EntryParts) -> EntryParts {
        if let Subject::Flight { sole_occupant, .. } = &mut parts.subject {
            *sole_occupant = true;
        }
        parts
    }

    /// A session of dual instruction in an approved device.
    fn session(days_ago: i64) -> EntryParts {
        let approved = EntryInformation {
            approved_fstd: Some(true),
            ..EntryInformation::default()
        };
        dual(informed(approved, simulated("s", ago(days_ago), "C172")))
    }

    #[test]
    fn an_applicant_with_every_record_meets_every_requirement() {
        assert_eq!(Applicant::ready().not_met(), [""; 0]);
    }

    /// In the issue's order, each with its regulation.
    #[test]
    fn an_applicant_with_only_a_first_solo_meets_none() {
        let applicant = Applicant::soloed();
        let rows = applicant.rows();
        let given: Vec<_> = rows
            .iter()
            .map(|row| (row.id.as_str(), row.regulation, row.name.as_str()))
            .collect();
        assert_eq!(
            given,
            [
                (AGE, "61.475(1)", "At least 16 years old"),
                (
                    FLIGHT_TIME,
                    "61.475(2)(d)",
                    "Flight time as pilot of an aeroplane"
                ),
                (DUAL, "61.475(2)(d)(i)", "Dual flight in an aeroplane"),
                (SOLO, "61.475(2)(d)(ii)", "Solo flight time in an aeroplane"),
                (EXAM, "61.475(2)(a)", "Aeronautical knowledge examination"),
                (
                    ENGLISH,
                    "61.160(b)(iii), 61.265",
                    "General English language proficiency"
                ),
                (TEST, "61.475(2)(c)", "Flight test"),
            ]
        );
        assert_eq!(applicant.not_met().len(), rows.len());
    }

    /// The owner's words (au-casa#187).
    #[test]
    fn what_the_records_cannot_show_is_always_said() {
        for applicant in [Applicant::soloed(), Applicant::ready()] {
            let answered = &applicant.answered()[0];
            assert_eq!(answered.id.as_str(), "recreational-aeroplane");
            assert_eq!(answered.name, "Recreational pilot licence (aeroplane)");
            assert_eq!(
                answered.records_cannot_show,
                "You must also complete the flight training for the licence (reg 61.475(2)(b)). \
                 Before the flight test, your training provider must certify in writing that \
                 you've met the requirements for it (reg 61.235(2)(aa))."
            );
        }
    }

    /// What a host relies on and the kernel does not check.
    #[test]
    fn the_kernels_guarantees_hold() {
        let rows = Applicant::soloed().rows();
        let ids: BTreeSet<_> = rows.iter().map(|row| row.id.clone()).collect();
        assert_eq!(ids.len(), rows.len());
        for requirement in currency::requirements() {
            assert!(!ids.contains(&requirement.id), "{:?}", requirement.id);
        }
        let logbook = Logbook::default();
        for privilege in Casa::new().student_pilot_privileges(None, None, &[], &logbook, TODAY) {
            for requirement in privilege.requirements {
                assert!(!ids.contains(&requirement.id), "{:?}", requirement.id);
            }
        }
        let listed: Vec<_> = Casa::new()
            .recordable_requirements()
            .into_iter()
            .map(|listed| (listed.id, listed.kind))
            .collect();
        assert_eq!(
            listed,
            [
                (
                    TermId::new("recreational-aeroplane-aeronautical-knowledge-examination"),
                    RecordableRequirementKind::Examination
                ),
                (
                    TermId::new("general-english-language-proficiency"),
                    RecordableRequirementKind::LanguageProficiency
                ),
            ]
        );
        let rested_on: Vec<_> = rows
            .into_iter()
            .filter_map(|row| match row.result {
                RequirementResult::Recordable { id, .. } => Some(id),
                _ => None,
            })
            .collect();
        assert!(rested_on.iter().eq(listed.iter().map(|(id, _)| id)));
    }

    /// Reg 61.010's pilot licences, in any category; not the glider pilot
    /// licence, nor a rating.
    #[rstest]
    #[case::recreational("recreational-aeroplane", false)]
    #[case::private("private-aeroplane", false)]
    #[case::another_category("private-helicopter", false)]
    #[case::glider("glider", true)]
    #[case::a_rating("night-vfr-rating", true)]
    fn the_holder_of_a_pilot_licence_is_answered_nothing(
        #[case] held: &str,
        #[case] answered: bool,
    ) {
        let mut applicant = Applicant::ready();
        applicant.held.insert(TermId::new(held));
        assert_eq!(!applicant.answered().is_empty(), answered);
    }

    #[rstest]
    #[case::nothing(None)]
    #[case::dual_only(Some(dual(aeroplane("e", ago(1)))))]
    #[case::not_the_sole_occupant(Some(aeroplane("e", ago(1))))]
    #[case::solo_in_a_sailplane(Some(solo(sailplane("e", ago(1)))))]
    #[case::solo_in_a_helicopter(Some(solo(flown("e", ago(1), "R44"))))]
    #[case::solo_in_no_known_category(Some(solo(unclassified("e", ago(1)))))]
    #[case::solo_after_today(Some(solo(aeroplane("e", ago(-1)))))]
    #[case::a_session(Some(session(1)))]
    fn a_pilot_with_no_solo_flight_time_in_an_aeroplane_is_answered_nothing(
        #[case] flown: Option<EntryParts>,
    ) {
        let mut applicant = Applicant::ready();
        applicant.logbook = Logbook::default();
        if let Some(parts) = flown {
            applicant.log(60, parts);
        }
        assert_eq!(applicant.answered(), []);
    }

    #[rstest]
    #[case::not_recorded(None, false)]
    #[case::the_day_before(Some(date!(2010 - 12 - 24)), false)]
    #[case::on_the_birthday(Some(date!(2010 - 12 - 23)), true)]
    fn at_least_16_is_from_the_16th_birthday(#[case] born: Option<Date>, #[case] met: bool) {
        let applicant = Applicant {
            born,
            ..Applicant::soloed()
        };
        assert_eq!(applicant.row(AGE).result.is_met(), met);
    }

    /// Each number of hours is met at exactly it, to the minute, and does not
    /// stand in for another.
    #[rstest]
    #[case::exactly(20 * 60, 5 * 60, 0, &[])]
    #[case::dual_a_minute_short(20 * 60 - 1, 5 * 60, 1, &[DUAL])]
    #[case::solo_a_minute_short(20 * 60, 5 * 60 - 1, 1, &[SOLO])]
    #[case::the_total_a_minute_short(20 * 60, 5 * 60 - 1, 0, &[FLIGHT_TIME, SOLO])]
    #[case::all_dual(30 * 60, 1, 0, &[SOLO])]
    #[case::all_solo(0, 30 * 60, 0, &[DUAL])]
    fn the_hours_are_met_at_exactly_each_number(
        #[case] dual_minutes: i64,
        #[case] solo_minutes: i64,
        #[case] other_minutes: i64,
        #[case] not_met: &[&str],
    ) {
        let mut applicant = Applicant::ready();
        applicant.logbook.entries.clear();
        applicant.logbook.assessments.clear();
        applicant.tested(aeroplane("e", ago(0)), 0, &[RPL_PASSED]);
        applicant.log(dual_minutes, dual(aeroplane("e", ago(9))));
        applicant.log(solo_minutes, solo(aeroplane("e", ago(8))));
        applicant.log(other_minutes, aeroplane("e", ago(7)));
        assert_eq!(applicant.not_met(), not_met);
        assert_eq!(
            applicant.minutes(),
            [
                dual_minutes + solo_minutes + other_minutes,
                dual_minutes,
                solo_minutes
            ]
        );
    }

    /// An hour of each, and what it adds to the three rows.
    #[rstest]
    #[case::dual(dual(aeroplane("e", ago(1))), [60, 60, 0])]
    #[case::solo(solo(aeroplane("e", ago(1))), [60, 0, 60])]
    #[case::today(solo(aeroplane("e", ago(0))), [60, 0, 60])]
    #[case::a_multi_engine_aeroplane(dual(flown("e", ago(1), "PA44")), [60, 60, 0])]
    #[case::pilot_in_command_not_solo(aeroplane("e", ago(1)), [60, 0, 0])]
    #[case::co_pilot(
        EntryParts { capacity: Capacity::CoPilot, ..aeroplane("e", ago(1)) }, [0; 3]
    )]
    #[case::pilot_in_command_under_supervision(
        EntryParts {
            capacity: Capacity::PilotInCommandUnderSupervision,
            ..aeroplane("e", ago(1))
        },
        [0; 3]
    )]
    #[case::an_approved_session(session(1), [0; 3])]
    #[case::a_sailplane(dual(sailplane("e", ago(1))), [0; 3])]
    #[case::a_helicopter(solo(flown("e", ago(1), "R44")), [0; 3])]
    #[case::no_known_category(dual(unclassified("e", ago(1))), [0; 3])]
    #[case::after_today(dual(aeroplane("e", ago(-1))), [0; 3])]
    fn only_flight_time_as_pilot_of_an_aeroplane_counts(
        #[case] parts: EntryParts,
        #[case] added: [i64; 3],
    ) {
        let mut applicant = Applicant::soloed();
        applicant.log(60, parts);
        let [as_pilot, dual, solo] = added;
        assert_eq!(applicant.minutes(), [as_pilot + 1, dual, solo + 1]);
    }

    /// Nobody with no pilot licence flies as co-pilot (reg 61.112(1)), so its
    /// time doesn't make up the 25 hours.
    #[test]
    fn co_pilot_time_does_not_reach_the_hours() {
        let mut applicant = Applicant::soloed();
        applicant.log(19 * 60, dual(aeroplane("e", ago(8))));
        applicant.log(5 * 60 - 1, solo(aeroplane("e", ago(7))));
        let co_pilot = EntryParts {
            capacity: Capacity::CoPilot,
            ..aeroplane("e", ago(6))
        };
        applicant.log(60, co_pilot);
        assert_eq!(applicant.minutes(), [24 * 60, 19 * 60, 5 * 60]);
        let row = applicant.row(FLIGHT_TIME);
        assert!(!row.result.is_met());
        assert_eq!(
            row.note.as_deref(),
            Some("Simulator sessions and flights in other aircraft categories are not counted.")
        );
    }

    #[rstest]
    #[case::the_examination(EXAMINATION, EXAM, ENGLISH)]
    #[case::general_english(GENERAL_ENGLISH, ENGLISH, EXAM)]
    fn what_the_pilot_records_meets_its_own_row(
        #[case] id: &str,
        #[case] own: &str,
        #[case] other: &str,
    ) {
        let mut applicant = Applicant::soloed();
        applicant.record("an-id-not-listed", 1);
        applicant.record(id, -1);
        assert_eq!((applicant.date(own), applicant.date(other)), (None, None));
        applicant.record(id, 0);
        assert_eq!(applicant.date(own), Some(TODAY));
        // It does not expire, and the first day it was met is given.
        applicant.record(id, 4000);
        assert_eq!(applicant.date(own), Some(ago(4000)));
        assert_eq!(applicant.date(other), None);
    }

    /// The owner's words (au-casa#189).
    #[test]
    fn general_english_says_who_accepts_it() {
        assert_eq!(
            Applicant::soloed().row(ENGLISH).description,
            "Assessed by CASA or an examiner, or accepted by a Part 141 or 142 operator after an \
             approved test."
        );
    }

    #[rstest]
    #[case::passed(aeroplane("e", ago(0)), 0, &[RPL_PASSED], true)]
    #[case::years_ago(aeroplane("e", ago(4000)), 4000, &[RPL_PASSED], true)]
    #[case::with_a_class_rating_failed(
        aeroplane("e", ago(1)),
        1,
        &[RPL_PASSED, (CheckPurpose::SingleEngineAeroplaneClassRating, CheckOutcome::Failed)],
        true
    )]
    #[case::failed(
        aeroplane("e", ago(1)),
        1,
        &[(CheckPurpose::RecreationalPilotLicence, CheckOutcome::Failed)],
        false
    )]
    #[case::for_another_licence(
        aeroplane("e", ago(1)),
        1,
        &[(CheckPurpose::PrivatePilotLicence, CheckOutcome::Passed)],
        false
    )]
    #[case::in_a_helicopter(flown("e", ago(1), "R44"), 1, &[RPL_PASSED], false)]
    #[case::in_a_session(session(1), 1, &[RPL_PASSED], false)]
    #[case::after_today(aeroplane("e", ago(-1)), -1, &[RPL_PASSED], false)]
    fn a_flight_test_passed_for_the_licence_in_an_aeroplane_is_required(
        #[case] on: EntryParts,
        #[case] days_ago: i64,
        #[case] purposes: &[(CheckPurpose, CheckOutcome)],
        #[case] met: bool,
    ) {
        let mut applicant = Applicant::soloed();
        applicant.tested(on, days_ago, purposes);
        let (result, _) = applicant.test();
        assert_eq!(result.expiry, met.then_some(Expiry::Never));
        assert_eq!(result.qualifying_assessments.len(), usize::from(met));
    }

    const PASSED_NOTE: &str = "A test in a simulator isn't counted.";
    const GENERAL_NOTE: &str =
        "A test in a simulator isn't counted. You must be eligible for the test on the day you \
         take it, or you're taken not to have passed (regs 61.235 and 61.240).";

    /// The flight test's note, which leaves the row met.
    fn test_note(applicant: &Applicant) -> String {
        let row = applicant.row(TEST);
        assert!(row.result.is_met());
        row.note.unwrap()
    }

    /// An applicant who passed a flight test 10 days ago, on 13 December 2026.
    fn tested_10_days_ago() -> Applicant {
        let mut applicant = Applicant::soloed();
        applicant.tested(aeroplane("e", ago(10)), 10, &[RPL_PASSED]);
        applicant
    }

    /// The architect's decision on au-casa#187: a flight test dated before one
    /// of these is still counted, and the note names both dates.
    #[rstest]
    #[case::birthday(|on: Date| Applicant {
        born: Some(on.replace_year(on.year() - 16).unwrap()),
        ..Applicant::default()
    }, "your 16th birthday")]
    #[case::examination(|on| Applicant {
        met: vec![RequirementMet::new(TermId::new(EXAMINATION), on)],
        ..Applicant::default()
    }, "the examination")]
    #[case::general_english(|on| Applicant {
        met: vec![RequirementMet::new(TermId::new(GENERAL_ENGLISH), on)],
        ..Applicant::default()
    }, "general English")]
    fn a_flight_test_dated_before_what_it_needs_says_so(
        #[case] with: fn(Date) -> Applicant,
        #[case] named: &str,
    ) {
        let note = |on| {
            test_note(&Applicant {
                logbook: tested_10_days_ago().logbook,
                ..with(on)
            })
        };
        assert_eq!(note(date!(2026 - 12 - 12)), PASSED_NOTE);
        assert_eq!(note(date!(2026 - 12 - 13)), PASSED_NOTE);
        assert_eq!(
            note(date!(2026 - 12 - 14)),
            format!(
                "The flight test you passed for this licence in an aeroplane is dated 13 December \
                 2026, before {named} (14 December 2026). You must be eligible on the day of the \
                 test, or you're taken not to have passed (regs 61.235 and 61.240). Check both \
                 dates."
            )
        );
    }

    #[test]
    fn each_date_that_a_flight_test_is_before_is_named() {
        let mut applicant = tested_10_days_ago();
        applicant.record(EXAMINATION, 9);
        applicant.record(GENERAL_ENGLISH, 2);
        assert_eq!(
            test_note(&applicant),
            "The flight test you passed for this licence in an aeroplane is dated 13 December \
             2026, before the examination (14 December 2026) and general English (21 \
             December 2026). You must be eligible on the day of the test, or you're taken not to \
             have passed (regs 61.235 and 61.240). Check each date."
        );
        applicant.born = Some(date!(2010 - 12 - 15));
        assert!(test_note(&applicant).contains(
            "before your 16th birthday (15 December 2026), the examination (14 December 2026) \
             and general English (21 December 2026)."
        ));
    }

    const ONE_COUNTED: &str = "The flight test you passed for this licence in an aeroplane is \
                               dated 13 December 2026, before the examination (18 December 2026).";
    const TWO_COUNTED: &str = "The last flight test you passed for this licence in an aeroplane \
                               is dated 15 December 2026, before the examination (18 December \
                               2026).";

    /// The note is about the last flight test that counts, so a later one with
    /// no such doubt settles it.
    #[test]
    fn a_later_flight_test_that_agrees_with_the_dates_settles_it() {
        let mut applicant = tested_10_days_ago();
        applicant.record(EXAMINATION, 5);
        applicant.tested(aeroplane("e", ago(8)), 8, &[RPL_PASSED]);
        assert!(test_note(&applicant).starts_with(TWO_COUNTED));
        applicant.tested(aeroplane("e", ago(5)), 5, &[RPL_PASSED]);
        assert_eq!(test_note(&applicant), PASSED_NOTE);
    }

    /// A later one that doesn't count settles nothing, and the note's words
    /// don't fit it.
    #[rstest]
    #[case::in_a_simulator(session(1), RPL_PASSED)]
    #[case::in_a_helicopter(flown("e", ago(1), "R44"), RPL_PASSED)]
    #[case::for_another_licence(
        aeroplane("e", ago(1)),
        (CheckPurpose::PrivatePilotLicence, CheckOutcome::Passed)
    )]
    #[case::failed(
        aeroplane("e", ago(1)),
        (CheckPurpose::RecreationalPilotLicence, CheckOutcome::Failed)
    )]
    fn the_note_is_true_with_a_later_flight_test_that_does_not_count(
        #[case] on: EntryParts,
        #[case] purpose: (CheckPurpose, CheckOutcome),
    ) {
        let mut applicant = tested_10_days_ago();
        applicant.record(EXAMINATION, 5);
        applicant.tested(on, 1, &[purpose]);
        assert!(test_note(&applicant).starts_with(ONE_COUNTED));
        applicant.tested(aeroplane("e", ago(8)), 8, &[RPL_PASSED]);
        assert!(test_note(&applicant).starts_with(TWO_COUNTED));
    }

    #[test]
    fn a_passed_flight_test_that_agrees_with_the_dates_says_nothing_of_eligibility() {
        assert_eq!(test_note(&Applicant::ready()), PASSED_NOTE);
        assert_eq!(test_note(&tested_10_days_ago()), PASSED_NOTE);
    }

    #[test]
    fn with_no_flight_test_passed_the_general_note_stands() {
        let mut applicant = Applicant::soloed();
        applicant.record(EXAMINATION, 5);
        assert_eq!(applicant.row(TEST).note.as_deref(), Some(GENERAL_NOTE));
    }

    #[test]
    fn a_failed_flight_test_ends_no_pass() {
        let failed = (CheckPurpose::RecreationalPilotLicence, CheckOutcome::Failed);
        let mut applicant = Applicant::ready();
        applicant.tested(aeroplane("e", ago(5)), 5, &[failed]);
        assert_eq!(applicant.not_met(), [""; 0]);
        applicant.logbook.assessments[0].date = ago(9);
        assert_eq!(applicant.not_met(), [""; 0]);
    }

    /// The answers a host opens the form with are the current questions' own,
    /// and find a flight test, passed or failed, whatever else it was for, and
    /// no other check.
    #[test]
    fn the_answers_say_that_an_assessment_is_a_flight_test() {
        let (_, answers) = Applicant::soloed().test();
        let review = AssessmentInformation {
            check_type: Some(CheckType::FlightReview),
            ..AssessmentInformation::default()
        };
        let on = entry(aeroplane("e", ago(1)));
        for (information, found) in [
            (flight_test(&[RPL_PASSED]), true),
            (
                flight_test(&[(CheckPurpose::RecreationalPilotLicence, CheckOutcome::Failed)]),
                true,
            ),
            (review, false),
        ] {
            let assessment = assessed("a", ago(1), "e", information);
            let stored = &assessment.authority_information[&casa()];
            assert_eq!(stored.holds_answers(&answers), found);
            let record = Record::Assessment {
                assessment: &assessment,
                entry: &on,
            };
            assert_eq!(Casa::new().problems_for(record, &answers), []);
        }
    }
}
