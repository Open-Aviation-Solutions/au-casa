// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's rules for a pilot's logbook, and CASA's information on an entry
//! and on an assessment.

use std::collections::{BTreeMap, BTreeSet};

use crate::logbook::assessment_information::{AssessmentInformationError, SoloFlightKind};
use crate::logbook::entry_information::migrate_to_version_3;
use crate::logbook::entry_information::EntryMigrationError;
use crate::logbook::entry_information::InformationError;
use crate::logbook::{questions, test_support};
use crate::logbook::{
    AssessedPurpose, AssessmentInformation, CheckOutcome, CheckPurpose, CheckType,
    EntryInformation, SupervisionRoute,
};
use crate::Casa;
use aircraft_type_descriptions::{AircraftDescription, AirframeKind, EngineType};
use icao_shared_kernel::{Capacity, FlightRules, LocationIndicator};
use logbook_shared_kernel::{
    entry_field_applies, AircraftCharacteristic, Answer, Approach, ApproachType, Assessment,
    AssessmentId, AuthorityId, AuthoritySpecificInformation, Choice, DateRange, Entry, EntryField,
    EntryId, EntryParts, LicensingAuthority, Logbook, MigrationRefused, ProblemAt, ProblemKind,
    Question, Record, Subject, TermId,
};
use rstest::rstest;
use serde_json::{json, Value};
use time::macros::date;
use uuid::Uuid;

/// An hour's flight in a single-engine aeroplane on 6 November 2026.
fn flight_parts() -> EntryParts {
    test_support::aeroplane("e1", date!(2026 - 11 - 06))
}

/// A session, with `information` as the information of `authority`.
fn session(authority: &str, information: Option<Value>) -> Entry {
    let mut parts = EntryParts {
        subject: Subject::Session {
            session: Uuid::nil(),
            device: Uuid::nil(),
            simulated: None,
        },
        ..flight_parts()
    };
    if let Some(information) = information {
        parts.authority_information.insert(
            AuthorityId::new("AU", authority).unwrap(),
            AuthoritySpecificInformation::new(information),
        );
    }
    Entry::new(parts).unwrap()
}

#[test]
fn casa_is_au_casa() {
    assert_eq!(Casa::new().id().to_string(), "AU-CASA");
}

#[test]
fn a_flight_counts() {
    assert!(Casa::new().counts(&Entry::new(flight_parts()).unwrap()));
}

/// Reg 61.010, "approved flight simulation training device".
#[rstest]
#[case::approved(Some(json!({"_version": 3, "approved_fstd": true})), true)]
#[case::not_approved(Some(json!({"_version": 3, "approved_fstd": false})), false)]
#[case::unanswered(Some(json!({"_version": 3})), false)]
#[case::no_information(None, false)]
#[case::unreadable(Some(json!({"_version": 3, "approved_fstd": "yes"})), false)]
#[case::unversioned(Some(json!({"approved_fstd": true})), false)]
fn a_session_counts_only_in_an_approved_device(
    #[case] information: Option<Value>,
    #[case] counts: bool,
) {
    assert_eq!(Casa::new().counts(&session("CASA", information)), counts);
}

/// An answer that cannot be read makes the information unreadable as
/// stored, even to a question that does not apply to the entry.
#[test]
fn a_badly_typed_answer_to_a_question_that_does_not_apply_still_makes_the_information_unreadable() {
    let answers = json!({"_version": 3, "approved_fstd": true, "route": 42});
    let entry = session("CASA", Some(answers.clone()));
    let (_, applicable) = asked_and_applicable(Record::Entry(&entry), answers);
    assert!(!applicable.contains(&"route"));
    assert!(!Casa::new().counts(&entry));
}

#[test]
fn another_authoritys_information_does_not_make_a_session_count() {
    let entry = session("OTHER", Some(json!({"_version": 3, "approved_fstd": true})));
    assert!(!Casa::new().counts(&entry));
}

/// Terms, each `(id, name)`.
type Terms = Vec<(String, String)>;

/// What an aircraft of this description and these characteristics counts as
/// and requires, each `(id, name)` (a requirement is the terms any one of
/// which meets it), and its cautions.
fn classified(
    airframe: AirframeKind,
    engines: u8,
    engine_type: EngineType,
    characteristics: &[AircraftCharacteristic],
) -> (Terms, Vec<Terms>, Vec<String>) {
    let classification = Casa::new()
        .classify(
            &AircraftDescription::new(airframe, engines, engine_type),
            &characteristics.iter().copied().collect::<BTreeSet<_>>(),
        )
        .unwrap();
    let terms = |terms: Vec<logbook_shared_kernel::Term>| {
        terms
            .into_iter()
            .map(|term| (term.id.as_str().to_owned(), term.name))
            .collect()
    };
    (
        terms(classification.counts_as),
        classification
            .requires
            .into_iter()
            .map(|requirement| terms(requirement.any_of))
            .collect(),
        classification.cautions,
    )
}

/// Regs 61.015 and 61.020, and 61.007(2) for a registered sailplane.
#[rstest]
#[case(AirframeKind::LandPlane, 1, &[("aeroplane", "aeroplane"), ("single-engine-aeroplane", "single-engine aeroplane")])]
#[case(AirframeKind::LandPlane, 2, &[("aeroplane", "aeroplane"), ("multi-engine-aeroplane", "multi-engine aeroplane")])]
#[case(AirframeKind::Helicopter, 1, &[("helicopter", "helicopter"), ("single-engine-helicopter", "single-engine helicopter")])]
#[case(AirframeKind::Helicopter, 2, &[("helicopter", "helicopter")])]
#[case(AirframeKind::Gyrocopter, 1, &[("gyroplane", "gyroplane"), ("single-engine-gyroplane", "single-engine gyroplane")])]
#[case(AirframeKind::TiltRotor, 2, &[("powered-lift", "powered-lift aircraft"), ("powered-lift-aircraft", "powered-lift aircraft")])]
#[case(AirframeKind::Airship, 2, &[("airship", "airship"), ("airship-class", "airship")])]
#[case(AirframeKind::Glider, 0, &[("registered-sailplane", "registered sailplane")])]
fn a_type_counts_as_its_category_and_class(
    #[case] airframe: AirframeKind,
    #[case] engines: u8,
    #[case] counts_as: &[(&str, &str)],
) {
    let (terms, _, cautions) = classified(airframe, engines, EngineType::Piston, &[]);
    let expected: Vec<_> = counts_as
        .iter()
        .map(|&(id, name)| (id.to_owned(), name.to_owned()))
        .collect();
    assert_eq!(terms, expected);
    assert!(cautions.is_empty());
}

/// The class's aircraft class rating (reg 61.735), under an id of its own,
/// is required; an aircraft with no class requires none. Type ratings are not
/// required yet (#101). Either aeroplane class rating meets the requirement
/// for a single-engine aeroplane, the single-engine one named first (reg
/// 61.375(4)); no other class has an alternative.
#[rstest]
#[case(AirframeKind::LandPlane, 1, &[("single-engine-aeroplane-class-rating", "single-engine aeroplane class rating"), ("multi-engine-aeroplane-class-rating", "multi-engine aeroplane class rating")])]
#[case(AirframeKind::LandPlane, 2, &[("multi-engine-aeroplane-class-rating", "multi-engine aeroplane class rating")])]
#[case(AirframeKind::Helicopter, 1, &[("single-engine-helicopter-class-rating", "single-engine helicopter class rating")])]
#[case(AirframeKind::Helicopter, 2, &[])]
#[case(AirframeKind::Gyrocopter, 1, &[("single-engine-gyroplane-class-rating", "single-engine gyroplane class rating")])]
#[case(AirframeKind::Gyrocopter, 2, &[])]
#[case(AirframeKind::TiltRotor, 2, &[("powered-lift-aircraft-class-rating", "powered-lift aircraft class rating")])]
#[case(AirframeKind::Airship, 2, &[("airship-class-rating", "airship class rating")])]
#[case(AirframeKind::Glider, 0, &[])]
fn a_type_requires_its_class_rating(
    #[case] airframe: AirframeKind,
    #[case] engines: u8,
    #[case] class_rating: &[(&str, &str)],
) {
    let (_, requires, _) = classified(airframe, engines, EngineType::Piston, &[]);
    let expected: Vec<Terms> = Some(class_rating)
        .filter(|terms| !terms.is_empty())
        .map(|terms| {
            terms
                .iter()
                .map(|&(id, name)| (id.to_owned(), name.to_owned()))
                .collect()
        })
        .into_iter()
        .collect();
    assert_eq!(requires, expected);
}

/// The ids of the design feature endorsements among what is required: all
/// but the class rating.
fn design_feature_ids(required: &[Terms]) -> Vec<&str> {
    required
        .iter()
        .flatten()
        .map(|(id, _)| id.as_str())
        .filter(|id| !id.ends_with("-class-rating"))
        .collect()
}

/// Reg 61.755's design features for each category, each from the
/// characteristic recorded for it; one its category does not list requires
/// nothing. A piston engine, so that gas turbine engine is not required.
#[rstest]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::TailwheelUndercarriage,
    Some("tailwheel-undercarriage")
)]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::RetractableUndercarriage,
    Some("retractable-undercarriage")
)]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::ManualPropellerPitchControl,
    Some("manual-propeller-pitch-control")
)]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::MultiEngineCentreLineThrust,
    Some("multi-engine-centre-line-thrust")
)]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::PressurisationSystem,
    Some("pressurisation-system")
)]
#[case(
    AirframeKind::SeaPlane,
    AircraftCharacteristic::FloatAlightingGear,
    Some("floatplane")
)]
#[case(
    AirframeKind::Amphibian,
    AircraftCharacteristic::FloatingHull,
    Some("floating-hull")
)]
#[case(
    AirframeKind::LandPlane,
    AircraftCharacteristic::SkiLandingGear,
    Some("ski-landing-gear")
)]
#[case(
    AirframeKind::Helicopter,
    AircraftCharacteristic::FloatAlightingGear,
    Some("float-alighting-gear")
)]
#[case(
    AirframeKind::Helicopter,
    AircraftCharacteristic::RetractableUndercarriage,
    Some("retractable-undercarriage")
)]
#[case(AirframeKind::Helicopter, AircraftCharacteristic::SkiLandingGear, None)]
#[case(
    AirframeKind::Helicopter,
    AircraftCharacteristic::PressurisationSystem,
    None
)]
#[case(
    AirframeKind::TiltRotor,
    AircraftCharacteristic::RetractableUndercarriage,
    Some("retractable-undercarriage")
)]
#[case(
    AirframeKind::TiltRotor,
    AircraftCharacteristic::PressurisationSystem,
    Some("pressurisation-system")
)]
#[case(
    AirframeKind::Gyrocopter,
    AircraftCharacteristic::RetractableUndercarriage,
    Some("retractable-undercarriage")
)]
#[case(
    AirframeKind::Gyrocopter,
    AircraftCharacteristic::PressurisationSystem,
    Some("pressurisation-system")
)]
#[case(
    AirframeKind::Gyrocopter,
    AircraftCharacteristic::TailwheelUndercarriage,
    None
)]
#[case(
    AirframeKind::Airship,
    AircraftCharacteristic::PressurisationSystem,
    Some("pressurisation-system")
)]
#[case(
    AirframeKind::Airship,
    AircraftCharacteristic::RetractableUndercarriage,
    None
)]
#[case(
    AirframeKind::Glider,
    AircraftCharacteristic::RetractableUndercarriage,
    None
)]
fn a_recorded_characteristic_requires_its_categorys_design_feature(
    #[case] airframe: AirframeKind,
    #[case] characteristic: AircraftCharacteristic,
    #[case] requires: Option<&str>,
) {
    let (_, required, _) = classified(airframe, 1, EngineType::Piston, &[characteristic]);
    let ids = design_feature_ids(&required);
    assert_eq!(ids, Vec::from_iter(requires));
}

/// Gas turbine engine is read from the description, for each of reg
/// 61.015's categories, and the features come in reg 61.755's order.
#[rstest]
#[case(AirframeKind::LandPlane, &["tailwheel-undercarriage", "gas-turbine-engine", "ski-landing-gear"])]
#[case(AirframeKind::Helicopter, &["gas-turbine-engine"])]
#[case(AirframeKind::TiltRotor, &["gas-turbine-engine"])]
#[case(AirframeKind::Gyrocopter, &["gas-turbine-engine"])]
#[case(AirframeKind::Airship, &["gas-turbine-engine"])]
#[case(AirframeKind::Glider, &[])]
fn a_gas_turbine_engine_is_read_from_the_description(
    #[case] airframe: AirframeKind,
    #[case] requires: &[&str],
) {
    let recorded = [
        AircraftCharacteristic::SkiLandingGear,
        AircraftCharacteristic::TailwheelUndercarriage,
    ];
    let (_, required, _) = classified(airframe, 1, EngineType::TurboProp, &recorded);
    let ids = design_feature_ids(&required);
    assert_eq!(ids, requires);
}

/// Each design feature is named in reg 61.755's words.
#[test]
fn a_design_feature_is_named_as_the_regulation_words_it() {
    let (_, required, _) = classified(
        AirframeKind::LandPlane,
        1,
        EngineType::Piston,
        &[AircraftCharacteristic::ManualPropellerPitchControl],
    );
    assert_eq!(
        required[1][0].1,
        "manual propeller pitch control (piston engine)"
    );
}

/// Reg 61.755(2)(c) is manual propeller pitch control "(piston engine)":
/// with any other engine, recording it requires nothing.
#[rstest]
#[case(EngineType::Piston, &["manual-propeller-pitch-control"])]
#[case(EngineType::TurboProp, &["gas-turbine-engine"])]
#[case(EngineType::None, &[])]
fn manual_propeller_pitch_control_is_required_only_with_a_piston_engine(
    #[case] engine_type: EngineType,
    #[case] requires: &[&str],
) {
    let (_, required, _) = classified(
        AirframeKind::LandPlane,
        1,
        engine_type,
        &[AircraftCharacteristic::ManualPropellerPitchControl],
    );
    let ids = design_feature_ids(&required);
    assert_eq!(ids, requires);
}

/// A category's and a class's id is its stored name, as the requirements'
/// ids have it, but for the airship class's.
#[test]
fn the_ids_are_the_stored_names() {
    use crate::aircraft::{AircraftCategory as Category, AircraftClassRating as Class};
    use crate::logbook::{category_id, class_id};
    let stored = |value: Value| value.as_str().unwrap().to_owned();
    for category in [
        Category::Aeroplane,
        Category::Helicopter,
        Category::PoweredLift,
        Category::Gyroplane,
        Category::Airship,
        Category::RegisteredSailplane,
    ] {
        assert_eq!(category_id(category), stored(json!(category)));
    }
    for class in [
        Class::SingleEngineAeroplane,
        Class::MultiEngineAeroplane,
        Class::SingleEngineHelicopter,
        Class::PoweredLiftAircraft,
        Class::SingleEngineGyroplane,
    ] {
        assert_eq!(class_id(class), stored(json!(class)));
    }
    assert_eq!(class_id(Class::Airship), "airship-class");
}

/// Reg 61.020(2)(a), au-casa#13.
#[test]
fn a_centre_line_thrust_aeroplane_counts_as_single_engine() {
    let (counts_as, required, _) = classified(
        AirframeKind::LandPlane,
        2,
        EngineType::Piston,
        &[AircraftCharacteristic::MultiEngineCentreLineThrust],
    );
    assert_eq!(counts_as[1].0, "single-engine-aeroplane");
    // The class rating requirement is the single-engine class's, met by
    // either aeroplane class rating (reg 61.375(4)).
    let ids: Vec<Vec<_>> = required
        .iter()
        .map(|terms| terms.iter().map(|(id, _)| id.as_str()).collect())
        .collect();
    assert_eq!(
        ids,
        [
            vec![
                "single-engine-aeroplane-class-rating",
                "multi-engine-aeroplane-class-rating"
            ],
            vec!["multi-engine-centre-line-thrust"]
        ]
    );
}

/// A seaplane or amphibian's description cannot say whether it has float
/// alighting gear or a floating hull, so it is cautioned until one is
/// recorded, and requires neither.
#[rstest]
#[case(AirframeKind::SeaPlane, &[], &[], true)]
#[case(AirframeKind::Amphibian, &[AircraftCharacteristic::RetractableUndercarriage], &["retractable-undercarriage"], true)]
#[case(AirframeKind::SeaPlane, &[AircraftCharacteristic::FloatAlightingGear], &["floatplane"], false)]
#[case(AirframeKind::Amphibian, &[AircraftCharacteristic::FloatingHull], &["floating-hull"], false)]
#[case(AirframeKind::LandPlane, &[], &[], false)]
fn a_type_on_water_is_cautioned_until_its_gear_is_recorded(
    #[case] airframe: AirframeKind,
    #[case] recorded: &[AircraftCharacteristic],
    #[case] requires: &[&str],
    #[case] cautioned: bool,
) {
    let (_, required, cautions) = classified(airframe, 1, EngineType::Piston, recorded);
    let ids = design_feature_ids(&required);
    assert_eq!(ids, requires);
    assert_eq!(cautions.len(), usize::from(cautioned));
}

/// The keys of the questions about `record`, and of those that apply to it
/// given `answers`.
fn asked_and_applicable(record: Record, answers: Value) -> (Vec<&'static str>, Vec<&'static str>) {
    let questions = Casa::new().questions_for(record);
    let information = AuthoritySpecificInformation::new(answers);
    let keys = |questions: Vec<&Question>| questions.iter().map(|q| q.key).collect();
    (
        keys(questions.iter().collect()),
        keys(questions.applicable_for(record, Some(&information))),
    )
}

/// Every key of the entry format, in the order asked.
const ENTRY_KEYS: [&str; 6] = [
    "approved_fstd",
    "route",
    "receiving_flight_training",
    "cross_country_flight",
    "azimuth_guidance_operation",
    "course_deviation_indicator_operation",
];

#[test]
fn only_whether_it_was_cross_country_applies_to_a_flight() {
    let entry = Entry::new(flight_parts()).unwrap();
    let questions = Casa::new().questions_for(Record::Entry(&entry));
    assert_eq!(questions.version(), EntryInformation::VERSION);
    let (asked, applicable) = asked_and_applicable(Record::Entry(&entry), json!({}));
    assert_eq!(asked, ENTRY_KEYS);
    assert_eq!(applicable, FLIGHT_KEYS);
}

/// The questions that apply to every flight.
const FLIGHT_KEYS: [&str; 1] = ["cross_country_flight"];

#[test]
fn whether_its_device_was_approved_applies_to_a_session() {
    let entry = session("CASA", None);
    let (asked, applicable) = asked_and_applicable(Record::Entry(&entry), json!({}));
    assert_eq!(asked, ENTRY_KEYS);
    assert_eq!(applicable, ["approved_fstd"]);
}

/// Reg 61.870(6) and (7), whatever the flight rules.
#[rstest]
#[case::vfr(Some(FlightRules::Vfr))]
#[case::unknown(None)]
#[case::ifr(Some(FlightRules::Ifr))]
#[case::initially_ifr(Some(FlightRules::InitiallyIfr))]
#[case::initially_vfr(Some(FlightRules::InitiallyVfr))]
fn approaches_are_asked_about_whatever_the_flight_rules(#[case] flight_rules: Option<FlightRules>) {
    let entry = Entry::new(EntryParts {
        flight_rules,
        approaches: vec![Approach::new(
            ApproachType::Vor,
            LocationIndicator::parse("YBAF").ok(),
            false,
        )],
        ..flight_parts()
    })
    .unwrap();
    let (_, applicable) = asked_and_applicable(Record::Entry(&entry), json!({}));
    assert_eq!(applicable, GUIDANCE_KEYS);
}

/// The questions that apply to a flight with an approach: whether it was
/// cross-country, and the guidance operations of reg 61.870(6) and (7) after
/// it.
const GUIDANCE_KEYS: [&str; 3] = [
    "cross_country_flight",
    "azimuth_guidance_operation",
    "course_deviation_indicator_operation",
];

/// A DME or GNSS arrival procedure is an instrument approach operation (Table 61.935,
/// item 20), recorded as an approach, so the guidance operations apply to an
/// entry that records only one, at no aerodrome.
#[test]
fn an_arrival_is_asked_about_as_any_approach_is() {
    let entry = Entry::new(test_support::arrivals(1, flight_parts())).unwrap();
    let (_, applicable) = asked_and_applicable(Record::Entry(&entry), json!({}));
    assert_eq!(applicable, GUIDANCE_KEYS);
}

/// CASA declares one approach type of its own, the DME or GNSS arrival procedure, by
/// an id a host may keep.
#[test]
fn casa_declares_the_dme_or_gnss_arrival_procedure() {
    let types = Casa::new().approach_types();
    let ids: Vec<_> = types.iter().map(|term| term.id.as_str()).collect();
    assert_eq!(ids, ["dme-or-gnss-arrival-procedure"]);
    assert_eq!(types[0].name, "DME or GNSS arrival procedure");
}

/// The host drops an answer to a question that no longer applies to the
/// entry, and keeps one to a question that still does.
#[test]
fn the_host_drops_only_the_answers_that_no_longer_apply() {
    let answers = json!({
        "_version": 3,
        "approved_fstd": true,
        "azimuth_guidance_operation": true,
        "course_deviation_indicator_operation": true,
    });
    let kept = |entry: &Entry, answers: &Value| {
        let mut information = AuthoritySpecificInformation::new(answers.clone());
        Casa::new()
            .questions_for(Record::Entry(entry))
            .retain_applicable_answers_for(Record::Entry(entry), &mut information);
        information.value().clone()
    };
    let flight = Entry::new(flight_parts()).unwrap();
    assert_eq!(kept(&flight, &answers), json!({"_version": 3}));
    let session_with_an_approach = Entry::new(EntryParts {
        approaches: vec![Approach::new(
            ApproachType::Vor,
            LocationIndicator::parse("YBAF").ok(),
            false,
        )],
        subject: session("CASA", None).subject().clone(),
        ..flight_parts()
    })
    .unwrap();
    assert_eq!(kept(&session_with_an_approach, &answers), answers);
}

/// Reg 61.095(1)(c), (2) and (3).
#[rstest]
#[case::unanswered(json!({}), &["route", "cross_country_flight"])]
#[case::operator(json!({"route": "operator"}), &["route", "cross_country_flight"])]
#[case::instructor(
    json!({"route": "instructor"}),
    &["route", "receiving_flight_training", "cross_country_flight"]
)]
fn a_pilot_in_command_under_supervision_is_asked_the_route(
    #[case] answers: Value,
    #[case] expected: &[&str],
) {
    let entry = Entry::new(EntryParts {
        capacity: Capacity::PilotInCommandUnderSupervision,
        ..flight_parts()
    })
    .unwrap();
    let (_, applicable) = asked_and_applicable(Record::Entry(&entry), answers);
    assert_eq!(applicable, expected);
    let questions = Casa::new().questions_for(Record::Entry(&entry));
    let unanswered: Vec<_> = questions
        .required_unanswered_for(
            Record::Entry(&entry),
            Some(&AuthoritySpecificInformation::new(
                json!({"route": "instructor"}),
            )),
        )
        .into_iter()
        .map(|q| q.key)
        .collect();
    assert_eq!(unanswered, ["receiving_flight_training"]);
}

/// An answer each question accepts, of its kind.
fn an_answer(question: &Question) -> Value {
    match &question.answer {
        Answer::Choice(choices) => choices[0].value.into(),
        Answer::YesNo => false.into(),
        Answer::Choices { groups, each, .. } => json!([{
            "kind": groups[0].kind.value,
            "value": groups[0].choices[0].value,
            "answer": each[0].value,
        }]),
        other => panic!("CASA asks no {other:?}"),
    }
}

#[test]
fn every_question_is_a_key_of_its_format() {
    let casa = Casa::new();
    let entry = Entry::new(EntryParts {
        subject: session("CASA", None).subject().clone(),
        flight_rules: Some(FlightRules::Ifr),
        approaches: vec![Approach::new(
            ApproachType::Ils,
            LocationIndicator::parse("YBAF").ok(),
            false,
        )],
        ..flight_parts()
    })
    .unwrap();
    let assessment = an_assessment();
    // A session that records no type cannot be placed in a category, which
    // an assessment is refused for, so the assessment's entry is a flight; of
    // dual instruction, as a dual flight check's is.
    let flight = Entry::new(dual_flight_parts()).unwrap();
    for record in [
        Record::Entry(&entry),
        Record::Assessment {
            assessment: &assessment,
            entry: &flight,
        },
    ] {
        let questions = casa.questions_for(record);
        let mut answers = serde_json::Map::new();
        for question in &questions {
            answers.insert(question.key.into(), an_answer(question));
            let alone = json!({ question.key: an_answer(question) });
            assert!(casa
                .problems_for(record, &AuthoritySpecificInformation::new(alone))
                .is_empty());
            if let Answer::Choice(choices) = &question.answer {
                for choice in choices {
                    let one = json!({ question.key: choice.value });
                    assert!(casa
                        .problems_for(record, &AuthoritySpecificInformation::new(one))
                        .is_empty());
                }
            }
        }
        assert_eq!(answers.len(), questions.iter().count());
        // Together, once the host has removed the answers to questions that
        // do not apply (an outcome of a flight test's own, for one).
        let mut information = AuthoritySpecificInformation::new(answers.into());
        questions.retain_applicable_answers_for(record, &mut information);
        assert!(casa.problems_for(record, &information).is_empty());
    }
}

#[test]
fn a_flight_tests_purposes_are_asked_in_part_61s_words_and_only_failing_is_adverse() {
    let assessment = an_assessment();
    let entry = an_entry();
    let questions = Casa::new().questions_for(Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    });
    let purposes = questions
        .iter()
        .find(|question| matches!(question.answer, Answer::Choices { .. }))
        .expect("a question for the purposes");
    assert_eq!(purposes.label, "What was the flight test for?");
    let Answer::Choices {
        groups,
        each,
        labels,
    } = &purposes.answer
    else {
        panic!("purposes are several choices");
    };
    assert_eq!(labels.item, "licence, rating or endorsement");
    assert_eq!(labels.answer, "Passed or failed");
    let adverse = |choices: &[Choice]| -> Vec<&str> {
        choices
            .iter()
            .filter(|choice| choice.adverse)
            .map(|choice| choice.value)
            .collect()
    };
    assert_eq!(adverse(each), ["failed"]);
    for question in &questions {
        match &question.answer {
            Answer::Choice(choices) if choices.iter().any(|c| c.value == "failed") => {
                assert_eq!(adverse(choices), ["failed"]);
            }
            Answer::Choice(choices) => assert!(adverse(choices).is_empty()),
            _ => {}
        }
    }
    let entry = Entry::new(flight_parts()).unwrap();
    for question in &Casa::new().questions_for(Record::Entry(&entry)) {
        match &question.answer {
            Answer::Choice(choices) => assert!(adverse(choices).is_empty()),
            Answer::Choices { groups, each, .. } => {
                assert!(adverse(each).is_empty());
                assert!(groups.iter().all(|g| adverse(&g.choices).is_empty()));
            }
            _ => {}
        }
    }
    for group in groups {
        assert!(adverse(&group.choices).is_empty());
    }
}

#[test]
fn an_assessment_is_asked_its_check_and_its_outcome_or_its_purposes() {
    let assessment = an_assessment();
    let entry = an_entry();
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    let questions = Casa::new().questions_for(record);
    assert_eq!(questions.version(), AssessmentInformation::VERSION);
    let (asked, applicable) = asked_and_applicable(record, json!({"check_type": "flight_review"}));
    assert_eq!(
        asked,
        [
            "check_type",
            "outcome",
            "check_purposes",
            "flight_review_ratings",
            "licence_level",
            "solo_flight_kind"
        ]
    );
    assert_eq!(applicable, ["check_type", "flight_review_ratings"]);
    let (_, applicable) = asked_and_applicable(record, json!({"check_type": "flight_test"}));
    assert_eq!(applicable, ["check_type", "check_purposes"]);
    let (_, applicable) =
        asked_and_applicable(record, json!({"check_type": "operator_proficiency_check"}));
    assert_eq!(applicable, ["check_type", "outcome"]);
    let required = |answers| -> Vec<_> {
        questions
            .required_unanswered_for(record, Some(&AuthoritySpecificInformation::new(answers)))
            .into_iter()
            .map(|q| q.key)
            .collect()
    };
    assert_eq!(required(json!({})), ["check_type"]);
    assert_eq!(
        required(json!({"check_type": "flight_review"})),
        ["flight_review_ratings"]
    );
    assert_eq!(
        required(json!({"check_type": "instrument_proficiency_check"})),
        ["outcome"]
    );
    assert_eq!(
        required(json!({"check_type": "flight_test"})),
        ["check_purposes"]
    );
}

/// Which pilot licence a flight test was for is asked when its purposes
/// include any aircraft category rating (reg 61.730(3)), and not of another
/// check whose answers still hold such purposes. An instrument endorsement
/// is a purpose of its own, and asks nothing more.
#[test]
fn a_flight_test_is_asked_which_licence_it_was_for() {
    let assessment = an_assessment();
    let entry = an_entry();
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    let purpose = |kind, value| json!({"kind": kind, "value": value, "answer": "passed"});
    let endorsement = purpose("operational_endorsement", "iap_3d_instrument_endorsement");
    let helicopter = purpose("category_rating", "helicopter_category_rating");
    let rating = purpose("operational_rating", "instrument_rating");
    let applicable = |check, purposes| {
        asked_and_applicable(
            record,
            json!({"check_type": check, "check_purposes": purposes}),
        )
        .1
    };
    assert_eq!(
        applicable("flight_test", json!([rating, endorsement])),
        ["check_type", "check_purposes"]
    );
    assert_eq!(
        applicable("flight_test", json!([helicopter])),
        ["check_type", "check_purposes", "licence_level"]
    );
    assert_eq!(
        applicable("flight_test", json!([rating])),
        ["check_type", "check_purposes"]
    );
    assert_eq!(
        applicable("flight_review", json!([helicopter, endorsement])),
        ["check_type", "flight_review_ratings"]
    );
    let questions = Casa::new().questions_for(record);
    let required: Vec<_> = questions
        .required_unanswered_for(
            record,
            Some(&AuthoritySpecificInformation::new(json!({
                "check_type": "flight_test",
                "check_purposes": [helicopter, endorsement],
            }))),
        )
        .into_iter()
        .map(|question| question.key)
        .collect();
    assert_eq!(required, ["licence_level"]);
}

/// The operational endorsements a flight test can be for are table 61.890's
/// instrument endorsements, by column 1, each citing its item, in its
/// order; and the levels are the pilot licences a category rating can be
/// for.
#[test]
fn the_endorsements_and_levels_offered_are_their_stored_spellings() {
    let assessment = an_assessment();
    let entry = an_entry();
    let questions = Casa::new().questions_for(Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    });
    let choices = |key| -> Vec<Choice> {
        match &questions.iter().find(|q| q.key == key).unwrap().answer {
            Answer::Choice(choices) => choices.clone(),
            Answer::Choices { groups, .. } => groups
                .iter()
                .find(|group| group.kind.value == "operational_endorsement")
                .unwrap()
                .choices
                .clone(),
            _ => panic!("{key} is not a choice"),
        }
    };
    let offered = |key| -> Vec<String> {
        choices(key)
            .iter()
            .map(|choice| format!("{}: {} ({})", choice.value, choice.label, choice.regulation))
            .collect()
    };
    assert_eq!(
        offered("check_purposes"),
        [
            "single_engine_aeroplane_instrument_endorsement: Single-engine aeroplane instrument endorsement (Table 61.890, item 1)",
            "multi_engine_aeroplane_instrument_endorsement: Multi-engine aeroplane instrument endorsement (Table 61.890, item 2)",
            "single_engine_helicopter_instrument_endorsement: Single-engine helicopter instrument endorsement (Table 61.890, item 3)",
            "multi_engine_helicopter_instrument_endorsement: Multi-engine helicopter instrument endorsement (Table 61.890, item 4)",
            "powered_lift_aircraft_instrument_endorsement: Powered-lift aircraft instrument endorsement (Table 61.890, item 5)",
            "gyroplane_instrument_endorsement: Gyroplane instrument endorsement (Table 61.890, item 6)",
            "airship_instrument_endorsement: Airship instrument endorsement (Table 61.890, item 7)",
            "iap_2d_instrument_endorsement: IAP 2D instrument endorsement (Table 61.890, item 8)",
            "iap_3d_instrument_endorsement: IAP 3D instrument endorsement (Table 61.890, item 9)",
        ]
    );
    assert_eq!(
        offered("licence_level"),
        [
            "recreational: Recreational pilot licence (61.010)",
            "private: Private pilot licence (61.010)",
            "commercial: Commercial pilot licence (61.010)",
            "air_transport: Air transport pilot licence (61.010)",
        ]
    );
    // What the questions offer is what the format reads and writes.
    for choice in choices("check_purposes") {
        let stored = json!({"check_purposes": [
            {"kind": "operational_endorsement", "value": choice.value, "answer": "passed"}
        ]});
        let read = read_assessment(stored.clone()).unwrap();
        assert_eq!(read.to_information().into_value(), stored);
    }
    for choice in choices("licence_level") {
        let stored = json!({"licence_level": choice.value});
        let read = read_assessment(stored.clone()).unwrap();
        assert_ne!(read, AssessmentInformation::default(), "{}", choice.value);
        assert_eq!(read.to_information().into_value(), stored);
    }
}

/// The stored order is part of format v2: the licences in reg 61.010's
/// order, an air transport pilot licence before a private pilot licence.
#[test]
fn the_purposes_are_stored_in_their_regulations_order() {
    let atpl =
        json!({"kind": "licence", "value": "air_transport_pilot_licence", "answer": "passed"});
    let ppl = json!({"kind": "licence", "value": "private_pilot_licence", "answer": "passed"});
    assert!(read_assessment(json!({"check_purposes": [atpl, ppl]})).is_ok());
    assert_eq!(
        read_assessment(json!({"check_purposes": [ppl, atpl]})),
        Err(AssessmentInformationError::InvalidAnswer("check_purposes"))
    );
}

/// An answer to a question that does not apply (a flight test's own
/// outcome, another check's purposes) is read as stored, not refused; the
/// checks read the information without it, as the host saves it.
#[test]
fn an_answer_its_check_does_not_take_is_read_as_stored() {
    let purposes =
        json!([{"kind": "licence", "value": "private_pilot_licence", "answer": "passed"}]);
    let test = read_assessment(json!({
        "check_type": "flight_test",
        "outcome": "failed",
        "check_purposes": purposes,
    }))
    .unwrap();
    assert_eq!(test.outcome, Some(CheckOutcome::Failed));
    let review = read_assessment(json!({
        "check_type": "flight_review",
        "outcome": "failed",
        "check_purposes": purposes,
    }))
    .unwrap();
    assert_eq!(review.check_purposes.len(), 1);
}

/// What the questions accept as a flight test's purposes is what the format
/// reads, so the host saves nothing CASA cannot read: each purpose alone,
/// and the purposes in their order, but not out of it.
#[test]
fn the_purposes_question_accepts_what_the_format_reads() {
    let assessment = an_assessment();
    let entry = an_entry();
    let questions = Casa::new().questions_for(Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    });
    let question = questions
        .iter()
        .find(|question| question.key == "check_purposes")
        .unwrap();
    let mut all = Vec::new();
    for purpose in CheckPurpose::ALL {
        let information = AssessmentInformation {
            check_purposes: vec![AssessedPurpose {
                purpose,
                outcome: CheckOutcome::Passed,
            }],
            ..AssessmentInformation::default()
        };
        let stored = information.to_information().into_value()["check_purposes"].clone();
        assert!(question.answer.accepts(&stored), "{purpose:?}");
        all.push(stored[0].clone());
    }
    assert!(question.answer.accepts(&Value::Array(all.clone())));
    all.reverse();
    assert!(!question.answer.accepts(&Value::Array(all)));
}

/// What the questions accept as a flight review's ratings is what the format
/// reads: the class ratings and the night VFR rating, each alone and all
/// together, and no other purpose.
#[test]
fn the_flight_review_ratings_question_accepts_what_the_format_reads() {
    let assessment = an_assessment();
    let entry = an_entry();
    let questions = Casa::new().questions_for(Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    });
    let question = questions
        .iter()
        .find(|question| question.key == "flight_review_ratings")
        .unwrap();
    let stored = |purposes: &[CheckPurpose]| {
        let information = AssessmentInformation {
            flight_review_ratings: purposes
                .iter()
                .map(|&purpose| AssessedPurpose {
                    purpose,
                    outcome: CheckOutcome::Passed,
                })
                .collect(),
            ..AssessmentInformation::default()
        };
        information.to_information().into_value()
    };
    for purpose in CheckPurpose::ALL {
        let stored = stored(&[purpose]);
        let reviewed = CheckPurpose::REVIEWED.contains(&purpose);
        assert_eq!(
            question.answer.accepts(&stored["flight_review_ratings"]),
            reviewed,
            "{purpose:?}"
        );
        assert_eq!(read_assessment(stored).is_ok(), reviewed, "{purpose:?}");
    }
    let all = stored(&CheckPurpose::REVIEWED);
    assert!(question.answer.accepts(&all["flight_review_ratings"]));
    assert!(read_assessment(all).is_ok());
}

/// Reg 61.095(3)(b): "the person is not receiving flight training".
#[test]
fn receiving_flight_training_on_the_instructors_route_is_refused() {
    let casa = Casa::new();
    let entry = Entry::new(EntryParts {
        capacity: Capacity::PilotInCommandUnderSupervision,
        ..flight_parts()
    })
    .unwrap();
    let problems = |receiving: bool| {
        casa.problems_for(
            Record::Entry(&entry),
            &AuthoritySpecificInformation::new(
                json!({"route": "instructor", "receiving_flight_training": receiving}),
            ),
        )
    };
    assert!(problems(false).is_empty());
    let refused = problems(true);
    assert_eq!(refused.len(), 1);
    assert_eq!(
        refused[0].at,
        ProblemAt::Question("receiving_flight_training")
    );
    assert_eq!(refused[0].kind, ProblemKind::Refusal);
    assert_eq!(refused[0].regulation, "61.095(3)(b)");
}

/// Information with no version is information not saved yet, whether the
/// host passes the record with it already inside or without it; stored
/// information that has lost its version is refused where it is read.
#[test]
fn information_with_no_version_is_information_not_saved_yet() {
    let casa = Casa::new();
    let answers = json!({"approved_fstd": true});
    let unversioned = AuthoritySpecificInformation::new(answers.clone());
    let with_it = session("CASA", Some(answers));
    let without_it = session("CASA", None);
    for entry in [&with_it, &without_it] {
        assert!(casa
            .problems_for(Record::Entry(entry), &unversioned)
            .is_empty());
    }
    assert!(!casa.counts(&with_it));
    assert_eq!(
        EntryInformation::read(&unversioned),
        Err(InformationError::UnsupportedVersion)
    );
    let refused = casa.problems_for(
        Record::Entry(&without_it),
        &AuthoritySpecificInformation::new(json!({"_version": 4, "approved_fstd": true})),
    );
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].at, ProblemAt::Information);
}

/// An answer left from when the entry was logged as pilot in command under
/// supervision is not the person's training on reg 61.095(3)'s route.
#[test]
fn receiving_flight_training_is_refused_only_where_it_is_asked() {
    let casa = Casa::new();
    let entry = Entry::new(flight_parts()).unwrap();
    let left = AuthoritySpecificInformation::new(
        json!({"route": "instructor", "receiving_flight_training": true}),
    );
    assert!(casa.problems_for(Record::Entry(&entry), &left).is_empty());
    let supervised = Entry::new(EntryParts {
        capacity: Capacity::PilotInCommandUnderSupervision,
        ..flight_parts()
    })
    .unwrap();
    let operator = AuthoritySpecificInformation::new(
        json!({"route": "operator", "receiving_flight_training": true}),
    );
    assert!(casa
        .problems_for(Record::Entry(&supervised), &operator)
        .is_empty());
}

#[test]
fn each_requirement_has_its_result_and_each_total_its_time() {
    let casa = Casa::new();
    let logbook = Logbook {
        entries: vec![Entry::new(flight_parts()).unwrap()],
        assessments: vec![an_assessment()],
    };
    let requirements = casa.requirements();
    assert_eq!(requirements.len(), 31);
    assert_eq!(
        requirements[0].name,
        "Carrying a passenger by day in an aeroplane: at least 3 take-offs, by day or night"
    );
    assert_eq!(requirements[0].regulation, "61.395(1)");
    assert_eq!(requirements[0].id.as_str(), "61.395(1)(a)");
    assert_eq!(requirements[1].id.as_str(), "61.395(1)(b)");
    assert_eq!(requirements[1].regulation, "61.395(1)");
    let answered: Vec<_> = casa
        .currency(date!(2026 - 11 - 06), &logbook)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let ids: Vec<_> = requirements.into_iter().map(|r| r.id).collect();
    assert_eq!(answered, ids);
    // The hour in a C172.
    let totals: Vec<_> = casa
        .totals(&logbook, DateRange::default())
        .into_iter()
        .map(|total| (total.id.as_str().to_owned(), total.time.total_minutes()))
        .collect();
    assert_eq!(totals[0], ("aeroplane".to_owned(), 60));
    assert_eq!(totals.len(), 7);
}

/// Read as information about to be saved, which may have no version yet.
fn read(value: Value) -> Result<EntryInformation, InformationError> {
    EntryInformation::read_to_save(&AuthoritySpecificInformation::new(value))
}

#[test]
fn stored_information_must_carry_its_version() {
    let stored = |value| EntryInformation::read(&AuthoritySpecificInformation::new(value));
    assert_eq!(
        stored(json!({"approved_fstd": true})),
        Err(InformationError::UnsupportedVersion)
    );
    assert_eq!(
        read(json!({"approved_fstd": true})).unwrap().approved_fstd,
        Some(true)
    );
    assert_eq!(
        stored(json!({"_version": 3, "approved_fstd": true}))
            .unwrap()
            .approved_fstd,
        Some(true)
    );
}

#[test]
fn information_that_cannot_be_read_is_refused_before_it_is_saved() {
    let casa = Casa::new();
    let entry = Entry::new(flight_parts()).unwrap();
    let problems = |value| {
        casa.problems_for(
            Record::Entry(&entry),
            &AuthoritySpecificInformation::new(value),
        )
    };
    assert!(problems(json!({"route": "operator"})).is_empty());
    assert!(problems(json!({"_version": 3, "route": "operator"})).is_empty());
    let refused = problems(json!({"_version": 2}));
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].at, ProblemAt::Information);
    assert_eq!(refused[0].kind, ProblemKind::Refusal);
}

#[test]
fn every_answer_has_its_spelling() {
    let information = EntryInformation {
        approved_fstd: Some(true),
        route: Some(SupervisionRoute::Instructor),
        receiving_flight_training: Some(false),
        azimuth_guidance_operation: Some(true),
        course_deviation_indicator_operation: Some(false),
        cross_country_flight: Some(true),
    };
    let stored = json!({
        "approved_fstd": true,
        "route": "instructor",
        "receiving_flight_training": false,
        "azimuth_guidance_operation": true,
        "course_deviation_indicator_operation": false,
        "cross_country_flight": true,
    });
    assert_eq!(information.to_information().into_value(), stored);
    assert_eq!(read(stored), Ok(information));
}

#[rstest]
#[case(SupervisionRoute::Operator, "operator")] // reg 61.095(2)
#[case(SupervisionRoute::Instructor, "instructor")] // reg 61.095(3)
fn every_route_has_its_spelling(#[case] route: SupervisionRoute, #[case] spelt: &str) {
    let information = EntryInformation {
        route: Some(route),
        ..EntryInformation::default()
    };
    assert_eq!(
        information.to_information().into_value(),
        json!({"route": spelt})
    );
    assert_eq!(read(json!({"route": spelt})), Ok(information));
}

#[test]
fn an_answer_not_given_has_no_key() {
    assert_eq!(
        EntryInformation::default().to_information().into_value(),
        json!({})
    );
    assert_eq!(read(json!({})), Ok(EntryInformation::default()));
}

#[test]
fn a_null_answer_on_an_entry_is_no_answer() {
    assert_eq!(
        read(json!({"azimuth_guidance_operation": null, "route": null})),
        Ok(EntryInformation::default())
    );
}

#[test]
fn the_version_is_read_when_it_is_this_formats() {
    assert_eq!(EntryInformation::VERSION, 3);
    let information = read(json!({"_version": 3, "approved_fstd": true})).unwrap();
    assert_eq!(information.approved_fstd, Some(true));
}

#[rstest]
#[case::not_an_object(json!([]), InformationError::NotAnObject)]
#[case::another_version(json!({"_version": 2}), InformationError::UnsupportedVersion)]
#[case::version_as_text(json!({"_version": "3"}), InformationError::UnsupportedVersion)]
#[case::unknown_key(json!({"notes": "x"}), InformationError::UnknownKey("notes".into()))]
#[case::yes_no_as_text(json!({"approved_fstd": "yes"}), InformationError::InvalidAnswer("approved_fstd"))]
#[case::unknown_route(json!({"route": "pilot"}), InformationError::InvalidAnswer("route"))]
#[case::the_arrivals_count(json!({"dme_or_gnss_arrivals": 0}), InformationError::UnknownKey("dme_or_gnss_arrivals".into()))]
fn what_is_not_this_format_is_refused(#[case] stored: Value, #[case] error: InformationError) {
    assert_eq!(read(stored), Err(error));
}

/// Migrated to version 3, as its value.
fn migrated(value: Value) -> Result<Value, EntryMigrationError> {
    migrate_to_version_3(&AuthoritySpecificInformation::new(value))
        .map(AuthoritySpecificInformation::into_value)
}

/// Versions 1 and 2 are restamped as version 3, every answer kept but the
/// arrivals count, which is removed when it counts none.
#[rstest]
#[case::version_1(json!({"_version": 1}))]
#[case::version_2(json!({"_version": 2, "cross_country_flight": true}))]
fn an_older_version_is_restamped_with_every_answer_kept(#[case] older: Value) {
    let mut answers = json!({
        "approved_fstd": true,
        "route": "instructor",
        "receiving_flight_training": false,
        "azimuth_guidance_operation": true,
        "course_deviation_indicator_operation": null,
    });
    for (key, value) in older.as_object().unwrap() {
        answers[key] = value.clone();
    }
    let mut version_3 = answers.clone();
    version_3["_version"] = 3.into();
    for count in [None, Some(Value::Null), Some(0.into())] {
        let mut stored = answers.clone();
        if let Some(count) = count {
            stored["dme_or_gnss_arrivals"] = count;
        }
        assert_eq!(migrated(stored), Ok(version_3.clone()));
    }
    assert!(EntryInformation::read(&AuthoritySpecificInformation::new(version_3)).is_ok());
}

/// A count of arrivals is not dropped: version 3 records each as an
/// approach, which only the pilot can add (the owner, on au-casa#153).
#[rstest]
#[case::version_1(1)]
#[case::version_2(2)]
fn a_count_of_arrivals_is_refused(#[case] version: u32) {
    let stored = json!({"_version": version, "dme_or_gnss_arrivals": 2});
    assert_eq!(
        migrated(stored.clone()),
        Err(EntryMigrationError::ArrivalsCounted(2))
    );
    let entry = Entry::new(flight_parts()).unwrap();
    let refused = Casa::new()
        .migrate_information(
            Record::Entry(&entry),
            &AuthoritySpecificInformation::new(stored),
        )
        .unwrap_err();
    let MigrationRefused::NeedsAnswer(text) = refused else {
        panic!("{refused:?} is not a refusal as needing an answer");
    };
    assert!(text.contains("\"dme_or_gnss_arrivals\""), "{text}");
}

#[test]
fn version_3_is_given_back_as_it_is() {
    let version_3 = json!({"_version": 3, "approved_fstd": true, "cross_country_flight": true});
    assert_eq!(migrated(version_3.clone()), Ok(version_3));
}

#[rstest]
#[case::not_an_object(json!([]), EntryMigrationError::NotAnObject)]
#[case::no_version(json!({"approved_fstd": true}), EntryMigrationError::UnsupportedVersion)]
#[case::another_version(json!({"_version": 4}), EntryMigrationError::UnsupportedVersion)]
#[case::a_key_version_1_has_not(
    json!({"_version": 1, "cross_country_flight": true}),
    EntryMigrationError::UnknownKey("cross_country_flight".into())
)]
#[case::a_key_version_3_has_not(
    json!({"_version": 3, "dme_or_gnss_arrivals": 0}),
    EntryMigrationError::UnknownKey("dme_or_gnss_arrivals".into())
)]
#[case::version_1_badly_typed(
    json!({"_version": 1, "approved_fstd": "yes"}),
    EntryMigrationError::InvalidAnswer("approved_fstd")
)]
#[case::version_2_badly_typed(
    json!({"_version": 2, "cross_country_flight": "yes"}),
    EntryMigrationError::InvalidAnswer("cross_country_flight")
)]
#[case::a_count_not_a_whole_number(
    json!({"_version": 2, "dme_or_gnss_arrivals": 2.0}),
    EntryMigrationError::InvalidAnswer("dme_or_gnss_arrivals")
)]
fn what_reads_as_no_version_is_refused(#[case] stored: Value, #[case] error: EntryMigrationError) {
    assert_eq!(migrated(stored), Err(error));
}

/// An assessment in [`an_entry`].
fn an_assessment() -> Assessment {
    Assessment {
        id: AssessmentId::new("a1"),
        date: date!(2026 - 11 - 06),
        entry: EntryId::new("e1"),
        authority_information: BTreeMap::new(),
    }
}

/// The entry `e1`, a flight.
fn an_entry() -> Entry {
    Entry::new(flight_parts()).unwrap()
}

/// The parts of `e1` as a flight of dual instruction.
fn dual_flight_parts() -> EntryParts {
    EntryParts {
        capacity: Capacity::DualInstruction,
        ..flight_parts()
    }
}

/// The information the pilot gives on a dual flight check or an operator's
/// assessment asks nothing more, saves on an entry of dual instruction, and
/// reads back as it was given once stamped; a dual flight check is not asked
/// which kind of solo flight.
#[rstest]
#[case::dual_flight_check(
    json!({"check_type": "dual_flight_check", "outcome": "passed"}),
    AssessmentInformation {
        check_type: Some(CheckType::DualFlightCheck),
        outcome: Some(CheckOutcome::Passed),
        ..AssessmentInformation::default()
    },
    &["check_type", "outcome"],
)]
#[case::circuit_training(
    json!({"check_type": "operator_solo_flight_assessment", "outcome": "passed",
        "solo_flight_kind": "circuit_training_flight"}),
    AssessmentInformation {
        check_type: Some(CheckType::OperatorSoloFlightAssessment),
        outcome: Some(CheckOutcome::Passed),
        solo_flight_kind: Some(SoloFlightKind::CircuitTraining),
        ..AssessmentInformation::default()
    },
    &["check_type", "outcome", "solo_flight_kind"],
)]
#[case::flight_training_area(
    json!({"check_type": "operator_solo_flight_assessment", "outcome": "failed",
        "solo_flight_kind": "flight_training_area_flight"}),
    AssessmentInformation {
        check_type: Some(CheckType::OperatorSoloFlightAssessment),
        outcome: Some(CheckOutcome::Failed),
        solo_flight_kind: Some(SoloFlightKind::FlightTrainingArea),
        ..AssessmentInformation::default()
    },
    &["check_type", "outcome", "solo_flight_kind"],
)]
fn an_assessment_for_solo_flight_is_recorded_and_read_back(
    #[case] answers: Value,
    #[case] read: AssessmentInformation,
    #[case] asked: &[&str],
) {
    let assessment = an_assessment();
    let entry = Entry::new(dual_flight_parts()).unwrap();
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    let check_type = json!({"check_type": answers["check_type"]});
    let questions = Casa::new().questions_for(record);
    let required: Vec<_> = questions
        .required_unanswered_for(record, Some(&AuthoritySpecificInformation::new(check_type)))
        .into_iter()
        .map(|question| question.key)
        .collect();
    assert_eq!(required, asked[1..]);
    assert_eq!(asked_and_applicable(record, answers.clone()).1, asked);

    let mut information = AuthoritySpecificInformation::new(answers.clone());
    assert_eq!(Casa::new().problems_for(record, &information), []);
    questions.retain_applicable_answers_for(record, &mut information);
    assert_eq!(information.value(), &answers);
    questions.stamp(&mut information);
    assert_eq!(AssessmentInformation::read(&information), Ok(read.clone()));
    assert_eq!(read.to_information().into_value(), answers);
}

/// "An in-flight assessment by a flight instructor" (reg 61.010): refused at
/// the check's question on any entry but a flight of dual instruction, where
/// the operator's assessment, and every other check, is not.
#[rstest]
#[case::pilot_in_command(flight_parts())]
#[case::co_pilot(EntryParts { capacity: Capacity::CoPilot, ..flight_parts() })]
#[case::under_supervision(EntryParts {
    capacity: Capacity::PilotInCommandUnderSupervision,
    ..flight_parts()
})]
#[case::a_dual_session(EntryParts {
    capacity: Capacity::DualInstruction,
    ..test_support::simulated("e1", date!(2026 - 11 - 06), "C172")
})]
fn a_dual_flight_check_is_refused_on_an_entry_that_is_not_dual_flight(#[case] parts: EntryParts) {
    let assessment = an_assessment();
    let entry = Entry::new(parts).unwrap();
    for check_type in CheckType::ALL {
        let problems = Casa::new().problems_for(
            Record::Assessment {
                assessment: &assessment,
                entry: &entry,
            },
            &AuthoritySpecificInformation::new(json!({"check_type": check_type.as_str()})),
        );
        if check_type != CheckType::DualFlightCheck {
            assert_eq!(problems, [], "{check_type:?}");
            continue;
        }
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].at, ProblemAt::Question("check_type"));
        assert_eq!(problems[0].kind, ProblemKind::Refusal);
        assert_eq!(problems[0].regulation, "61.010");
    }
}

/// The two assessments for solo flight, and the kinds of solo flight, are
/// offered in Part 61's words, each citing what names it.
#[test]
fn the_assessments_for_solo_flight_are_offered_in_part_61s_words() {
    let assessment = an_assessment();
    let entry = an_entry();
    let questions = Casa::new().questions_for(Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    });
    let asked = |key| {
        let question = questions.iter().find(|q| q.key == key).unwrap();
        let Answer::Choice(choices) = &question.answer else {
            panic!("{key} is not a choice");
        };
        let offered: Vec<String> = choices
            .iter()
            .map(|choice| format!("{}: {} ({})", choice.value, choice.label, choice.regulation))
            .collect();
        (question.label.as_str(), offered)
    };
    let (label, checks) = asked("check_type");
    assert_eq!(label, "Which check or assessment was it?");
    assert_eq!(
        checks[8..],
        [
            "dual_flight_check: Dual flight check (61.010)",
            "operator_solo_flight_assessment: Operator's assessment as competent to conduct a \
             solo flight (61.1225(4)(b)(ii))",
        ]
    );
    let (label, kinds) = asked("solo_flight_kind");
    assert_eq!(label, "Which kind of solo flight was it for?");
    assert_eq!(
        kinds,
        [
            "circuit_training_flight: Circuit training flight (61.1225(5)(a))",
            "flight_training_area_flight: Flight between an aerodrome and the flight training \
             area for the aerodrome (61.1225(5)(b))",
        ]
    );
}

/// Read as information on an assessment about to be saved.
fn read_assessment(value: Value) -> Result<AssessmentInformation, AssessmentInformationError> {
    AssessmentInformation::read_to_save(&AuthoritySpecificInformation::new(value))
}

#[test]
fn information_on_an_assessment_that_cannot_be_read_is_refused_before_it_is_saved() {
    let casa = Casa::new();
    let assessment = an_assessment();
    let entry = an_entry();
    let problems = |value| {
        casa.problems_for(
            Record::Assessment {
                assessment: &assessment,
                entry: &entry,
            },
            &AuthoritySpecificInformation::new(value),
        )
    };
    assert!(problems(json!({"outcome": "passed"})).is_empty());
    assert!(problems(json!({"_version": 5, "outcome": "passed"})).is_empty());
    // Information on an entry is not information on an assessment.
    let refused = problems(json!({"approved_fstd": true}));
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].at, ProblemAt::Information);
    assert_eq!(refused[0].kind, ProblemKind::Refusal);
}

/// Every check CASA records is evidence about an aircraft category, so one
/// whose entry's aircraft cannot be placed in one is refused, saying what is
/// missing (pilot-logbook#249).
#[rstest]
#[case::a_flight_in_a_type_with_no_description(
    test_support::unclassified("e1", date!(2026 - 11 - 06)),
    "This flight's aircraft can't be placed in a category, as its type, ZZZZ, has no \
     description: describe the type, its airframe and its engines, on the entry"
)]
#[case::a_session_representing_a_type_with_no_description(
    test_support::simulated("e1", date!(2026 - 11 - 06), "ZZZZ"),
    "The aircraft this session's device represented can't be placed in a category, as its \
     type, ZZZZ, has no description: describe the type, its airframe and its engines, on the \
     entry"
)]
#[case::a_session_that_records_no_type(
    EntryParts {
        subject: Subject::Session { session: Uuid::nil(), device: Uuid::nil(), simulated: None },
        ..flight_parts()
    },
    "The aircraft this session's device represented can't be placed in a category, as the \
     session doesn't record its type: record the type on the entry"
)]
fn an_assessment_whose_entrys_aircraft_cannot_be_classified_is_refused(
    #[case] parts: EntryParts,
    #[case] text: &str,
) {
    let assessment = an_assessment();
    let entry = Entry::new(parts).unwrap();
    let refused = Casa::new().problems_for(
        Record::Assessment {
            assessment: &assessment,
            entry: &entry,
        },
        &AuthoritySpecificInformation::new(json!({"check_type": "flight_review"})),
    );
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].at, ProblemAt::Information);
    assert_eq!(refused[0].kind, ProblemKind::Refusal);
    assert_eq!(refused[0].text, text);
    assert_eq!(refused[0].regulation, "61.015");
}

/// A type the table does not catalogue is placed by the description the
/// entry carries, and a session by the type its device represented.
#[test]
fn an_assessment_whose_entrys_aircraft_is_described_is_not_refused() {
    let assessment = an_assessment();
    let mut described = test_support::unclassified("e1", date!(2026 - 11 - 06));
    if let Subject::Flight { description, .. } = &mut described.subject {
        *description = crate::logbook::guards::tabled("C172");
    }
    for parts in [
        described,
        test_support::simulated("e1", date!(2026 - 11 - 06), "C172"),
    ] {
        let entry = Entry::new(parts).unwrap();
        let problems = Casa::new().problems_for(
            Record::Assessment {
                assessment: &assessment,
                entry: &entry,
            },
            &AuthoritySpecificInformation::new(json!({"check_type": "flight_review"})),
        );
        assert!(problems.is_empty(), "{problems:?}");
    }
}

#[test]
fn stored_information_on_an_assessment_must_carry_its_version() {
    let stored = |value| AssessmentInformation::read(&AuthoritySpecificInformation::new(value));
    assert_eq!(
        stored(json!({"outcome": "passed"})),
        Err(AssessmentInformationError::UnsupportedVersion)
    );
    assert_eq!(
        stored(json!({"_version": 5, "outcome": "passed"}))
            .unwrap()
            .outcome,
        Some(CheckOutcome::Passed)
    );
    assert_eq!(AssessmentInformation::VERSION, 5);
}

/// Regs 61.745(3) and (3A), 61.010 and 61.1225(4)(b)(ii).
#[rstest]
#[case(CheckType::FlightTest, "flight_test")]
#[case(CheckType::FlightReview, "flight_review")]
#[case(CheckType::OperatorProficiencyCheck, "operator_proficiency_check")]
#[case(CheckType::InstrumentProficiencyCheck, "instrument_proficiency_check")]
#[case(
    CheckType::NightVisionImagingSystemProficiencyCheck,
    "night_vision_imaging_system_proficiency_check"
)]
#[case(
    CheckType::AerialApplicationProficiencyCheck,
    "aerial_application_proficiency_check"
)]
#[case(CheckType::InstructorProficiencyCheck, "instructor_proficiency_check")]
#[case(CheckType::ExaminerProficiencyCheck, "examiner_proficiency_check")]
#[case(CheckType::DualFlightCheck, "dual_flight_check")]
#[case(
    CheckType::OperatorSoloFlightAssessment,
    "operator_solo_flight_assessment"
)]
fn every_check_type_has_its_spelling(#[case] check_type: CheckType, #[case] spelt: &str) {
    let information = AssessmentInformation {
        check_type: Some(check_type),
        ..AssessmentInformation::default()
    };
    assert_eq!(
        information.to_information().into_value(),
        json!({"check_type": spelt})
    );
    assert_eq!(
        read_assessment(json!({"check_type": spelt})),
        Ok(information)
    );
}

#[rstest]
#[case(CheckOutcome::Passed, "passed")]
#[case(CheckOutcome::Failed, "failed")]
fn every_outcome_has_its_spelling(#[case] outcome: CheckOutcome, #[case] spelt: &str) {
    let information = AssessmentInformation {
        outcome: Some(outcome),
        ..AssessmentInformation::default()
    };
    assert_eq!(
        information.to_information().into_value(),
        json!({"outcome": spelt})
    );
    assert_eq!(read_assessment(json!({"outcome": spelt})), Ok(information));
}

/// A flight test's purposes, each stored with its own outcome.
#[rstest]
#[case(
    CheckPurpose::RecreationalPilotLicence,
    "licence",
    "recreational_pilot_licence"
)]
#[case(CheckPurpose::PrivatePilotLicence, "licence", "private_pilot_licence")]
#[case(
    CheckPurpose::CommercialPilotLicence,
    "licence",
    "commercial_pilot_licence"
)]
#[case(
    CheckPurpose::MultiCrewPilotLicence,
    "licence",
    "multi_crew_pilot_licence"
)]
#[case(
    CheckPurpose::AirTransportPilotLicence,
    "licence",
    "air_transport_pilot_licence"
)]
#[case(
    CheckPurpose::AeroplaneCategoryRating,
    "category_rating",
    "aeroplane_category_rating"
)]
#[case(
    CheckPurpose::HelicopterCategoryRating,
    "category_rating",
    "helicopter_category_rating"
)]
#[case(
    CheckPurpose::PoweredLiftAircraftCategoryRating,
    "category_rating",
    "powered_lift_aircraft_category_rating"
)]
#[case(
    CheckPurpose::GyroplaneCategoryRating,
    "category_rating",
    "gyroplane_category_rating"
)]
#[case(
    CheckPurpose::AirshipCategoryRating,
    "category_rating",
    "airship_category_rating"
)]
#[case(
    CheckPurpose::SingleEngineAeroplaneClassRating,
    "class_rating",
    "single_engine_aeroplane_class_rating"
)]
#[case(
    CheckPurpose::MultiEngineAeroplaneClassRating,
    "class_rating",
    "multi_engine_aeroplane_class_rating"
)]
#[case(
    CheckPurpose::SingleEngineHelicopterClassRating,
    "class_rating",
    "single_engine_helicopter_class_rating"
)]
#[case(
    CheckPurpose::PoweredLiftAircraftClassRating,
    "class_rating",
    "powered_lift_aircraft_class_rating"
)]
#[case(
    CheckPurpose::SingleEngineGyroplaneClassRating,
    "class_rating",
    "single_engine_gyroplane_class_rating"
)]
#[case(
    CheckPurpose::AirshipClassRating,
    "class_rating",
    "airship_class_rating"
)]
#[case(
    CheckPurpose::AerialApplicationRating,
    "operational_rating",
    "aerial_application_rating"
)]
#[case(CheckPurpose::ExaminerRating, "operational_rating", "examiner_rating")]
#[case(
    CheckPurpose::InstructorRating,
    "operational_rating",
    "instructor_rating"
)]
#[case(
    CheckPurpose::InstrumentRating,
    "operational_rating",
    "instrument_rating"
)]
#[case(CheckPurpose::LowLevelRating, "operational_rating", "low_level_rating")]
#[case(CheckPurpose::NightVfrRating, "operational_rating", "night_vfr_rating")]
#[case(
    CheckPurpose::NightVisionImagingSystemRating,
    "operational_rating",
    "night_vision_imaging_system_rating"
)]
#[case(
    CheckPurpose::PrivateInstrumentRating,
    "operational_rating",
    "private_instrument_rating"
)]
#[case(
    CheckPurpose::SingleEngineAeroplaneInstrumentEndorsement,
    "operational_endorsement",
    "single_engine_aeroplane_instrument_endorsement"
)]
#[case(
    CheckPurpose::MultiEngineAeroplaneInstrumentEndorsement,
    "operational_endorsement",
    "multi_engine_aeroplane_instrument_endorsement"
)]
#[case(
    CheckPurpose::SingleEngineHelicopterInstrumentEndorsement,
    "operational_endorsement",
    "single_engine_helicopter_instrument_endorsement"
)]
#[case(
    CheckPurpose::MultiEngineHelicopterInstrumentEndorsement,
    "operational_endorsement",
    "multi_engine_helicopter_instrument_endorsement"
)]
#[case(
    CheckPurpose::PoweredLiftAircraftInstrumentEndorsement,
    "operational_endorsement",
    "powered_lift_aircraft_instrument_endorsement"
)]
#[case(
    CheckPurpose::GyroplaneInstrumentEndorsement,
    "operational_endorsement",
    "gyroplane_instrument_endorsement"
)]
#[case(
    CheckPurpose::AirshipInstrumentEndorsement,
    "operational_endorsement",
    "airship_instrument_endorsement"
)]
#[case(
    CheckPurpose::Iap2DInstrumentEndorsement,
    "operational_endorsement",
    "iap_2d_instrument_endorsement"
)]
#[case(
    CheckPurpose::Iap3DInstrumentEndorsement,
    "operational_endorsement",
    "iap_3d_instrument_endorsement"
)]
fn every_check_purpose_has_its_kind_and_spelling(
    #[case] purpose: CheckPurpose,
    #[case] kind: &str,
    #[case] spelt: &str,
) {
    let information = test_support::flight_test(&[(purpose, CheckOutcome::Failed)]);
    let stored = json!({
        "check_type": "flight_test",
        "check_purposes": [{"kind": kind, "value": spelt, "answer": "failed"}],
    });
    assert_eq!(information.to_information().into_value(), stored);
    assert_eq!(read_assessment(stored), Ok(information));
}

#[test]
fn every_check_purpose_is_one_of_the_list_once() {
    assert_eq!(CheckPurpose::ALL.len(), 33);
    for (at, purpose) in CheckPurpose::ALL.iter().enumerate() {
        assert!(!CheckPurpose::ALL[..at].contains(purpose), "{purpose:?}");
    }
}

/// The owner's multi-engine instrument rating test: passed for the class
/// rating and failed for the instrument rating, which come in the order of
/// the purposes, whatever order they are held in.
#[test]
fn each_purpose_is_stored_with_its_own_outcome_in_the_purposes_order() {
    let information = test_support::flight_test(&[
        (CheckPurpose::InstrumentRating, CheckOutcome::Failed),
        (
            CheckPurpose::MultiEngineAeroplaneClassRating,
            CheckOutcome::Passed,
        ),
    ]);
    let stored = json!({
        "check_type": "flight_test",
        "check_purposes": [
            {"kind": "class_rating", "value": "multi_engine_aeroplane_class_rating", "answer": "passed"},
            {"kind": "operational_rating", "value": "instrument_rating", "answer": "failed"},
        ],
    });
    assert_eq!(information.to_information().into_value(), stored);
    let read = read_assessment(stored).unwrap();
    assert_eq!(read.check_purposes.len(), 2);
    assert_eq!(read.to_information(), information.to_information());
}

#[test]
fn an_assessment_answer_not_given_has_no_key() {
    assert_eq!(
        AssessmentInformation::default()
            .to_information()
            .into_value(),
        json!({})
    );
    assert_eq!(
        read_assessment(json!({})),
        Ok(AssessmentInformation::default())
    );
}

const PURPOSES: AssessmentInformationError =
    AssessmentInformationError::InvalidAnswer("check_purposes");

#[rstest]
#[case::not_an_object(json!("passed"), AssessmentInformationError::NotAnObject)]
#[case::another_version(json!({"_version": 2}), AssessmentInformationError::UnsupportedVersion)]
#[case::version_1s_purpose(json!({"check_purpose": "instrument rating"}), AssessmentInformationError::UnknownKey("check_purpose".into()))]
#[case::version_1s_check_type(json!({"check_type": "flight review"}), AssessmentInformationError::InvalidAnswer("check_type"))]
#[case::outcome_as_yes_no(json!({"outcome": true}), AssessmentInformationError::InvalidAnswer("outcome"))]
#[case::no_purposes(json!({"check_purposes": []}), PURPOSES)]
#[case::not_a_list(json!({"check_purposes": {"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "passed"}}), PURPOSES)]
#[case::another_kind(json!({"check_purposes": [{"kind": "operational_rating", "value": "iap_3d_instrument_endorsement", "answer": "passed"}]}), PURPOSES)]
#[case::no_answer(json!({"check_purposes": [{"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement"}]}), PURPOSES)]
#[case::another_answer(json!({"check_purposes": [{"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "yes"}]}), PURPOSES)]
#[case::another_key(json!({"check_purposes": [{"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "passed", "on": "2024-01-01"}]}), PURPOSES)]
#[case::out_of_order(json!({"check_purposes": [
    {"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "passed"},
    {"kind": "licence", "value": "private_pilot_licence", "answer": "passed"},
]}), PURPOSES)]
#[case::twice(json!({"check_purposes": [
    {"kind": "licence", "value": "private_pilot_licence", "answer": "passed"},
    {"kind": "licence", "value": "private_pilot_licence", "answer": "failed"},
]}), PURPOSES)]
#[case::any_instrument_endorsement(json!({"check_purposes": [{"kind": "operational_endorsement", "value": "instrument_endorsement", "answer": "passed"}]}), PURPOSES)]
#[case::which_instrument_endorsement(json!({"instrument_endorsement": "iap_3d_instrument_endorsement"}), AssessmentInformationError::UnknownKey("instrument_endorsement".into()))]
#[case::another_solo_flight_kind(json!({"solo_flight_kind": "night_flight"}), AssessmentInformationError::InvalidAnswer("solo_flight_kind"))]
#[case::a_licences_name(json!({"licence_level": "private_pilot_licence"}), AssessmentInformationError::InvalidAnswer("licence_level"))]
fn what_is_not_the_assessment_format_is_refused(
    #[case] stored: Value,
    #[case] error: AssessmentInformationError,
) {
    assert_eq!(read_assessment(stored), Err(error));
}

/// What `Casa` migrates `value` to, as an entry's or an assessment's
/// information: its value, or `None` when there is nothing to rewrite.
fn migrated_as(record: Record, value: Value) -> Result<Option<Value>, MigrationRefused> {
    Casa::new()
        .migrate_information(record, &AuthoritySpecificInformation::new(value))
        .map(|migrated| migrated.map(AuthoritySpecificInformation::into_value))
}

#[rstest]
#[case::version_1(1)]
#[case::version_2(2)]
fn an_entry_at_version_1_or_2_is_migrated_once(#[case] version: u32) {
    let entry = session("CASA", None);
    let record = Record::Entry(&entry);
    let older = json!({"_version": version, "approved_fstd": true, "dme_or_gnss_arrivals": 0});
    let version_3 = json!({"_version": 3, "approved_fstd": true});
    let migrated = migrated_as(record, older).unwrap();
    assert_eq!(migrated, Some(version_3.clone()));
    assert_eq!(migrated_as(record, version_3), Ok(None));
}

#[test]
fn an_entry_at_version_3_is_current_without_its_answers_read() {
    let entry = session("CASA", None);
    assert_eq!(
        migrated_as(
            Record::Entry(&entry),
            json!({"_version": 3, "approved_fstd": "yes"})
        ),
        Ok(None)
    );
}

#[test]
fn an_assessment_at_version_5_is_current() {
    let assessment = an_assessment();
    let entry = an_entry();
    assert_eq!(
        migrated_as(
            Record::Assessment {
                assessment: &assessment,
                entry: &entry
            },
            json!({"_version": 5})
        ),
        Ok(None)
    );
}

/// An assessment's stored information in entry `e1`, a flight in
/// `aircraft_type`, migrated.
fn assessment_migrated_in(
    aircraft_type: &str,
    stored: Value,
) -> Result<Option<Value>, MigrationRefused> {
    let assessment = an_assessment();
    let entry = test_support::entry(test_support::flown(
        "e1",
        date!(2026 - 11 - 06),
        aircraft_type,
    ));
    migrated_as(
        Record::Assessment {
            assessment: &assessment,
            entry: &entry,
        },
        stored,
    )
}

/// A flight review of version 2 is taken as one for the class rating of its
/// entry's aircraft only, not the night VFR rating, with its outcome; the
/// migrated information reads, asks nothing more, and is current.
#[rstest]
#[case::single_engine("C172", "passed", "single_engine_aeroplane_class_rating")]
#[case::multi_engine("PA44", "failed", "multi_engine_aeroplane_class_rating")]
#[case::single_engine_helicopter("R44", "passed", "single_engine_helicopter_class_rating")]
fn a_flight_review_at_version_2_is_for_its_aircrafts_class_rating(
    #[case] aircraft_type: &str,
    #[case] outcome: &str,
    #[case] class_rating: &str,
) {
    let stored = json!({"_version": 2, "check_type": "flight_review", "outcome": outcome});
    let migrated = assessment_migrated_in(aircraft_type, stored)
        .unwrap()
        .unwrap();
    assert_eq!(
        migrated,
        json!({
            "_version": 5,
            "check_type": "flight_review",
            "flight_review_ratings": [
                {"kind": "class_rating", "value": class_rating, "answer": outcome}
            ],
        })
    );
    let assessment = an_assessment();
    let entry = test_support::entry(test_support::flown(
        "e1",
        date!(2026 - 11 - 06),
        aircraft_type,
    ));
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    let migrated = AuthoritySpecificInformation::new(migrated);
    assert!(Casa::new().problems_for(record, &migrated).is_empty());
    assert!(questions::ASSESSMENT
        .required_unanswered_for(record, Some(&migrated))
        .is_empty());
    assert_eq!(Casa::new().migrate_information(record, &migrated), Ok(None));
}

/// What a migration of version 2 keeps as it was: a flight review with no
/// outcome, which is left for the pilot to say what it was for, and every
/// other check, with its answers.
#[rstest]
#[case::review_without_outcome(json!({"check_type": "flight_review"}))]
#[case::proficiency_check(json!({"check_type": "instrument_proficiency_check", "outcome": "failed"}))]
#[case::flight_test(json!({"check_type": "flight_test", "check_purposes": [
    {"kind": "operational_rating", "value": "night_vfr_rating", "answer": "passed"}
]}))]
#[case::unanswered(json!({}))]
fn what_a_migration_of_version_2_keeps(#[case] answers: Value) {
    let mut stored = answers.clone();
    stored["_version"] = 2.into();
    let mut expected = answers;
    expected["_version"] = 5.into();
    assert_eq!(assessment_migrated_in("C172", stored), Ok(Some(expected)));
}

/// A flight review of version 2 whose aircraft is in no class, a
/// multi-engine helicopter's, can't be taken as for a class rating: it is
/// given no ratings, so the pilot is asked what it was for, and counts for
/// nothing until then.
#[test]
fn a_flight_review_at_version_2_in_no_class_is_left_for_the_pilot() {
    let stored = json!({"_version": 2, "check_type": "flight_review", "outcome": "passed"});
    let migrated = assessment_migrated_in("EC35", stored).unwrap().unwrap();
    assert_eq!(
        migrated,
        json!({"_version": 5, "check_type": "flight_review"})
    );
    let assessment = an_assessment();
    let entry = test_support::entry(test_support::flown("e1", date!(2026 - 11 - 06), "EC35"));
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    assert!(!questions::ASSESSMENT
        .required_unanswered_for(record, Some(&AuthoritySpecificInformation::new(migrated)))
        .is_empty());
}

/// Version 2 had no ratings to answer, nor any other key.
#[rstest]
#[case::ratings_in_version_2("C172", json!({"_version": 2, "check_type": "flight_review", "flight_review_ratings": [
    {"kind": "operational_rating", "value": "night_vfr_rating", "answer": "passed"}
]}), "has no key")]
#[case::does_not_read("C172", json!({"_version": 2, "outcome": "yes"}), "no answer of its kind")]
fn a_version_2_assessment_that_cannot_be_rewritten_is_unreadable(
    #[case] aircraft_type: &str,
    #[case] stored: Value,
    #[case] why: &str,
) {
    match assessment_migrated_in(aircraft_type, stored) {
        Err(MigrationRefused::Unreadable(message)) => assert!(message.contains(why), "{message}"),
        other => panic!("{other:?}"),
    }
}

/// The purpose versions 2 and 3 had for any instrument endorsement, which
/// version 4 replaces with one for each.
fn any_instrument_endorsement() -> Value {
    json!({"kind": "operational_endorsement", "value": "instrument_endorsement", "answer": "passed"})
}

/// Version 4 asks which pilot licence a flight test for a category rating
/// was for, which only the pilot can say: version 3 is restamped with every
/// answer kept, once each purpose that needs one has its answer, added by
/// hand where it had none, and a `licence_level` where it does not apply is
/// dropped, as is the purpose for any instrument endorsement on a check that
/// is not a flight test, which is not asked about.
#[test]
fn an_assessment_at_version_3_is_migrated_once_it_has_its_new_answers() {
    let assessment = an_assessment();
    let entry = an_entry();
    let record = Record::Assessment {
        assessment: &assessment,
        entry: &entry,
    };
    let endorsement = any_instrument_endorsement();
    let aeroplane = json!({"kind": "category_rating", "value": "aeroplane_category_rating", "answer": "passed"});
    let rating =
        json!({"kind": "operational_rating", "value": "instrument_rating", "answer": "failed"});
    let review = json!({"kind": "class_rating", "value": "single_engine_aeroplane_class_rating", "answer": "passed"});
    let restamped = |mut value: Value| {
        value["_version"] = 5.into();
        Some(value)
    };
    for version_3 in [
        json!({"_version": 3, "check_type": "flight_review", "flight_review_ratings": [review]}),
        json!({"_version": 3, "check_type": "flight_test", "check_purposes": [rating]}),
        json!({
            "_version": 3,
            "check_type": "flight_test",
            "check_purposes": [aeroplane, rating],
            "licence_level": "commercial",
        }),
        // Purposes stored on another check are not asked about.
        json!({"_version": 3, "check_type": "flight_review", "flight_review_ratings": [review], "check_purposes": [aeroplane]}),
    ] {
        let migrated = migrated_as(record, version_3.clone());
        assert_eq!(migrated, Ok(restamped(version_3.clone())), "{version_3}");
        assert_eq!(migrated_as(record, migrated.unwrap().unwrap()), Ok(None));
    }
    for (version_3, version_5) in [
        (
            json!({"_version": 3, "check_type": "flight_test", "check_purposes": [rating], "licence_level": "private"}),
            json!({"_version": 5, "check_type": "flight_test", "check_purposes": [rating]}),
        ),
        (
            json!({"_version": 3, "check_type": "flight_review", "flight_review_ratings": [review], "check_purposes": [rating, endorsement]}),
            json!({"_version": 5, "check_type": "flight_review", "flight_review_ratings": [review], "check_purposes": [rating]}),
        ),
        (
            json!({"_version": 3, "check_type": "operator_proficiency_check", "outcome": "passed", "check_purposes": [endorsement]}),
            json!({"_version": 5, "check_type": "operator_proficiency_check", "outcome": "passed"}),
        ),
    ] {
        assert_eq!(migrated_as(record, version_3), Ok(Some(version_5)));
    }
}

/// A flight test of version 2 goes through versions 3 and 4 to version 5, with an
/// answer the pilot added by hand to it still of version 2; and the purpose
/// for any instrument endorsement on another check is dropped on the way.
#[test]
fn an_assessment_at_version_2_with_its_new_answers_is_migrated_to_version_5() {
    let stored = json!({
        "_version": 2,
        "check_type": "flight_test",
        "check_purposes": [
            {"kind": "category_rating", "value": "helicopter_category_rating", "answer": "passed"}
        ],
        "licence_level": "recreational",
    });
    let mut expected = stored.clone();
    expected["_version"] = 5.into();
    assert_eq!(assessment_migrated_in("C172", stored), Ok(Some(expected)));
    let stored = json!({
        "_version": 2,
        "check_type": "instrument_proficiency_check",
        "outcome": "passed",
        "check_purposes": [any_instrument_endorsement()],
    });
    assert_eq!(
        assessment_migrated_in("C172", stored),
        Ok(Some(
            json!({"_version": 5, "check_type": "instrument_proficiency_check", "outcome": "passed"})
        ))
    );
}

/// A flight test of version 2 or 3 fixed by hand, as the refusal says, with
/// a purpose for each instrument endorsement it was for, migrates with its
/// purposes as they are.
#[test]
fn an_assessment_with_its_endorsements_replaced_by_hand_is_migrated() {
    let purposes = json!([
        {"kind": "operational_rating", "value": "instrument_rating", "answer": "passed"},
        {"kind": "operational_endorsement", "value": "multi_engine_aeroplane_instrument_endorsement", "answer": "passed"},
        {"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "failed"},
    ]);
    for version in [2, 3] {
        let stored =
            json!({"_version": version, "check_type": "flight_test", "check_purposes": purposes});
        let expected =
            json!({"_version": 5, "check_type": "flight_test", "check_purposes": purposes});
        assert_eq!(
            assessment_migrated_in("PA44", stored),
            Ok(Some(expected)),
            "at version {version}"
        );
    }
}

/// A flight test of version 2 or 3 for any instrument endorsement is to say
/// which endorsements, each a purpose of its own, and one for a category
/// rating which pilot licence: only the pilot can say either.
#[rstest]
#[case::no_endorsement(json!([any_instrument_endorsement()]), &["\"instrument_endorsement\""])]
#[case::no_licence(
    json!([{"kind": "category_rating", "value": "gyroplane_category_rating", "answer": "failed"}]),
    &["\"licence_level\""],
)]
#[case::neither(
    json!([
        {"kind": "category_rating", "value": "aeroplane_category_rating", "answer": "passed"},
        {"kind": "operational_rating", "value": "instrument_rating", "answer": "passed"},
        any_instrument_endorsement(),
    ]),
    &["\"instrument_endorsement\"", "\"licence_level\""],
)]
fn an_assessment_without_its_new_answers_needs_them(
    #[case] purposes: Value,
    #[case] missing: &[&str],
) {
    for version in [2, 3] {
        let stored =
            json!({"_version": version, "check_type": "flight_test", "check_purposes": purposes});
        let refused = assessment_migrated_in("C172", stored).unwrap_err();
        let MigrationRefused::NeedsAnswer(message) = refused else {
            panic!("{refused:?} at version {version} does not need an answer");
        };
        for key in missing {
            assert!(message.contains(key), "{message}");
        }
        if missing.contains(&"\"licence_level\"") {
            assert!(message.contains("\"private\", \"commercial\""), "{message}");
        }
        if missing.contains(&"\"instrument_endorsement\"") {
            assert!(
                message.contains(
                    "replace the purpose \"instrument_endorsement\" under \"check_purposes\""
                ),
                "{message}"
            );
            assert!(
                message.contains(
                    "kept in this order: \"single_engine_aeroplane_instrument_endorsement\", \
                     \"multi_engine_aeroplane_instrument_endorsement\", "
                ),
                "{message}"
            );
            assert!(
                message.contains(
                    "\"iap_3d_instrument_endorsement\"; or remove it if the test was for no \
                     instrument endorsement"
                ),
                "{message}"
            );
        }
    }
}

#[test]
fn an_assessment_at_version_3_that_does_not_read_is_unreadable() {
    for version_3 in [
        json!({"_version": 3, "check_purpose": "instrument rating"}),
        // Version 4 has no key for which instrument endorsement.
        json!({"_version": 3, "instrument_endorsement": "iap_3d_instrument_endorsement"}),
        // A malformed purpose for any instrument endorsement is not dropped
        // where purposes do not apply, but refused.
        json!({"_version": 3, "check_type": "instrument_proficiency_check", "outcome": "passed", "check_purposes": [
            {"kind": "operational_endorsement", "value": "instrument_endorsement", "answer": "yes", "on": "2024-01-01"}
        ]}),
        json!({"_version": 3, "check_type": "flight_review", "outcome": "yes"}),
    ] {
        assert!(matches!(
            assessment_migrated_in("C172", version_3),
            Err(MigrationRefused::Unreadable(_))
        ));
    }
}

/// Version 5 only adds to version 4, so every answer of version 4 is kept,
/// one that does not apply included, and the rest is restamped, once.
#[rstest]
#[case::unanswered(json!({}))]
#[case::proficiency_check(json!({"check_type": "instrument_proficiency_check", "outcome": "failed"}))]
#[case::flight_review(json!({"check_type": "flight_review", "flight_review_ratings": [
    {"kind": "operational_rating", "value": "night_vfr_rating", "answer": "passed"}
]}))]
#[case::flight_test(json!({"check_type": "flight_test", "check_purposes": [
    {"kind": "category_rating", "value": "aeroplane_category_rating", "answer": "passed"},
    {"kind": "operational_endorsement", "value": "iap_3d_instrument_endorsement", "answer": "passed"},
], "licence_level": "private"}))]
#[case::unanswered_licence(json!({"check_type": "flight_test", "check_purposes": [
    {"kind": "category_rating", "value": "aeroplane_category_rating", "answer": "passed"},
]}))]
#[case::one_that_does_not_apply(json!({"check_type": "flight_test", "outcome": "passed"}))]
fn an_assessment_at_version_4_is_restamped_with_every_answer_kept(#[case] answers: Value) {
    let mut stored = answers.clone();
    stored["_version"] = 4.into();
    let mut expected = answers;
    expected["_version"] = 5.into();
    assert_eq!(
        assessment_migrated_in("C172", stored),
        Ok(Some(expected.clone()))
    );
    assert_eq!(assessment_migrated_in("C172", expected), Ok(None));
}

/// What version 5 added is not of an older version, so it does not read as
/// one; nor does a spelling no version has.
#[test]
fn what_version_5_added_does_not_read_as_an_older_version() {
    for version in [2, 3, 4] {
        for stored in [
            json!({"_version": version, "check_type": "dual_flight_check"}),
            json!({"_version": version, "check_type": "operator_solo_flight_assessment"}),
            json!({"_version": version, "solo_flight_kind": "circuit_training_flight"}),
            json!({"_version": version, "outcome": "yes"}),
        ] {
            let refused = assessment_migrated_in("C172", stored.clone());
            let Err(MigrationRefused::Unreadable(message)) = refused else {
                panic!("{refused:?} for {stored}");
            };
            assert!(
                message.contains(&format!("of version {version} does not read")),
                "{message}"
            );
        }
    }
}

#[rstest]
#[case::newer(json!({"_version": 6}), "newer")]
#[case::no_version(json!({"approved_fstd": true}), "unreadable")]
#[case::not_an_object(json!([]), "unreadable")]
#[case::version_0(json!({"_version": 0}), "too_old")]
fn what_cannot_be_migrated_is_refused_by_kind(#[case] stored: Value, #[case] kind: &str) {
    let entry = session("CASA", None);
    let assessment = an_assessment();
    for record in [
        Record::Entry(&entry),
        Record::Assessment {
            assessment: &assessment,
            entry: &entry,
        },
    ] {
        let refused = migrated_as(record, stored.clone()).unwrap_err();
        let expected = match kind {
            "newer" => matches!(refused, MigrationRefused::Newer(_)),
            "too_old" => matches!(refused, MigrationRefused::TooOld(_)),
            "unreadable" => matches!(refused, MigrationRefused::Unreadable(_)),
            other => unreachable!("no kind {other}"),
        };
        assert!(expected, "{refused:?} for {stored}");
    }
}

#[test]
fn an_entry_at_version_1_that_does_not_read_is_unreadable() {
    let entry = session("CASA", None);
    assert!(matches!(
        migrated_as(
            Record::Entry(&entry),
            json!({"_version": 1, "cross_country_flight": true})
        ),
        Err(MigrationRefused::Unreadable(_))
    ));
}

#[test]
fn an_assessment_at_version_1_is_too_old_as_none_is_kept() {
    let assessment = an_assessment();
    let entry = an_entry();
    assert!(matches!(
        migrated_as(
            Record::Assessment {
                assessment: &assessment,
                entry: &entry
            },
            json!({"_version": 1})
        ),
        Err(MigrationRefused::TooOld(_))
    ));
}

/// Whether CASA asks for `field` of `parts` when the pilot holds `held`.
fn casa_asks(field: EntryField, parts: EntryParts, held: &[&str]) -> bool {
    let held: BTreeSet<TermId> = held.iter().map(|id| TermId::new(*id)).collect();
    entry_field_applies(
        field,
        &test_support::entry(parts),
        [(&Casa::new() as &dyn LicensingAuthority, &held)],
    )
}

/// Instructor time is asked of a holder of a flight instructor rating for a
/// flight (reg 61.345(3)(g)) and for a session (reg 61.345(4)(d)), and of a
/// holder of a simulator instructor rating for a session only.
#[rstest]
#[case::flight_instructor_on_a_flight("flight-instructor-rating", true, true)]
#[case::flight_instructor_in_a_session("flight-instructor-rating", false, true)]
#[case::simulator_instructor_on_a_flight("simulator-instructor-rating", true, false)]
#[case::simulator_instructor_in_a_session("simulator-instructor-rating", false, true)]
#[case::flight_examiner_on_a_flight("flight-examiner-rating", true, false)]
#[case::no_instructor_rating_on_a_flight("instrument-rating", true, false)]
#[case::no_instructor_rating_in_a_session("instrument-rating", false, false)]
fn instructor_time_is_asked_of_the_holder_of_an_instructor_rating(
    #[case] held: &str,
    #[case] flight: bool,
    #[case] asked: bool,
) {
    let on = date!(2026 - 11 - 06);
    let parts = if flight {
        test_support::aeroplane("e1", on)
    } else {
        test_support::simulated("e1", on, "C172")
    };
    assert_eq!(casa_asks(EntryField::Instructor, parts, &[held]), asked);
}

/// Examiner time is asked of a holder of a flight examiner rating for a
/// flight (reg 61.345(3)(h)), and of no one for a session, for which reg
/// 61.345(4) asks none.
#[rstest]
#[case::examiner_on_a_flight("flight-examiner-rating", true, true)]
#[case::examiner_in_a_session("flight-examiner-rating", false, false)]
#[case::flight_instructor_on_a_flight("flight-instructor-rating", true, false)]
#[case::no_examiner_rating_on_a_flight("instrument-rating", true, false)]
fn examiner_time_is_asked_of_the_holder_of_a_flight_examiner_rating(
    #[case] held: &str,
    #[case] flight: bool,
    #[case] asked: bool,
) {
    let on = date!(2026 - 11 - 06);
    let parts = if flight {
        test_support::aeroplane("e1", on)
    } else {
        test_support::simulated("e1", on, "C172")
    };
    assert_eq!(casa_asks(EntryField::Examiner, parts, &[held]), asked);
}

#[test]
fn casa_names_the_reference_number_the_arn() {
    let term = Casa::new().reference_number().expect("CASA has one");
    assert_eq!(term.label, "ARN");
    assert_eq!(
        term.help,
        "Your aviation reference number is printed on your CASA licence. If you \
         don't have an ARN yet, apply for one in myCASA, and CASA emails it to you."
    );
}
