// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The medicals CASA lists, for logbook-shared-kernel's
//! [`LicensingAuthority::medicals`](logbook_shared_kernel::LicensingAuthority::medicals),
//! and when one is in force, as the owner decided on au-casa#155.
//!
//! Only the class 1 and class 2 medical certificates (Part 67, reg 67.205),
//! as Annex 1's classes 1 and 2, in Part 61's words for them (reg 61.415(1)
//! and (2)). Not listed yet: the Basic Class 2 and the Class 5 (each used
//! through an exemption), the recreational aviation medical practitioner's
//! certificate (reg 61.405), the medical exemption (reg 61.040) and the
//! overseas medical certificate (reg 61.300). The class 3 is for air traffic
//! controllers.

use icao_shared_kernel::MedicalAssessmentClass;
use logbook_shared_kernel::{
    AuthorityId, HeldMedical, MedicalDate, MedicalTerm, PrivilegeId, TermId,
};
use time::Date;

use super::{casa, term};

/// The class 1 medical certificate's id, which a host may keep.
const CLASS_1: &str = "class-1-medical-certificate";
/// The class 2 medical certificate's id, which a host may keep.
const CLASS_2: &str = "class-2-medical-certificate";

/// The class 1 and class 2 medical certificates, in that order, each with
/// its printed expiry date, the only date asked for.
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
    .collect()
}

/// What every privilege lists: a class 1 or a class 2 medical certificate,
/// any one of them (regs 61.405(1)(a), 61.410(1)(a)).
///
/// A holder of a commercial, multi-crew or air transport pilot licence needs
/// a class 1 to exercise its privileges (reg 61.415(1)), and a class 2 is
/// enough only for a commercial or air transport pilot licence holder in an
/// activity a private pilot licence would authorise (reg 61.415(2)). The
/// privileges are not split by operation, so this is not shown yet, and a
/// class 2 reads as enough for them all (au-casa#154).
pub(super) fn any_class() -> Vec<(AuthorityId, TermId)> {
    [CLASS_1, CLASS_2]
        .into_iter()
        .map(|id| (casa(), TermId::new(id)))
        .collect()
}

/// What every privilege lists for a pilot whose only licence is the
/// multi-crew pilot licence: a class 1 medical certificate alone, since reg
/// 61.415(2) lets a class 2 serve only a holder of a commercial or air
/// transport pilot licence (au-casa#159). The privileges name the medicals
/// that satisfy them, and `medical_in_force` is given no licence, so a class
/// 2 is left out here, and a host finds no medical in force for it.
pub(super) fn class_1_only() -> Vec<(AuthorityId, TermId)> {
    vec![(casa(), TermId::new(CLASS_1))]
}

/// Whether `held`, one of CASA's class 1 or class 2 medical certificates, is
/// in force on `on`: on any day up to and including its printed expiry date,
/// as it "remains in force for the period set out in the certificate" (reg
/// 67.205(2), (3)), and "current" is "in force" (reg 61.010). An extension
/// (regs 67.215, 67.220) is recorded as the new expiry date. No step-down
/// from class 1 to class 2 was found in Part 67, so the privilege and the
/// date of birth are not read.
///
/// It answers only up to the expiry: no date of issue or examination is
/// recorded, so a day before the certificate came into force (reg
/// 67.205(1), (2)) also reads as in force.
///
/// False for a medical that is not one of those, another authority's, and
/// one with no expiry date.
pub(super) fn medical_in_force(held: &HeldMedical, _privilege: &PrivilegeId, on: Date) -> bool {
    held.authority == casa()
        && [CLASS_1, CLASS_2].contains(&held.medical.as_str())
        && held
            .date(MedicalDate::Expiry)
            .is_some_and(|expiry| on <= expiry)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rstest::rstest;
    use time::macros::date;

    use super::*;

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
        let listed: Vec<_> = medicals()
            .iter()
            .map(|medical| match medical {
                MedicalTerm::Annex1 { class, term, dates } => (
                    *class,
                    term.id.as_str().to_owned(),
                    term.name.clone(),
                    dates.clone(),
                ),
                MedicalTerm::National { .. } => panic!("no national medical is listed"),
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
    fn every_privilege_may_rest_on_either_listed_medical() {
        let listed: Vec<_> = medicals()
            .iter()
            .map(|medical| (casa(), medical.term().id.clone()))
            .collect();
        assert_eq!(any_class(), listed);
    }

    #[test]
    fn a_multi_crew_pilot_licence_alone_is_met_by_the_class_1_only() {
        assert_eq!(class_1_only(), [(casa(), TermId::new(CLASS_1))]);
        assert!(any_class().contains(&class_1_only()[0]));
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
}
