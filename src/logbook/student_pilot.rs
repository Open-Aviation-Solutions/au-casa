// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Solo flight as a student pilot, and what it rests on (regs 61.112 to
//! 61.115 and 61.1225(4)), for logbook-shared-kernel's
//! [`LicensingAuthority::student_pilot_privileges`](logbook_shared_kernel::LicensingAuthority::student_pilot_privileges),
//! as the owner decided on au-casa#178 and pilot-logbook#551.
//!
//! The regulations are quoted from CASR compilation 103 (F2026C01047).
//!
//! The ids are stable, as a host may keep them. A requirement's is its
//! regulation and, for the operator's assessment, `|` and the kind of solo
//! flight. None is the id of one of `requirements`.

use std::collections::BTreeMap;

use icao_shared_kernel::{AircraftType, FlightDuration};
use logbook_shared_kernel::authority::window::months_on;
use logbook_shared_kernel::{
    Assessment, AuthoritySpecificInformation, CurrencyResult, DateRange, Entry, EntryId,
    EventWindow, Expiry, HeldMedical, Logbook, PilotDetail, PrivilegeId, PrivilegePart,
    RequirementId, RequirementResult, SoloFlightTimeLimit, StudentPilotPrivilege,
    StudentPilotRequirement, Subject,
};
use serde_json::json;
use time::Date;

use super::assessment_information::{SoloFlightKind, CHECK_TYPE, SOLO_FLIGHT_KIND};
use super::totals::solo_flight_time;
use super::{
    assessment_information, medicals, not_dual_flight, AssessmentInformation, Casa, CheckOutcome,
    CheckType,
};

/// "Is at least 15" (reg 61.113(1)(b)).
const MINIMUM_AGE_YEARS: i32 = 15;
/// "Within the previous 30 days" (reg 61.115(1)(a)).
const CHECK_WINDOW_DAYS: u32 = 30;
/// "Would not exceed 3 hours" (reg 61.115(1)(b)).
const SOLO_LIMIT_MINUTES: i64 = 3 * 60;
/// What an aircraft with no ICAO type designator is recorded as.
const NO_DESIGNATOR: &str = "ZZZZ";

/// Solo flight as a student pilot, with where the pilot stands on `as_of`
/// against each requirement, in the regulations' order.
pub(super) fn solo_flight(
    casa: &Casa,
    reference_number: Option<&str>,
    date_of_birth: Option<Date>,
    medicals: &[HeldMedical],
    logbook: &Logbook,
    as_of: Date,
) -> StudentPilotPrivilege {
    let assessed = Assessed::by(as_of, logbook);
    let mut requirements = vec![
        arn(reference_number),
        age(date_of_birth, as_of),
        medical(medicals, as_of),
        dual_flight_check(&assessed),
        solo_time(casa, &assessed, logbook),
    ];
    let shared: Vec<RequirementId> = requirements.iter().map(|r| r.id.clone()).collect();
    let mut parts = Vec::new();
    for kind in SoloFlightKind::ALL {
        let assessment = operators_assessment(kind, &assessed);
        let mut rests_on = shared.clone();
        rests_on.push(assessment.id.clone());
        parts.push(PrivilegePart::new(part_name(kind), rests_on));
        requirements.push(assessment);
    }
    StudentPilotPrivilege::new(
        PrivilegeId::new("solo-flight-as-a-student-pilot"),
        "Solo flight as a student pilot",
        "61.112(1)",
        "Each flight must be approved by, and conducted under the supervision of, a flight \
         instructor authorised by a Part 141 or 142 operator, and be conducted under the VFR and \
         in accordance with the instructor's approval (reg 61.112(1)(c), (3)).",
        parts,
        requirements,
    )
}

fn part_name(kind: SoloFlightKind) -> &'static str {
    match kind {
        SoloFlightKind::CircuitTraining => "Circuit training",
        SoloFlightKind::FlightTrainingArea => "Between an aerodrome and its flight training area",
    }
}

/// The assessments made by a day, passed or failed, each with its entry and
/// its information. One whose entry is not in the logbook, which a host does
/// not let happen, is left out.
pub(super) struct Assessed<'a> {
    pub(super) as_of: Date,
    pub(super) assessments: Vec<(&'a Assessment, &'a Entry, AssessmentInformation)>,
}

impl<'a> Assessed<'a> {
    pub(super) fn by(as_of: Date, logbook: &'a Logbook) -> Self {
        let entries: BTreeMap<&EntryId, &Entry> = logbook
            .entries
            .iter()
            .map(|entry| (entry.id(), entry))
            .collect();
        let assessments = logbook
            .assessments
            .iter()
            .filter(|assessment| assessment.date <= as_of)
            .filter_map(|assessment| {
                let entry = *entries.get(&assessment.entry)?;
                Some((
                    assessment,
                    entry,
                    assessment_information(assessment, entry)?,
                ))
            })
            .collect();
        Self { as_of, assessments }
    }

    /// The dual flight checks with this outcome, each with the aircraft type
    /// it was in: "an in-flight assessment by a flight instructor" (reg
    /// 61.010), so one on an entry that is not a flight of dual instruction, a
    /// session among them, is not a dual flight check, as `problems_for`
    /// refuses it.
    fn dual_flight_checks(
        &self,
        outcome: CheckOutcome,
    ) -> impl Iterator<Item = (&'a Assessment, &'a AircraftType)> + '_ {
        self.assessments
            .iter()
            .filter(move |(_, entry, information)| {
                information.check_type == Some(CheckType::DualFlightCheck)
                    && information.outcome == Some(outcome)
                    && not_dual_flight(entry).is_none()
            })
            .filter_map(|&(assessment, entry, _)| match entry.subject() {
                Subject::Flight { aircraft, .. } => Some((assessment, &aircraft.aircraft_type)),
                Subject::Session { .. } => None,
            })
    }

    /// The operator's assessments for this kind of solo flight with this
    /// outcome, on any entry.
    fn operators_assessments(
        &self,
        kind: SoloFlightKind,
        outcome: CheckOutcome,
    ) -> impl Iterator<Item = &'a Assessment> + '_ {
        self.assessments
            .iter()
            .filter(move |(_, _, information)| {
                information.check_type == Some(CheckType::OperatorSoloFlightAssessment)
                    && information.solo_flight_kind == Some(kind)
                    && information.outcome == Some(outcome)
            })
            .map(|&(assessment, _, _)| assessment)
    }
}

/// Whether a pass still stands, given the day of the last failure that could
/// end it: a failure ends every pass before it and on its own day, as entries
/// on one day have no order to rely on (the owner, on au-casa#178).
fn stands(passed: &Assessment, last_failed: Option<Date>) -> bool {
    last_failed.is_none_or(|failed| passed.date > failed)
}

/// Reg 61.113(1)(a): the student pilot "has an ARN".
fn arn(reference_number: Option<&str>) -> StudentPilotRequirement {
    StudentPilotRequirement::new(
        RequirementId::new("61.113(1)(a)"),
        "ARN",
        "An aviation reference number (ARN)",
        "61.113(1)(a)",
        RequirementResult::Pilot {
            detail: PilotDetail::ReferenceNumber,
            met: reference_number.is_some_and(|number| !number.trim().is_empty()),
        },
    )
}

/// Reg 61.113(1)(b): the student pilot "is at least 15".
fn age(date_of_birth: Option<Date>, as_of: Date) -> StudentPilotRequirement {
    StudentPilotRequirement::new(
        RequirementId::new("61.113(1)(b)"),
        "At least 15 years old",
        "At least 15 years old on the day of the flight",
        "61.113(1)(b)",
        RequirementResult::Pilot {
            detail: PilotDetail::DateOfBirth,
            met: is_at_least(MINIMUM_AGE_YEARS, date_of_birth, as_of),
        },
    )
}

/// Whether a person is at least `years` old on `as_of`; not, with no date of
/// birth recorded.
pub(super) fn is_at_least(years: i32, date_of_birth: Option<Date>, as_of: Date) -> bool {
    birthday(years, date_of_birth).is_some_and(|birthday| birthday <= as_of)
}

/// The day a person reaches `years` old, which for one born on 29 February is
/// 1 March in a year with no 29 February.
pub(super) fn birthday(years: i32, date_of_birth: Option<Date>) -> Option<Date> {
    months_on(date_of_birth?, years * 12)
}

/// Reg 61.114(2)(a) and (4)(a): the student pilot "holds a class 1 or 2 medical
/// certificate" and "carries the medical certificate on the flight". Subreg (4)
/// is for a solo flight by day in a recreational aircraft, and (2) for any other
/// (subregs (1), (3)); the id keeps the first alone, as a host may store it. Or
/// a class 5 medical self-declaration, on which CASA EX01/24 exempts a student
/// pilot from holding one, in a recreational aircraft by day (s 8) or in any
/// other (s 7), with a copy of the record carried (s 14(1)). It is met by the
/// same rule as `medical_in_force`, so the two agree (au-casa#193).
///
/// What a class 5 permits is narrower than this privilege (s 10), and nothing
/// checks whether a flight keeps to it: the note says to keep within its
/// limits, and `medicals` gives a host where they are. It gives the least age
/// CASA gives one at (s 5), a year above this card's own, which is not checked. The other
/// alternatives are not listed as medicals (`logbook::medicals`), so the note
/// says they may serve (the owner, on pilot-logbook#551).
fn medical(medicals: &[HeldMedical], as_of: Date) -> StudentPilotRequirement {
    StudentPilotRequirement::new(
        RequirementId::new("61.114(2)"),
        "Class 1, class 2 or class 5 medical",
        "A class 1 or class 2 medical certificate, or a class 5 medical self-declaration, in force",
        "61.114(2), (4)",
        RequirementResult::Pilot {
            detail: PilotDetail::Medical,
            met: medicals.iter().any(|held| medicals::in_force(held, as_of)),
        },
    )
    .with_note(format!(
        "Carry the certificate, or a copy of your class 5 record. With a class 5 (from age 16), \
         keep within its limits; it counts only before its renewal date, and not after {}. A \
         recreational aviation medical practitioner's certificate, medical exemption or Basic \
         Class 2 may serve, but isn't counted here.",
        medicals::class_5_last_day()
    ))
}

/// Reg 61.115(1)(a): the student pilot "has, within the previous 30 days and
/// in the same type of aircraft, successfully completed a dual flight check".
/// The type is the ICAO designator the entry records, and the 30 days are
/// counted as the 90 of reg 61.395 are: a check counts on its own day and the
/// 29 after it.
///
/// A check recorded as `ZZZZ` is in no type that can be told from another, so
/// it is left out of `result` as well as `by_type` (the owner, on
/// au-casa#178), and the two agree: `result` is current exactly when a type is
/// listed. Nor does one on an entry that is not dual flight count, a session in
/// a simulator among them, as the check is done in flight
/// ([`Assessed::dual_flight_checks`]).
///
/// A generic designator, such as `GLID` (a glider with no designator of its
/// own), covers many types. A check recorded under it is counted and listed, as
/// au-casa#178 leaves out only `ZZZZ`, but it was in one actual type and does
/// not count for another, so the note says it can't be relied on.
///
/// A failed check ends each pass in its own type that is not after it
/// ([`stands`]), and none in another type. The regulation does not say so: the
/// owner decided it, on au-casa#178. So a pass and a failure on one day count
/// as failed, and a check passed on a later day counts again. A failed check
/// that would not have counted as a pass ends none.
fn dual_flight_check(assessed: &Assessed) -> StudentPilotRequirement {
    let mut last_failed: BTreeMap<&str, Date> = BTreeMap::new();
    for (assessment, aircraft_type) in assessed.dual_flight_checks(CheckOutcome::Failed) {
        let last = last_failed
            .entry(aircraft_type.as_str())
            .or_insert(assessment.date);
        *last = assessment.date.max(*last);
    }
    let window = || EventWindow::new(assessed.as_of, CHECK_WINDOW_DAYS, 1);
    let mut every_type = window();
    let mut by_type: BTreeMap<&str, (&AircraftType, EventWindow)> = BTreeMap::new();
    for (assessment, aircraft_type) in assessed.dual_flight_checks(CheckOutcome::Passed) {
        let designator = aircraft_type.as_str();
        if designator == NO_DESIGNATOR || !stands(assessment, last_failed.get(designator).copied())
        {
            continue;
        }
        every_type.record_assessment(assessment);
        by_type
            .entry(designator)
            .or_insert_with(|| (aircraft_type, window()))
            .1
            .record_assessment(assessment);
    }
    StudentPilotRequirement::new(
        RequirementId::new("61.115(1)(a)"),
        "Dual flight check",
        "An in-flight assessment by a flight instructor of your competency to conduct a solo \
         training flight, passed within the previous 30 days in the same type of aircraft as the \
         solo flight",
        "61.115(1)(a)",
        RequirementResult::Assessment {
            result: every_type.result(),
            by_type: by_type
                .into_values()
                .map(|(aircraft_type, window)| (aircraft_type.clone(), window.result()))
                .filter(|(_, result)| result.is_current())
                .collect(),
            answers: AuthoritySpecificInformation::new(json!({
                CHECK_TYPE: CheckType::DualFlightCheck.as_str(),
            })),
        },
    )
    .with_note(
        "The check must be in the same type of aircraft you'll fly solo. If you fail a later \
         check in that type, you need to pass another. Checks in a simulator, or in an aircraft \
         with no type designator of its own (such as ZZZZ or GLID), can't be relied on here.",
    )
}

/// Reg 61.115(1)(b): "as a result of the flight, his or her solo flight time
/// since he or she last successfully completed a dual flight check would not
/// exceed 3 hours".
///
/// It names no type, so the solo flight time is in any aircraft (the owner, on
/// au-casa#178), and the last check is the last in any aircraft, one recorded
/// as `ZZZZ` included, which paragraph (a) does not count. One in a simulator
/// is not a dual flight check, so it does not start the 3 hours again. A solo
/// flight on the day of the check counts as after it, as entries on one day
/// have no order to rely on (the owner, on au-casa#178). A later failure does
/// not change the 3 hours: they count from the last check passed, whether or
/// not that pass still stands for paragraph (a) (the owner, there too).
///
/// Subregulations (2) and (3) take the limit off some students, which is not
/// checked: the note sends the pilot to their instructor. Under (2), a student
/// "enrolled in an integrated training course". Under (3), one undergoing
/// training, conducted by a Part 141 operator, for a private or commercial
/// pilot licence with a rating for the aircraft's category, who either (a)
/// holds a recreational pilot licence with such a rating, or (b) has the
/// operator's written certification that it is satisfied the student is
/// competent to safely conduct a solo flight in an aircraft of that category,
/// and has met the competency standards for a recreational pilot licence with a
/// rating for it. (3)(a) is for a licence holder, whom this privilege is not for.
fn solo_time(casa: &Casa, assessed: &Assessed, logbook: &Logbook) -> StudentPilotRequirement {
    let since = assessed
        .dual_flight_checks(CheckOutcome::Passed)
        .map(|(assessment, _)| assessment.date)
        .max();
    let minutes = |minutes| FlightDuration::new(minutes).expect("not negative");
    let used = since.map_or(minutes(0), |since| {
        let range = DateRange {
            from: Some(since),
            until: Some(assessed.as_of),
        };
        solo_flight_time(casa, logbook, range)
    });
    StudentPilotRequirement::new(
        RequirementId::new("61.115(1)(b)"),
        "Solo flight time since the last dual flight check",
        "No more than 3 hours of solo flight time, in any aircraft, since the last dual flight \
         check passed, with the flight to be made included",
        "61.115(1)(b)",
        RequirementResult::SoloFlightTime(SoloFlightTimeLimit {
            since,
            used,
            limit: minutes(SOLO_LIMIT_MINUTES),
        }),
    )
    .with_note(
        "Passing a dual flight check in any type of aircraft starts the 3 hours again. Solo \
         flights on the day of the check count towards them. The limit doesn't apply to some \
         students on integrated courses or training with a Part 141 operator: ask your \
         instructor (reg 61.115(2) and (3)).",
    )
}

/// Reg 61.1225(4)(b)(ii): the student "has been assessed by the Part 141 or
/// 142 operator as competent to conduct the solo flight", which an instructor
/// must be satisfied of to approve one of its kind "for the first time". So
/// one passed never expires.
///
/// One failed ends each pass for its own kind of flight that is not after it
/// ([`stands`]), and none for the other kind. The regulation does not say so:
/// the owner decided it, on au-casa#178. So a pass and a failure on one day
/// count as failed, and one passed on a later day counts again.
fn operators_assessment(kind: SoloFlightKind, assessed: &Assessed) -> StudentPilotRequirement {
    let check_type = CheckType::OperatorSoloFlightAssessment;
    let last_failed = assessed
        .operators_assessments(kind, CheckOutcome::Failed)
        .map(|assessment| assessment.date)
        .max();
    let passed = assessed
        .operators_assessments(kind, CheckOutcome::Passed)
        .filter(|assessment| stands(assessment, last_failed));
    let (id, name) = match kind {
        SoloFlightKind::CircuitTraining => (
            "61.1225(4)|circuit-training-flight",
            "Operator's assessment for circuit training",
        ),
        SoloFlightKind::FlightTrainingArea => (
            "61.1225(4)|flight-training-area-flight",
            "Operator's assessment for flight to and from the flight training area",
        ),
    };
    StudentPilotRequirement::new(
        RequirementId::new(id),
        name,
        format!(
            "Assessed by the Part 141 or 142 operator as competent to conduct a solo flight of \
             this kind: a {}",
            kind.label()
        ),
        "61.1225(4)",
        RequirementResult::Assessment {
            result: never_expiring(passed, assessed.as_of),
            by_type: Vec::new(),
            answers: AuthoritySpecificInformation::new(json!({
                CHECK_TYPE: check_type.as_str(),
                SOLO_FLIGHT_KIND: kind.as_str(),
            })),
        },
    )
    .with_note("If you fail an assessment for this kind of solo flight, you need to pass another.")
}

/// The result of a requirement for one assessment `passed`, however long
/// before `as_of`.
pub(super) fn never_expiring<'a>(
    passed: impl Iterator<Item = &'a Assessment>,
    as_of: Date,
) -> CurrencyResult {
    let mut assessments: Vec<_> = passed.map(|assessment| assessment.id.clone()).collect();
    assessments.sort();
    CurrencyResult {
        expiry: (!assessments.is_empty()).then_some(Expiry::Never),
        reference: as_of,
        qualifying: Vec::new(),
        found: assessments.len(),
        qualifying_assessments: assessments,
        required: 1,
        look_back_days: 0,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use icao_shared_kernel::Capacity;
    use logbook_shared_kernel::{
        AuthorityId, EntryParts, LicensingAuthority, MedicalDate, Record, TermId,
    };
    use rstest::rstest;
    use time::macros::date;
    use time::Duration;

    use super::*;
    use crate::logbook::test_support::{assessed, entry, flown, simulated};
    use crate::logbook::{casa, currency, questions};

    const TODAY: Date = date!(2026 - 12 - 21);
    const CIRCUIT: &str = "61.1225(4)|circuit-training-flight";
    const TRAINING_AREA: &str = "61.1225(4)|flight-training-area-flight";
    const CHECK: &str = "61.115(1)(a)";
    const SOLO_TIME: &str = "61.115(1)(b)";

    /// A made-up student pilot's records.
    #[derive(Default)]
    struct Student {
        arn: Option<&'static str>,
        born: Option<Date>,
        medicals: Vec<HeldMedical>,
        logbook: Logbook,
    }

    impl Student {
        /// Every requirement met today: a check in a C172 5 days ago, an
        /// hour solo since, and the operator's assessment for each kind.
        fn ready() -> Self {
            let mut student = Self {
                arn: Some("123456"),
                born: Some(date!(2010 - 01 - 01)),
                medicals: vec![medical_of(casa(), "class-2-medical-certificate", TODAY)],
                logbook: Logbook::default(),
            };
            for kind in SoloFlightKind::ALL {
                student.assess(
                    dual("C172", 300),
                    300,
                    operators(kind, CheckOutcome::Passed),
                );
            }
            student.check("C172", 5, CheckOutcome::Passed);
            student.solo("C172", 4, 60);
            student
        }

        /// An assessment `days_ago` on an entry of these parts.
        fn assess(&mut self, parts: EntryParts, days_ago: i64, information: AssessmentInformation) {
            let id = format!("e{}", self.logbook.entries.len());
            let parts = EntryParts {
                id: EntryId::new(&id),
                ..parts
            };
            self.logbook.entries.push(entry(parts));
            self.logbook
                .assessments
                .push(assessed(&id, ago(days_ago), &id, information));
        }

        fn check(&mut self, designator: &str, days_ago: i64, outcome: CheckOutcome) {
            self.assess(dual(designator, days_ago), days_ago, check(outcome));
        }

        fn solo(&mut self, designator: &str, days_ago: i64, minutes: i64) {
            let id = format!("e{}", self.logbook.entries.len());
            let mut parts = flown(&id, ago(days_ago), designator);
            parts.flight_time = FlightDuration::new(minutes).unwrap();
            if let Subject::Flight { sole_occupant, .. } = &mut parts.subject {
                *sole_occupant = true;
            }
            self.logbook.entries.push(entry(parts));
        }

        fn privilege(&self) -> StudentPilotPrivilege {
            let mut answered = Casa::new().student_pilot_privileges(
                self.arn,
                self.born,
                &self.medicals,
                &self.logbook,
                TODAY,
            );
            assert_eq!(answered.len(), 1);
            answered.remove(0)
        }

        fn requirement(&self, id: &str) -> StudentPilotRequirement {
            let mut requirements = self.privilege().requirements;
            requirements.retain(|requirement| requirement.id.as_str() == id);
            assert_eq!(requirements.len(), 1, "{id}");
            requirements.remove(0)
        }

        fn is_met(&self, id: &str) -> bool {
            self.requirement(id).result.is_met()
        }

        /// The ids of the requirements not met.
        fn not_met(&self) -> Vec<String> {
            self.privilege()
                .requirements
                .into_iter()
                .filter(|requirement| !requirement.result.is_met())
                .map(|requirement| requirement.id.as_str().to_owned())
                .collect()
        }

        /// The dual flight check's result and the types listed, which agree:
        /// a type is listed exactly when the result is current, and the
        /// result expires with the last of them.
        fn checked(&self) -> (CurrencyResult, Vec<String>) {
            let requirement = self.requirement(CHECK);
            assert!(requirement.note.unwrap().contains("ZZZZ"));
            let RequirementResult::Assessment {
                result, by_type, ..
            } = requirement.result
            else {
                panic!("an assessment's");
            };
            assert_eq!(result.is_current(), !by_type.is_empty());
            assert!(by_type.iter().all(|(_, result)| result.is_current()));
            if result.is_current() {
                let last = by_type
                    .iter()
                    .filter_map(|(_, of_type)| match of_type.expiry {
                        Some(Expiry::On(expiry)) => Some(expiry),
                        _ => None,
                    });
                assert_eq!(result.expiry, last.max().map(Expiry::On));
            }
            let types = by_type.iter().map(|(t, _)| t.as_str().to_owned());
            (result, types.collect())
        }

        /// The day the 3 hours count from, and the minutes used and left.
        fn time(&self) -> (Option<Date>, i64, i64) {
            let RequirementResult::SoloFlightTime(limit) = self.requirement(SOLO_TIME).result
            else {
                panic!("solo flight time's");
            };
            assert_eq!(limit.limit.total_minutes(), 180);
            (
                limit.since,
                limit.used.total_minutes(),
                limit.left().total_minutes(),
            )
        }
    }

    fn ago(days: i64) -> Date {
        TODAY - Duration::days(days)
    }

    /// An hour of dual instruction.
    fn dual(designator: &str, days_ago: i64) -> EntryParts {
        EntryParts {
            capacity: Capacity::DualInstruction,
            ..flown("e", ago(days_ago), designator)
        }
    }

    /// An hour of dual instruction in a simulator.
    fn dual_session(days_ago: i64) -> EntryParts {
        EntryParts {
            capacity: Capacity::DualInstruction,
            ..simulated("s", ago(days_ago), "C172")
        }
    }

    fn outcome(passed: bool) -> CheckOutcome {
        if passed {
            CheckOutcome::Passed
        } else {
            CheckOutcome::Failed
        }
    }

    fn check(outcome: CheckOutcome) -> AssessmentInformation {
        AssessmentInformation {
            check_type: Some(CheckType::DualFlightCheck),
            outcome: Some(outcome),
            ..AssessmentInformation::default()
        }
    }

    fn operators(kind: SoloFlightKind, outcome: CheckOutcome) -> AssessmentInformation {
        AssessmentInformation {
            check_type: Some(CheckType::OperatorSoloFlightAssessment),
            outcome: Some(outcome),
            solo_flight_kind: Some(kind),
            ..AssessmentInformation::default()
        }
    }

    fn medical_of(authority: AuthorityId, id: &str, expiry: Date) -> HeldMedical {
        HeldMedical::new(
            authority,
            TermId::new(id),
            BTreeMap::from([(MedicalDate::Expiry, expiry)]),
            Vec::new(),
        )
    }

    #[test]
    fn a_student_with_every_record_meets_every_requirement() {
        let student = Student::ready();
        assert_eq!(student.not_met(), [""; 0]);
        // Never enough by itself.
        let privilege = student.privilege();
        for word in ["approved", "supervision", "61.112(1)(c), (3)"] {
            assert!(privilege.records_cannot_show.contains(word), "{word}");
        }
    }

    #[test]
    fn a_student_with_no_records_meets_none() {
        let student = Student::default();
        assert_eq!(
            student.not_met(),
            [
                "61.113(1)(a)",
                "61.113(1)(b)",
                "61.114(2)",
                CHECK,
                SOLO_TIME,
                CIRCUIT,
                TRAINING_AREA
            ]
        );
        assert_eq!(student.checked().1, [""; 0]);
        assert_eq!(student.time(), (None, 0, 180));
    }

    /// What a host relies on and the kernel does not check: each part rests
    /// on the privilege's requirements, each given once and in some part, and
    /// no id is one of `requirements` or `privileges_for`.
    #[test]
    fn the_kernels_guarantees_hold() {
        let privilege = Student::default().privilege();
        assert!(!privilege.records_cannot_show.trim().is_empty());
        let ids: Vec<_> = privilege.requirements.iter().map(|r| &r.id).collect();
        let once: BTreeSet<_> = ids.iter().copied().collect();
        assert_eq!(once.len(), ids.len());
        let rested_on: BTreeSet<_> = privilege.parts.iter().flat_map(|p| &p.rests_on).collect();
        assert_eq!(rested_on, once);
        for requirement in currency::requirements() {
            assert!(!once.contains(&requirement.id), "{:?}", requirement.id);
        }
        let everything = Casa::new()
            .ratings_and_endorsements()
            .into_iter()
            .map(|term| term.id)
            .chain([TermId::new("private-aeroplane")])
            .collect();
        for held in Casa::new().privileges_for(&everything) {
            assert_ne!(held.id, privilege.id);
        }
        let parts: Vec<_> = privilege
            .parts
            .iter()
            .map(|part| (part.name.as_str(), part.rests_on[5].as_str()))
            .collect();
        assert_eq!(
            parts,
            [
                ("Circuit training", CIRCUIT),
                (
                    "Between an aerodrome and its flight training area",
                    TRAINING_AREA
                ),
            ]
        );
        assert!(privilege.parts.iter().all(|part| part.rests_on.len() == 6));
    }

    #[rstest]
    #[case::none(None, false)]
    #[case::blank(Some(" "), false)]
    #[case::recorded(Some("123456"), true)]
    fn an_arn_is_required(#[case] arn: Option<&'static str>, #[case] met: bool) {
        let student = Student {
            arn,
            ..Student::default()
        };
        assert_eq!(student.is_met("61.113(1)(a)"), met);
    }

    #[rstest]
    #[case::the_day_before(date!(2011 - 12 - 22), TODAY, false)]
    #[case::on_the_birthday(date!(2011 - 12 - 21), TODAY, true)]
    #[case::born_on_29_february(date!(2012 - 02 - 29), date!(2027 - 02 - 28), false)]
    #[case::born_on_29_february_the_day_after(date!(2012 - 02 - 29), date!(2027 - 03 - 01), true)]
    fn at_least_15_is_from_the_15th_birthday(
        #[case] born: Date,
        #[case] on: Date,
        #[case] met: bool,
    ) {
        assert_eq!(age(Some(born), on).result.is_met(), met);
    }

    #[rstest]
    #[case::class_1(casa(), "class-1-medical-certificate", TODAY, true)]
    #[case::class_2(casa(), "class-2-medical-certificate", TODAY, true)]
    #[case::expired(casa(), "class-2-medical-certificate", ago(1), false)]
    #[case::one_not_listed(casa(), "basic-class-2", TODAY, false)]
    #[case::another_authoritys(
        AuthorityId::new("NZ", "CAA").unwrap(), "class-2-medical-certificate", TODAY, false
    )]
    fn a_medical_counts_only_if_it_is_listed_and_in_force(
        #[case] authority: AuthorityId,
        #[case] id: &str,
        #[case] expiry: Date,
        #[case] met: bool,
    ) {
        let student = Student {
            medicals: vec![medical_of(authority, id, expiry)],
            ..Student::default()
        };
        let requirement = student.requirement("61.114(2)");
        assert_eq!(requirement.result.is_met(), met);
        let note = requirement.note.unwrap();
        for other in [
            "recreational aviation medical practitioner's certificate",
            "medical exemption",
            "Basic Class 2",
        ] {
            assert!(note.contains(other), "{other}");
        }
    }

    /// The medical's row says that a class 5 counts, and its note where it
    /// stops (au-casa#193).
    #[test]
    fn the_medicals_row_says_what_counts() {
        let requirement = Student::default().requirement("61.114(2)");
        assert_eq!(requirement.name, "Class 1, class 2 or class 5 medical");
        assert_eq!(requirement.regulation, "61.114(2), (4)");
        assert_eq!(
            requirement.description,
            "A class 1 or class 2 medical certificate, or a class 5 medical self-declaration, in \
             force"
        );
        assert_eq!(
            requirement.note.unwrap(),
            "Carry the certificate, or a copy of your class 5 record. With a class 5 (from age \
             16), keep within its limits; it counts only before its renewal date, and not after 8 \
             February 2027. A recreational aviation medical practitioner's certificate, medical \
             exemption or Basic Class 2 may serve, but isn't counted here."
        );
    }

    /// What the kernel asks of the answers about a student pilot's privilege
    /// and nothing there checks: the card's medical requirement, whether each
    /// medical is in force for the privilege, and its last day, for every
    /// medical listed, on the days about each end it can have.
    #[test]
    fn the_card_and_the_medical_methods_agree() {
        const COMMENCES: Date = date!(2024 - 02 - 09);
        const LAST: Date = date!(2027 - 02 - 08);
        let casa_ = Casa::new();
        let privilege = Student::default().privilege().id;
        let born = date!(2000 - 01 - 01);
        let about = |day: Date| (-2..=2).map(move |days| day + Duration::days(days));
        let terms = casa_.medicals();
        assert_eq!(terms.len(), 3);
        for term in terms {
            let id = &term.term().id;
            let dates_of = |day: Option<Date>| {
                let dates = term.dates().iter().copied();
                dates.zip(day).collect::<BTreeMap<MedicalDate, Date>>()
            };
            let ends = [COMMENCES, TODAY, LAST].into_iter().flat_map(about);
            let mut seen = BTreeSet::new();
            for end in ends.map(Some).chain([None]) {
                let held = HeldMedical::new(casa(), id.clone(), dates_of(end), Vec::new());
                let in_force = |on| casa_.medical_in_force(&held, &privilege, on, born);
                let days: Vec<Date> = [COMMENCES, TODAY, LAST]
                    .into_iter()
                    .flat_map(about)
                    .collect();
                for &on in &days {
                    let card = Casa::new().student_pilot_privileges(
                        None,
                        Some(born),
                        std::slice::from_ref(&held),
                        &Logbook::default(),
                        on,
                    );
                    let medical = &card[0].requirements[2];
                    assert_eq!(medical.id.as_str(), "61.114(2)");
                    let context = format!("{} to {end:?} on {on}", id.as_str());
                    assert_eq!(medical.result.is_met(), in_force(on), "{context}");
                    seen.insert(in_force(on));
                    match casa_.medical_last_day_in_force(&held, &privilege, on, born) {
                        Some(Expiry::On(last)) => {
                            assert!(in_force(last), "{context}");
                            assert!(!in_force(last.next_day().unwrap()), "{context}");
                            assert_eq!(in_force(on), on <= last, "{context}");
                        }
                        Some(Expiry::Never) => panic!("every one ends: {context}"),
                        None => assert!(
                            days.iter().all(|&day| day > on || !in_force(day)),
                            "{context}"
                        ),
                    }
                }
            }
            assert_eq!(seen, BTreeSet::from([false, true]), "{}", id.as_str());
        }
    }

    /// The words are reg 61.010's definition of a dual flight check, with
    /// "your competency" for "the competency of a student pilot", then reg
    /// 61.115(1)(a)'s 30 days and type: a student with nothing recorded is
    /// told what one is (au-casa#183).
    #[test]
    fn the_dual_flight_check_says_what_one_is() {
        assert_eq!(
            Student::default().requirement(CHECK).description,
            "An in-flight assessment by a flight instructor of your competency to conduct a solo \
             training flight, passed within the previous 30 days in the same type of aircraft as \
             the solo flight"
        );
    }

    /// "Within the previous 30 days": current on the 30th day, the check's
    /// own being the first, and not on the 31st.
    #[rstest]
    #[case::on_its_day(0, true)]
    #[case::on_the_30th_day(29, true)]
    #[case::on_the_31st_day(30, false)]
    #[case::after_today(-1, false)]
    fn a_dual_flight_check_counts_for_30_days(#[case] days_ago: i64, #[case] current: bool) {
        let mut student = Student::default();
        student.check("C172", days_ago, CheckOutcome::Passed);
        let (result, types) = student.checked();
        assert_eq!(student.is_met(CHECK), current);
        assert_eq!(types.len(), usize::from(current));
        let passed = days_ago >= 0;
        assert_eq!(
            result.expiry,
            passed.then_some(Expiry::On(ago(days_ago - 30)))
        );
        // The 3 hours count from the last check, however long ago.
        assert_eq!(student.time().0, passed.then_some(ago(days_ago)));
    }

    #[test]
    fn a_dual_flight_check_counts_for_its_own_type() {
        let mut student = Student::default();
        student.check("P28A", 10, CheckOutcome::Passed);
        student.check("C172", 20, CheckOutcome::Passed);
        student.check("C172", 2, CheckOutcome::Passed);
        student.check("C152", 30, CheckOutcome::Passed);
        let (result, types) = student.checked();
        assert_eq!(types, ["C172", "P28A"]);
        assert_eq!(result.expiry, Some(Expiry::On(ago(2 - 30))));
        assert_eq!(result.found, 3);
    }

    /// Neither counts, nor starts the 3 hours again, nor ends a check passed
    /// before it in another type.
    #[rstest]
    #[case::failed(CheckOutcome::Failed, Capacity::DualInstruction)]
    #[case::not_dual_flight(CheckOutcome::Passed, Capacity::PilotInCommand)]
    fn a_check_failed_or_not_in_dual_flight_counts_for_nothing(
        #[case] outcome: CheckOutcome,
        #[case] capacity: Capacity,
    ) {
        let uncounted = |student: &mut Student| {
            let parts = EntryParts {
                capacity,
                ..dual("P28A", 1)
            };
            student.assess(parts, 1, check(outcome));
        };
        let mut student = Student::default();
        uncounted(&mut student);
        assert_eq!(student.checked().1, [""; 0]);
        assert_eq!(student.checked().0.expiry, None);
        assert_eq!(student.time().0, None);
        student.check("C172", 5, CheckOutcome::Passed);
        assert_eq!(student.checked().1, ["C172"]);
        assert_eq!(student.time().0, Some(ago(5)));
    }

    /// Checks in a C172, each days ago and with its outcome, in the order
    /// recorded, and whether a pass stands after them. The 3 hours count from
    /// the last one passed, whether or not it stands.
    #[rstest]
    #[case::passed_then_failed(&[(5, true), (1, false)], false)]
    #[case::failed_then_passed(&[(5, false), (1, true)], true)]
    #[case::recorded_out_of_order(&[(1, false), (5, true)], false)]
    #[case::passed_first_on_one_day(&[(5, true), (5, false)], false)]
    #[case::failed_first_on_one_day(&[(5, false), (5, true)], false)]
    #[case::passed_again(&[(9, true), (5, false), (1, true)], true)]
    #[case::passed_between_failures(&[(9, false), (5, true), (1, false)], false)]
    #[case::failed_after_today(&[(5, true), (-1, false)], true)]
    fn a_failed_dual_flight_check_ends_an_earlier_pass(
        #[case] checks: &[(i64, bool)],
        #[case] stands: bool,
    ) {
        let mut student = Student::default();
        for &(days_ago, passed) in checks {
            student.check("C172", days_ago, outcome(passed));
        }
        student.solo("C172", 0, 30);
        let (result, types) = student.checked();
        assert_eq!(student.is_met(CHECK), stands);
        // A pass that has ended is not found, even beside one that stands.
        assert_eq!(result.found, usize::from(stands));
        assert_eq!(types.len(), usize::from(stands));
        let last_passed = checks.iter().filter(|(_, passed)| *passed).map(|c| c.0);
        assert_eq!(student.time(), (last_passed.min().map(ago), 30, 150));
        let note = student.requirement(CHECK).note.unwrap();
        for words in [
            "such as ZZZZ or GLID",
            "can't be relied on here",
            "If you fail a later check in that type, you need to pass another",
        ] {
            assert!(note.contains(words), "{words}");
        }
    }

    /// A failure ends no pass in another type, and none at all when a pass on
    /// its entry would not have counted.
    #[rstest]
    #[case::the_same_type(dual("C172", 1), &["P28A"])]
    #[case::another_type(dual("C152", 1), &["C172", "P28A"])]
    #[case::no_designator(dual("ZZZZ", 1), &["C172", "P28A"])]
    #[case::a_simulator(dual_session(1), &["C172", "P28A"])]
    #[case::not_dual_flight(flown("e", ago(1), "C172"), &["C172", "P28A"])]
    fn a_failed_dual_flight_check_ends_a_pass_in_its_own_type_only(
        #[case] failed_on: EntryParts,
        #[case] left: &[&str],
    ) {
        let mut student = Student::default();
        student.check("C172", 5, CheckOutcome::Passed);
        student.check("P28A", 9, CheckOutcome::Passed);
        student.assess(failed_on, 1, check(CheckOutcome::Failed));
        let (result, types) = student.checked();
        assert_eq!(types, left);
        assert_eq!(result.found, left.len());
        assert_eq!(student.time().0, Some(ago(5)));
    }

    /// A check in a `ZZZZ` aircraft or a simulator is in neither `result` nor
    /// `by_type`, alone or beside one that counts. The first is still a dual
    /// flight check, and reg 61.115(1)(b) names no type, so it starts the 3
    /// hours again; the second is not "in-flight" (reg 61.010), so it does not.
    #[rstest]
    #[case::no_designator(dual("ZZZZ", 1), true)]
    #[case::a_simulator(dual_session(1), false)]
    fn a_check_with_no_type_to_list_is_not_counted(
        #[case] parts: EntryParts,
        #[case] starts_again: bool,
    ) {
        let mut student = Student::default();
        student.assess(parts.clone(), 1, check(CheckOutcome::Passed));
        let (result, types) = student.checked();
        assert_eq!((result.expiry, result.found, types.len()), (None, 0, 0));
        assert_eq!(student.time().0, starts_again.then_some(ago(1)));

        let mut student = Student::default();
        student.check("C172", 5, CheckOutcome::Passed);
        student.solo("C172", 4, 100);
        student.assess(parts, 1, check(CheckOutcome::Passed));
        student.solo("C172", 0, 30);
        let (result, types) = student.checked();
        assert_eq!(types, ["C172"]);
        assert_eq!(result.expiry, Some(Expiry::On(ago(5 - 30))));
        assert_eq!(
            student.time(),
            if starts_again {
                (Some(ago(1)), 30, 150)
            } else {
                (Some(ago(5)), 130, 50)
            }
        );
    }

    #[rstest]
    #[case::none(0, 180, true)]
    #[case::a_minute_under(179, 1, true)]
    #[case::exactly(180, 0, false)]
    #[case::over(200, 0, false)]
    fn the_limit_is_3_hours(#[case] solo: i64, #[case] left: i64, #[case] met: bool) {
        let mut student = Student::default();
        student.check("C172", 5, CheckOutcome::Passed);
        if solo > 0 {
            student.solo("C172", 3, solo);
        }
        assert_eq!(student.time(), (Some(ago(5)), solo, left));
        assert_eq!(student.is_met(SOLO_TIME), met);
        let note = student.requirement(SOLO_TIME).note.unwrap();
        assert!(note.starts_with(
            "Passing a dual flight check in any type of aircraft starts the 3 hours again."
        ));
        assert!(note.contains("reg 61.115(2) and (3)"));
    }

    /// Solo flight time in any aircraft, from the day of the last check in
    /// any aircraft, that day included, to today; not dual flight, nor a
    /// session.
    #[test]
    fn solo_flight_time_counts_from_the_day_of_the_last_check() {
        let mut student = Student::default();
        student.check("C172", 9, CheckOutcome::Passed);
        student.solo("C172", 7, 90);
        student.check("P28A", 6, CheckOutcome::Passed);
        student.solo("C172", 6, 20);
        student.solo("ZZZZ", 2, 30);
        student.solo("P28A", 0, 5);
        student.solo("P28A", -1, 45);
        student.logbook.entries.push(entry(dual("C172", 1)));
        student.logbook.entries.push(entry(dual_session(1)));
        assert_eq!(student.time(), (Some(ago(6)), 55, 125));
    }

    /// Each operator's assessment is for its own kind of flight, and does not
    /// expire. One failed ends a pass for its own kind only.
    #[rstest]
    #[case::circuit_training(SoloFlightKind::CircuitTraining, CIRCUIT, TRAINING_AREA)]
    #[case::flight_training_area(SoloFlightKind::FlightTrainingArea, TRAINING_AREA, CIRCUIT)]
    fn an_operators_assessment_is_for_its_kind(
        #[case] kind: SoloFlightKind,
        #[case] own: &str,
        #[case] other: &str,
    ) {
        let mut student = Student::default();
        let mut assess = |days_ago, outcome| {
            student.assess(dual("C172", days_ago), days_ago, operators(kind, outcome));
            (student.is_met(own), student.is_met(other))
        };
        assert_eq!(assess(-1, CheckOutcome::Passed), (false, false));
        assert_eq!(assess(400, CheckOutcome::Failed), (false, false));
        assert_eq!(assess(300, CheckOutcome::Passed), (true, false));
        // It is no dual flight check.
        assert_eq!(student.time().0, None);
        let RequirementResult::Assessment { result, .. } = student.requirement(own).result else {
            panic!("an assessment's");
        };
        assert_eq!((result.expiry, result.found), (Some(Expiry::Never), 1));

        let mut student = Student::ready();
        let failed = operators(kind, CheckOutcome::Failed);
        student.assess(dual("C172", 10), 10, failed);
        assert_eq!(student.not_met(), [own]);
        let note = student.requirement(own).note.unwrap();
        assert!(note.contains(
            "If you fail an assessment for this kind of solo flight, you need to pass another"
        ));
    }

    /// As for the dual flight check, by the day and not the order recorded.
    #[rstest]
    #[case::passed_then_failed(&[(5, true), (1, false)], false)]
    #[case::failed_then_passed(&[(5, false), (1, true)], true)]
    #[case::passed_first_on_one_day(&[(5, true), (5, false)], false)]
    #[case::failed_first_on_one_day(&[(5, false), (5, true)], false)]
    #[case::passed_again(&[(9, true), (5, false), (1, true)], true)]
    #[case::failed_after_today(&[(5, true), (-1, false)], true)]
    fn a_failed_operators_assessment_ends_an_earlier_pass(
        #[case] assessments: &[(i64, bool)],
        #[case] stands: bool,
    ) {
        let kind = SoloFlightKind::CircuitTraining;
        let mut student = Student::default();
        for &(days_ago, passed) in assessments {
            let information = operators(kind, outcome(passed));
            student.assess(dual("C172", days_ago), days_ago, information);
        }
        let RequirementResult::Assessment { result, .. } = student.requirement(CIRCUIT).result
        else {
            panic!("an assessment's");
        };
        assert_eq!(result.is_current(), stands);
        assert_eq!(result.found, usize::from(stands));
        assert_eq!(result.qualifying_assessments.len(), result.found);
    }

    /// An operator's assessment counts on any entry, so a failed one ends a
    /// pass from any entry too.
    #[rstest]
    #[case::another_type(dual("P28A", 1))]
    #[case::no_designator(dual("ZZZZ", 1))]
    #[case::a_simulator(dual_session(1))]
    fn an_operators_assessment_passed_or_failed_counts_on_any_entry(#[case] on: EntryParts) {
        let circuit = |outcome| operators(SoloFlightKind::CircuitTraining, outcome);
        let mut student = Student::default();
        student.assess(on.clone(), 1, circuit(CheckOutcome::Passed));
        assert!(student.is_met(CIRCUIT));

        let mut student = Student::ready();
        student.assess(on, 1, circuit(CheckOutcome::Failed));
        assert_eq!(student.not_met(), [CIRCUIT]);
    }

    /// The answers a host opens the form with are the current questions'
    /// own, and find an assessment of the kind, passed or failed, and no
    /// other.
    #[test]
    fn the_answers_say_which_kind_an_assessment_is() {
        let student = Student::ready();
        let kinds = [
            (CHECK, check(CheckOutcome::Failed)),
            (
                CIRCUIT,
                operators(SoloFlightKind::CircuitTraining, CheckOutcome::Failed),
            ),
            (
                TRAINING_AREA,
                operators(SoloFlightKind::FlightTrainingArea, CheckOutcome::Passed),
            ),
        ];
        let on = entry(dual("C172", 1));
        for (id, _) in &kinds {
            let RequirementResult::Assessment { answers, .. } = student.requirement(id).result
            else {
                panic!("an assessment's");
            };
            for (other, information) in &kinds {
                let assessment = assessed("a", ago(1), "e", information.clone());
                let stored = &assessment.authority_information[&casa()];
                assert_eq!(stored.holds_answers(&answers), id == other, "{id} {other}");
                let record = Record::Assessment {
                    assessment: &assessment,
                    entry: &on,
                };
                assert_eq!(Casa::new().problems_for(record, &answers), []);
                let mut kept = answers.clone();
                questions::ASSESSMENT.retain_applicable_answers_for(record, &mut kept);
                assert_eq!(kept, answers);
            }
        }
    }
}
