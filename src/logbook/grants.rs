// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a passed flight test grants, for logbook-shared-kernel's
//! [`LicensingAuthority::grants_from`], by the ids CASA lists titles of
//! licence ([`licence_titles`](super::licence_titles)) and ratings and
//! endorsements ([`ratings_and_endorsements`](super::ratings_and_endorsements))
//! under.

use logbook_shared_kernel::{
    Assessment, Classification, Entry, Grant, LicensingAuthority, ProblemKind, Record, TermId,
};

use super::assessment_information::LicenceLevel;
use super::currency::CATEGORIES;
use super::licence_titles::title_of;
use super::ratings_and_endorsements::{
    class_rating_id, INSTRUMENT_RATING, NIGHT_VFR_RATING, PRIVATE_INSTRUMENT_RATING,
};
use super::{
    assessment_information, casa, category_id, AssessmentInformation, Casa, CheckOutcome,
    CheckPurpose, CheckType,
};
use crate::aircraft::{AircraftCategory, AircraftClassRating};
use crate::licence::FlightCrewLicence;

/// The grants of each passed purpose of a flight test, in the order of
/// [`CheckPurpose::ALL`], each once. None for any other check, for a failed
/// purpose, or for an assessment with no CASA information, or with
/// information that `problems_for` refuses. `classification` is what
/// `classify` gave for the entry's aircraft, read only for a licence's
/// title, which is for the aircraft's category.
pub(super) fn grants_from(
    casa_rules: &Casa,
    assessment: &Assessment,
    entry: &Entry,
    classification: Option<&Classification>,
) -> Vec<Grant> {
    let record = Record::Assessment { assessment, entry };
    let Some(stored) = record.information_for(&casa()) else {
        return Vec::new();
    };
    let refused = casa_rules
        .problems_for(record, stored)
        .iter()
        .any(|problem| problem.kind == ProblemKind::Refusal);
    let Some(information) = assessment_information(assessment, entry).filter(|_| !refused) else {
        return Vec::new();
    };
    if information.check_type != Some(CheckType::FlightTest) {
        return Vec::new();
    }
    let category = classification.and_then(category_in);
    let mut grants: Vec<Grant> = Vec::new();
    for assessed in &information.check_purposes {
        if assessed.outcome != CheckOutcome::Passed {
            continue;
        }
        if let Some(grant) = grant(assessed.purpose, &information, category) {
            if !grants.contains(&grant) {
                grants.push(grant);
            }
        }
    }
    grants
}

/// What a passed `purpose` grants; `None` when CASA lists no single title,
/// rating or endorsement for it. `category` is the category of the flight's
/// aircraft, for a licence's title.
fn grant(
    purpose: CheckPurpose,
    information: &AssessmentInformation,
    category: Option<AircraftCategory>,
) -> Option<Grant> {
    use CheckPurpose as P;
    let licence_title = |licence, category| title_of(licence, category).map(Grant::LicenceTitle);
    let rating = |id: &str| Some(Grant::RatingOrEndorsement(TermId::new(id)));
    let class = |class| rating(class_rating_id(class));
    // A category rating for an existing pilot licence (reg 61.730(3)) grants
    // that licence with the category rating: the title of the licence
    // `licence_level` names, in the category the purpose names (the owner, on
    // au-casa#115).
    let category_rating = |category| licence_title(licence(information.licence_level?), category);
    match purpose {
        P::AirTransportPilotLicence => licence_title(FlightCrewLicence::AirTransport, category?),
        P::CommercialPilotLicence => licence_title(FlightCrewLicence::Commercial, category?),
        P::MultiCrewPilotLicence => licence_title(FlightCrewLicence::MultiCrew, category?),
        P::PrivatePilotLicence => licence_title(FlightCrewLicence::Private, category?),
        P::RecreationalPilotLicence => licence_title(FlightCrewLicence::Recreational, category?),
        P::AeroplaneCategoryRating => category_rating(AircraftCategory::Aeroplane),
        P::HelicopterCategoryRating => category_rating(AircraftCategory::Helicopter),
        P::PoweredLiftAircraftCategoryRating => category_rating(AircraftCategory::PoweredLift),
        P::GyroplaneCategoryRating => category_rating(AircraftCategory::Gyroplane),
        P::AirshipCategoryRating => category_rating(AircraftCategory::Airship),
        P::SingleEngineAeroplaneClassRating => class(AircraftClassRating::SingleEngineAeroplane),
        P::MultiEngineAeroplaneClassRating => class(AircraftClassRating::MultiEngineAeroplane),
        P::SingleEngineHelicopterClassRating => class(AircraftClassRating::SingleEngineHelicopter),
        P::PoweredLiftAircraftClassRating => class(AircraftClassRating::PoweredLiftAircraft),
        P::SingleEngineGyroplaneClassRating => class(AircraftClassRating::SingleEngineGyroplane),
        P::AirshipClassRating => class(AircraftClassRating::Airship),
        P::InstrumentRating => rating(INSTRUMENT_RATING),
        P::PrivateInstrumentRating => rating(PRIVATE_INSTRUMENT_RATING),
        P::NightVfrRating => rating(NIGHT_VFR_RATING),
        // The endorsement `instrument_endorsement` names (table 61.890).
        P::InstrumentEndorsement => information
            .instrument_endorsement
            .and_then(|endorsement| rating(endorsement.id())),
        // Not listed in `ratings_and_endorsements`: no grant until they are.
        // The instructor and examiner ratings are reg 61.010's umbrella
        // terms, each for more than one listed rating, so neither names one.
        P::AerialApplicationRating
        | P::ExaminerRating
        | P::InstructorRating
        | P::LowLevelRating
        | P::NightVisionImagingSystemRating => None,
    }
}

/// The pilot licence of a level.
fn licence(level: LicenceLevel) -> FlightCrewLicence {
    match level {
        LicenceLevel::Recreational => FlightCrewLicence::Recreational,
        LicenceLevel::Private => FlightCrewLicence::Private,
        LicenceLevel::Commercial => FlightCrewLicence::Commercial,
        LicenceLevel::AirTransport => FlightCrewLicence::AirTransport,
    }
}

/// The category of reg 61.015 a classification counts its aircraft as, by
/// the category's id; `None` for none (a registered sailplane).
fn category_in(classification: &Classification) -> Option<AircraftCategory> {
    CATEGORIES.into_iter().find(|category| {
        classification
            .counts_as
            .iter()
            .any(|term| term.id.as_str() == category_id(*category))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use icao_shared_kernel::{LicenceTitle, PrivateOrCommercialCategory};
    use logbook_shared_kernel::{
        AuthoritySpecificInformation, EntryParts, LicenceTitleId, Subject,
    };
    use rstest::rstest;
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::logbook::ratings_and_endorsements::InstrumentEndorsement;
    use crate::logbook::test_support::{
        aeroplane, assessed, entry, flight_review, flight_test, flown, unclassified,
    };
    use crate::logbook::AssessedPurpose;

    const ON: time::Date = date!(2026 - 11 - 1);

    /// What `Casa::grants_from` gives for an assessment with this
    /// information in the entry `parts`, passed CASA's own classification
    /// of its aircraft, as a host does.
    fn granted(information: AssessmentInformation, parts: EntryParts) -> Vec<Grant> {
        let entry = entry(parts);
        let classification = classification_of(&entry);
        let assessment = assessed("t", ON, entry.id().as_str(), information);
        Casa::new().grants_from(&assessment, &entry, classification.as_ref())
    }

    /// What `classify` gives for the entry's aircraft, as the host passes it.
    fn classification_of(entry: &Entry) -> Option<Classification> {
        match entry.subject() {
            Subject::Flight {
                description: Some(description),
                characteristics,
                ..
            } => Casa::new().classify(description, characteristics),
            _ => None,
        }
    }

    fn passed(purposes: &[CheckPurpose]) -> AssessmentInformation {
        flight_test(
            &purposes
                .iter()
                .map(|&purpose| (purpose, CheckOutcome::Passed))
                .collect::<Vec<_>>(),
        )
    }

    fn rating(id: &str) -> Grant {
        Grant::RatingOrEndorsement(TermId::new(id))
    }

    fn national(id: &str) -> Grant {
        Grant::LicenceTitle(LicenceTitleId::National(TermId::new(id)))
    }

    fn annex_1(title: LicenceTitle) -> Grant {
        Grant::LicenceTitle(LicenceTitleId::Annex1(title))
    }

    #[test]
    fn a_passed_licence_and_class_rating_grant_the_title_in_the_aircrafts_category_and_the_rating()
    {
        let information = passed(&[
            CheckPurpose::PrivatePilotLicence,
            CheckPurpose::SingleEngineAeroplaneClassRating,
        ]);
        assert_eq!(
            granted(information, aeroplane("e", ON)),
            [
                annex_1(LicenceTitle::Private(
                    PrivateOrCommercialCategory::Aeroplane
                )),
                rating("single-engine-aeroplane-class-rating"),
            ]
        );
    }

    #[test]
    fn a_recreational_pilot_licence_in_an_aeroplane_grants_the_national_title() {
        assert_eq!(
            granted(
                passed(&[CheckPurpose::RecreationalPilotLicence]),
                aeroplane("e", ON)
            ),
            [national("recreational-aeroplane")]
        );
    }

    #[test]
    fn a_failed_purpose_grants_nothing() {
        let information = flight_test(&[
            (CheckPurpose::InstrumentRating, CheckOutcome::Failed),
            (CheckPurpose::NightVfrRating, CheckOutcome::Passed),
        ]);
        assert_eq!(
            granted(information, aeroplane("e", ON)),
            [rating(NIGHT_VFR_RATING)]
        );
    }

    #[test]
    fn a_flight_review_grants_nothing() {
        let information = flight_review(&[(
            CheckPurpose::SingleEngineAeroplaneClassRating,
            CheckOutcome::Passed,
        )]);
        assert_eq!(granted(information, aeroplane("e", ON)), []);
    }

    #[test]
    fn a_refused_test_grants_nothing() {
        // `problems_for` refuses an assessment whose aircraft is in no
        // category.
        assert_eq!(
            granted(
                passed(&[CheckPurpose::InstrumentRating]),
                unclassified("e", ON)
            ),
            []
        );
    }

    #[test]
    fn an_assessment_with_no_casa_information_grants_nothing() {
        let entry = entry(aeroplane("e", ON));
        let mut assessment = assessed("t", ON, "e", passed(&[CheckPurpose::InstrumentRating]));
        assessment.authority_information.clear();
        assert_eq!(Casa::new().grants_from(&assessment, &entry, None), []);
    }

    #[test]
    fn information_of_an_older_version_grants_nothing() {
        let entry = entry(aeroplane("e", ON));
        let mut assessment = assessed("t", ON, "e", AssessmentInformation::default());
        assessment.authority_information.insert(
            casa(),
            AuthoritySpecificInformation::new(json!({
                "_version": 3,
                "check_type": "flight_test",
                "check_purposes": [{"kind": "operational_rating", "value": "instrument_rating", "answer": "passed"}],
            })),
        );
        assert_eq!(Casa::new().grants_from(&assessment, &entry, None), []);
    }

    #[test]
    fn with_no_classification_a_licence_grants_nothing_and_the_rest_are_still_given() {
        let entry = entry(aeroplane("e", ON));
        let information = AssessmentInformation {
            licence_level: Some(LicenceLevel::Private),
            ..passed(&[
                CheckPurpose::PrivatePilotLicence,
                CheckPurpose::HelicopterCategoryRating,
                CheckPurpose::InstrumentRating,
            ])
        };
        let assessment = assessed("t", ON, "e", information);
        assert_eq!(
            Casa::new().grants_from(&assessment, &entry, None),
            [
                annex_1(LicenceTitle::Private(
                    PrivateOrCommercialCategory::Helicopter
                )),
                rating(INSTRUMENT_RATING),
            ]
        );
    }

    #[rstest]
    #[case::the_aircrafts_own(
        CheckPurpose::AeroplaneCategoryRating,
        LicenceLevel::Commercial,
        Some(annex_1(LicenceTitle::Commercial(PrivateOrCommercialCategory::Aeroplane)))
    )]
    #[case::another_than_the_aircrafts(
        CheckPurpose::GyroplaneCategoryRating,
        LicenceLevel::Private,
        Some(national("private-gyroplane"))
    )]
    #[case::no_such_title(
        CheckPurpose::PoweredLiftAircraftCategoryRating,
        LicenceLevel::Recreational,
        None
    )]
    fn a_category_rating_grants_the_title_at_its_level_in_the_category_it_names(
        #[case] purpose: CheckPurpose,
        #[case] level: LicenceLevel,
        #[case] title: Option<Grant>,
    ) {
        let information = AssessmentInformation {
            licence_level: Some(level),
            ..passed(&[purpose])
        };
        assert_eq!(
            granted(information, aeroplane("e", ON)),
            Vec::from_iter(title)
        );
    }

    #[test]
    fn an_instrument_endorsement_grants_the_one_it_names() {
        let information = AssessmentInformation {
            instrument_endorsement: Some(InstrumentEndorsement::Iap3D),
            ..passed(&[CheckPurpose::InstrumentEndorsement])
        };
        assert_eq!(
            granted(information, aeroplane("e", ON)),
            [rating("iap-3d-instrument-endorsement")]
        );
    }

    #[test]
    fn a_title_granted_twice_is_given_once() {
        // The private pilot licence, and the aeroplane category rating for
        // the private pilot licence, in an aeroplane.
        let information = AssessmentInformation {
            licence_level: Some(LicenceLevel::Private),
            ..passed(&[
                CheckPurpose::PrivatePilotLicence,
                CheckPurpose::AeroplaneCategoryRating,
            ])
        };
        assert_eq!(
            granted(information, aeroplane("e", ON)),
            [annex_1(LicenceTitle::Private(
                PrivateOrCommercialCategory::Aeroplane
            ))]
        );
    }

    #[test]
    fn a_licence_in_a_category_casa_issues_it_in_no_title_for_grants_nothing() {
        // The multi-crew pilot licence is for the aeroplane category only.
        assert_eq!(
            granted(
                passed(&[
                    CheckPurpose::MultiCrewPilotLicence,
                    CheckPurpose::PrivatePilotLicence
                ]),
                flown("e", ON, "R44")
            ),
            [annex_1(LicenceTitle::Private(
                PrivateOrCommercialCategory::Helicopter
            ))]
        );
    }

    /// Every grant of every purpose, at every level, with every
    /// endorsement and in every category, is one CASA lists, as a title or
    /// as a rating or endorsement: so the mapping and the lists keep in
    /// step.
    #[test]
    fn every_grant_is_listed() {
        let casa_rules = Casa::new();
        let titles: BTreeSet<LicenceTitleId> = casa_rules
            .licence_titles()
            .iter()
            .map(|title| title.id())
            .collect();
        let listed: BTreeSet<TermId> = casa_rules
            .ratings_and_endorsements()
            .into_iter()
            .map(|term| term.id)
            .collect();
        let mut granting = Vec::new();
        for purpose in CheckPurpose::ALL {
            for level in LicenceLevel::ALL {
                for endorsement in InstrumentEndorsement::ALL {
                    for category in CATEGORIES {
                        let information = AssessmentInformation {
                            check_purposes: vec![AssessedPurpose {
                                purpose,
                                outcome: CheckOutcome::Passed,
                            }],
                            instrument_endorsement: Some(endorsement),
                            licence_level: Some(level),
                            ..AssessmentInformation::default()
                        };
                        if let Some(grant) = grant(purpose, &information, Some(category)) {
                            granting.push(purpose);
                            match grant {
                                Grant::LicenceTitle(id) => assert!(titles.contains(&id), "{id:?}"),
                                Grant::RatingOrEndorsement(id) => {
                                    assert!(listed.contains(&id), "{id:?}")
                                }
                                _ => unreachable!("CASA gives no other grant"),
                            }
                        }
                    }
                }
            }
        }
        let granting_nothing: Vec<CheckPurpose> = CheckPurpose::ALL
            .into_iter()
            .filter(|purpose| !granting.contains(purpose))
            .collect();
        assert_eq!(
            granting_nothing,
            [
                CheckPurpose::AerialApplicationRating,
                CheckPurpose::ExaminerRating,
                CheckPurpose::InstructorRating,
                CheckPurpose::LowLevelRating,
                CheckPurpose::NightVisionImagingSystemRating,
            ]
        );
    }
}
