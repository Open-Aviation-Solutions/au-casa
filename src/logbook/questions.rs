// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's questions, for its information on an entry and on an assessment:
//! one question for each key of the two formats.

use std::sync::LazyLock;

use icao_shared_kernel::Capacity;
use logbook_shared_kernel::{
    Answer, Choice, ChoiceGroup, ChoiceKind, ChoicesLabels, Condition, Question, Questions,
};

use super::assessment_information::{
    LicenceLevel, SoloFlightKind, CHECK_PURPOSES, CHECK_TYPE, FLIGHT_REVIEW_RATINGS, LICENCE_LEVEL,
    OUTCOME, SOLO_FLIGHT_KIND,
};
use super::entry_information::{
    APPROVED_FSTD, AZIMUTH_GUIDANCE_OPERATION, COURSE_DEVIATION_INDICATOR_OPERATION,
    CROSS_COUNTRY_FLIGHT, RECEIVING_FLIGHT_TRAINING, ROUTE,
};
use super::{
    AssessmentInformation, CheckOutcome, CheckPurpose, CheckType, EntryInformation, PurposeKind,
    SupervisionRoute,
};

/// The questions about an entry, built once.
pub(super) static ENTRY: LazyLock<Questions> = LazyLock::new(for_entry);

/// The questions about an assessment, built once.
pub(super) static ASSESSMENT: LazyLock<Questions> = LazyLock::new(for_assessment);

/// The questions about an entry. Each is in the list whatever the entry,
/// and one that applies only to some entries has a kernel [`Condition`], so
/// that the host removes its answer when the entry no longer meets it:
/// whether the device was approved for a session, whether a flight was a
/// cross-country flight, the guidance operations for an entry with an
/// approach, a DME or GNSS arrival procedure among them (reg 61.870(6) and (7)'s
/// operations are each "an instrument approach operation", reg 61.010), the
/// route for a pilot in command under supervision, and its follow-up on the
/// route's answer.
fn for_entry() -> Questions {
    let questions = vec![
        Question {
            key: APPROVED_FSTD,
            label: "Was the device an approved flight simulation training device for the purpose?"
                .into(),
            regulation: "61.010",
            answer: Answer::YesNo,
            applies_when: Some(Condition::Session),
            required: true,
        },
        Question {
            key: ROUTE,
            label: "Which applies to the flight?".into(),
            regulation: "61.095(1)(c)",
            answer: Answer::Choice(vec![
                route(
                    SupervisionRoute::Operator,
                    "The flight is conducted by an operator that has training and checking \
                     responsibilities, and the pilot in command of the flight is authorised by \
                     the operator or the operator's Part 142 operator to conduct the supervision \
                     of the person",
                    "61.095(2)",
                ),
                route(
                    SupervisionRoute::Instructor,
                    "The person is supervised by a flight instructor or flight examiner",
                    "61.095(3)",
                ),
            ]),
            applies_when: Some(Condition::Capacity(
                Capacity::PilotInCommandUnderSupervision,
            )),
            required: true,
        },
        Question {
            key: RECEIVING_FLIGHT_TRAINING,
            label: "Was the person receiving flight training?".into(),
            regulation: "61.095(3)(b)",
            answer: Answer::YesNo,
            applies_when: Some(Condition::Answer {
                key: ROUTE,
                is: SupervisionRoute::Instructor.as_str().into(),
            }),
            required: true,
        },
        // Not required: an unanswered flight is not a cross-country flight,
        // and no flight stored before it was asked has an answer.
        Question {
            key: CROSS_COUNTRY_FLIGHT,
            label: "Was it a cross-country flight (along a pre-planned route, during which the \
                    pilot used geometry, topography or radio navigation aids to determine the \
                    aircraft's position and course)?"
                .into(),
            regulation: "61.010",
            answer: Answer::YesNo,
            applies_when: Some(Condition::Flight),
            required: false,
        },
        Question {
            key: AZIMUTH_GUIDANCE_OPERATION,
            label: "Was an approach an azimuth guidance operation (an instrument approach \
                    operation using azimuth bearings for lateral navigation guidance)?"
                .into(),
            regulation: "61.870(6)",
            answer: Answer::YesNo,
            applies_when: Some(Condition::AnyApproach),
            required: false,
        },
        Question {
            key: COURSE_DEVIATION_INDICATOR_OPERATION,
            label: "Was an approach a course deviation indicator operation (an instrument \
                    approach operation using a course deviation indicator for lateral navigation \
                    guidance)?"
                .into(),
            regulation: "61.870(7)",
            answer: Answer::YesNo,
            applies_when: Some(Condition::AnyApproach),
            required: false,
        },
    ];
    Questions::new(EntryInformation::VERSION, questions)
        .expect("no question holds a Condition::Holds")
}

/// The questions about an assessment: which check or assessment, then its
/// outcome or, for a flight test, its purposes, and for a flight review, the
/// ratings it was for, each with its own outcome, since neither has an
/// outcome of its own; then, for a flight test for an aircraft category rating, which pilot
/// licence it was for; and for an operator's assessment, which kind of solo
/// flight it was for. A flight test's purposes include each instrument
/// endorsement of table 61.890, so one test is for each it was for. Each is
/// required where it applies, as pilot-logbook requires the
/// check and its outcome, a flight test must have its purposes and a flight
/// review its ratings.
fn for_assessment() -> Questions {
    use CheckType::*;
    let regulation = |check: CheckType| match check {
        FlightTest => "61.745(3)(a), (b)",
        FlightReview => "61.745(1)",
        OperatorProficiencyCheck => "61.745(3)(e)(i)",
        InstrumentProficiencyCheck => "61.745(3A)(a)",
        NightVisionImagingSystemProficiencyCheck => "61.745(3A)(b)",
        AerialApplicationProficiencyCheck => "61.745(3A)(c)",
        InstructorProficiencyCheck => "61.745(3A)(d)",
        ExaminerProficiencyCheck => "61.745(3A)(e)",
        DualFlightCheck => "61.010",
        OperatorSoloFlightAssessment => "61.1225(4)(b)(ii)",
    };
    let is = |check: CheckType| Condition::Answer {
        key: CHECK_TYPE,
        is: check.as_str().into(),
    };
    // The regulations that speak of passing the checks of an outcome of
    // their own: reg 61.745(3)'s, the dual flight check ("successfully
    // completed") and the operator's assessment ("assessed ... as
    // competent").
    let passing = "61.745(3), 61.115(1)(a), 61.1225(4)(b)(ii)";
    let outcomes = |passing| {
        vec![
            choice(CheckOutcome::Passed.as_str(), "passed", passing),
            // They speak only of passing; no one regulation speaks of
            // failing every kind of check.
            Choice {
                adverse: true,
                ..choice(CheckOutcome::Failed.as_str(), "failed", "")
            },
        ]
    };
    let questions = vec![
        Question {
            key: CHECK_TYPE,
            label: "Which check or assessment was it?".into(),
            regulation: "61.745(3), (3A), 61.010, 61.1225(4)(b)(ii)",
            answer: Answer::Choice(
                CheckType::ALL
                    .map(|check| choice(check.as_str(), check.label(), regulation(check)))
                    .into(),
            ),
            applies_when: None,
            required: true,
        },
        Question {
            key: OUTCOME,
            label: "What was its outcome?".into(),
            regulation: passing,
            answer: Answer::Choice(outcomes(passing)),
            // Every check but a flight test and a flight review, whose
            // purposes have outcomes.
            applies_when: Some(Condition::Any(
                CheckType::ALL
                    .into_iter()
                    .filter(|check| ![FlightTest, FlightReview].contains(check))
                    .map(is)
                    .collect(),
            )),
            required: true,
        },
        Question {
            key: CHECK_PURPOSES,
            label: "What was the flight test for?".into(),
            regulation: "61.010",
            answer: Answer::Choices {
                groups: PurposeKind::ALL
                    .into_iter()
                    .map(|kind| ChoiceGroup {
                        kind: ChoiceKind {
                            value: kind.as_str(),
                            label: capitalised(kind.label()),
                        },
                        choices: CheckPurpose::ALL
                            .into_iter()
                            .filter(|purpose| purpose.kind() == kind)
                            .map(|purpose| {
                                choice(purpose.as_str(), purpose.label(), purpose.regulation())
                            })
                            .collect(),
                    })
                    .collect(),
                each: outcomes("61.745(3)"),
                // The item's words are reg 61.010's definition of a flight
                // test ("for the licence, rating or endorsement"); "passes"
                // is reg 61.250's.
                labels: ChoicesLabels {
                    item: "licence, rating or endorsement".into(),
                    answer: "Passed or failed".into(),
                },
            },
            applies_when: Some(is(FlightTest)),
            required: true,
        },
        Question {
            key: FLIGHT_REVIEW_RATINGS,
            label: "What was the flight review for?".into(),
            regulation: "61.745(1), 61.970",
            answer: Answer::Choices {
                groups: PurposeKind::ALL
                    .into_iter()
                    .filter(|kind| {
                        CheckPurpose::REVIEWED
                            .iter()
                            .any(|rating| rating.kind() == *kind)
                    })
                    .map(|kind| ChoiceGroup {
                        kind: ChoiceKind {
                            value: kind.as_str(),
                            label: capitalised(kind.label()),
                        },
                        choices: CheckPurpose::REVIEWED
                            .into_iter()
                            .filter(|rating| rating.kind() == kind)
                            .map(|rating| {
                                // "A flight review for the rating", decided for
                                // each rating, so that one added to `REVIEWED`
                                // fails here until it is.
                                let regulation = match rating {
                                    CheckPurpose::SingleEngineAeroplaneClassRating
                                    | CheckPurpose::MultiEngineAeroplaneClassRating
                                    | CheckPurpose::SingleEngineHelicopterClassRating
                                    | CheckPurpose::PoweredLiftAircraftClassRating
                                    | CheckPurpose::SingleEngineGyroplaneClassRating
                                    | CheckPurpose::AirshipClassRating => "61.745(1)",
                                    CheckPurpose::NightVfrRating => "61.970",
                                    other => unreachable!("no regulation decided for {other:?}"),
                                };
                                choice(rating.as_str(), rating.label(), regulation)
                            })
                            .collect(),
                    })
                    .collect(),
                each: outcomes("61.745(3)"),
                labels: ChoicesLabels {
                    item: "rating".into(),
                    answer: "Passed or failed".into(),
                },
            },
            applies_when: Some(is(FlightReview)),
            required: true,
        },
        Question {
            key: LICENCE_LEVEL,
            label: "Which pilot licence was the aircraft category rating for?".into(),
            regulation: "61.730(3)",
            answer: Answer::Choice(
                LicenceLevel::ALL
                    .map(|level| choice(level.as_str(), level.label(), "61.010"))
                    .into(),
            ),
            applies_when: Some(Condition::Chosen {
                key: CHECK_PURPOSES,
                kind: PurposeKind::CategoryRating.as_str(),
                value: None,
            }),
            required: true,
        },
        Question {
            key: SOLO_FLIGHT_KIND,
            label: "Which kind of solo flight was it for?".into(),
            regulation: "61.1225(5)",
            answer: Answer::Choice(
                SoloFlightKind::ALL
                    .map(|kind| choice(kind.as_str(), kind.label(), kind.regulation()))
                    .into(),
            ),
            applies_when: Some(is(OperatorSoloFlightAssessment)),
            required: true,
        },
    ];
    Questions::new(AssessmentInformation::VERSION, questions)
        .expect("no question holds a Condition::Holds")
}

fn route(route: SupervisionRoute, label: &str, regulation: &'static str) -> Choice {
    Choice {
        value: route.as_str(),
        label: label.into(),
        regulation,
        adverse: false,
    }
}

/// A choice, labelled in its regulation's words, capitalised.
fn choice(value: &'static str, label: &str, regulation: &'static str) -> Choice {
    Choice {
        value,
        label: capitalised(label),
        regulation,
        adverse: false,
    }
}

fn capitalised(words: &str) -> String {
    let mut capitalised = words.to_owned();
    if let Some(first) = capitalised.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    capitalised
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of the answers `condition` reads. A condition the kernel
    /// adds later reads none here until it is matched.
    fn keys_read(condition: &Condition) -> Vec<&'static str> {
        match condition {
            Condition::Answer { key, .. }
            | Condition::CountAtLeast { key, .. }
            | Condition::Chosen { key, .. } => vec![key],
            Condition::All(conditions) | Condition::Any(conditions) => {
                conditions.iter().flat_map(keys_read).collect()
            }
            _ => Vec::new(),
        }
    }

    /// A condition reads only the answer to an earlier question, so each
    /// key a condition reads is an earlier question's: the route before
    /// whether the person was receiving flight training.
    #[test]
    fn every_condition_reads_an_earlier_questions_answer() {
        for questions in [ENTRY.clone(), for_assessment()] {
            let keys: Vec<_> = questions.iter().map(|question| question.key).collect();
            for (at, question) in questions.iter().enumerate() {
                for key in question.applies_when.iter().flat_map(keys_read) {
                    assert!(keys[..at].contains(&key), "{} reads {key}", question.key);
                }
            }
        }
    }
}
