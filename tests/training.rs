// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's training rules, through training-shared-kernel's
//! `TrainingAuthority`, over au-casa-competency-standards' data.

#![cfg(feature = "training")]

use au_casa::training::Casa;
use au_casa_competency_standards as standards;
use time::macros::date;
use training_shared_kernel::authority::{SourceError, SourceKind, TrainingAuthority};
use training_shared_kernel::model::{
    CourseId, Enrolment, ItemId, LessonId, LevelId, Planned, ScaleId, SourceId,
};
use uuid::Uuid;

const MOS: &str = "part61-mos-F2025C00050";
const RPL: &str = "rpl-a-part-141-v2.1";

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

#[test]
fn does_not_yet_count_the_flights_a_final_standard_was_met_on() {
    let enrolment = Enrolment {
        id: Uuid::nil(),
        trainee: Uuid::nil(),
        source: id(RPL),
        course: CourseId::new("casa-sample-rpl-a-part-141"),
    };
    assert_eq!(
        Casa::new().final_standard_met_on_two_flights(&enrolment, &[]),
        Ok(Default::default())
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
