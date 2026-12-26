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
    AuthorityId, HeldMedical, LicenceTitleId, MedicalCaution, MedicalDate, MedicalTerm,
    PrivilegeId, TermId,
};
use time::Date;

use super::licence_titles::titles_with_part61_terms;
use super::{casa, term};
use crate::FlightCrewLicence;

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
    in_force(held, on)
}

/// `medical_in_force`'s rule, which no privilege changes, and which a student
/// pilot's medical requirement (reg 61.114) reads too.
pub(super) fn in_force(held: &HeldMedical, on: Date) -> bool {
    last_day_in_force(held).is_some_and(|last| on <= last)
}

/// The last day `held` is in force, or was, by [`in_force`]'s rule, which is
/// read from it, so that the two cannot disagree: its expiry date. None for
/// one that never is.
pub(super) fn last_day_in_force(held: &HeldMedical) -> Option<Date> {
    if held.authority != casa() {
        return None;
    }
    match held.medical.as_str() {
        CLASS_1 | CLASS_2 => held.date(MedicalDate::Expiry),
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
