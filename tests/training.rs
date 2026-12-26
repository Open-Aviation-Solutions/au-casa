// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's training rules, through training-shared-kernel's
//! `TrainingAuthority`, over au-casa-competency-standards' data.

#![cfg(feature = "training")]

use std::collections::BTreeMap;

use au_casa::training::Casa;
use au_casa_competency_standards as standards;
use icao_shared_kernel::{
    Aircraft, AircraftRegistration, AircraftType, FlightDuration, NationalityMark,
};
use time::macros::date;
use training_shared_kernel::authority::{
    FinalStandardMet, SourceError, SourceKind, TrainingAuthority,
};
use training_shared_kernel::model::{
    Assessment, CourseId, Enrolment, Grade, ItemId, LessonId, LevelId, Planned, RecordSources,
    ScaleId, SourceId, Subject, TermId, Training, TrainingRecord,
};
use uuid::Uuid;

const MOS: &str = "part61-mos-F2025C00050";
const RPL: &str = "rpl-a-part-141-v2.1";
const RPL_COURSE: &str = "casa-sample-rpl-a-part-141";

fn id(source: &str) -> SourceId {
    SourceId::new(source)
}

#[test]
fn is_au_casa_and_object_safe() {
    let authority: Box<dyn TrainingAuthority> = Box::new(Casa::new());
    assert_eq!(authority.id().to_string(), "AU-CASA");
}

#[test]
fn lists_every_source_of_the_data_with_its_kind() {
    let sources = Casa::new().sources();
    let ids: Vec<&str> = sources.iter().map(|s| s.id.as_str()).collect();
    let packaged: Vec<&str> = standards::sources().iter().map(|s| s.id).collect();
    assert_eq!(ids, packaged);

    let mos = sources.iter().find(|s| s.id.as_str() == MOS).unwrap();
    assert_eq!(mos.kind, SourceKind::Competencies);
    assert_eq!(mos.register_id.as_deref(), Some("F2025C00050"));
    assert_eq!(mos.read, date!(2026 - 12 - 16));
    assert!(!mos.files.is_empty());

    let rpl = sources.iter().find(|s| s.id.as_str() == RPL).unwrap();
    assert_eq!(rpl.kind, SourceKind::Courses);
    assert_eq!(rpl.register_id, None);
}

#[test]
fn reads_a_compilation_into_units_of_competency_and_their_elements() {
    let model = Casa::new().competency_model(&id(MOS)).unwrap();
    assert_eq!(model.source(), &id(MOS));
    assert_eq!(model.levels(), ["unit of competency", "element"]);

    let units = standards::units(MOS).unwrap();
    let codes: Vec<&str> = model.groups().iter().map(|g| g.label.as_str()).collect();
    let packaged: Vec<&str> = units.iter().map(|u| u.reference).collect();
    assert_eq!(codes, packaged);

    let a3 = standards::unit(MOS, "A3").unwrap();
    let (unit, level) = model.group(&ItemId::new(a3.id)).unwrap();
    assert_eq!(level, "unit of competency");
    assert_eq!(unit.title, a3.title);
    assert_eq!(unit.description, [a3.description]);
    assert!(unit.criteria.is_empty());
    assert_eq!(unit.conditions.len(), a3.range_of_variables.len());
    assert_eq!(unit.knowledge.len(), a3.underpinning_knowledge.len());
    assert_eq!(unit.groups.len(), a3.elements.len());

    let a3_2 = &a3.elements[1];
    let (element, level) = model.group(&ItemId::new(a3_2.id)).unwrap();
    assert_eq!(level, "element");
    assert_eq!(element.label, a3_2.reference);
    assert_eq!(element.criteria.len(), a3_2.criteria.len());
    assert!(element.groups.is_empty());

    let criterion = &a3_2.criteria[0];
    let item = model.criterion(&ItemId::new(criterion.id)).unwrap();
    assert_eq!(item.label, criterion.reference);
    assert_eq!(item.text, criterion.text);
}

#[test]
fn keeps_an_elements_lead_in_as_its_description() {
    let model = Casa::new().competency_model(&id(MOS)).unwrap();
    let led_in = standards::units(MOS)
        .unwrap()
        .iter()
        .flat_map(|u| u.elements)
        .find(|e| !e.lead_in.is_empty())
        .expect("an element with a lead-in");
    let (element, _) = model.group(&ItemId::new(led_in.id)).unwrap();
    assert_eq!(element.description, led_in.lead_in);
}

#[test]
fn reads_a_syllabus_scale_from_the_data() {
    let scales = Casa::new().grading_scales(&id(RPL)).unwrap();
    let packaged = standards::syllabus(RPL).unwrap().scale;
    assert_eq!(scales.len(), 1);
    let scale = &scales[0];
    assert_eq!(scale.id(), &ScaleId::new("performance-standards"));
    assert_eq!(scale.source(), &id(RPL));
    assert_eq!(scale.title(), packaged.heading);
    assert_eq!(scale.final_standard(), &LevelId::new("1"));
    let levels: Vec<(&str, &str)> = scale
        .levels()
        .iter()
        .map(|l| (l.id.as_str(), l.words.as_str()))
        .collect();
    let words: Vec<(&str, &str)> = packaged.levels.iter().map(|l| (l.level, l.words)).collect();
    assert_eq!(levels, words);
    assert_eq!(scale.notes(), packaged.notes);
}

#[test]
fn reads_a_syllabus_as_casas_sample_course() {
    let courses = Casa::new().courses(&id(RPL)).unwrap();
    assert_eq!(courses.len(), 1);
    let course = &courses[0];
    assert_eq!(course.id(), &CourseId::new("casa-sample-rpl-a-part-141"));
    assert_eq!(course.source(), &id(RPL));
    assert_eq!(course.competencies(), &id(MOS));
    assert_eq!(course.scale(), &ScaleId::new("performance-standards"));
    assert_eq!(course.lessons().len(), 30);

    let stalling = course.lesson(&LessonId::new("5")).unwrap();
    assert_eq!(stalling.title, "Stalling");
    assert!(matches!(&stalling.planned, Planned::Dual(planned) if !planned.is_empty()));

    let first_solo = course.lesson(&LessonId::new("11")).unwrap();
    assert!(matches!(&first_solo.planned, Planned::Solo(planned) if !planned.is_empty()));

    // Lesson 12 plans nothing, and has dual hours only.
    let consolidation = course.lesson(&LessonId::new("12")).unwrap();
    assert_eq!(consolidation.planned, Planned::Dual(Vec::new()));
}

#[test]
fn every_packaged_syllabus_is_a_course_that_fits_its_competencies() {
    let casa = Casa::new();
    for syllabus in standards::syllabuses() {
        let source = id(syllabus.source);
        let courses = casa.courses(&source).unwrap();
        let model = casa
            .competency_model(&SourceId::new(syllabus.units_source))
            .unwrap();
        for course in &courses {
            assert_eq!(course.check(&model), Ok(()), "{}", syllabus.source);
        }
        assert_eq!(casa.grading_scales(&source).unwrap().len(), 1);
    }
}

#[test]
fn refuses_a_source_of_the_other_kind() {
    let casa = Casa::new();
    let mos_kind = SourceError::WrongKind {
        source: id(MOS),
        kind: SourceKind::Competencies,
    };
    assert_eq!(casa.grading_scales(&id(MOS)).err(), Some(mos_kind.clone()));
    assert_eq!(casa.courses(&id(MOS)).err(), Some(mos_kind));
    assert_eq!(
        casa.competency_model(&id(RPL)).err(),
        Some(SourceError::WrongKind {
            source: id(RPL),
            kind: SourceKind::Courses,
        })
    );
}

#[test]
fn refuses_a_source_it_does_not_know() {
    let casa = Casa::new();
    let unknown = id("rpl-a-part-141-v9.9");
    let refused = SourceError::Unknown(unknown.clone());
    assert_eq!(casa.competency_model(&unknown).err(), Some(refused.clone()));
    assert_eq!(casa.grading_scales(&unknown).err(), Some(refused.clone()));
    assert_eq!(casa.courses(&unknown).err(), Some(refused));
}

#[test]
fn gives_ac_61_09s_assessment_types() {
    let types: Vec<(String, String)> = Casa::new()
        .assessment_types()
        .into_iter()
        .map(|t| (t.id.as_str().to_owned(), t.name))
        .collect();
    assert_eq!(
        types,
        [
            ("formative-assessment", "formative assessment"),
            ("diagnostic-assessment", "diagnostic assessment"),
            ("summative-assessment", "summative assessment"),
        ]
        .map(|(id, name)| (id.to_owned(), name.to_owned()))
    );
}

/// The final standard of the RPL(A) syllabus's scale.
fn final_level() -> &'static str {
    standards::syllabus(RPL).unwrap().scale.final_standard
}

/// A level of the RPL(A) syllabus's scale that is not its final standard.
fn lower_level() -> &'static str {
    let levels = standards::syllabus(RPL).unwrap().scale.levels;
    let lower = levels.iter().find(|l| l.level != final_level());
    lower.expect("a level below the final standard").level
}

/// Two criteria of A3.2 that a record grades.
fn criteria() -> [ItemId; 2] {
    let a3 = standards::unit(MOS, "A3").unwrap();
    let graded: Vec<ItemId> = a3.elements[1]
        .criteria
        .iter()
        .filter(|c| c.items.is_empty())
        .map(|c| ItemId::new(c.id))
        .take(2)
        .collect();
    graded.try_into().expect("two criteria with no sub-items")
}

fn enrolment() -> Enrolment {
    Enrolment {
        id: Uuid::from_u128(1),
        trainee: Uuid::from_u128(2),
        source: id(RPL),
        course: CourseId::new(RPL_COURSE),
    }
}

/// A formative assessment grading each item at the level given.
fn formative(grades: &[(&ItemId, &str)]) -> Assessment {
    Assessment {
        kind: TermId::new("formative-assessment"),
        grades: grades
            .iter()
            .map(|(item, achieved)| Grade {
                item: (*item).clone(),
                required: Some(LevelId::new(final_level())),
                achieved: LevelId::new(*achieved),
            })
            .collect(),
    }
}

/// A made-up dual record of lesson 12, which plans no criteria, on a day of
/// December 2026.
fn record(record: u128, day: u8, flight: u128, assessments: Vec<Assessment>) -> TrainingRecord {
    TrainingRecord {
        id: Uuid::from_u128(record),
        enrolment: enrolment().id,
        sources: RecordSources {
            competencies: id(MOS),
            course: id(RPL),
        },
        course: CourseId::new(RPL_COURSE),
        lesson: LessonId::new("12"),
        instructor: Uuid::from_u128(3),
        date: date!(2026 - 12 - 01).replace_day(day).unwrap(),
        subject: Subject::Flight {
            flight: Uuid::from_u128(flight),
            aircraft: Aircraft::with(
                Uuid::from_u128(4),
                AircraftType::parse("C172").unwrap(),
                AircraftRegistration::new(NationalityMark::parse("VH").unwrap(), "ABC").unwrap(),
            ),
        },
        flight_time: FlightDuration::new(60).unwrap(),
        training: Training::Dual(assessments),
        comments: String::new(),
        proceed: true,
    }
}

/// CASA's answer over records that each fit the course they cite.
fn answer(records: &[TrainingRecord]) -> BTreeMap<ItemId, FinalStandardMet> {
    let casa = Casa::new();
    let model = casa.competency_model(&id(MOS)).unwrap();
    let course = &casa.courses(&id(RPL)).unwrap()[0];
    let scale = &casa.grading_scales(&id(RPL)).unwrap()[0];
    for record in records {
        assert_eq!(record.check(&model, course, scale), Ok(()));
    }
    casa.criteria_final_standard_met(&enrolment(), records)
        .unwrap()
}

/// The answer for a criterion met on the flights given, each by the ids of
/// the records that show it.
fn met(occasions: &[&[u128]], on_two_flights: bool) -> FinalStandardMet {
    FinalStandardMet {
        occasions: occasions
            .iter()
            .map(|records| records.iter().copied().map(Uuid::from_u128).collect())
            .collect(),
        on_two_flights,
    }
}

#[test]
fn a_criterions_final_standard_is_met_on_two_flights() {
    let [a, b] = criteria();
    let answer = answer(&[
        // Given out of date order.
        record(11, 3, 21, vec![formative(&[(&a, final_level())])]),
        record(
            10,
            2,
            20,
            vec![formative(&[(&a, final_level()), (&b, final_level())])],
        ),
    ]);
    assert_eq!(
        answer,
        BTreeMap::from([(a, met(&[&[10], &[11]], true)), (b, met(&[&[10]], false))])
    );
}

#[test]
fn only_the_final_standard_of_the_records_scale_counts() {
    let [a, b] = criteria();
    for level in standards::syllabus(RPL).unwrap().scale.levels {
        let answer = answer(&[
            record(10, 2, 20, vec![formative(&[(&a, level.level)])]),
            record(11, 3, 21, vec![formative(&[(&a, level.level)])]),
        ]);
        let expected = if level.level == final_level() {
            met(&[&[10], &[11]], true)
        } else {
            // Graded, and never met.
            met(&[], false)
        };
        assert_eq!(answer[&a], expected, "level {}", level.level);
        // Never graded.
        assert!(!answer.contains_key(&b));
    }
}

#[test]
fn the_records_of_one_flight_are_one_occasion() {
    let [a, _] = criteria();
    let graded = |id, flight| record(id, 2, flight, vec![formative(&[(&a, final_level())])]);
    let one_flight = answer(&[graded(10, 20), graded(11, 20)]);
    assert_eq!(one_flight[&a], met(&[&[10, 11]], false));

    // Two flights on the same day, in the same aircraft, are two.
    let two_flights = answer(&[graded(10, 20), graded(12, 21), graded(11, 20)]);
    assert_eq!(two_flights[&a], met(&[&[10, 11], &[12]], true));
}

#[test]
fn any_two_flights_count_whatever_lower_grades_follow() {
    let [a, _] = criteria();
    let graded = |id, day, level| {
        let flight = id + 10;
        record(id, day, flight, vec![formative(&[(&a, level)])])
    };
    let answer = answer(&[
        graded(10, 2, final_level()),
        graded(11, 3, lower_level()),
        graded(12, 4, final_level()),
        graded(13, 5, lower_level()),
        graded(14, 6, lower_level()),
    ]);
    assert_eq!(answer[&a], met(&[&[10], &[12]], true));
}

#[test]
fn any_grade_at_the_final_standard_meets_it_on_that_flight() {
    let [a, b] = criteria();
    let answer = answer(&[
        // Within one record: met then lower, and met twice.
        record(
            10,
            2,
            20,
            vec![
                formative(&[(&a, final_level()), (&b, final_level())]),
                formative(&[(&a, lower_level()), (&b, final_level())]),
            ],
        ),
        // Across the two records of one flight, only the second shows it.
        record(11, 3, 21, vec![formative(&[(&a, lower_level())])]),
        record(12, 3, 21, vec![formative(&[(&a, final_level())])]),
    ]);
    assert_eq!(answer[&a], met(&[&[10], &[12]], true));
    assert_eq!(answer[&b], met(&[&[10]], false));
}

#[test]
fn a_grade_in_an_assessment_of_any_type_counts() {
    let [a, _] = criteria();
    for kind in Casa::new().assessment_types() {
        let mut assessment = formative(&[(&a, final_level())]);
        assessment.kind = kind.id;
        let answer = answer(&[record(10, 2, 20, vec![assessment])]);
        assert_eq!(answer[&a], met(&[&[10]], false), "{}", kind.name);
    }
}

#[test]
fn a_criterion_with_no_standard_required_counts_as_any_other() {
    let [a, b] = criteria();
    // Lesson 12 plans no criteria, so both are the instructor's additions.
    // `b` holds no standard required, beside `a`, which holds one.
    let graded = |id, day, flight, level| {
        let mut assessment = formative(&[(&a, level), (&b, level)]);
        assessment.grades[1].required = None;
        record(id, day, flight, vec![assessment])
    };
    for (level, expected) in [
        (final_level(), met(&[&[10], &[11]], true)),
        (lower_level(), met(&[], false)),
    ] {
        let answer = answer(&[graded(10, 2, 20, level), graded(11, 3, 21, level)]);
        let both = [a.clone(), b.clone()].map(|item| (item, expected.clone()));
        assert_eq!(answer, BTreeMap::from(both), "level {level}");
    }
}

#[test]
fn a_solo_record_is_no_occasion_and_a_dual_one_of_a_solo_lesson_is() {
    let [a, _] = criteria();
    // Lesson 11, the first solo, is planned solo.
    let first_solo = |id, day, training| {
        let mut record = record(id, day, id + 10, Vec::new());
        record.lesson = LessonId::new("11");
        record.training = training;
        record
    };
    let solo = first_solo(10, 2, Training::Solo);
    assert_eq!(answer(std::slice::from_ref(&solo)), BTreeMap::new());

    let dual = Training::Dual(vec![formative(&[(&a, final_level())])]);
    let answer = answer(&[
        solo,
        first_solo(11, 3, dual),
        record(12, 4, 22, vec![formative(&[(&a, final_level())])]),
    ]);
    assert_eq!(answer, BTreeMap::from([(a, met(&[&[11], &[12]], true))]));
}

#[test]
fn a_record_of_no_flight_time_is_no_occasion() {
    let [a, _] = criteria();
    let graded = |id, flight, level| record(id, 2, flight, vec![formative(&[(&a, level)])]);
    let mut no_time = graded(10, 20, final_level());
    no_time.flight_time = FlightDuration::new(0).unwrap();

    // Alone, and beside a met flight: graded, and no occasion.
    let alone = answer(std::slice::from_ref(&no_time));
    assert_eq!(alone, BTreeMap::from([(a.clone(), met(&[], false))]));
    let beside = answer(&[no_time.clone(), graded(11, 21, final_level())]);
    assert_eq!(beside[&a], met(&[&[11]], false));

    // Another record of its flight counts by its own grade and time.
    let same_flight = answer(&[no_time.clone(), graded(11, 20, final_level())]);
    assert_eq!(same_flight[&a], met(&[&[11]], false));
    let lower = answer(&[no_time, graded(11, 20, lower_level())]);
    assert_eq!(lower[&a], met(&[], false));
}

#[test]
fn reads_only_the_enrolments_records() {
    let [a, _] = criteria();
    let mut other = record(10, 2, 20, vec![formative(&[(&a, final_level())])]);
    other.enrolment = Uuid::from_u128(99);
    assert_eq!(answer(&[other]), BTreeMap::new());
}

#[test]
fn refuses_a_dual_record_whose_scale_it_cannot_read() {
    let [a, _] = criteria();
    let refused = |record: TrainingRecord| {
        Casa::new()
            .criteria_final_standard_met(&enrolment(), &[record])
            .err()
    };
    let graded = record(10, 2, 20, vec![formative(&[(&a, final_level())])]);

    let mut newer = graded.clone();
    newer.sources.course = id("rpl-a-part-141-v9.9");
    let unknown = SourceError::Unknown(newer.sources.course.clone());
    assert_eq!(refused(newer.clone()), Some(unknown));
    // A solo record has no grades to read.
    newer.training = Training::Solo;
    assert_eq!(refused(newer), None);

    let mut another = graded;
    another.course = CourseId::new("another-course");
    let unknown = SourceError::UnknownCourse {
        source: id(RPL),
        course: another.course.clone(),
    };
    assert_eq!(refused(another), Some(unknown));
}

#[test]
fn does_not_yet_answer_for_a_unit() {
    let [a, b] = criteria();
    let records = [(10, 20), (11, 21)].map(|(id, flight)| {
        let grades = [(&a, final_level()), (&b, final_level())];
        record(id, 2, flight, vec![formative(&grades)])
    });
    assert_eq!(
        Casa::new().final_standard_met_on_two_flights(&enrolment(), &records),
        Ok(BTreeMap::new())
    );
}

#[test]
fn leaves_out_and_refuses_no_syllabus_of_the_data() {
    // A syllabus the data holds with no course id fails here, not silently:
    // `sources` would leave it out and `courses` and `grading_scales` refuse it.
    let casa = Casa::new();
    let listed = casa.sources();
    for syllabus in standards::syllabuses() {
        let source = id(syllabus.source);
        assert!(listed.iter().any(|s| s.id == source), "{}", syllabus.source);
        assert!(casa.courses(&source).is_ok(), "{}", syllabus.source);
        assert!(casa.grading_scales(&source).is_ok(), "{}", syllabus.source);
    }
}
