// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The medicals CASA lists, for logbook-shared-kernel's
//! [`LicensingAuthority::medicals`](logbook_shared_kernel::LicensingAuthority::medicals),
//! and when one is in force, as the owner decided on au-casa#155.
//!
//! The class 1 and class 2 medical certificates (Part 67, reg 67.205), as
//! Annex 1's classes 1 and 2, in Part 61's words for them (reg 61.415(1) and
//! (2)); and the class 5 medical self-declaration (au-casa#193), a national
//! medical used through an exemption, CASA EX01/24 (F2024L00136), whose
//! sections are cited here with "s". Not listed yet: the Basic Class 2 (used
//! through an exemption too), the recreational aviation medical
//! practitioner's certificate (reg 61.405), the medical exemption (reg
//! 61.040) and the overseas medical certificate (reg 61.300). The class 3 is
//! for air traffic controllers.

use icao_shared_kernel::MedicalAssessmentClass;
use logbook_shared_kernel::{
    AuthorityId, HeldMedical, LicenceTitleId, MedicalCaution, MedicalDate, MedicalTerm,
    PrivilegeId, TermId,
};
use time::{Date, Month};

use super::licence_titles::titles_with_part61_terms;
use super::{casa, term};
use crate::FlightCrewLicence;

/// The class 1 medical certificate's id, which a host may keep.
const CLASS_1: &str = "class-1-medical-certificate";
/// The class 2 medical certificate's id, which a host may keep.
const CLASS_2: &str = "class-2-medical-certificate";
/// The class 5 medical self-declaration's id, which a host may keep.
const CLASS_5: &str = "class-5-medical-self-declaration";

/// The day CASA EX01/24 commenced, 9 February 2024 (s 2(a)): no class 5
/// medical self-declaration serves before it.
const CLASS_5_FIRST_DAY: Date = day(2024, Month::February, 9);
/// The last day CASA EX01/24 is in force: it "is repealed at the end of 8
/// February 2027" (s 2(b)), so that day counts. No class 5 medical
/// self-declaration is counted after it, whatever its renewal date, until a
/// replacement is registered (the owner, on au-casa#179).
///
/// au-casa#192 changes it here, with [`CLASS_5_EXEMPTION`]: the rule and the
/// texts a pilot reads follow. The day is also written out in the public
/// documentation of `medical_in_force` and `medical_last_day_in_force`
/// (`logbook.rs`), in README.md and in INSTRUCTIONS.md ("The class 5"), and is
/// changed there by hand, as are the sections cited.
///
/// The end of a day is by the legal time of the State or part of Australia
/// one is in (Acts Interpretation Act 1901, s 37, which applies to an
/// instrument through the Legislation Act 2003, s 13(1)(a)), and the flights
/// it serves by itself are all within Australian territory (ss 10(c),
/// 28(1)(c)). So the day asked about is the local day of the flight, and no
/// time zone is worked out here.
const CLASS_5_LAST_DAY: Date = day(2027, Month::February, 8);
/// The exemption that ends then, as a pilot reads its name.
const CLASS_5_EXEMPTION: &str = "CASA EX01/24";

const fn day(year: i32, month: Month, day: u8) -> Date {
    match Date::from_calendar_date(year, month, day) {
        Ok(date) => date,
        Err(_) => panic!("a day of the calendar"),
    }
}

/// [`CLASS_5_LAST_DAY`] as a pilot reads it: "8 February 2027".
pub(super) fn class_5_last_day() -> String {
    let day = CLASS_5_LAST_DAY;
    format!("{} {} {}", day.day(), day.month(), day.year())
}

/// The class 1 and class 2 medical certificates, in that order, each with
/// its printed expiry date, the only date asked for; then the class 5
/// medical self-declaration, with its renewal date and its limits.
pub(super) fn medicals() -> Vec<MedicalTerm> {
    [
        (
            MedicalAssessmentClass::Class1,
            CLASS_1,
            "class 1 medical certificate",
        ),
        (
            MedicalAssessmentClass::Class2,
            CLASS_2,
            "class 2 medical certificate",
        ),
    ]
    .into_iter()
    .map(|(class, id, name)| MedicalTerm::Annex1 {
        class,
        term: term(id, name),
        dates: vec![MedicalDate::Expiry],
    })
    .chain([MedicalTerm::National {
        term: term(CLASS_5, "class 5 medical self-declaration"),
        dates: vec![MedicalDate::Renewal],
        limits: Some(class_5_limits()),
    }])
    .collect()
}

/// The limits of a class 5 medical self-declaration, for the pilot to read:
/// nothing checks whether a flight keeps to them. One text serves a licence
/// holder, a student pilot and an applicant on a flight test, whose conditions
/// are in the same words (ss 28(1), 10 and 20). In its order:
///
/// - what it is for: "the privileges of the licence" of the holder of a private
///   or recreational one (ss 25(1), 26(1)); a student pilot's solo flight (ss
///   7(1), 8(1)); and a flight test for a recreational pilot licence (s 15(1)),
///   or for a rating "other than an operational rating, on a private pilot
///   licence or a recreational pilot licence" (s 16(1); Schedule 1, "rating
///   applicant"). And only "in a single-pilot operation" (ss 25(1), 26(1)), one
///   that does not need 2 pilots (reg 61.010). These are terms of the exemption,
///   which no other pilot lifts, so they are kept apart from the limits;
/// - carrying a copy of the record (ss 14(1), 24(1), 32(1)), and, for a pilot who
///   needs correcting lenses, having them "available for use" and "a spare pair
///   of spectacles" "within reach" (ss 13, 23, 31), which no other pilot lifts
///   either;
/// - the limits: "a private operation or permitted class 5 training", which is
///   read as the "permitted class 5 flight training" that Schedule 1 defines, as
///   it has no entry for the shorter term: Part 141 or 142 flight training
///   "without a flight instructor or flight examiner on board"; the conditions of
///   ss 28(1)(a) to (f), 10(a) to (f) and 20(a) to (f); and not "in conjunction
///   with an operational rating" (s 28(2)), with the low-level rating as the
///   example, as others of reg 61.010's list (the night VFR and instrument
///   ratings) are ruled out by day under the VFR too, and that one isn't;
/// - that a student pilot carries no passengers (the note to s 10; reg
///   61.113(2)), as "two people" could suggest one;
/// - who lifts the limits: another pilot at the controls, for the holder of a
///   private or recreational pilot licence using it (s 28(3)). Nothing lifts them
///   for a student pilot (s 10) or on a flight test (s 20), a licence holder's
///   included;
/// - its ends ([`last_day_in_force`]), so that the last day a host shows has its
///   reason, and having to surrender the record (ss 7(1)(b), 8(1)(b), 15(1)(b),
///   16(1)(b), 25(1)(b), 26(1)(b)), which isn't recorded, so that no host can
///   show it. Its examples are two of the reasons in ss 11(1), 21(1) and 29(1): a
///   disqualifying condition, or one that impairs the pilot for more than 60
///   days, and regular use of a disqualifying medication.
///
/// Left out: not flying while impaired (ss 12, 22, 30), and the other reasons to
/// notify CASA and surrender the record (ss 11, 21, 29).
fn class_5_limits() -> String {
    format!(
        "Only for using a private or recreational licence, a student pilot's solo flight, or a \
         flight test for a recreational licence or a non-operational rating on either. Never for \
         a flight needing two pilots. Carry a copy of your record and any glasses or contact \
         lenses you need, with spare glasses in reach. Limits: private operations, or Part 141 or \
         142 training with no instructor or examiner aboard; day VFR; below 10,000 feet; in \
         Australian territory; under 2,000 kg maximum take-off weight; two people aboard at most \
         (student pilots, no passengers); no formation, aerobatics or operational rating \
         (low-level, say). They don't apply (except to student pilots and flight tests) while \
         another pilot in a flight control seat is authorised to be pilot in command of the \
         flight and has a current class 1 or 2 medical. A class 5 counts only before its renewal \
         date, and not after {}, when {CLASS_5_EXEMPTION} ends. It ends early if you must \
         surrender your record: for illness or medicine, say.",
        class_5_last_day()
    )
}

/// What every privilege but a multi-crew pilot licence's own lists: a class 1
/// or a class 2 medical certificate, any one of them (regs 61.405(1)(a),
/// 61.410(1)(a)). A privilege by day under the VFR may list [`class_5`] too.
///
/// A holder of a commercial, multi-crew or air transport pilot licence needs
/// a class 1 to exercise its privileges (reg 61.415(1)), and a class 2 is
/// enough only for a commercial or air transport pilot licence holder in an
/// activity a private pilot licence would authorise (reg 61.415(2)). The
/// privileges are not split by operation, so a class 2 reads as enough for
/// the privileges a licence other than the multi-crew pilot licence grants,
/// and [`medical_cautions`] says so for those two licences (au-casa#154). A
/// privilege only the multi-crew pilot licence grants lists [`class_1_only`].
pub(super) fn any_class() -> Vec<(AuthorityId, TermId)> {
    [CLASS_1, CLASS_2]
        .into_iter()
        .map(|id| (casa(), TermId::new(id)))
        .collect()
}

/// What a privilege lists where only the multi-crew pilot licence grants it,
/// in its category: a class 1 medical certificate alone (reg 61.415(1)), as
/// a class 2 serves only a holder of a commercial or air transport pilot
/// licence (reg 61.415(2)) or a private or recreational one (regs 61.405,
/// 61.410), none of whom is that pilot for the privilege (au-casa#159). The
/// privileges name the medicals that satisfy them, and `medical_in_force` is
/// given no licence, so the class 2 is left out here, and a host finds no
/// medical in force for it.
pub(super) fn class_1_only() -> Vec<(AuthorityId, TermId)> {
    vec![(casa(), TermId::new(CLASS_1))]
}

/// The class 5 medical self-declaration, which a privilege lists beside
/// [`any_class`] only by day under the VFR, and only where a private or
/// recreational pilot licence that grants it is held: the exemptions are for
/// "a person who holds a private pilot licence" and "a recreational pilot
/// licence", to exercise "the privileges of the licence" (ss 25(1), 26(1)).
/// `Held::class_5_serves` says where (au-casa#193).
pub(super) fn class_5() -> (AuthorityId, TermId) {
    (casa(), TermId::new(CLASS_5))
}

/// Whether `held`, one of CASA's medicals listed here, is in force on `on`.
///
/// A class 1 or class 2 medical certificate is on any day up to and including
/// its printed expiry date, as it "remains in force for the period set out in
/// the certificate" (reg 67.205(2), (3)), and "current" is "in force" (reg
/// 61.010). An extension (regs 67.215, 67.220) is recorded as the new expiry
/// date. No step-down from class 1 to class 2 was found in Part 67, so the
/// privilege and the date of birth are not read.
///
/// A class 5 medical self-declaration is on any day before its renewal date:
/// an exemption is for a flight "conducted before the renewal date" (ss
/// 7(1)(c), 8(1)(c), 25(1)(c), 26(1)(c)), so that day itself does not count.
/// The notes to Parts 3 and 5 have the exemption lost once that date "has
/// passed", which could count the day; the sections are followed. Nor is it
/// on a day CASA EX01/24 is not in force ([`CLASS_5_FIRST_DAY`],
/// [`CLASS_5_LAST_DAY`]). Which privileges it serves is their own list's to
/// say, so the privilege is not read here either.
/// **Known limits:** that the record has to be surrendered (ss 11(2), 29(2)),
/// which ends the exemption, and that the pilot is impaired (ss 12, 30) are not
/// recorded (pilot-logbook#370); nor is the least age of 16 (s 5) checked, as
/// it is CASA's to check when it gives the record.
///
/// It answers only up to the end: no date of issue, examination or
/// declaration is recorded, so a day before the certificate came into force
/// (reg 67.205(1), (2)), or before CASA gave the record, also reads as in
/// force.
///
/// False for a medical that is not one of those, another authority's, and
/// one without its date.
pub(super) fn medical_in_force(held: &HeldMedical, _privilege: &PrivilegeId, on: Date) -> bool {
    in_force(held, on)
}

/// `medical_in_force`'s rule, which no privilege changes, and which a student
/// pilot's medical requirement (reg 61.114) reads too.
pub(super) fn in_force(held: &HeldMedical, on: Date) -> bool {
    last_day_in_force(held, on).is_some_and(|last| on <= last)
}

/// The last day `held` is in force, whether it is past or to come on `on`, by
/// [`medical_in_force`]'s rule, which is read from it, so that the two cannot
/// disagree: a class 1 or class 2 medical certificate's expiry date, and for a
/// class 5 medical self-declaration the earlier of the day before its renewal
/// date and [`CLASS_5_LAST_DAY`]. None for one that is not in force on `on` or
/// any day before it.
pub(super) fn last_day_in_force(held: &HeldMedical, on: Date) -> Option<Date> {
    if held.authority != casa() {
        return None;
    }
    match held.medical.as_str() {
        CLASS_1 | CLASS_2 => held.date(MedicalDate::Expiry),
        CLASS_5 => {
            let before_renewal = held.date(MedicalDate::Renewal)?.previous_day()?;
            let last = before_renewal.min(CLASS_5_LAST_DAY);
            (CLASS_5_FIRST_DAY <= on.min(last)).then_some(last)
        }
        _ => None,
    }
}

/// The caution for the holder of a commercial or air transport pilot licence
/// (reg 61.010, under any category rating, the gyroplane's included) who has
/// a class 2 medical certificate in force on `on` and no class 1: a class 2
/// serves only for what a private pilot licence would authorise (reg
/// 61.415(2)), and the licence's other privileges need a class 1 (reg
/// 61.415(1)). One caution, naming the air transport pilot licence when both
/// licences are held. None with a class 1 in force, whatever else is held,
/// with no such licence, or with no class 2 in force.
///
/// A class 5 medical self-declaration changes none of it (au-casa#193): beside
/// a class 2, both sentences stay true, as CASA EX01/24 names neither licence
/// and does nothing for reg 61.415(1); and alone it is no class 2, and serves
/// only the private or recreational pilot licence held too (ss 25(1), 26(1)),
/// whose privileges list it with its limits.
///
/// Not handled: a recreational aviation medical practitioner's certificate
/// (reg 61.415(3)), which is not listed as a medical, and a medical exemption
/// (reg 61.415(1)(b)), as au-casa does not list exemptions as medicals. A
/// multi-crew pilot licence's need for a class 1 is shown through the
/// privileges (au-casa#159), not by this caution, which names only the
/// commercial or air transport pilot licence held with it.
pub(super) fn medical_cautions(
    titles: &[LicenceTitleId],
    medicals: &[HeldMedical],
    on: Date,
) -> Vec<MedicalCaution> {
    let licences: Vec<FlightCrewLicence> = titles_with_part61_terms()
        .into_iter()
        .filter(|(id, _)| titles.contains(id))
        .map(|(_, part61)| part61.licence)
        .collect();
    let licence = if licences.contains(&FlightCrewLicence::AirTransport) {
        "ATPL"
    } else if licences.contains(&FlightCrewLicence::Commercial) {
        "CPL"
    } else {
        return Vec::new();
    };
    let in_force = |id: &str| {
        medicals
            .iter()
            .any(|held| held.medical.as_str() == id && in_force(held, on))
    };
    if in_force(CLASS_1) || !in_force(CLASS_2) {
        return Vec::new();
    }
    vec![MedicalCaution::new(
        format!(
            "To exercise your {licence}'s other privileges, you need a class 1 medical \
             certificate. Your class 2 medical certificate covers only what a private pilot \
             licence would authorise."
        ),
        "61.415(2)",
    )]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use icao_shared_kernel::{AirlineTransportCategory, LicenceTitle, PrivateOrCommercialCategory};
    use logbook_shared_kernel::{Expiry, LicensingAuthority};
    use rstest::rstest;
    use time::macros::date;

    use super::*;
    use crate::logbook::Casa;
    use crate::NationalTitle;

    fn held(authority: AuthorityId, medical: &str, expiry: Option<Date>) -> HeldMedical {
        HeldMedical::new(
            authority,
            TermId::new(medical),
            expiry
                .map(|expiry| (MedicalDate::Expiry, expiry))
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            Vec::new(),
        )
    }

    #[test]
    fn the_class_1_and_class_2_medical_certificates_are_listed_with_their_expiry() {
        let listed: Vec<_> = medicals()[..2]
            .iter()
            .map(|medical| match medical {
                MedicalTerm::Annex1 { class, term, dates } => (
                    *class,
                    term.id.as_str().to_owned(),
                    term.name.clone(),
                    dates.clone(),
                ),
                MedicalTerm::National { .. } => panic!("Annex 1's come first"),
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    MedicalAssessmentClass::Class1,
                    "class-1-medical-certificate".to_owned(),
                    "class 1 medical certificate".to_owned(),
                    vec![MedicalDate::Expiry],
                ),
                (
                    MedicalAssessmentClass::Class2,
                    "class-2-medical-certificate".to_owned(),
                    "class 2 medical certificate".to_owned(),
                    vec![MedicalDate::Expiry],
                ),
            ]
        );
    }

    #[test]
    fn the_class_5_self_declaration_is_listed_last_with_its_renewal_date_and_limits() {
        let expected = MedicalTerm::National {
            term: term(
                "class-5-medical-self-declaration",
                "class 5 medical self-declaration",
            ),
            dates: vec![MedicalDate::Renewal],
            limits: Some(
                "Only for using a private or recreational licence, a student pilot's solo flight, \
                 or a flight test for a recreational licence or a non-operational rating on \
                 either. Never for a flight needing two pilots. Carry a copy of your record and \
                 any glasses or contact lenses you need, with spare glasses in reach. Limits: \
                 private operations, or Part 141 or 142 training with no instructor or examiner \
                 aboard; day VFR; below 10,000 feet; in Australian territory; under 2,000 kg \
                 maximum take-off weight; two people aboard at most (student pilots, no \
                 passengers); no formation, aerobatics or operational rating (low-level, say). \
                 They don't apply (except to student pilots and flight tests) while another pilot \
                 in a flight control seat is authorised to be pilot in command of the flight and \
                 has a current class 1 or 2 medical. A class 5 counts only before its renewal \
                 date, and not after 8 February 2027, when CASA EX01/24 ends. It ends early if \
                 you must surrender your record: for illness or medicine, say."
                    .to_owned(),
            ),
        };
        assert_eq!(medicals()[2..], [expected]);
    }

    #[test]
    fn a_privilege_may_rest_on_any_listed_medical() {
        let listed: Vec<_> = medicals()
            .iter()
            .map(|medical| (casa(), medical.term().id.clone()))
            .collect();
        assert_eq!([any_class(), vec![class_5()]].concat(), listed);
    }

    #[rstest]
    #[case::before_its_expiry(CLASS_1, date!(2027 - 03 - 30), true)]
    #[case::on_its_expiry_day(CLASS_2, date!(2027 - 03 - 31), true)]
    #[case::after_its_expiry(CLASS_1, date!(2027 - 04 - 01), false)]
    #[case::of_a_medical_not_listed(
        "basic-class-2",
        date!(2027 - 03 - 30),
        false
    )]
    fn is_in_force_up_to_and_including_its_expiry(
        #[case] medical: &str,
        #[case] on: Date,
        #[case] in_force: bool,
    ) {
        let medical = held(casa(), medical, Some(date!(2027 - 03 - 31)));
        let privilege = PrivilegeId::new("by-day-under-the-vfr|single-engine-aeroplane");
        assert_eq!(medical_in_force(&medical, &privilege, on), in_force);
    }

    #[test]
    fn is_not_in_force_without_an_expiry_or_from_another_authority() {
        let privilege = PrivilegeId::new("under-the-ifr|aeroplane");
        let on = date!(2027 - 01 - 01);
        assert!(!medical_in_force(
            &held(casa(), CLASS_1, None),
            &privilege,
            on
        ));
        let other = AuthorityId::new("NZ", "CAA").unwrap();
        assert!(!medical_in_force(
            &held(other, CLASS_1, Some(date!(2027 - 03 - 31))),
            &privilege,
            on
        ));
    }

    #[rstest]
    #[case::before_its_expiry(CLASS_1, date!(2027 - 03 - 30))]
    #[case::on_its_expiry_day(CLASS_2, date!(2027 - 03 - 31))]
    #[case::after_its_expiry(CLASS_1, date!(2027 - 04 - 01))]
    #[case::long_after_its_expiry(CLASS_2, date!(2030 - 01 - 01))]
    fn a_class_1_or_2_is_last_in_force_on_its_expiry_day(#[case] medical: &str, #[case] on: Date) {
        let expiry = date!(2027 - 03 - 31);
        let last_day = |held: HeldMedical| {
            Casa::new().medical_last_day_in_force(
                &held,
                &PrivilegeId::new("under-the-ifr|aeroplane"),
                on,
                date!(1990 - 01 - 01),
            )
        };
        assert_eq!(
            last_day(held(casa(), medical, Some(expiry))),
            Some(Expiry::On(expiry))
        );
        assert_eq!(last_day(held(casa(), medical, None)), None);
        let other = AuthorityId::new("NZ", "CAA").unwrap();
        assert_eq!(last_day(held(other, medical, Some(expiry))), None);
    }

    fn class_5_renewed_by(renewal: Date) -> HeldMedical {
        HeldMedical::new(
            casa(),
            TermId::new(CLASS_5),
            BTreeMap::from([(MedicalDate::Renewal, renewal)]),
            Vec::new(),
        )
    }

    /// `held`'s last day in force as of `on`, once it is seen to agree with
    /// whether it is in force on `on`.
    fn last_day(held: &HeldMedical, on: Date) -> Option<Date> {
        let casa = Casa::new();
        let privilege = PrivilegeId::new("by-day-under-the-vfr|single-engine-aeroplane");
        let born = date!(1990 - 01 - 01);
        let last = casa
            .medical_last_day_in_force(held, &privilege, on, born)
            .map(|last| match last {
                Expiry::On(day) => day,
                Expiry::Never => panic!("every one ends"),
            });
        assert_eq!(
            casa.medical_in_force(held, &privilege, on, born),
            last.is_some_and(|last| on <= last)
        );
        last
    }

    /// The day before each end, the end and the day after it: the renewal date
    /// does not count (CASA EX01/24, s 25(1)(c)), and 8 February 2027 does (s
    /// 2(b)), whichever comes first.
    #[rstest]
    #[case::renewed_before_the_repeal(
        date!(2026 - 12 - 20),
        date!(2026 - 12 - 19),
        [(date!(2026 - 12 - 19), true), (date!(2026 - 12 - 20), false), (date!(2026 - 12 - 21), false)]
    )]
    #[case::repealed_before_the_renewal(
        date!(2029 - 01 - 15),
        date!(2027 - 02 - 08),
        [(date!(2027 - 02 - 07), true), (date!(2027 - 02 - 08), true), (date!(2027 - 02 - 09), false)]
    )]
    #[case::repealed_before_the_renewal_which_is_past(
        date!(2029 - 01 - 15),
        date!(2027 - 02 - 08),
        [(date!(2029 - 01 - 14), false), (date!(2029 - 01 - 15), false), (date!(2029 - 01 - 16), false)]
    )]
    #[case::renewed_on_the_last_day(
        date!(2027 - 02 - 08),
        date!(2027 - 02 - 07),
        [(date!(2027 - 02 - 07), true), (date!(2027 - 02 - 08), false), (date!(2027 - 02 - 09), false)]
    )]
    #[case::renewed_the_day_after_the_last(
        date!(2027 - 02 - 09),
        date!(2027 - 02 - 08),
        [(date!(2027 - 02 - 07), true), (date!(2027 - 02 - 08), true), (date!(2027 - 02 - 09), false)]
    )]
    fn a_class_5_ends_before_its_renewal_date_or_with_its_exemption(
        #[case] renewal: Date,
        #[case] last: Date,
        #[case] days: [(Date, bool); 3],
    ) {
        let held = class_5_renewed_by(renewal);
        for (on, in_force) in days {
            assert_eq!(last_day(&held, on), Some(last), "{on}");
            assert_eq!(super::in_force(&held, on), in_force, "{on}");
        }
    }

    /// The exemption commenced on 9 February 2024 (s 2(a)), so a class 5 was in
    /// force on no day before it, nor ever with a renewal date by then.
    #[test]
    fn a_class_5_is_in_force_on_no_day_before_its_exemption() {
        let held = class_5_renewed_by(date!(2026 - 03 - 01));
        assert_eq!(last_day(&held, date!(2024 - 02 - 08)), None);
        let last = Some(date!(2026 - 02 - 28));
        assert_eq!(last_day(&held, date!(2024 - 02 - 09)), last);
        let of_one_day = class_5_renewed_by(date!(2024 - 02 - 10));
        let first = Some(date!(2024 - 02 - 09));
        assert_eq!(last_day(&of_one_day, date!(2024 - 02 - 10)), first);
        let never = class_5_renewed_by(date!(2024 - 02 - 09));
        assert_eq!(last_day(&never, date!(2024 - 02 - 08)), None);
        assert_eq!(last_day(&never, date!(2026 - 12 - 26)), None);
    }

    #[test]
    fn a_class_5_is_never_in_force_without_a_renewal_date_or_from_another_authority() {
        let on = date!(2026 - 12 - 26);
        // An expiry date is not its renewal date.
        for expiry in [None, Some(CURRENT)] {
            assert_eq!(last_day(&held(casa(), CLASS_5, expiry), on), None);
        }
        let mut others = class_5_renewed_by(CURRENT);
        others.authority = AuthorityId::new("NZ", "CAA").unwrap();
        assert_eq!(last_day(&others, on), None);
    }

    fn titles(titles: impl IntoIterator<Item = LicenceTitle>) -> Vec<LicenceTitleId> {
        titles.into_iter().map(LicenceTitleId::Annex1).collect()
    }

    fn gyroplane(title: NationalTitle) -> LicenceTitleId {
        titles_with_part61_terms()
            .into_iter()
            .find(|(id, part61)| {
                matches!(id, LicenceTitleId::National(_)) && *part61 == title.part61_term()
            })
            .map(|(id, _)| id)
            .unwrap()
    }

    fn cpl() -> LicenceTitle {
        LicenceTitle::Commercial(PrivateOrCommercialCategory::Aeroplane)
    }

    fn atpl() -> LicenceTitle {
        LicenceTitle::AirlineTransport(AirlineTransportCategory::Aeroplane)
    }

    const ON: Date = date!(2027 - 01 - 01);
    const CURRENT: Date = date!(2027 - 03 - 31);
    const EXPIRED: Date = date!(2026 - 12 - 31);

    fn texts(cautions: Vec<MedicalCaution>) -> Vec<String> {
        cautions.into_iter().map(|caution| caution.text).collect()
    }

    #[rstest]
    #[case::a_cpl_holder(titles([cpl()]), "CPL")]
    #[case::an_atpl_holder(titles([atpl()]), "ATPL")]
    #[case::both_naming_the_atpl(titles([cpl(), atpl()]), "ATPL")]
    #[case::a_cpl_with_the_gyroplane_rating(vec![gyroplane(NationalTitle::CommercialGyroplane)], "CPL")]
    fn a_class_2_in_force_and_no_class_1_is_cautioned_naming_the_licence(
        #[case] held_titles: Vec<LicenceTitleId>,
        #[case] name: &str,
    ) {
        let cautions = medical_cautions(&held_titles, &[held(casa(), CLASS_2, Some(CURRENT))], ON);
        assert_eq!(
            texts(cautions.clone()),
            [format!(
                "To exercise your {name}'s other privileges, you need a class 1 medical \
                 certificate. Your class 2 medical certificate covers only what a private \
                 pilot licence would authorise."
            )]
        );
        assert_eq!(cautions[0].regulation, "61.415(2)");
    }

    #[rstest]
    #[case::a_class_1_in_force_too(vec![
        held(casa(), CLASS_2, Some(CURRENT)),
        held(casa(), CLASS_1, Some(CURRENT)),
    ])]
    #[case::a_class_1_alone(vec![held(casa(), CLASS_1, Some(CURRENT))])]
    #[case::a_class_2_only_expired(vec![held(casa(), CLASS_2, Some(EXPIRED))])]
    #[case::a_class_1_in_force_with_a_class_2_expired(vec![
        held(casa(), CLASS_1, Some(CURRENT)),
        held(casa(), CLASS_2, Some(EXPIRED)),
    ])]
    #[case::no_medical(vec![])]
    #[case::another_authoritys_class_2(vec![
        held(AuthorityId::new("NZ", "CAA").unwrap(), CLASS_2, Some(CURRENT)),
    ])]
    fn no_caution_without_a_class_2_in_force_alone(#[case] medicals: Vec<HeldMedical>) {
        assert!(medical_cautions(&titles([cpl(), atpl()]), &medicals, ON).is_empty());
    }

    /// A class 5 beside a class 2 leaves the caution as it is, and alone gives
    /// none.
    #[test]
    fn a_class_5_changes_no_caution() {
        let class_2 = held(casa(), CLASS_2, Some(CURRENT));
        let class_5 = class_5_renewed_by(CURRENT);
        assert!(super::in_force(&class_5, ON));
        let cautions = |medicals: &[HeldMedical]| medical_cautions(&titles([cpl()]), medicals, ON);
        let beside = cautions(&[class_5.clone(), class_2.clone()]);
        assert_eq!(beside.len(), 1);
        assert_eq!(beside, cautions(&[class_2]));
        assert!(cautions(&[class_5]).is_empty());
    }

    #[test]
    fn an_expired_class_1_does_not_stop_the_caution() {
        let medicals = [
            held(casa(), CLASS_1, Some(EXPIRED)),
            held(casa(), CLASS_2, Some(CURRENT)),
        ];
        assert_eq!(medical_cautions(&titles([cpl()]), &medicals, ON).len(), 1);
    }

    #[test]
    fn no_caution_without_a_commercial_or_air_transport_pilot_licence() {
        let medicals = [held(casa(), CLASS_2, Some(CURRENT))];
        let no_commercial = titles([
            LicenceTitle::Private(PrivateOrCommercialCategory::Aeroplane),
            LicenceTitle::MultiCrew,
        ]);
        assert!(medical_cautions(&no_commercial, &medicals, ON).is_empty());
        let gyroplanes = [
            gyroplane(NationalTitle::PrivateGyroplane),
            gyroplane(NationalTitle::RecreationalGyroplane),
        ];
        assert!(medical_cautions(&gyroplanes, &medicals, ON).is_empty());
        assert!(medical_cautions(&[], &medicals, ON).is_empty());
    }
}
