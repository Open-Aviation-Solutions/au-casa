// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reg 61.745: the flight review for an aircraft class rating.

use std::collections::BTreeMap;

use logbook_shared_kernel::authority::window::add_months_clamped;
use logbook_shared_kernel::{
    Assessment, AssessmentAccumulator, AssessmentCurrencyCheck, AssessmentId, CurrencyResult,
    Entry, EntryId, Expiry, SubjectId,
};
use time::Date;

use super::renewal;
use crate::aircraft::AircraftClassRating;
use crate::logbook::guards::is_class_rating;
use crate::logbook::{
    assessment_information, AssessedPurpose, AssessmentInformation, CheckOutcome, CheckPurpose,
    CheckType, PurposeKind,
};

/// "The end of the 24th month after the month in which the holder
/// completes the review" (reg 61.745(1A)(a)).
const VALID_MONTHS: u32 = 24;
/// "The validity of the previous flight review is due to expire within 3
/// months after the holder successfully completes the flight review" (reg
/// 61.745(1A)(b)(ii)).
const EARLY_RENEWAL_MONTHS: i32 = 3;
const REQUIRED: usize = 1;

/// Reg 61.745(1): the holder of an aircraft class rating may exercise its
/// privileges "only if the holder has a valid flight review for the
/// rating", which is valid to "the end of the 24th month after the month in
/// which the holder completes the review" (reg 61.745(1A)(a)): a review
/// completed on any day of a month is valid to the last day of the 24th
/// month after it, so one completed on 1 March 2024 and one on 31 March 2024
/// are both valid to 31 March 2026. If "the holder already has a
/// valid flight review for the rating (the previous flight review)" and its
/// "validity ... is due to expire within 3 months after the holder
/// successfully completes the flight review", the review is valid "at the
/// end of the 24th month after the validity of the previous flight review
/// expires" (reg 61.745(1A)(b)), as the instrument proficiency check's is
/// ([`renewal`]): one completed from 1 January 2026 to the last day of a
/// previous flight review valid to 31 March 2026 is valid to 31 March 2028.
/// Every check that satisfies [`satisfies_flight_review`] is "taken to have
/// successfully completed a flight review" for that (reg 61.745(3)), so
/// each may renew. The previous flight review is read as the one valid
/// longest. The review the holder is valid by is the one valid longest.
///
/// A check counts when CASA's information on the assessment records it as
/// passed for something reg 61.745(3) takes as a completed flight review
/// for the rating ([`passed`]: a flight test, for the rating, an
/// operational rating or, in a single-engine class, a pilot licence or a
/// category rating of the class's category for an existing licence (reg
/// 61.730(3)); a flight review, for the rating, as it
/// may be for another rating only), as a check that reg 61.745(3) takes as
/// a completed flight review ([`satisfies_flight_review`]), and it was
/// conducted "in an aircraft of the class covered by the rating" (reg
/// 61.745(2)(a)). The
/// assessment's aircraft is that of the entry it names: an assessment whose
/// entry is not among those given, is of a session, or whose entry's type is
/// of no known class, does not count. A failed check counts for nothing; it does
/// not end a valid review.
pub(crate) struct FlightReview<'a> {
    reference: Date,
    class_rating: AircraftClassRating,
    /// The entries that record a flight in an aircraft of the class.
    entries: BTreeMap<&'a EntryId, &'a Entry>,
    /// The checks that count, by the date of each, up to the reference.
    passed: Vec<(Date, AssessmentId)>,
}

impl<'a> FlightReview<'a> {
    /// The check for `class_rating`, finding each assessment's aircraft
    /// among `entries`. The caller passes the entries
    /// [`Casa::counts`](crate::Casa) lets through, as the kernel's `run`
    /// would: this check is not run over entries, so it does not apply that
    /// gate itself.
    pub(crate) fn new(
        reference: Date,
        class_rating: AircraftClassRating,
        entries: impl IntoIterator<Item = &'a Entry>,
    ) -> Self {
        let entries = entries
            .into_iter()
            .filter(|entry| matches!(entry.subject().id(), SubjectId::Flight(_)))
            .filter(|entry| is_class_rating(entry, class_rating))
            .map(|entry| (entry.id(), entry))
            .collect();
        Self {
            reference,
            class_rating,
            entries,
            passed: Vec::new(),
        }
    }
}

/// The result of the flight review requirement for flying single-engine
/// aeroplanes (regs 61.375(4) and 61.745): the single-engine class
/// rating's review, or the multi-engine class rating's, since the
/// multi-engine class rating is an appropriate class rating for an aeroplane
/// in the single-engine class (reg 61.375(4)(b)). It is current through the
/// later of the two, each worked out on its own, since each is a review for
/// its own rating (reg 61.745(1A)(b) renews a review "for the rating"); the
/// reviews found are both's.
pub(crate) fn either(
    single_engine: CurrencyResult,
    multi_engine: CurrencyResult,
) -> CurrencyResult {
    let later = |a: Option<Expiry>, b: Option<Expiry>| match (a, b) {
        (Some(Expiry::Never), _) | (_, Some(Expiry::Never)) => Some(Expiry::Never),
        (Some(Expiry::On(a)), Some(Expiry::On(b))) => Some(Expiry::On(a.max(b))),
        (a, None) => a,
        (None, b) => b,
    };
    let mut qualifying_assessments = single_engine.qualifying_assessments;
    qualifying_assessments.extend(multi_engine.qualifying_assessments);
    qualifying_assessments.sort();
    CurrencyResult {
        expiry: later(single_engine.expiry, multi_engine.expiry),
        found: single_engine.found + multi_engine.found,
        qualifying_assessments,
        ..single_engine
    }
}

/// The latest day a review can have been completed on and not be valid on
/// `reference`, as one that renews nothing: the last day of the 25th month
/// before `reference`'s, since one completed in the 24th month before it is
/// valid to the end of `reference`'s month. A review that renews a previous
/// one within the 3 months before it expires can be valid from up to 3
/// months earlier still (reg 61.745(1A)(b)), so the look-back reaches back
/// that far more. Only the reported `look_back_days` is taken from it;
/// whether a review is valid is [`renewal::validity`]'s.
fn cutoff(reference: Date) -> Date {
    reference
        .replace_day(1)
        .ok()
        .and_then(|first| {
            add_months_clamped(
                first,
                -i32::try_from(VALID_MONTHS).ok()? - EARLY_RENEWAL_MONTHS,
            )
        })
        .and_then(Date::previous_day)
        .unwrap_or(Date::MIN)
}

/// Whether a passed check of this type is taken as a completed flight
/// review (regs 61.745(3) and (3A)). Every check those name is, as
/// pilot-logbook had it; a dual flight check (reg 61.010) and an operator's
/// assessment for a solo flight (reg 61.1225(4)(b)(ii)) are not among them.
/// The match is exhaustive so that a type added later is decided here.
fn satisfies_flight_review(check_type: CheckType) -> bool {
    match check_type {
        CheckType::FlightTest
        | CheckType::FlightReview
        | CheckType::OperatorProficiencyCheck
        | CheckType::InstrumentProficiencyCheck
        | CheckType::NightVisionImagingSystemProficiencyCheck
        | CheckType::AerialApplicationProficiencyCheck
        | CheckType::InstructorProficiencyCheck
        | CheckType::ExaminerProficiencyCheck => true,
        CheckType::DualFlightCheck | CheckType::OperatorSoloFlightAssessment => false,
    }
}

/// Whether the check was passed for `class_rating`: a flight test, which has
/// no outcome of its own, when it was passed for a purpose that reg
/// 61.745(3) takes as a flight review for the rating ([`reviews`]); a
/// flight review, which has none either, when it was passed for the rating
/// ("a flight review for the rating", reg 61.745(1)), and not for another
/// rating only, such as the night VFR rating; and any other check by its
/// outcome.
fn passed(information: &AssessmentInformation, class_rating: AircraftClassRating) -> bool {
    match information.check_type {
        Some(CheckType::FlightTest) => information.check_purposes.iter().any(|assessed| {
            assessed.outcome == CheckOutcome::Passed && reviews(assessed.purpose, class_rating)
        }),
        Some(CheckType::FlightReview) => {
            information
                .flight_review_ratings
                .contains(&AssessedPurpose {
                    purpose: CheckPurpose::class_rating(class_rating),
                    outcome: CheckOutcome::Passed,
                })
        }
        _ => information.outcome == Some(CheckOutcome::Passed),
    }
}

/// Whether a flight test passed for `purpose`, in an aircraft of the class
/// (the entries the check reads are only those), is taken as a flight
/// review for `class_rating` (reg 61.745(3)): one that "passes the flight
/// test for the rating" ((a)), or "the flight test for an operational
/// rating in an aircraft of the class" ((b)).
///
/// The flight test for the rating is the class rating's own, or, for a
/// single-engine class, a pilot licence's with the class's category
/// rating: the Part 61 Manual of Standards, Schedule 5, Appendix L.1,
/// clause 1.2, says "An applicant who completes a flight test in an
/// aeroplane covered by the single-engine aeroplane class rating and meets
/// the flight test standard for the grant of a pilot licence with aeroplane
/// category rating is taken to meet these flight test requirements", and
/// Appendices L.2 and L.3, clause 1.2, say the same of the single-engine
/// helicopter and gyroplane classes and their categories
/// ([`taken_as_class_rating_test`]). That is any pilot licence (reg 61.010;
/// Schedule 5's Sections G to K set a "category rating flight test" for each),
/// the category rating that comes with it implied by the aircraft (reg
/// 61.155(2)(b)); and a category rating's for an existing pilot licence,
/// whose applicant "must meet the requirements for the grant of the pilot
/// licence with the aircraft category rating" (reg 61.730(3)). Appendix L.5
/// (multi-engine aeroplane) says nothing of the kind, Appendix L.4 (airship)
/// is reserved, and Section L has no appendix for the powered-lift aircraft
/// class rating, so each of those is met by its own test only. A test for
/// another class rating, or for an endorsement, is none of these.
///
/// Not counted, so that the check under-reports, the safe direction:
/// completing flight training for a design feature endorsement in an
/// aircraft of the class ((c)), which has no check type; a flight review
/// for a pilot type rating in a type prescribed for the class ((d), reg
/// 61.061), as [`CheckPurpose`] has no type ratings; and a class rating's
/// flight test in an approved flight simulator (reg 61.245(1)(b)(ii)), or a
/// proficiency check in an approved flight simulation training device
/// ((e)(ii)), since a session's check does not count.
///
/// Not read, and this one can over-report: reg 61.745(4), that (a) "does
/// not apply if the holder was taken to have met the requirements for the
/// grant of the rating under subregulation 61.480(3)". Nothing records how
/// a rating was granted, so a holder whose class rating came that way is
/// shown a review from a later pilot licence's flight test, which (4) says
/// is not one for them, until the record says how a rating was granted.
fn reviews(purpose: CheckPurpose, class_rating: AircraftClassRating) -> bool {
    purpose == CheckPurpose::class_rating(class_rating)
        || purpose.kind() == PurposeKind::OperationalRating
        || taken_as_class_rating_test(class_rating).is_some_and(|category_rating| {
            purpose.kind() == PurposeKind::Licence || purpose == category_rating
        })
}

/// The category rating whose grant with a pilot licence, in an aircraft of
/// the class, is taken to meet `class_rating`'s flight test (Schedule 5,
/// Appendices L.1 to L.3, clause 1.2); `None` for a class whose appendix
/// says nothing of the kind.
fn taken_as_class_rating_test(class_rating: AircraftClassRating) -> Option<CheckPurpose> {
    use AircraftClassRating::*;
    match class_rating {
        SingleEngineAeroplane => Some(CheckPurpose::AeroplaneCategoryRating),
        SingleEngineHelicopter => Some(CheckPurpose::HelicopterCategoryRating),
        SingleEngineGyroplane => Some(CheckPurpose::GyroplaneCategoryRating),
        MultiEngineAeroplane | PoweredLiftAircraft | Airship => None,
    }
}

impl AssessmentAccumulator for FlightReview<'_> {
    fn accept_assessment(&mut self, assessment: &Assessment) {
        // An assessment dated after the reference has not happened yet.
        if assessment.date > self.reference {
            return;
        }
        let Some(entry) = self.entries.get(&assessment.entry) else {
            return;
        };
        let Some(information) = assessment_information(assessment, entry) else {
            return;
        };
        if passed(&information, self.class_rating)
            && information.check_type.is_some_and(satisfies_flight_review)
        {
            self.passed.push((assessment.date, assessment.id.clone()));
        }
    }
}

impl AssessmentCurrencyCheck for FlightReview<'_> {
    fn result(&self) -> CurrencyResult {
        let mut passed = self.passed.clone();
        passed.sort();
        // Each kind of check that counts renews: reg 61.745(3).
        let passes: Vec<(Date, bool)> = passed.iter().map(|(on, _)| (*on, true)).collect();
        let validity = renewal::validity(&passes, VALID_MONTHS, EARLY_RENEWAL_MONTHS);
        let latest = validity.longest.map(|(to, _)| to);
        let mut valid: Vec<AssessmentId> = passed
            .into_iter()
            .zip(validity.each)
            .filter(|(_, to)| *to >= self.reference)
            .map(|((_, id), _)| id)
            .collect();
        valid.sort();
        CurrencyResult {
            // The first day it is not valid.
            expiry: latest.and_then(Date::next_day).map(Expiry::On),
            reference: self.reference,
            qualifying: Vec::new(),
            found: valid.len(),
            qualifying_assessments: valid,
            required: REQUIRED,
            look_back_days: (self.reference - cutoff(self.reference)).whole_days(),
        }
    }
}

#[cfg(test)]
mod tests {
    use logbook_shared_kernel::{AssessmentId, AuthoritySpecificInformation, EntryId, EntryParts};
    use serde_json::json;
    use time::macros::date;
    use time::Duration;

    use super::*;
    use crate::logbook::test_support::{
        aeroplane, assessed, entry, flight_review, flight_test, flown, simulated, unclassified,
    };
    use crate::logbook::{casa, CheckPurpose};

    use AircraftClassRating::{MultiEngineAeroplane as Mea, SingleEngineAeroplane as Sea};

    const REFERENCE: Date = date!(2024 - 09 - 01);
    const ON: Date = date!(2024 - 05 - 24);

    /// A check of this type with this outcome, in entry `e`: a flight test's
    /// for the private pilot licence, as a flight test has no outcome of
    /// its own, which counts for the single-engine aeroplane class rating
    /// only; and a flight review's for each aeroplane class rating, as it
    /// has none either, so that its aircraft's class decides which it
    /// counts for.
    fn checked(on: Date, check_type: CheckType, outcome: CheckOutcome) -> Assessment {
        let information = match check_type {
            CheckType::FlightTest => flight_test(&[(CheckPurpose::PrivatePilotLicence, outcome)]),
            CheckType::FlightReview => flight_review(&[
                (CheckPurpose::SingleEngineAeroplaneClassRating, outcome),
                (CheckPurpose::MultiEngineAeroplaneClassRating, outcome),
            ]),
            _ => AssessmentInformation {
                check_type: Some(check_type),
                outcome: Some(outcome),
                ..AssessmentInformation::default()
            },
        };
        assessed("a", on, "e", information)
    }

    /// A passed flight review, in entry `e`.
    fn passed(on: Date) -> Assessment {
        checked(on, CheckType::FlightReview, CheckOutcome::Passed)
    }

    /// A passed flight review, `id`, in entry `e`.
    fn passed_as(id: &str, on: Date) -> Assessment {
        Assessment {
            id: AssessmentId::new(id),
            ..passed(on)
        }
    }

    /// The check for `class_rating`, over these entries and assessments.
    fn result(
        class_rating: AircraftClassRating,
        entries: &[EntryParts],
        assessments: &[Assessment],
    ) -> CurrencyResult {
        let entries: Vec<Entry> = entries.iter().cloned().map(entry).collect();
        let mut check = FlightReview::new(REFERENCE, class_rating, &entries);
        for assessment in assessments {
            check.accept_assessment(assessment);
        }
        check.result()
    }

    /// Entry `e`, a flight in a single-engine aeroplane.
    fn single_engine() -> Vec<EntryParts> {
        vec![aeroplane("e", ON)]
    }

    #[test]
    fn a_passed_review_is_valid_to_the_end_of_the_24th_month_after_its_month() {
        let r = result(Sea, &single_engine(), &[passed(ON)]);
        assert!(r.is_current());
        assert_eq!(r.found, 1);
        assert_eq!(r.current_through(), Some(Expiry::On(date!(2026 - 05 - 31))));
        assert_eq!(r.qualifying_assessments, [AssessmentId::new("a")]);
    }

    /// Every day of a month is valid to the same month's end, a leap
    /// February's included, and across a year's end.
    #[test]
    fn every_day_of_a_month_is_valid_to_the_same_months_end() {
        let current_through = |on| {
            let entries = [aeroplane("e", on)].map(entry);
            let mut check = FlightReview::new(on, Sea, &entries);
            check.accept_assessment(&passed(on));
            check.result().current_through()
        };
        for (first, last, through) in [
            (
                date!(2022 - 02 - 01),
                date!(2022 - 02 - 28),
                date!(2024 - 02 - 29),
            ),
            (
                date!(2023 - 12 - 01),
                date!(2023 - 12 - 31),
                date!(2025 - 12 - 31),
            ),
        ] {
            let mut on = first;
            while on <= last {
                assert_eq!(current_through(on), Some(Expiry::On(through)), "{on}");
                on = on.next_day().unwrap();
            }
        }
    }

    /// One completed in the 24th month before the reference's is valid to
    /// that month's end; one completed in the month before that is not.
    #[test]
    fn the_windows_edge_is_the_first_day_of_the_24th_month_before_the_references() {
        let inside = result(Sea, &single_engine(), &[passed(date!(2022 - 09 - 01))]);
        assert!(inside.is_current());
        assert_eq!(inside.found, 1);
        assert_eq!(
            inside.current_through(),
            Some(Expiry::On(date!(2024 - 09 - 30)))
        );
        // Reaching back 3 months further, for a review that renews one.
        assert_eq!(inside.look_back_days, 824);
        let outside = result(Sea, &single_engine(), &[passed(date!(2022 - 08 - 31))]);
        assert!(!outside.is_current());
        assert_eq!(outside.found, 0);
        assert_eq!(outside.expiry, Some(Expiry::On(REFERENCE)));
    }

    /// A review is counted as found exactly while it is valid, and the
    /// look-back reported reaches it whenever it is, over every day of three
    /// years: it reaches back 3 months further, for a review that renews one.
    #[test]
    fn a_review_is_found_exactly_while_it_is_valid() {
        let mut on = date!(2021 - 06 - 01);
        while on <= REFERENCE {
            let r = result(Sea, &single_engine(), &[passed(on)]);
            assert_eq!(r.found == 1, r.is_current(), "{on}");
            let reached = on > REFERENCE - Duration::days(r.look_back_days);
            assert!(reached || !r.is_current(), "{on}");
            on = on.next_day().unwrap();
        }
    }

    /// The latest review is the one the holder's is valid by.
    #[test]
    fn the_latest_passed_review_sets_the_expiry() {
        let earlier = passed_as("b", date!(2023 - 01 - 10));
        let r = result(Sea, &single_engine(), &[passed(ON), earlier]);
        assert_eq!(r.found, 2);
        assert_eq!(
            r.qualifying_assessments,
            [AssessmentId::new("a"), AssessmentId::new("b")]
        );
        assert_eq!(r.current_through(), Some(Expiry::On(date!(2026 - 05 - 31))));
    }

    /// A review completed from the 1st of the 3rd month before the one the
    /// previous flight review ends in runs from that expiry (reg 61.745(1A)(b)),
    /// as the instrument proficiency check's does; one before the window
    /// opens does not, and so shortens nothing but renews nothing.
    #[test]
    fn a_review_in_the_3_months_before_expiry_runs_from_the_expiry() {
        let existing = passed(ON);
        let renewed = |on| {
            let later = passed_as("b", on);
            let entries = single_engine().into_iter().map(entry).collect::<Vec<_>>();
            let mut check = FlightReview::new(date!(2026 - 07 - 01), Sea, &entries);
            check.accept_assessment(&existing);
            check.accept_assessment(&later);
            let r = check.result();
            r.current_through()
        };
        // The previous flight review is valid to 31 May 2026.
        assert_eq!(
            renewed(date!(2026 - 02 - 28)),
            Some(Expiry::On(date!(2028 - 02 - 29)))
        );
        assert_eq!(
            renewed(date!(2026 - 03 - 01)),
            Some(Expiry::On(date!(2028 - 05 - 31)))
        );
        assert_eq!(
            renewed(date!(2026 - 05 - 31)),
            Some(Expiry::On(date!(2028 - 05 - 31)))
        );
        assert_eq!(
            renewed(date!(2026 - 06 - 01)),
            Some(Expiry::On(date!(2028 - 06 - 30)))
        );
    }

    /// The requirement for single-engine aeroplanes is current through the
    /// later of the single-engine and multi-engine reviews.
    #[test]
    fn either_is_current_through_the_later_review() {
        let one = |on, entry_id: &str| {
            let entries = [entry(aeroplane("s", ON)), entry(flown("m", ON, "PA44"))];
            let mut check =
                FlightReview::new(REFERENCE, if entry_id == "s" { Sea } else { Mea }, &entries);
            let rating = if entry_id == "s" {
                CheckPurpose::SingleEngineAeroplaneClassRating
            } else {
                CheckPurpose::MultiEngineAeroplaneClassRating
            };
            check.accept_assessment(&assessed(
                entry_id,
                on,
                entry_id,
                flight_review(&[(rating, CheckOutcome::Passed)]),
            ));
            check.result()
        };
        let lapsed = one(date!(2021 - 01 - 10), "s");
        let valid = one(ON, "m");
        assert!(!lapsed.is_current());
        for r in [
            either(lapsed.clone(), valid.clone()),
            either(valid.clone(), lapsed.clone()),
        ] {
            assert!(r.is_current());
            assert_eq!(r.current_through(), Some(Expiry::On(date!(2026 - 05 - 31))));
            assert_eq!(r.found, 1);
            assert_eq!(r.qualifying_assessments, [AssessmentId::new("m")]);
        }
        let neither = either(
            one(date!(2021 - 01 - 10), "s"),
            one(date!(2021 - 02 - 10), "m"),
        );
        assert!(!neither.is_current());
        assert_eq!(neither.expiry, Some(Expiry::On(date!(2023 - 03 - 01))));
        assert_eq!(neither.found, 0);
        assert_eq!(either(one(ON, "s"), one(ON, "m")).found, 2);
    }

    #[test]
    fn only_a_passed_check_counts() {
        let failed = checked(ON, CheckType::FlightReview, CheckOutcome::Failed);
        assert_eq!(result(Sea, &single_engine(), &[failed]).expiry, None);
        let no_outcome = assessed("a", ON, "e", flight_review(&[]));
        assert_eq!(result(Sea, &single_engine(), &[no_outcome]).expiry, None);
        // A flight review has no outcome of its own.
        let own_outcome = assessed(
            "a",
            ON,
            "e",
            AssessmentInformation {
                outcome: Some(CheckOutcome::Passed),
                ..flight_review(&[])
            },
        );
        assert_eq!(result(Sea, &single_engine(), &[own_outcome]).expiry, None);
        let no_type = assessed(
            "a",
            ON,
            "e",
            AssessmentInformation {
                outcome: Some(CheckOutcome::Passed),
                ..AssessmentInformation::default()
            },
        );
        assert_eq!(result(Sea, &single_engine(), &[no_type]).expiry, None);
    }

    /// A flight test passed for these purposes, in entry `e`.
    fn tested(purposes: &[(CheckPurpose, CheckOutcome)]) -> Assessment {
        assessed("a", ON, "e", flight_test(purposes))
    }

    /// Whether a flight test passed for `purpose`, in entry `e` flown in
    /// `designator`, gives `class_rating` a flight review.
    fn renews(class_rating: AircraftClassRating, designator: &str, purpose: CheckPurpose) -> bool {
        let test = tested(&[(purpose, CheckOutcome::Passed)]);
        result(class_rating, &[flown("e", ON, designator)], &[test]).is_current()
    }

    /// "Passes the flight test for the rating" (reg 61.745(3)(a)).
    #[test]
    fn a_flight_test_for_the_class_rating_counts() {
        use CheckPurpose::{MultiEngineAeroplaneClassRating, SingleEngineAeroplaneClassRating};
        assert!(renews(Sea, "C172", SingleEngineAeroplaneClassRating));
        assert!(renews(Mea, "PA44", MultiEngineAeroplaneClassRating));
    }

    /// A flight test for another class rating is not the flight test for
    /// this one, even in an aircraft of this one's class.
    #[test]
    fn a_flight_test_for_another_class_rating_does_not_count() {
        use CheckPurpose::{MultiEngineAeroplaneClassRating, SingleEngineAeroplaneClassRating};
        assert!(!renews(Sea, "C172", MultiEngineAeroplaneClassRating));
        assert!(!renews(Mea, "PA44", SingleEngineAeroplaneClassRating));
    }

    /// A pilot licence's flight test, or a category rating's for an
    /// existing licence, in an aircraft of a single-engine class is taken to
    /// meet that class rating's flight test (Part 61 MOS, Schedule 5,
    /// Appendices L.1 to L.3, clause 1.2), and so is a flight review for it;
    /// the multi-engine aeroplane class rating's appendix (L.5) says no such
    /// thing.
    #[test]
    fn a_licence_flight_test_counts_for_a_single_engine_class_only() {
        use AircraftClassRating::SingleEngineHelicopter as Seh;
        use CheckPurpose::*;
        for licence in [
            AirTransportPilotLicence,
            CommercialPilotLicence,
            MultiCrewPilotLicence,
            PrivatePilotLicence,
            RecreationalPilotLicence,
        ] {
            assert!(renews(Sea, "C172", licence), "{licence:?}");
            assert!(renews(Seh, "R44", licence), "{licence:?}");
            assert!(!renews(Mea, "PA44", licence), "{licence:?}");
        }
        assert!(renews(Sea, "C172", AeroplaneCategoryRating));
        assert!(renews(Seh, "R44", HelicopterCategoryRating));
        assert!(!renews(Mea, "PA44", AeroplaneCategoryRating));
        // The flight test for a licence with another category rating.
        assert!(!renews(Sea, "C172", HelicopterCategoryRating));
    }

    /// "Passes the flight test for an operational rating in an aircraft of
    /// the class" (reg 61.745(3)(b)); an operational endorsement's is not
    /// one.
    #[test]
    fn a_flight_test_for_an_operational_rating_counts() {
        use CheckPurpose::{InstructorRating, InstrumentRating, NightVfrRating};
        for rating in [InstrumentRating, InstructorRating, NightVfrRating] {
            assert!(renews(Mea, "PA44", rating), "{rating:?}");
            assert!(renews(Sea, "C172", rating), "{rating:?}");
        }
        assert!(!renews(
            Mea,
            "PA44",
            CheckPurpose::MultiEngineAeroplaneInstrumentEndorsement
        ));
    }

    /// A flight test counts when it was passed for a purpose that counts,
    /// whatever its other purposes' outcomes; one with an outcome of its
    /// own, which it does not have, does not.
    #[test]
    fn a_flight_test_counts_by_the_outcome_of_a_purpose_that_counts() {
        use CheckOutcome::{Failed, Passed};
        use CheckPurpose::{InstrumentRating, MultiEngineAeroplaneClassRating as Class};
        let multi_engine = [flown("e", ON, "PA44")];
        let partly = tested(&[(Class, Passed), (InstrumentRating, Failed)]);
        assert!(result(Mea, &multi_engine, &[partly]).is_current());
        let failed = tested(&[(Class, Failed), (InstrumentRating, Failed)]);
        assert!(!result(Mea, &multi_engine, &[failed]).is_current());
        let outcome_only = assessed(
            "a",
            ON,
            "e",
            AssessmentInformation {
                outcome: Some(Passed),
                ..flight_test(&[])
            },
        );
        assert!(!result(Mea, &multi_engine, &[outcome_only]).is_current());
    }

    /// A multi-engine aeroplane class rating's flight test renews the
    /// requirement for flying single-engine aeroplanes through the
    /// multi-engine rating's review (reg 61.375(4)), not through the
    /// single-engine rating's own.
    #[test]
    fn a_multi_engine_test_renews_flying_single_engine_aeroplanes_through_its_own_review() {
        let entries = [entry(aeroplane("s", ON)), entry(flown("e", ON, "PA44"))];
        let test = tested(&[(
            CheckPurpose::MultiEngineAeroplaneClassRating,
            CheckOutcome::Passed,
        )]);
        let review = |class_rating| {
            let mut check = FlightReview::new(REFERENCE, class_rating, &entries);
            check.accept_assessment(&test);
            check.result()
        };
        let (single_engine, multi_engine) = (review(Sea), review(Mea));
        assert!(!single_engine.is_current());
        assert!(multi_engine.is_current());
        let r = either(single_engine, multi_engine);
        assert!(r.is_current());
        assert_eq!(r.qualifying_assessments, [AssessmentId::new("a")]);
    }

    /// An answer that does not apply is dropped, not counted: a flight
    /// review's purposes do not make a failed review passed, and a flight
    /// test's own failed outcome does not undo its passed purposes.
    #[test]
    fn an_answer_that_does_not_apply_is_not_counted() {
        use CheckOutcome::{Failed, Passed};
        let purposes = flight_test(&[(CheckPurpose::PrivatePilotLicence, Passed)]).check_purposes;
        let review = assessed(
            "a",
            ON,
            "e",
            AssessmentInformation {
                check_purposes: purposes,
                ..flight_review(&[(CheckPurpose::SingleEngineAeroplaneClassRating, Failed)])
            },
        );
        assert!(!result(Sea, &single_engine(), &[review]).is_current());
        let test = assessed(
            "a",
            ON,
            "e",
            AssessmentInformation {
                outcome: Some(Failed),
                ..flight_test(&[(CheckPurpose::PrivatePilotLicence, Passed)])
            },
        );
        assert!(result(Sea, &single_engine(), &[test]).is_current());
    }

    /// Regs 61.745(3) and (3A) name every check but the two for a student
    /// pilot's solo flight.
    #[test]
    fn every_check_type_but_those_for_solo_flight_is_taken_as_a_flight_review() {
        use CheckType::{DualFlightCheck, OperatorSoloFlightAssessment};
        for check_type in CheckType::ALL {
            let check = checked(ON, check_type, CheckOutcome::Passed);
            assert_eq!(
                result(Sea, &single_engine(), &[check]).is_current(),
                ![DualFlightCheck, OperatorSoloFlightAssessment].contains(&check_type),
                "{check_type:?}"
            );
        }
    }

    /// "In an aircraft of the class" (reg 61.745(2)(a)): a session in a
    /// device simulating one is not a flight.
    #[test]
    fn a_check_in_a_session_does_not_count() {
        let session = simulated("s", ON, "C172");
        assert!(is_class_rating(&entry(session.clone()), Sea));
        let review = Assessment {
            entry: EntryId::new("s"),
            ..passed(ON)
        };
        assert!(!result(Sea, &[session], &[review]).is_current());
    }

    #[test]
    fn a_check_counts_only_for_the_class_of_its_entrys_aircraft() {
        let multi_engine = [flown("e", ON, "PA44")];
        let helicopter = [flown("e", ON, "R44")];
        let unknown = [unclassified("e", ON)];
        assert!(result(Sea, &single_engine(), &[passed(ON)]).is_current());
        assert!(!result(Mea, &single_engine(), &[passed(ON)]).is_current());
        assert!(result(Mea, &multi_engine, &[passed(ON)]).is_current());
        assert!(!result(Sea, &multi_engine, &[passed(ON)]).is_current());
        for entries in [&helicopter, &unknown] {
            assert!(!result(Sea, entries, &[passed(ON)]).is_current());
            assert!(!result(Mea, entries, &[passed(ON)]).is_current());
        }
    }

    /// "A flight review for the rating" (reg 61.745(1)): one passed for
    /// another rating only, or failed for this one, does not count, even in
    /// an aircraft of the class.
    #[test]
    fn a_review_counts_only_for_the_rating_it_was_passed_for() {
        use CheckOutcome::{Failed, Passed};
        use CheckPurpose::{
            MultiEngineAeroplaneClassRating, NightVfrRating,
            SingleEngineAeroplaneClassRating as Single,
        };
        let review = |ratings| assessed("a", ON, "e", flight_review(ratings));
        assert!(result(Sea, &single_engine(), &[review(&[(Single, Passed)])]).is_current());
        for ratings in [
            &[(NightVfrRating, Passed)][..],
            &[(MultiEngineAeroplaneClassRating, Passed)],
            &[(Single, Failed), (NightVfrRating, Passed)],
        ] {
            assert!(
                !result(Sea, &single_engine(), &[review(ratings)]).is_current(),
                "{ratings:?}"
            );
        }
    }

    #[test]
    fn a_check_whose_entry_is_not_given_does_not_count() {
        assert!(!result(Sea, &[], &[passed(ON)]).is_current());
        let another_entry = [aeroplane("f", ON)];
        assert!(!result(Sea, &another_entry, &[passed(ON)]).is_current());
    }

    #[test]
    fn a_check_without_casas_readable_information_does_not_count() {
        let mut unreadable = passed(ON);
        unreadable.authority_information.insert(
            casa(),
            AuthoritySpecificInformation::new(json!({"_version": 2})),
        );
        let mut none = passed(ON);
        none.authority_information.clear();
        for assessment in [unreadable, none] {
            assert!(!result(Sea, &single_engine(), &[assessment]).is_current());
        }
    }

    #[test]
    fn an_assessment_dated_after_the_reference_has_not_happened_yet() {
        let future = passed(REFERENCE + Duration::days(1));
        assert_eq!(result(Sea, &single_engine(), &[future]).expiry, None);
    }
}
