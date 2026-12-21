// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's authority-specific information on an assessment, as it is stored.

use logbook_shared_kernel::{
    Answer, AuthoritySpecificInformation, Entry, MigrationRefused, Record,
};
use serde_json::{Map, Value};
use thiserror::Error;

use super::guards;
use super::questions;
use super::ratings_and_endorsements::InstrumentEndorsement;
use super::stored::{self, Unreadable};
use crate::aircraft::AircraftClassRating;

/// CASA's information on an assessment: what kind of check or assessment it
/// was, and its outcome or, for a flight test, its purposes, and for a
/// flight review, the ratings it was for, each with its own outcome.
/// Every answer is optional here; which are asked, and which are required,
/// is for CASA's questions.
///
/// A stored format, versioned independently of
/// [`EntryInformation`](super::EntryInformation)'s, with every key and
/// spelling mapped by hand, as that one is. The host stores the version
/// beside the answers, under the kernel's reserved key
/// [`AuthoritySpecificInformation::VERSION_KEY`] (`_version`). Every stored
/// value is an identifier, and its wording is its choice's label, so a
/// stored value does not change when its wording does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssessmentInformation {
    /// `check_type`: which check or assessment it was: one of the checks of
    /// regs 61.745(3) and (3A), a dual flight check (reg 61.010), or the
    /// operator's assessment of reg 61.1225(4)(b)(ii).
    pub check_type: Option<CheckType>,
    /// `outcome`: whether the pilot passed it. A flight test and a flight
    /// review have none of their own, only their purposes' outcomes: the
    /// question does not apply to them, so the host removes such an answer
    /// on a save, and the checks read none ([`applicable`]).
    pub outcome: Option<CheckOutcome>,
    /// `check_purposes`: what a flight test was for, each purpose with its
    /// outcome; it applies to a flight test only, as `outcome` does not.
    /// Empty is no answer.
    pub check_purposes: Vec<AssessedPurpose>,
    /// `flight_review_ratings`: the ratings a flight review was for, of
    /// [`CheckPurpose::REVIEWED`], each with its outcome, as `check_purposes`
    /// is a flight test's: one review can be for a class rating and the
    /// night VFR rating (regs 61.745(1), 61.970). It applies to a flight
    /// review only. Empty is no answer.
    pub flight_review_ratings: Vec<AssessedPurpose>,
    /// `licence_level`: which pilot licence a flight test for an aircraft
    /// category rating for an existing pilot licence (reg 61.730(3)) was
    /// for; it applies only when the purposes include a category rating.
    pub licence_level: Option<LicenceLevel>,
    /// `solo_flight_kind`: which kind of solo flight (reg 61.1225(5)) an
    /// operator's assessment was for; it applies to that assessment only.
    /// Each is for one kind, with one outcome, so a student assessed for
    /// both kinds has two.
    pub solo_flight_kind: Option<SoloFlightKind>,
}

/// The checks and assessments that can be recorded against an entry: the
/// checks regs 61.745(3) and (3A) name, which are taken as a flight review,
/// and two of a student pilot's, for solo flight, which are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckType {
    /// `flight_test` (reg 61.745(3)(a), (b)).
    FlightTest,
    /// `flight_review` (reg 61.745(1); and reg 61.745(3)(d), "a flight
    /// review for a pilot type rating").
    FlightReview,
    /// `operator_proficiency_check` (reg 61.745(3)(e)(i)).
    OperatorProficiencyCheck,
    /// `instrument_proficiency_check` (reg 61.745(3A)(a)).
    InstrumentProficiencyCheck,
    /// `night_vision_imaging_system_proficiency_check` (reg 61.745(3A)(b)).
    NightVisionImagingSystemProficiencyCheck,
    /// `aerial_application_proficiency_check` (reg 61.745(3A)(c)).
    AerialApplicationProficiencyCheck,
    /// `instructor_proficiency_check` (reg 61.745(3A)(d)).
    InstructorProficiencyCheck,
    /// `examiner_proficiency_check` (reg 61.745(3A)(e)).
    ExaminerProficiencyCheck,
    /// `dual_flight_check`: "an in-flight assessment by a flight instructor
    /// of the competency of a student pilot to conduct a solo training
    /// flight" (reg 61.010), which reg 61.115(1)(a) requires before a solo
    /// flight. It is made in flight, with the instructor, so it is refused
    /// on an entry that is not a flight of dual instruction.
    DualFlightCheck,
    /// `operator_solo_flight_assessment`: that a student pilot "has been
    /// assessed by the Part 141 or 142 operator as competent to conduct the
    /// solo flight" (reg 61.1225(4)(b)(ii)), before the first of its kind
    /// ([`SoloFlightKind`]). Part 61 has no term for it, only that
    /// description, which does not say it is made in flight.
    OperatorSoloFlightAssessment,
}

impl CheckType {
    /// Every check and assessment, in the order CASA's question offers them.
    pub const ALL: [Self; 10] = [
        Self::FlightTest,
        Self::FlightReview,
        Self::OperatorProficiencyCheck,
        Self::InstrumentProficiencyCheck,
        Self::NightVisionImagingSystemProficiencyCheck,
        Self::AerialApplicationProficiencyCheck,
        Self::InstructorProficiencyCheck,
        Self::ExaminerProficiencyCheck,
        Self::DualFlightCheck,
        Self::OperatorSoloFlightAssessment,
    ];

    /// Its stored spelling, and its name in Part 61's words.
    fn spelling(self) -> (&'static str, &'static str) {
        match self {
            Self::FlightTest => ("flight_test", "flight test"),
            Self::FlightReview => ("flight_review", "flight review"),
            Self::OperatorProficiencyCheck => {
                ("operator_proficiency_check", "operator proficiency check")
            }
            Self::InstrumentProficiencyCheck => (
                "instrument_proficiency_check",
                "instrument proficiency check",
            ),
            Self::NightVisionImagingSystemProficiencyCheck => (
                "night_vision_imaging_system_proficiency_check",
                "night vision imaging system proficiency check",
            ),
            Self::AerialApplicationProficiencyCheck => (
                "aerial_application_proficiency_check",
                "aerial application proficiency check",
            ),
            Self::InstructorProficiencyCheck => (
                "instructor_proficiency_check",
                "instructor proficiency check",
            ),
            Self::ExaminerProficiencyCheck => {
                ("examiner_proficiency_check", "examiner proficiency check")
            }
            Self::DualFlightCheck => ("dual_flight_check", "dual flight check"),
            Self::OperatorSoloFlightAssessment => (
                "operator_solo_flight_assessment",
                "operator's assessment as competent to conduct a solo flight",
            ),
        }
    }

    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        self.spelling().0
    }

    /// Its name, in Part 61's words.
    pub fn label(self) -> &'static str {
        self.spelling().1
    }

    /// The check a stored spelling names; `None` for any other.
    pub fn parse(spelling: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|check| check.as_str() == spelling)
    }
}

/// Whether the pilot passed the check ("passes", "successfully completes",
/// reg 61.745(3); "successfully completed a dual flight check", reg
/// 61.115(1)(a); "assessed ... as competent", reg 61.1225(4)(b)(ii)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckOutcome {
    /// `passed`.
    Passed,
    /// `failed`.
    Failed,
}

impl CheckOutcome {
    /// Its stored spelling, which is also its wording.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }

    /// The outcome a stored spelling names; `None` for any other.
    pub fn parse(spelling: &str) -> Option<Self> {
        match spelling {
            "passed" => Some(Self::Passed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

/// The kinds of grant a flight test can be for. The kind is stored with
/// each purpose, since the difference between a licence and a rating
/// matters to the pilot; class and operational ratings are kept apart, as
/// reg 61.745(3)(a) and (b) treat them differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PurposeKind {
    /// `licence`: a pilot licence (reg 61.010). The aircraft category
    /// rating granted with it is implied (reg 61.155(2)(b)), not listed.
    Licence,
    /// `category_rating`: an aircraft category rating for an existing pilot
    /// licence (reg 61.730(3)), which licence being `licence_level`'s
    /// answer.
    CategoryRating,
    /// `class_rating`: an aircraft class rating (reg 61.750).
    ClassRating,
    /// `operational_rating`: an operational rating (reg 61.010).
    OperationalRating,
    /// `operational_endorsement`: an operational endorsement (reg 61.010),
    /// such as an instrument endorsement. Not any endorsement: reg
    /// 61.745(3)(c) has a design feature endorsement's flight training
    /// completed, not a flight test passed, so it is no flight test's
    /// purpose.
    OperationalEndorsement,
}

impl PurposeKind {
    /// Every kind, in the order CASA's question offers them.
    pub const ALL: [Self; 5] = [
        Self::Licence,
        Self::CategoryRating,
        Self::ClassRating,
        Self::OperationalRating,
        Self::OperationalEndorsement,
    ];

    /// Its stored spelling, and its name in Part 61's words.
    fn spelling(self) -> (&'static str, &'static str) {
        match self {
            Self::Licence => ("licence", "pilot licence"),
            Self::CategoryRating => ("category_rating", "aircraft category rating"),
            Self::ClassRating => ("class_rating", "aircraft class rating"),
            Self::OperationalRating => ("operational_rating", "operational rating"),
            Self::OperationalEndorsement => ("operational_endorsement", "operational endorsement"),
        }
    }

    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        self.spelling().0
    }

    /// Its name, in Part 61's words.
    pub fn label(self) -> &'static str {
        self.spelling().1
    }
}

/// What a flight test ("a test ... for the licence, rating or endorsement",
/// reg 61.010) was for. Type ratings, and endorsements other than the
/// instrument endorsements, are left out until they are needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckPurpose {
    /// The pilot licences, in reg 61.010's order.
    AirTransportPilotLicence,
    CommercialPilotLicence,
    MultiCrewPilotLicence,
    PrivatePilotLicence,
    RecreationalPilotLicence,
    /// The category ratings, one for each category of reg 61.015, in its
    /// order.
    AeroplaneCategoryRating,
    HelicopterCategoryRating,
    PoweredLiftAircraftCategoryRating,
    GyroplaneCategoryRating,
    AirshipCategoryRating,
    /// The aircraft class ratings of Division 61.L.3, one for each class of
    /// reg 61.020(1)
    /// ([`AircraftClassRating`](crate::aircraft::AircraftClassRating)), in
    /// its order, each named as Part 61 names one ("single-engine aeroplane
    /// class rating", reg 61.375(4)).
    SingleEngineAeroplaneClassRating,
    MultiEngineAeroplaneClassRating,
    SingleEngineHelicopterClassRating,
    PoweredLiftAircraftClassRating,
    SingleEngineGyroplaneClassRating,
    AirshipClassRating,
    /// The operational ratings, as reg 61.010 defines them, in its order.
    AerialApplicationRating,
    ExaminerRating,
    InstructorRating,
    /// "The flight test for the instrument rating" (reg 61.880(3)(a)).
    InstrumentRating,
    LowLevelRating,
    NightVfrRating,
    NightVisionImagingSystemRating,
    PrivateInstrumentRating,
    /// "The flight test for an instrument endorsement" (reg 61.880(3)(b)):
    /// one for each item of table 61.890, in its order, so that one flight
    /// test is for each endorsement it was for, with its own outcome, as an
    /// initial instrument rating test is for the rating and at least a Part
    /// 1 and a Part 2 endorsement (regs 61.885(1)(b), 61.905(2)(c)).
    SingleEngineAeroplaneInstrumentEndorsement,
    MultiEngineAeroplaneInstrumentEndorsement,
    SingleEngineHelicopterInstrumentEndorsement,
    MultiEngineHelicopterInstrumentEndorsement,
    PoweredLiftAircraftInstrumentEndorsement,
    GyroplaneInstrumentEndorsement,
    AirshipInstrumentEndorsement,
    Iap2DInstrumentEndorsement,
    Iap3DInstrumentEndorsement,
}

impl CheckPurpose {
    /// Every purpose, kind by kind in the order of [`PurposeKind::ALL`], and
    /// within a kind in its regulation's order: the order CASA's question
    /// offers them in, and they are stored in. The stored order is part of
    /// the format, as the kernel's `Answer::Choices` accepts
    /// only that order, so reordering this list is a breaking change to the
    /// format, with a new version and a migration.
    pub const ALL: [Self; 33] = [
        Self::AirTransportPilotLicence,
        Self::CommercialPilotLicence,
        Self::MultiCrewPilotLicence,
        Self::PrivatePilotLicence,
        Self::RecreationalPilotLicence,
        Self::AeroplaneCategoryRating,
        Self::HelicopterCategoryRating,
        Self::PoweredLiftAircraftCategoryRating,
        Self::GyroplaneCategoryRating,
        Self::AirshipCategoryRating,
        Self::SingleEngineAeroplaneClassRating,
        Self::MultiEngineAeroplaneClassRating,
        Self::SingleEngineHelicopterClassRating,
        Self::PoweredLiftAircraftClassRating,
        Self::SingleEngineGyroplaneClassRating,
        Self::AirshipClassRating,
        Self::AerialApplicationRating,
        Self::ExaminerRating,
        Self::InstructorRating,
        Self::InstrumentRating,
        Self::LowLevelRating,
        Self::NightVfrRating,
        Self::NightVisionImagingSystemRating,
        Self::PrivateInstrumentRating,
        Self::SingleEngineAeroplaneInstrumentEndorsement,
        Self::MultiEngineAeroplaneInstrumentEndorsement,
        Self::SingleEngineHelicopterInstrumentEndorsement,
        Self::MultiEngineHelicopterInstrumentEndorsement,
        Self::PoweredLiftAircraftInstrumentEndorsement,
        Self::GyroplaneInstrumentEndorsement,
        Self::AirshipInstrumentEndorsement,
        Self::Iap2DInstrumentEndorsement,
        Self::Iap3DInstrumentEndorsement,
    ];

    /// The ratings a flight review can be for, in [`Self::ALL`]'s order: the
    /// aircraft class ratings (reg 61.745(1)) and the night VFR rating (reg
    /// 61.970). The others are added when they are needed.
    pub const REVIEWED: [Self; 7] = [
        Self::SingleEngineAeroplaneClassRating,
        Self::MultiEngineAeroplaneClassRating,
        Self::SingleEngineHelicopterClassRating,
        Self::PoweredLiftAircraftClassRating,
        Self::SingleEngineGyroplaneClassRating,
        Self::AirshipClassRating,
        Self::NightVfrRating,
    ];

    /// The purpose that is this aircraft class rating.
    pub fn class_rating(class_rating: AircraftClassRating) -> Self {
        match class_rating {
            AircraftClassRating::SingleEngineAeroplane => Self::SingleEngineAeroplaneClassRating,
            AircraftClassRating::MultiEngineAeroplane => Self::MultiEngineAeroplaneClassRating,
            AircraftClassRating::SingleEngineHelicopter => Self::SingleEngineHelicopterClassRating,
            AircraftClassRating::PoweredLiftAircraft => Self::PoweredLiftAircraftClassRating,
            AircraftClassRating::SingleEngineGyroplane => Self::SingleEngineGyroplaneClassRating,
            AircraftClassRating::Airship => Self::AirshipClassRating,
        }
    }

    /// The instrument endorsement (table 61.890) this purpose is the flight
    /// test for; `None` for a purpose that is not an instrument
    /// endorsement's.
    pub(crate) fn instrument_endorsement(self) -> Option<InstrumentEndorsement> {
        use InstrumentEndorsement as E;
        Some(match self {
            Self::SingleEngineAeroplaneInstrumentEndorsement => E::SingleEngineAeroplane,
            Self::MultiEngineAeroplaneInstrumentEndorsement => E::MultiEngineAeroplane,
            Self::SingleEngineHelicopterInstrumentEndorsement => E::SingleEngineHelicopter,
            Self::MultiEngineHelicopterInstrumentEndorsement => E::MultiEngineHelicopter,
            Self::PoweredLiftAircraftInstrumentEndorsement => E::PoweredLiftAircraft,
            Self::GyroplaneInstrumentEndorsement => E::Gyroplane,
            Self::AirshipInstrumentEndorsement => E::Airship,
            Self::Iap2DInstrumentEndorsement => E::Iap2D,
            Self::Iap3DInstrumentEndorsement => E::Iap3D,
            _ => return None,
        })
    }

    /// Its kind, its stored spelling, its name in Part 61's words, and the
    /// regulation that names it.
    fn spelling(self) -> (PurposeKind, &'static str, &'static str, &'static str) {
        use PurposeKind::*;
        // Reg 61.010 defines the pilot licences and the operational
        // ratings; reg 61.730(3) grants a category rating for an existing
        // licence, and reg 61.750 a class rating; table 61.890 sets out the
        // instrument endorsements, each cited by its item.
        match self {
            Self::RecreationalPilotLicence => (
                Licence,
                "recreational_pilot_licence",
                "recreational pilot licence",
                "61.010",
            ),
            Self::PrivatePilotLicence => (
                Licence,
                "private_pilot_licence",
                "private pilot licence",
                "61.010",
            ),
            Self::CommercialPilotLicence => (
                Licence,
                "commercial_pilot_licence",
                "commercial pilot licence",
                "61.010",
            ),
            Self::MultiCrewPilotLicence => (
                Licence,
                "multi_crew_pilot_licence",
                "multi-crew pilot licence",
                "61.010",
            ),
            Self::AirTransportPilotLicence => (
                Licence,
                "air_transport_pilot_licence",
                "air transport pilot licence",
                "61.010",
            ),
            Self::AeroplaneCategoryRating => (
                CategoryRating,
                "aeroplane_category_rating",
                "aeroplane category rating",
                "61.730(3)",
            ),
            Self::HelicopterCategoryRating => (
                CategoryRating,
                "helicopter_category_rating",
                "helicopter category rating",
                "61.730(3)",
            ),
            Self::PoweredLiftAircraftCategoryRating => (
                CategoryRating,
                "powered_lift_aircraft_category_rating",
                "powered-lift aircraft category rating",
                "61.730(3)",
            ),
            Self::GyroplaneCategoryRating => (
                CategoryRating,
                "gyroplane_category_rating",
                "gyroplane category rating",
                "61.730(3)",
            ),
            Self::AirshipCategoryRating => (
                CategoryRating,
                "airship_category_rating",
                "airship category rating",
                "61.730(3)",
            ),
            Self::SingleEngineAeroplaneClassRating => (
                ClassRating,
                "single_engine_aeroplane_class_rating",
                "single-engine aeroplane class rating",
                "61.750",
            ),
            Self::MultiEngineAeroplaneClassRating => (
                ClassRating,
                "multi_engine_aeroplane_class_rating",
                "multi-engine aeroplane class rating",
                "61.750",
            ),
            Self::SingleEngineHelicopterClassRating => (
                ClassRating,
                "single_engine_helicopter_class_rating",
                "single-engine helicopter class rating",
                "61.750",
            ),
            Self::PoweredLiftAircraftClassRating => (
                ClassRating,
                "powered_lift_aircraft_class_rating",
                "powered-lift aircraft class rating",
                "61.750",
            ),
            Self::SingleEngineGyroplaneClassRating => (
                ClassRating,
                "single_engine_gyroplane_class_rating",
                "single-engine gyroplane class rating",
                "61.750",
            ),
            Self::AirshipClassRating => (
                ClassRating,
                "airship_class_rating",
                "airship class rating",
                "61.750",
            ),
            Self::AerialApplicationRating => (
                OperationalRating,
                "aerial_application_rating",
                "aerial application rating",
                "61.010",
            ),
            Self::ExaminerRating => (
                OperationalRating,
                "examiner_rating",
                "examiner rating",
                "61.010",
            ),
            Self::InstructorRating => (
                OperationalRating,
                "instructor_rating",
                "instructor rating",
                "61.010",
            ),
            Self::InstrumentRating => (
                OperationalRating,
                "instrument_rating",
                "instrument rating",
                "61.010",
            ),
            Self::LowLevelRating => (
                OperationalRating,
                "low_level_rating",
                "low-level rating",
                "61.010",
            ),
            Self::NightVfrRating => (
                OperationalRating,
                "night_vfr_rating",
                "night VFR rating",
                "61.010",
            ),
            Self::NightVisionImagingSystemRating => (
                OperationalRating,
                "night_vision_imaging_system_rating",
                "night vision imaging system rating",
                "61.010",
            ),
            Self::PrivateInstrumentRating => (
                OperationalRating,
                "private_instrument_rating",
                "private instrument rating",
                "61.010",
            ),
            Self::SingleEngineAeroplaneInstrumentEndorsement
            | Self::MultiEngineAeroplaneInstrumentEndorsement
            | Self::SingleEngineHelicopterInstrumentEndorsement
            | Self::MultiEngineHelicopterInstrumentEndorsement
            | Self::PoweredLiftAircraftInstrumentEndorsement
            | Self::GyroplaneInstrumentEndorsement
            | Self::AirshipInstrumentEndorsement
            | Self::Iap2DInstrumentEndorsement
            | Self::Iap3DInstrumentEndorsement => {
                let endorsement = self
                    .instrument_endorsement()
                    .expect("an instrument endorsement's purpose");
                (
                    OperationalEndorsement,
                    instrument_endorsement_spelling(endorsement),
                    endorsement.name(),
                    endorsement.table_item(),
                )
            }
        }
    }

    /// Its kind.
    pub fn kind(self) -> PurposeKind {
        self.spelling().0
    }

    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        self.spelling().1
    }

    /// Its name, in Part 61's words.
    pub fn label(self) -> &'static str {
        self.spelling().2
    }

    /// The regulation that names it.
    pub fn regulation(self) -> &'static str {
        self.spelling().3
    }

    /// Where in [`Self::ALL`] the purpose a stored kind and spelling name
    /// is.
    fn position(kind: &str, spelling: &str) -> Option<usize> {
        Self::ALL
            .iter()
            .position(|purpose| purpose.kind().as_str() == kind && purpose.as_str() == spelling)
    }
}

/// The stored spelling of the purpose that is an instrument endorsement: its
/// name in column 1 of table 61.890, in lower case, joined by `_`.
fn instrument_endorsement_spelling(endorsement: InstrumentEndorsement) -> &'static str {
    use InstrumentEndorsement::*;
    match endorsement {
        SingleEngineAeroplane => "single_engine_aeroplane_instrument_endorsement",
        MultiEngineAeroplane => "multi_engine_aeroplane_instrument_endorsement",
        SingleEngineHelicopter => "single_engine_helicopter_instrument_endorsement",
        MultiEngineHelicopter => "multi_engine_helicopter_instrument_endorsement",
        PoweredLiftAircraft => "powered_lift_aircraft_instrument_endorsement",
        Gyroplane => "gyroplane_instrument_endorsement",
        Airship => "airship_instrument_endorsement",
        Iap2D => "iap_2d_instrument_endorsement",
        Iap3D => "iap_3d_instrument_endorsement",
    }
}

/// The level of the pilot licence a flight test for an aircraft category
/// rating was for: a category rating has effect only with the pilot licence
/// it was granted for (reg 61.725, note 2). The multi-crew pilot licence is
/// granted in the aeroplane category only, so it has no level here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LicenceLevel {
    /// `recreational`.
    Recreational,
    /// `private`.
    Private,
    /// `commercial`.
    Commercial,
    /// `air_transport`.
    AirTransport,
}

impl LicenceLevel {
    /// Every level, in the order CASA's question offers them.
    pub const ALL: [Self; 4] = [
        Self::Recreational,
        Self::Private,
        Self::Commercial,
        Self::AirTransport,
    ];

    /// Its stored spelling, and the name of its pilot licence in reg
    /// 61.010's words.
    fn spelling(self) -> (&'static str, &'static str) {
        match self {
            Self::Recreational => ("recreational", "recreational pilot licence"),
            Self::Private => ("private", "private pilot licence"),
            Self::Commercial => ("commercial", "commercial pilot licence"),
            Self::AirTransport => ("air_transport", "air transport pilot licence"),
        }
    }

    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        self.spelling().0
    }

    /// The name of its pilot licence, in reg 61.010's words.
    pub fn label(self) -> &'static str {
        self.spelling().1
    }

    /// The level a stored spelling names; `None` for any other.
    pub fn parse(spelling: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|level| level.as_str() == spelling)
    }
}

/// The kinds of solo flight an operator's assessment can be for, of those
/// reg 61.1225(5) lists. A cross-country flight and a night flight are left
/// out until they are needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoloFlightKind {
    /// `circuit_training_flight` (reg 61.1225(5)(a)).
    CircuitTraining,
    /// `flight_training_area_flight` (reg 61.1225(5)(b)).
    FlightTrainingArea,
}

impl SoloFlightKind {
    /// Every kind, in reg 61.1225(5)'s order, which CASA's question offers
    /// them in.
    pub const ALL: [Self; 2] = [Self::CircuitTraining, Self::FlightTrainingArea];

    /// Its stored spelling, its name in reg 61.1225(5)'s words, and the
    /// paragraph that names it.
    fn spelling(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::CircuitTraining => (
                "circuit_training_flight",
                "circuit training flight",
                "61.1225(5)(a)",
            ),
            Self::FlightTrainingArea => (
                "flight_training_area_flight",
                "flight between an aerodrome and the flight training area for the aerodrome",
                "61.1225(5)(b)",
            ),
        }
    }

    /// Its stored spelling.
    pub fn as_str(self) -> &'static str {
        self.spelling().0
    }

    /// Its name, in reg 61.1225(5)'s words.
    pub fn label(self) -> &'static str {
        self.spelling().1
    }

    /// The paragraph that names it.
    pub fn regulation(self) -> &'static str {
        self.spelling().2
    }

    /// The kind a stored spelling names; `None` for any other.
    pub fn parse(spelling: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == spelling)
    }
}

/// One purpose of a flight test, with its own outcome: one flight test can
/// be for more than one grant (regs 61.155(2)(b) and 61.175), and passed
/// for one and failed for another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AssessedPurpose {
    pub purpose: CheckPurpose,
    pub outcome: CheckOutcome,
}

/// Why stored information cannot be read as [`AssessmentInformation`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AssessmentInformationError {
    #[error("CASA's information on an assessment is not a JSON object")]
    NotAnObject,
    #[error(
        "CASA's information on an assessment is not of version {}",
        AssessmentInformation::VERSION
    )]
    UnsupportedVersion,
    #[error("CASA's information on an assessment has no key {0:?}")]
    UnknownKey(String),
    #[error("CASA's information on an assessment holds no answer of its kind under {0:?}")]
    InvalidAnswer(&'static str),
}

impl AssessmentInformationError {
    fn from_unreadable(unreadable: Unreadable) -> Self {
        match unreadable {
            Unreadable::NotAnObject => Self::NotAnObject,
            Unreadable::UnsupportedVersion => Self::UnsupportedVersion,
            Unreadable::UnknownKey(key) => Self::UnknownKey(key),
            Unreadable::InvalidAnswer(key) => Self::InvalidAnswer(key),
        }
    }
}

pub(super) const CHECK_TYPE: &str = "check_type";
pub(super) const OUTCOME: &str = "outcome";
pub(super) const CHECK_PURPOSES: &str = "check_purposes";
pub(super) const FLIGHT_REVIEW_RATINGS: &str = "flight_review_ratings";
pub(super) const LICENCE_LEVEL: &str = "licence_level";
pub(super) const SOLO_FLIGHT_KIND: &str = "solo_flight_kind";

/// Every key of the format, in the order
/// [`AssessmentInformation::to_information`] writes them.
const KEYS: [&str; 6] = [
    CHECK_TYPE,
    OUTCOME,
    CHECK_PURPOSES,
    FLIGHT_REVIEW_RATINGS,
    LICENCE_LEVEL,
    SOLO_FLIGHT_KIND,
];

/// Version 4's keys. Version 3 is read with them too: it had no
/// `licence_level`, but the pilot adds it by hand to information still of
/// version 3, as [`MigrationRefused::NeedsAnswer`] says, for the migration
/// to read there.
const VERSION_4_KEYS: [&str; 5] = [
    CHECK_TYPE,
    OUTCOME,
    CHECK_PURPOSES,
    FLIGHT_REVIEW_RATINGS,
    LICENCE_LEVEL,
];

/// The keys version 2 is read with. It had no `flight_review_ratings`: a
/// flight review's `outcome` was its own. It is read with the key version 4
/// added, as version 3 is, for an answer the pilot adds by hand to
/// information still of version 2.
const VERSION_2_KEYS: [&str; 4] = [CHECK_TYPE, OUTCOME, CHECK_PURPOSES, LICENCE_LEVEL];

/// The check types version 5 added, which no older version reads.
const CHECK_TYPES_ADDED_IN_VERSION_5: [CheckType; 2] = [
    CheckType::DualFlightCheck,
    CheckType::OperatorSoloFlightAssessment,
];

/// Read stored information of an older `version`, with the `keys` it is read
/// with. Its answers mean what this version's do, so this version's reader
/// reads them, but for the check types version 5 added, which it refuses.
fn read_older(
    information: &AuthoritySpecificInformation,
    version: u32,
    keys: &[&str],
) -> Result<AssessmentInformation, Unreadable> {
    let answers = stored::answers(information, version, keys, true)?;
    let read = AssessmentInformation::from_answers(answers)?;
    if read
        .check_type
        .is_some_and(|check| CHECK_TYPES_ADDED_IN_VERSION_5.contains(&check))
    {
        return Err(Unreadable::InvalidAnswer(CHECK_TYPE));
    }
    Ok(read)
}

/// The keys version 4 added, with what each says to add to a purpose that
/// stored information of an older version holds without it.
const ADDED_IN_VERSION_4: [(&str, &str); 1] = [(
    LICENCE_LEVEL,
    "a flight test for an aircraft category rating must say which pilot licence (reg \
     61.730(3)) it was for",
)];

/// The one purpose versions 2 and 3 had for every instrument endorsement,
/// of kind `operational_endorsement`, which version 4 replaces with a
/// purpose for each item of table 61.890.
const ANY_INSTRUMENT_ENDORSEMENT: &str = "instrument_endorsement";

/// Stored information of version 2 or 3 without the purpose
/// [`ANY_INSTRUMENT_ENDORSEMENT`], which version 4 does not read, and
/// whether it held it. Only a well-formed one is taken out (its kind, its
/// value and an outcome, with no other key): a malformed one is left, for
/// the reader to refuse, as are purposes that are not a list. Purposes left
/// empty without it are no answer.
fn without_any_instrument_endorsement(
    information: &AuthoritySpecificInformation,
) -> (AuthoritySpecificInformation, bool) {
    let is_it = |item: &Value| {
        let field = |key| item.get(key).and_then(Value::as_str);
        item.as_object().is_some_and(|item| item.len() == 3)
            && field("kind") == Some(PurposeKind::OperationalEndorsement.as_str())
            && field("value") == Some(ANY_INSTRUMENT_ENDORSEMENT)
            && field("answer").and_then(CheckOutcome::parse).is_some()
    };
    let mut without = information.value().clone();
    let Some(object) = without.as_object_mut() else {
        return (information.clone(), false);
    };
    let Some(purposes) = object.get_mut(CHECK_PURPOSES).and_then(Value::as_array_mut) else {
        return (information.clone(), false);
    };
    let held = purposes.iter().any(is_it);
    purposes.retain(|item| !is_it(item));
    if purposes.is_empty() && held {
        object.remove(CHECK_PURPOSES);
    }
    (AuthoritySpecificInformation::new(without), held)
}

/// What the pilot is to do with a flight test of version 2 or 3 for
/// [`ANY_INSTRUMENT_ENDORSEMENT`]: replace it with a purpose for each
/// endorsement the test was for, or remove it if it was for none, which
/// only the pilot can say.
fn replace_any_instrument_endorsement() -> String {
    let spellings: Vec<String> = CheckPurpose::ALL
        .into_iter()
        .filter(|purpose| purpose.instrument_endorsement().is_some())
        .map(|purpose| format!("\"{}\"", purpose.as_str()))
        .collect();
    format!(
        "a flight test is for each instrument endorsement (table 61.890) it was for as a purpose \
         of its own: replace the purpose \"{ANY_INSTRUMENT_ENDORSEMENT}\" under \
         \"{CHECK_PURPOSES}\" with one for each endorsement the test was for, each with its \
         outcome, of kind \"{}\" and spelt as table 61.890's items, kept in this order: {}; or \
         remove it if the test was for no instrument endorsement",
        PurposeKind::OperationalEndorsement.as_str(),
        spellings.join(", ")
    )
}

// The migrations read older versions with this version's reader
// (`read_older`), and the last one stamps this version: a new version writes
// a migration of its own.
const _: () = assert!(AssessmentInformation::VERSION == 5);

/// Rewrite one assessment's stored information of version 4 as version 5,
/// the last step of
/// [`LicensingAuthority::migrate_information`](logbook_shared_kernel::LicensingAuthority::migrate_information)'s:
/// restamped as version 5, with every answer kept. Version 5 only adds two
/// check types, `dual_flight_check` and `operator_solo_flight_assessment`,
/// and `solo_flight_kind` for the second, so no answer of version 4 changes
/// its meaning and nothing more is asked of it.
pub(super) fn migrate_from_version_4(
    information: &AuthoritySpecificInformation,
) -> Result<AuthoritySpecificInformation, MigrationRefused> {
    read_older(information, 4, &VERSION_4_KEYS).map_err(|error| unreadable(4, error))?;
    let mut migrated = information.clone();
    questions::ASSESSMENT.stamp(&mut migrated);
    Ok(migrated)
}

/// The refusal of information of an older `version` that does not read.
fn unreadable(version: u32, error: Unreadable) -> MigrationRefused {
    MigrationRefused::Unreadable(format!(
        "CASA's information on an assessment of version {version} does not read: {}",
        AssessmentInformationError::from_unreadable(error)
    ))
}

/// Rewrite one assessment's stored information of version 3 as version 4,
/// a step of
/// [`LicensingAuthority::migrate_information`](logbook_shared_kernel::LicensingAuthority::migrate_information)'s,
/// which then takes it to version 5 ([`migrate_from_version_4`]):
/// restamped as version 4. Version 4 records each instrument endorsement a
/// flight test was for as a purpose of its own, where version 3 had one
/// purpose, `instrument_endorsement`, for any; and it adds `licence_level`,
/// required where it applies. Nothing can say either for the pilot, so a
/// flight test whose purposes include `instrument_endorsement`, or an
/// aircraft category rating without `licence_level`, is refused as needing
/// an answer ([`MigrationRefused::NeedsAnswer`]), saying what to change or
/// add, under which key. Each answer of version 3 is read as version 4 reads
/// it, as it means the same, and so is a `licence_level` that the pilot
/// added by hand to information still of version 3 (or of version 2, which
/// [`migrate_from_version_2`] keeps). Every answer is kept, but a
/// `licence_level` where it does not apply, and the purpose
/// `instrument_endorsement` among the purposes of a check that is not a
/// flight test, which are dropped.
pub(super) fn migrate_from_version_3(
    record: Record,
    information: &AuthoritySpecificInformation,
) -> Result<AuthoritySpecificInformation, MigrationRefused> {
    let (readable, held) = without_any_instrument_endorsement(information);
    read_older(&readable, 3, &VERSION_4_KEYS).map_err(|error| unreadable(3, error))?;
    let purposes_apply = applicable(information, record)
        .value()
        .get(CHECK_PURPOSES)
        .is_some();
    let replaced = (held && purposes_apply).then(replace_any_instrument_endorsement);
    let unanswered: Vec<String> = replaced
        .into_iter()
        .chain(
            questions::ASSESSMENT
                .required_unanswered_for(record, Some(&readable))
                .into_iter()
                .filter_map(|question| {
                    ADDED_IN_VERSION_4
                        .iter()
                        .find(|(key, _)| *key == question.key)
                        .map(|(key, why)| (question, key, why))
                })
                .map(|(question, key, why)| {
                    let accepted = match &question.answer {
                        Answer::Choice(choices) => choices
                            .iter()
                            .map(|choice| format!("\"{}\"", choice.value))
                            .collect::<Vec<_>>()
                            .join(", "),
                        _ => unreachable!("the answers added in version 4 are choices"),
                    };
                    format!("{why}: add the answer under \"{key}\", one of {accepted}")
                }),
        )
        .collect();
    if !unanswered.is_empty() {
        return Err(MigrationRefused::NeedsAnswer(format!(
            "CASA's information on an assessment can't be brought up to version 4, which asks \
             more of it: {}",
            unanswered.join("; ")
        )));
    }
    let applicable = applicable(&readable, record);
    let mut migrated = readable.into_value();
    let object = migrated
        .as_object_mut()
        .expect("information that reads is a JSON object");
    for (key, _) in ADDED_IN_VERSION_4 {
        if applicable.value().get(key).is_none() {
            object.remove(key);
        }
    }
    object.insert(
        AuthoritySpecificInformation::VERSION_KEY.to_owned(),
        4.into(),
    );
    Ok(AuthoritySpecificInformation::new(migrated))
}

impl AssessmentInformation {
    /// The version of this format.
    pub const VERSION: u32 = 5;

    /// Read stored information, which carries its version: it must be
    /// [`Self::VERSION`]. A key that is not this format's, or a spelling
    /// that is not one of its key's, is refused; a `null` is no answer, as
    /// an absent key is. The purposes are read as the kernel's
    /// `Answer::Choices` accepts them: a list of at least one
    /// `{"kind", "value", "answer"}`, with no other key, in the order of
    /// [`CheckPurpose::ALL`] and none listed twice, and a flight review's
    /// ratings the same way, each one of [`CheckPurpose::REVIEWED`]. An empty
    /// list is refused, as no purposes are stored as no key. An answer to a
    /// question that does not apply (a flight test's or a flight review's own
    /// outcome, another check's purposes, ratings or `solo_flight_kind`, a
    /// `licence_level` whose purpose is gone) is read here as stored; the checks
    /// read the information without those answers ([`applicable`]), as the
    /// host removes them on a save.
    pub fn read(
        information: &AuthoritySpecificInformation,
    ) -> Result<Self, AssessmentInformationError> {
        Self::read_with(information, true)
    }

    /// Read information about to be saved, as [`Self::read`] does, except
    /// that its version may be absent, as it is on information not saved
    /// yet (the host stamps it after checking it).
    pub fn read_to_save(
        information: &AuthoritySpecificInformation,
    ) -> Result<Self, AssessmentInformationError> {
        Self::read_with(information, false)
    }

    fn read_with(
        information: &AuthoritySpecificInformation,
        stored: bool,
    ) -> Result<Self, AssessmentInformationError> {
        Self::read_answers(information, stored).map_err(AssessmentInformationError::from_unreadable)
    }

    fn read_answers(
        information: &AuthoritySpecificInformation,
        stored: bool,
    ) -> Result<Self, Unreadable> {
        Self::from_answers(stored::answers(information, Self::VERSION, &KEYS, stored)?)
    }

    fn from_answers(answers: &Map<String, Value>) -> Result<Self, Unreadable> {
        let purposes = |key, offered: &'static [CheckPurpose]| {
            stored::answer(answers, key, |value| purposes(value, offered))
                .map(Option::unwrap_or_default)
        };
        Ok(Self {
            check_type: choice(answers, CHECK_TYPE, CheckType::parse)?,
            outcome: choice(answers, OUTCOME, CheckOutcome::parse)?,
            check_purposes: purposes(CHECK_PURPOSES, &CheckPurpose::ALL)?,
            flight_review_ratings: purposes(FLIGHT_REVIEW_RATINGS, &CheckPurpose::REVIEWED)?,
            licence_level: choice(answers, LICENCE_LEVEL, LicenceLevel::parse)?,
            solo_flight_kind: choice(answers, SOLO_FLIGHT_KIND, SoloFlightKind::parse)?,
        })
    }

    /// The answers as they are stored, without a version: the host writes
    /// that ([`Questions::stamp`](logbook_shared_kernel::Questions::stamp)).
    /// An answer not given has no key, and no purposes are none given. The
    /// purposes, and a flight review's ratings, are written in the order of
    /// [`CheckPurpose::ALL`], whatever order they are held in, and one held
    /// twice is written once, with its first outcome, so that what is
    /// written reads.
    #[cfg(test)]
    pub fn to_information(&self) -> AuthoritySpecificInformation {
        // In the order of `KEYS`.
        let values: [Option<Value>; KEYS.len()] = [
            self.check_type.map(|check| check.as_str().into()),
            self.outcome.map(|outcome| outcome.as_str().into()),
            stored_purposes(&self.check_purposes),
            stored_purposes(&self.flight_review_ratings),
            self.licence_level.map(|level| level.as_str().into()),
            self.solo_flight_kind.map(|kind| kind.as_str().into()),
        ];
        stored::information(KEYS.into_iter().zip(values))
    }
}

/// The purposes as they are stored, in the order of [`CheckPurpose::ALL`],
/// each once; `None` for none.
#[cfg(test)]
fn stored_purposes(assessed: &[AssessedPurpose]) -> Option<Value> {
    let stored: Vec<Value> = CheckPurpose::ALL
        .into_iter()
        .filter_map(|purpose| {
            let first = assessed.iter().find(|held| held.purpose == purpose)?;
            Some(stored_purpose(purpose, first.outcome))
        })
        .collect();
    (!stored.is_empty()).then(|| stored.into())
}

/// One purpose as it is stored, with its outcome.
fn stored_purpose(purpose: CheckPurpose, outcome: CheckOutcome) -> Value {
    serde_json::json!({
        "kind": purpose.kind().as_str(),
        "value": purpose.as_str(),
        "answer": outcome.as_str(),
    })
}

/// Why stored information of version 2 cannot be rewritten as version 3.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum AssessmentMigrationError {
    #[error("CASA's information on an assessment of version 2 does not read: {0}")]
    Unreadable(AssessmentInformationError),
}

/// CASA's stored information on an assessment of version 2, rewritten as
/// version 3, the first step of
/// [`LicensingAuthority::migrate_information`](logbook_shared_kernel::LicensingAuthority::migrate_information)'s
/// from version 2, which then takes it to version 4
/// ([`migrate_from_version_3`]) and version 5; `entry` is the entry the assessment names. Version 3 asks what a flight
/// review was for, as a flight test's purposes are asked, each rating with
/// its outcome, and a flight review has no outcome of its own. So a flight
/// review's outcome is moved to the class rating of its entry's aircraft
/// (the owner's decision on au-casa#131): it is taken as for that class
/// rating only, and not the night VFR rating, until the pilot says
/// otherwise. One with no outcome, or whose aircraft is in no class, is
/// given no ratings, for the pilot to answer, and counts for nothing until
/// then. `entry` must be the real entry, since its aircraft's class is read.
/// Every other answer, and every other check, is kept as it was, a
/// `licence_level` added by hand among them, and so is the purpose
/// `instrument_endorsement`, which version 4 replaces, for
/// [`migrate_from_version_3`] to refuse or drop.
pub(super) fn migrate_from_version_2(
    information: &AuthoritySpecificInformation,
    entry: &Entry,
) -> Result<AuthoritySpecificInformation, AssessmentMigrationError> {
    let (readable, _) = without_any_instrument_endorsement(information);
    let answers = read_older(&readable, 2, &VERSION_2_KEYS).map_err(|unreadable| {
        AssessmentMigrationError::Unreadable(AssessmentInformationError::from_unreadable(
            unreadable,
        ))
    })?;
    let mut migrated = information.value().clone();
    let object = migrated
        .as_object_mut()
        .expect("information that reads is a JSON object");
    if answers.check_type == Some(CheckType::FlightReview) {
        object.remove(OUTCOME);
        if let (Some(outcome), Some(class_rating)) = (answers.outcome, guards::class_of(entry)) {
            object.insert(
                FLIGHT_REVIEW_RATINGS.to_owned(),
                vec![stored_purpose(
                    CheckPurpose::class_rating(class_rating),
                    outcome,
                )]
                .into(),
            );
        }
    }
    object.insert(
        AuthoritySpecificInformation::VERSION_KEY.to_owned(),
        3.into(),
    );
    Ok(AuthoritySpecificInformation::new(migrated))
}

/// The choice under `key`, read by `parse`, which gives `None` for a
/// spelling that is not one of the key's.
fn choice<T>(
    answers: &Map<String, Value>,
    key: &'static str,
    parse: fn(&str) -> Option<T>,
) -> Result<Option<T>, Unreadable> {
    stored::answer(answers, key, |value| value.as_str().and_then(parse))
}

/// The purposes a stored list holds; `None` when it is not a list of at
/// least one purpose of `offered`, each with its outcome and no other key,
/// in the order of [`CheckPurpose::ALL`] with none twice.
fn purposes(value: &Value, offered: &[CheckPurpose]) -> Option<Vec<AssessedPurpose>> {
    let mut previous: Option<usize> = None;
    let mut purposes = Vec::new();
    for item in value.as_array()? {
        let item = item.as_object().filter(|item| item.len() == 3)?;
        let field = |key| item.get(key).and_then(Value::as_str);
        let position = CheckPurpose::position(field("kind")?, field("value")?)?;
        let purpose = CheckPurpose::ALL[position];
        if !offered.contains(&purpose) {
            return None;
        }
        let outcome = CheckOutcome::parse(field("answer")?)?;
        if previous.is_some_and(|previous| position <= previous) {
            return None;
        }
        previous = Some(position);
        purposes.push(AssessedPurpose { purpose, outcome });
    }
    (!purposes.is_empty()).then_some(purposes)
}

/// Stored information without the answers to questions that do not apply
/// to the assessment `record` (a flight test's or a flight review's own
/// outcome, another check's purposes, ratings or `solo_flight_kind`, a
/// `licence_level` whose purpose is gone), as the host removes them on a save.
pub(crate) fn applicable(
    information: &AuthoritySpecificInformation,
    record: Record,
) -> AuthoritySpecificInformation {
    let mut applicable = information.clone();
    questions::ASSESSMENT.retain_applicable_answers_for(record, &mut applicable);
    applicable
}
