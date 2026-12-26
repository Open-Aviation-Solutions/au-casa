// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's rules for a pilot's competency-based training, as [`Casa`], which
//! implements training-shared-kernel's [`TrainingAuthority`] for `AU-CASA`
//! (au-casa#170; pilot-training's ADR 0002).
//!
//! The units of competency and the sample syllabuses are
//! au-casa-competency-standards' data, read here into the kernel's models at
//! the source version asked for: au-casa holds no copy of their words, the
//! grading scales' and which level is the final competency standard
//! included. What au-casa adds is CASA's reading of them: the levels of the
//! competency model, each sample syllabus's course id, the assessment types
//! of AC 61-09, and how the flights on which a final standard was met are
//! counted (AC 61-09 2.3.4).
//!
//! Built only with the `training` feature.

use std::collections::BTreeMap;

use au_casa_competency_standards as standards;
use standards::Mark;
use time::format_description::well_known::Iso8601;
use time::Date;
use training_shared_kernel::authority::{
    AuthorityId, FinalStandardMet, Source, SourceError, SourceFile, SourceKind, Term,
    TrainingAuthority,
};
use training_shared_kernel::model::{
    CompetencyModel, Course, CourseId, Enrolment, GradingScale, Group, Item, ItemId, Lesson,
    LessonId, Level, LevelId, Planned, Required, ScaleId, SourceId, Subject, TermId, Training,
    TrainingRecord,
};
use uuid::Uuid;

/// The levels of CASA's competency model, the outermost first: a unit of
/// competency, and its elements (Part 61 MOS 8.5(a)).
const LEVELS: [&str; 2] = ["unit of competency", "element"];

/// Each sample syllabus's course, by the syllabus's source id: CASA's
/// sample, under an id kept the same across the sample's versions (the
/// owner, on au-casa#170). A host stores the id in every enrolment and
/// training record, so it does not change; a new version of a syllabus is a
/// row under the same id.
const COURSE_IDS: [(&str, &str); 1] = [("rpl-a-part-141-v2.1", "casa-sample-rpl-a-part-141")];

/// AC 61-09's assessment types, each with its id and its name in AC 61-09's
/// words (1.2), in the order 2.3 sets them out.
const ASSESSMENT_TYPES: [(&str, &str); 3] = [
    ("formative-assessment", "formative assessment"),
    ("diagnostic-assessment", "diagnostic assessment"),
    ("summative-assessment", "summative assessment"),
];

/// How many separate flights the final competency standard is to be met on:
/// "on at least two occasions, with each occasion on a separate flight" (AC
/// 61-09 2.3.4).
const FLIGHTS_REQUIRED: usize = 2;

/// CASA's rules, as the training app calls them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Casa {
    id: AuthorityId,
}

impl Casa {
    pub fn new() -> Self {
        Self { id: crate::casa() }
    }
}

impl Default for Casa {
    fn default() -> Self {
        Self::new()
    }
}

impl TrainingAuthority for Casa {
    /// `AU-CASA`.
    fn id(&self) -> &AuthorityId {
        &self.id
    }

    /// Every source au-casa-competency-standards was read from, as its
    /// `sources.json` lists them: a MOS compilation holds competencies, and a
    /// sample syllabus courses. A sample syllabus with no course id here
    /// (`COURSE_IDS`) is left out, as a source this version does not know.
    fn sources(&self) -> Vec<Source> {
        standards::sources()
            .iter()
            .filter(|found| {
                found.kind != standards::SourceKind::SampleSyllabus || course_id(found.id).is_some()
            })
            .map(source)
            .collect()
    }

    /// A MOS compilation's units of competency, each a group of the outer
    /// level with its elements nested in it ([`LEVELS`]). A unit's
    /// description is its clause 1, its conditions its range of variables
    /// (clause 3) and its knowledge its underpinning knowledge (clause 4); an
    /// element's description is the paragraphs the MOS sets before its
    /// performance criteria.
    fn competency_model(&self, id: &SourceId) -> Result<CompetencyModel, SourceError> {
        let units = standards::units(id.as_str()).ok_or_else(|| refusal(id))?;
        let groups = units
            .iter()
            .map(|unit| Group {
                id: ItemId::new(unit.id),
                label: unit.reference.to_owned(),
                title: unit.title.to_owned(),
                description: paragraphs([unit.description]),
                groups: unit
                    .elements
                    .iter()
                    .map(|element| Group {
                        id: ItemId::new(element.id),
                        label: element.reference.to_owned(),
                        title: element.title.to_owned(),
                        description: paragraphs(element.lead_in.iter().copied()),
                        groups: Vec::new(),
                        criteria: items(element.criteria),
                        conditions: Vec::new(),
                        knowledge: Vec::new(),
                    })
                    .collect(),
                criteria: Vec::new(),
                conditions: items(unit.range_of_variables),
                knowledge: items(unit.underpinning_knowledge),
            })
            .collect();
        Ok(
            CompetencyModel::new(id.clone(), LEVELS.map(String::from).to_vec(), groups).expect(
                "au-casa-competency-standards gives each item an id unique in its compilation",
            ),
        )
    }

    /// A sample syllabus's scale, the performance standards of its planning
    /// matrix's key, and its final competency standard, as the data holds
    /// them.
    fn grading_scales(&self, id: &SourceId) -> Result<Vec<GradingScale>, SourceError> {
        let syllabus = known_syllabus(id)?;
        Ok(vec![scale(syllabus)])
    }

    /// A sample syllabus's one course, under its course id (`COURSE_IDS`).
    /// A lesson's id is its number in the syllabus (`5` for Stalling, the
    /// owner, on au-casa#170). A lesson is solo when every criterion it plans
    /// is marked `S`, and dual otherwise, one that plans nothing included
    /// (lesson 12 of the RPL(A) syllabus, which has dual hours only).
    ///
    /// A syllabus with no course id here is not known to this version, as a
    /// source released after it is not.
    fn courses(&self, id: &SourceId) -> Result<Vec<Course>, SourceError> {
        let syllabus = known_syllabus(id)?;
        let course = course_id(syllabus.source).ok_or_else(|| SourceError::Unknown(id.clone()))?;
        let lessons = syllabus
            .lessons
            .iter()
            .map(|lesson| Lesson {
                id: LessonId::new(lesson.number.to_string()),
                title: lesson.title.to_owned(),
                phase: lesson.phase,
                dual_hours: lesson.dual_hours,
                solo_hours: lesson.solo_hours,
                instrument_hours: lesson.instrument_hours,
                planned: planned(syllabus.source, lesson),
            })
            .collect();
        let course = Course::new(
            CourseId::new(course),
            id.clone(),
            syllabus.title.to_owned(),
            syllabus.description.to_owned(),
            SourceId::new(syllabus.units_source),
            &scale(syllabus),
            lessons,
        )
        .expect("au-casa-competency-standards numbers each lesson once, on its syllabus's scale");
        Ok(vec![course])
    }

    /// Formative, diagnostic and summative assessment (AC 61-09 1.2, 2.3).
    fn assessment_types(&self) -> Vec<Term> {
        ASSESSMENT_TYPES
            .iter()
            .map(|(id, name)| Term {
                id: TermId::new(*id),
                name: (*name).to_owned(),
            })
            .collect()
    }

    /// Not yet implemented: always an empty map, whatever the records show.
    /// Counting the flights on which each unit's final competency standard
    /// was met (AC 61-09 2.3.4) is au-casa#172, outside pilot-training's
    /// first slice (the owner, on au-casa#170). It is to be built on
    /// [`criteria_final_standard_met`](TrainingAuthority::criteria_final_standard_met).
    fn final_standard_met_on_two_flights(
        &self,
        _enrolment: &Enrolment,
        _records: &[TrainingRecord],
    ) -> Result<BTreeMap<ItemId, bool>, SourceError> {
        Ok(BTreeMap::new())
    }

    /// Counted by AC 61-09 2.3.4: "competence must be demonstrated on at
    /// least two occasions, with each occasion on a separate flight" (the
    /// owner's decisions on pilot-training#98 and au-casa#176):
    ///
    /// - A grade meets the final standard when the standard achieved is the
    ///   final standard of the scale of the course the record cites, at the
    ///   source version it cites. A later version's scale changes nothing for
    ///   it.
    /// - The records of one flight are one occasion, and any two flights are
    ///   enough: a lower grade between or since takes neither away.
    /// - Any one grade at the final standard meets it on that flight, whatever
    ///   the item's other grades on it.
    /// - A grade counts in an assessment of any type, a formative one
    ///   included: 2.3.4 names none, and the instructor uses a formative
    ///   assessment "on every instructional flight" (2.3.2).
    /// - A record of no flight time is no flight, so it is no occasion, though
    ///   an item graded in it is still in the answer (the owner, on
    ///   pilot-training#51). Another record of the same flight that has flight
    ///   time still counts.
    /// - A grade counts by the standard achieved alone, whatever standard it
    ///   required, or none.
    /// - A solo record grades nothing, so it is no occasion. A dual record
    ///   counts whether its lesson was planned dual or solo.
    ///
    /// It certifies nothing. 2.3.4 speaks of "a unit or element of a
    /// standard": this is what a unit's answer is to be counted from
    /// (au-casa#172), not that answer.
    ///
    /// Only the enrolment's own records are read. Occasions on the same date
    /// are in the order their records were given. The records are taken as
    /// checked ([`TrainingRecord::check`]). A dual record citing a source, or
    /// a course in it, that this version does not know is refused, as its
    /// grades can't be read; a solo one has none to read.
    fn criteria_final_standard_met(
        &self,
        enrolment: &Enrolment,
        records: &[TrainingRecord],
    ) -> Result<BTreeMap<ItemId, FinalStandardMet>, SourceError> {
        let mut records: Vec<&TrainingRecord> = records
            .iter()
            .filter(|record| record.enrolment == enrolment.id)
            .collect();
        records.sort_by_key(|record| record.date);

        // For each item graded, each flight its final standard was met on,
        // with the records that show it.
        let mut graded: BTreeMap<&ItemId, Vec<(Uuid, Vec<Uuid>)>> = BTreeMap::new();
        for record in records {
            let Training::Dual(assessments) = &record.training else {
                continue;
            };
            let final_standard = final_standard(record)?;
            let no_flight_time = record.flight_time.total_minutes() == 0;
            for grade in assessments.iter().flat_map(|a| &a.grades) {
                let flights = graded.entry(&grade.item).or_default();
                if grade.achieved.as_str() != final_standard || no_flight_time {
                    continue;
                }
                // The kernel has no other subject yet. A session in a flight
                // simulation training device is to count too (the owner, on
                // pilot-training#8), once the kernel can record one.
                let Subject::Flight { flight, .. } = &record.subject else {
                    continue;
                };
                match flights.iter_mut().find(|(met_on, _)| met_on == flight) {
                    // Graded more than once in the record, which shows it once.
                    Some((_, shown_by)) if shown_by.contains(&record.id) => {}
                    Some((_, shown_by)) => shown_by.push(record.id),
                    None => flights.push((*flight, vec![record.id])),
                }
            }
        }
        Ok(graded
            .into_iter()
            .map(|(item, flights)| {
                let met = FinalStandardMet {
                    on_two_flights: flights.len() >= FLIGHTS_REQUIRED,
                    occasions: flights.into_iter().map(|(_, shown_by)| shown_by).collect(),
                };
                (item.clone(), met)
            })
            .collect())
    }
}

/// The final standard of the scale of the course a record cites, at the
/// source version it cites.
fn final_standard(record: &TrainingRecord) -> Result<&'static str, SourceError> {
    let source = &record.sources.course;
    let syllabus = known_syllabus(source)?;
    if course_id(syllabus.source) != Some(record.course.as_str()) {
        return Err(SourceError::UnknownCourse {
            source: source.clone(),
            course: record.course.clone(),
        });
    }
    Ok(syllabus.scale.final_standard)
}

/// The course id of a sample syllabus, by its source id.
fn course_id(source: &str) -> Option<&'static str> {
    COURSE_IDS
        .iter()
        .find(|(known, _)| *known == source)
        .map(|(_, course)| *course)
}

/// A sample syllabus the data holds and this version knows (it has a course
/// id), so that `sources`, `grading_scales` and `courses` agree.
fn known_syllabus(id: &SourceId) -> Result<&'static standards::Syllabus, SourceError> {
    let syllabus = standards::syllabus(id.as_str()).ok_or_else(|| refusal(id))?;
    course_id(syllabus.source).ok_or_else(|| SourceError::Unknown(id.clone()))?;
    Ok(syllabus)
}

/// Why a source that holds no units, or no syllabus, was refused: it is
/// another kind, or not known to this version.
fn refusal(id: &SourceId) -> SourceError {
    match standards::source(id.as_str()) {
        Some(found) => SourceError::WrongKind {
            source: id.clone(),
            kind: kind(found.kind),
        },
        None => SourceError::Unknown(id.clone()),
    }
}

fn kind(kind: standards::SourceKind) -> SourceKind {
    match kind {
        standards::SourceKind::MosCompilation => SourceKind::Competencies,
        standards::SourceKind::SampleSyllabus => SourceKind::Courses,
    }
}

fn source(found: &standards::Source) -> Source {
    Source {
        id: SourceId::new(found.id),
        kind: kind(found.kind),
        title: found.title.to_owned(),
        reference: found.reference.to_owned(),
        register_id: found.register_id.map(str::to_owned),
        version: found.version.to_owned(),
        date: found.date.to_owned(),
        url: found.url.to_owned(),
        files: found
            .files
            .iter()
            .map(|file| SourceFile {
                name: file.name.to_owned(),
                sha256: file.sha256.to_owned(),
            })
            .collect(),
        read: Date::parse(found.read, &Iso8601::DATE)
            .expect("au-casa-competency-standards gives the day a source was read as a date"),
        licence: found.licence.to_owned(),
        attribution: found.attribution.to_owned(),
        changes: found.changes.to_owned(),
    }
}

/// The paragraphs given, leaving out an empty one.
fn paragraphs<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    texts
        .into_iter()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .collect()
}

fn items(items: &[standards::Item]) -> Vec<Item> {
    items
        .iter()
        .map(|item| Item {
            id: ItemId::new(item.id),
            label: item.reference.to_owned(),
            text: item.text.to_owned(),
            items: self::items(item.items),
        })
        .collect()
}

fn scale(syllabus: &standards::Syllabus) -> GradingScale {
    let scale = syllabus.scale;
    GradingScale::new(
        ScaleId::new(scale.id),
        SourceId::new(syllabus.source),
        scale.heading.to_owned(),
        scale
            .levels
            .iter()
            .map(|level| Level {
                id: LevelId::new(level.level),
                words: level.words.to_owned(),
            })
            .collect(),
        LevelId::new(scale.final_standard),
        scale.notes.iter().map(|note| (*note).to_owned()).collect(),
    )
    .expect(
        "au-casa-competency-standards gives each scale its levels, one of them its final standard",
    )
}

/// What a lesson plans: solo when it plans criteria and marks every one `S`,
/// and dual otherwise.
///
/// # Panics
///
/// On a lesson that marks some criteria `S` and gives others a standard,
/// which the kernel's lesson cannot hold. No packaged syllabus has one, and a
/// test holds every one to that. The tests vouch for the data crate version
/// Cargo.toml pins exactly (`=0.1.0`), and that pin is what makes this panic,
/// and the `expect`s on the kernel's constructors and on the dates, safe: a
/// data crate update is a release of au-casa, once these tests pass on it.
fn planned(syllabus: &str, lesson: &standards::Lesson) -> Planned {
    let solo = !lesson.planned.is_empty() && lesson.planned.iter().all(|p| p.mark == Mark::Solo);
    if solo {
        return Planned::Solo(
            lesson
                .planned
                .iter()
                .map(|p| ItemId::new(p.criterion))
                .collect(),
        );
    }
    Planned::Dual(
        lesson
            .planned
            .iter()
            .map(|p| match p.mark {
                Mark::Standard(level) => Required {
                    item: ItemId::new(p.criterion),
                    standard: LevelId::new(level),
                },
                Mark::Solo => panic!(
                    "lesson {} of {syllabus} marks {} `S` beside criteria with a standard",
                    lesson.number, p.reference
                ),
            })
            .collect(),
    )
}
