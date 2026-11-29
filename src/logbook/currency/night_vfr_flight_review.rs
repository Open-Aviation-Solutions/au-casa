// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Reg 61.970: the night VFR rating's flight review.

use std::collections::BTreeMap;

use logbook_shared_kernel::{
    Assessment, AssessmentAccumulator, AssessmentCurrencyCheck, CurrencyResult, Entry, EntryId,
    EventWindow,
};
use time::Date;

use crate::aircraft::{AircraftCategory, AircraftClassRating};
use crate::logbook::guards::{is_category, is_class_rating};
use crate::logbook::{
    assessment_information, AssessedPurpose, AssessmentInformation, CheckOutcome, CheckPurpose,
    CheckType,
};

/// "Within the previous 24 months".
const WINDOW_MONTHS: u32 = 24;
const REQUIRED: usize = 1;

/// The aircraft a check of reg 61.970 is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NightVfrFlightReviewFor {
    /// Subregulation (1): "an aircraft of a particular category, other than a
    /// multi-engine aeroplane", for the aeroplane category only (the owner,
    /// on au-casa#131).
    Aeroplanes,
    /// Subregulation (2): "a multi-engine aeroplane", read as an aeroplane
    /// in the multi-engine class, so a centre-line thrust twin, which is in
    /// the single-engine class (reg 61.020(2)(a)), is (1)'s, as reg
    /// 61.880(2) is read.
    MultiEngineAeroplanes,
}

/// Reg 61.970(1): "The holder of a night VFR rating is authorised to pilot
/// an aircraft of a particular category, other than a multi-engine
/// aeroplane, at night under the VFR only if: (a) the holder has
/// successfully completed a flight review for the rating in an aircraft of
/// the same category or an approved flight simulator for the flight review
/// within the previous 24 months; or (b) the holder has passed a flight test
/// for the rating in an aircraft of the same category or an approved flight
/// simulator for the flight test within the previous 24 months"; only the
/// aeroplane category is checked. Subregulation (2) asks the same for a
/// multi-engine aeroplane, each "in a multi-engine aeroplane or an approved
/// flight simulator". The 24 months are counted back by calendar months, as
/// reg 61.965(a)'s 6 are.
///
/// A check counts when CASA's information on the assessment records a
/// flight review passed for the night VFR rating, or a flight test passed
/// for it ([`passed_for_the_rating`]), and its entry is a flight in, or an
/// approved session in a device that represented, an aircraft of the
/// category (for subregulation (1)) or a multi-engine aeroplane (for (2)). Its caller
/// passes only the entries [`Casa::counts`](crate::Casa) lets through, so a
/// session counts only in an approved flight simulation training device: a
/// session does not record which kind of device it was in, so any approved
/// one is taken as "an approved flight simulator", as reg 61.395(2)'s is.
/// Paragraphs (c) to (e), a night VFR endorsement's flight test, an
/// operator proficiency check that covers night VFR operations and an
/// operator's training and checking system, are not read (the owner, on
/// au-casa#131).
pub(crate) struct NightVfrFlightReview<'a> {
    window: EventWindow,
    /// The entries in an aircraft, or a device, of what the check is for.
    entries: BTreeMap<&'a EntryId, &'a Entry>,
}

impl<'a> NightVfrFlightReview<'a> {
    /// The check of `check_for`, finding each assessment's aircraft among
    /// `entries`, the entries `Casa::counts` lets through.
    pub(crate) fn new(
        reference: Date,
        check_for: NightVfrFlightReviewFor,
        entries: impl IntoIterator<Item = &'a Entry>,
    ) -> Self {
        let in_aircraft = |entry: &Entry| match check_for {
            NightVfrFlightReviewFor::Aeroplanes => is_category(entry, AircraftCategory::Aeroplane),
            NightVfrFlightReviewFor::MultiEngineAeroplanes => {
                is_class_rating(entry, AircraftClassRating::MultiEngineAeroplane)
            }
        };
        Self {
            window: EventWindow::months(reference, WINDOW_MONTHS, REQUIRED),
            entries: entries
                .into_iter()
                .filter(|entry| in_aircraft(entry))
                .map(|entry| (entry.id(), entry))
                .collect(),
        }
    }
}

/// Whether the assessment was a flight review or a flight test passed for
/// the night VFR rating (reg 61.970(1)(a) and (b)).
fn passed_for_the_rating(information: &AssessmentInformation) -> bool {
    let passed = AssessedPurpose {
        purpose: CheckPurpose::NightVfrRating,
        outcome: CheckOutcome::Passed,
    };
    match information.check_type {
        Some(CheckType::FlightReview) => information.flight_review_ratings.contains(&passed),
        Some(CheckType::FlightTest) => information.check_purposes.contains(&passed),
        _ => false,
    }
}

impl AssessmentAccumulator for NightVfrFlightReview<'_> {
    fn accept_assessment(&mut self, assessment: &Assessment) {
        let Some(entry) = self.entries.get(&assessment.entry) else {
            return;
        };
        if assessment_information(assessment, entry)
            .is_some_and(|information| passed_for_the_rating(&information))
        {
            // One dated after the reference is left out by the window.
            self.window.record_assessment(assessment);
        }
    }
}

impl AssessmentCurrencyCheck for NightVfrFlightReview<'_> {
    fn result(&self) -> CurrencyResult {
        self.window.result()
    }
}

#[cfg(test)]
mod tests {
    use logbook_shared_kernel::{AssessmentId, EntryParts, Expiry};
    use time::macros::date;
    use time::Duration;

    use super::*;
    use crate::logbook::test_support::{
        aeroplane, assessed, entry, flight_review, flight_test, flown, simulated, unclassified,
    };

    use CheckOutcome::{Failed, Passed};
    use CheckPurpose::{NightVfrRating, SingleEngineAeroplaneClassRating as Class};
    use NightVfrFlightReviewFor::MultiEngineAeroplanes;

    const AEROPLANES: NightVfrFlightReviewFor = NightVfrFlightReviewFor::Aeroplanes;

    const REFERENCE: Date = date!(2024 - 09 - 01);
    const ON: Date = date!(2024 - 05 - 24);

    /// A flight review for the night VFR rating, passed, in entry `e`.
    fn passed(on: Date) -> Assessment {
        assessed("a", on, "e", flight_review(&[(NightVfrRating, Passed)]))
    }

    /// The check of `check_for`, over these entries and assessments.
    fn result(
        check_for: NightVfrFlightReviewFor,
        entries: &[EntryParts],
        assessments: &[Assessment],
    ) -> CurrencyResult {
        let entries: Vec<Entry> = entries.iter().cloned().map(entry).collect();
        let mut check = NightVfrFlightReview::new(REFERENCE, check_for, &entries);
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
    fn a_passed_review_is_current_for_24_calendar_months() {
        let r = result(AEROPLANES, &single_engine(), &[passed(ON)]);
        assert!(r.is_current());
        assert_eq!(r.qualifying_assessments, [AssessmentId::new("a")]);
        assert_eq!(r.current_through(), Some(Expiry::On(date!(2026 - 05 - 23))));
        let edge = REFERENCE - Duration::days(r.look_back_days);
        assert!(result(
            AEROPLANES,
            &single_engine(),
            &[passed(edge.next_day().unwrap())]
        )
        .is_current());
        assert!(!result(AEROPLANES, &single_engine(), &[passed(edge)]).is_current());
    }

    /// Paragraphs (a) and (b): a review or a flight test passed for the
    /// rating; not one failed for it, nor one for a class rating only.
    #[test]
    fn a_review_or_flight_test_passed_for_the_rating_counts() {
        let check = |information| {
            result(
                AEROPLANES,
                &single_engine(),
                &[assessed("a", ON, "e", information)],
            )
            .is_current()
        };
        assert!(check(flight_review(&[
            (Class, Passed),
            (NightVfrRating, Passed)
        ])));
        assert!(check(flight_test(&[(NightVfrRating, Passed)])));
        assert!(!check(flight_review(&[(Class, Passed)])));
        assert!(!check(flight_review(&[
            (Class, Passed),
            (NightVfrRating, Failed)
        ])));
        assert!(!check(flight_test(&[
            (NightVfrRating, Failed),
            (Class, Passed)
        ])));
        assert!(!check(AssessmentInformation {
            check_type: Some(CheckType::OperatorProficiencyCheck),
            outcome: Some(Passed),
            ..AssessmentInformation::default()
        }));
    }

    /// Subregulation (1) counts one in any aeroplane, and (2) one in a
    /// multi-engine aeroplane only; neither counts a helicopter's, nor one of
    /// a type of no known category.
    #[test]
    fn each_counts_its_own_aircraft() {
        let multi_engine = [flown("e", ON, "PA44")];
        assert!(result(AEROPLANES, &single_engine(), &[passed(ON)]).is_current());
        assert!(result(AEROPLANES, &multi_engine, &[passed(ON)]).is_current());
        assert!(result(MultiEngineAeroplanes, &multi_engine, &[passed(ON)]).is_current());
        assert!(!result(MultiEngineAeroplanes, &single_engine(), &[passed(ON)]).is_current());
        for entries in [[flown("e", ON, "R44")], [unclassified("e", ON)]] {
            assert!(!result(AEROPLANES, &entries, &[passed(ON)]).is_current());
            assert!(!result(MultiEngineAeroplanes, &entries, &[passed(ON)]).is_current());
        }
    }

    /// "Or an approved flight simulator": a session counts, in a device that
    /// represented an aircraft of what the check is for. The caller gives
    /// only the entries that count, so one in a device not approved is not
    /// given.
    #[test]
    fn a_session_counts() {
        let sessions = [simulated("e", ON, "PA44")];
        assert!(result(AEROPLANES, &sessions, &[passed(ON)]).is_current());
        assert!(result(MultiEngineAeroplanes, &sessions, &[passed(ON)]).is_current());
    }

    #[test]
    fn an_assessment_dated_after_the_reference_has_not_happened_yet() {
        let future = passed(REFERENCE + Duration::days(1));
        assert_eq!(result(AEROPLANES, &single_engine(), &[future]).expiry, None);
    }
}
