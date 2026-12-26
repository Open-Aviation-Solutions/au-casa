// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The privileges of what a pilot holds, and the requirements each part of
//! one rests on, for logbook-shared-kernel's
//! [`LicensingAuthority::privileges_for`](logbook_shared_kernel::LicensingAuthority::privileges_for),
//! as the owner decided on au-casa#129.
//!
//! Each privilege is named in Part 61's words for what its holder is
//! authorised to do: "By day under the VFR" (the licence's own privilege,
//! in a category and class, regs 61.375(2) and (3)), "At night under the VFR"
//! (regs 61.955, 61.855(b); table 61.375 item 3) and "Under the IFR" (reg
//! 61.855(a)). Its parts rest on the requirements of `requirements_for`, so
//! a part rests only on requirements that apply to what is held, and one
//! whose own requirement does not apply is left out.
//!
//! A privilege's id is fixed and is not derived from its name, so the name
//! can be reworded without changing it. So is its key, which the privileges
//! of one name share (`by-day-under-the-vfr`, `at-night-under-the-vfr` and
//! `under-the-ifr`, the start of each id), so a host groups them by it and
//! not by the name.

use std::collections::BTreeSet;

use logbook_shared_kernel::{AuthorityId, Privilege, PrivilegeId, PrivilegePart, Term, TermId};

use super::currency::{
    at_night_on_the_licence, with_implied, CasaRequirement as R, NightVfrFlightReviewFor,
    ProficiencyCheckFor, TakeOffsOrLandings, CATEGORIES,
};
use super::licence_titles::{holds_pilot_licence_in, pilot_licences_in};
use super::medicals::{any_class, class_1_only, class_5};
use super::ratings_and_endorsements::class_rating_id;
use super::{category_id, class_id, class_name, term};
use crate::aircraft::{AircraftCategory, AircraftClassRating};
use crate::licence::FlightCrewLicence;

const SINGLE_ENGINE: AircraftClassRating = AircraftClassRating::SingleEngineAeroplane;
const MULTI_ENGINE: AircraftClassRating = AircraftClassRating::MultiEngineAeroplane;
const AEROPLANE: AircraftCategory = AircraftCategory::Aeroplane;

/// The take-offs and landings of reg 61.395(1), by day.
const PASSENGER_BY_DAY: [R; 2] = [
    R::PassengerDay(TakeOffsOrLandings::TakeOffs),
    R::PassengerDay(TakeOffsOrLandings::Landings),
];

/// The take-offs and landings of reg 61.395(2), at night.
const PASSENGER_AT_NIGHT: [R; 2] = [
    R::PassengerNight(TakeOffsOrLandings::TakeOffs),
    R::PassengerNight(TakeOffsOrLandings::Landings),
];

/// What the VFR privileges are for in an aeroplane: a class of aeroplane the
/// pilot may fly, or the aeroplane category, for a pilot licence with the
/// aeroplane category rating and no aeroplane class rating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VfrAircraft {
    Class(AircraftClassRating),
    Category,
}

impl VfrAircraft {
    fn term(self) -> Term {
        match self {
            Self::Class(class) => term(class_id(class), class_name(class)),
            Self::Category => term(category_id(AEROPLANE), AEROPLANE.to_string()),
        }
    }

    /// The flight review for the class (reg 61.745), which the single-engine
    /// one meets through either aeroplane class rating's review (reg
    /// 61.375(4)); none for the category.
    fn flight_review(self) -> Option<R> {
        match self {
            Self::Class(class) => Some(R::FlightReview(class)),
            Self::Category => None,
        }
    }
}

/// What a pilot holds, with what it implies, as `requirements_for` reads it.
struct Held(BTreeSet<TermId>);

impl Held {
    fn holds(&self, id: &str) -> bool {
        self.0.contains(&TermId::new(id))
    }

    /// A part named `name`, resting on those of `rests_on` that apply to
    /// what is held, in that order; `None` when one of `own`, the
    /// requirements among them it is the part for, does not apply, or when
    /// nothing it rests on does.
    fn part(&self, name: &str, own: &[R], rests_on: &[R]) -> Option<PrivilegePart> {
        if !own
            .iter()
            .all(|requirement| requirement.applies_to(&self.0))
        {
            return None;
        }
        let rests_on: Vec<_> = rests_on
            .iter()
            .filter(|requirement| requirement.applies_to(&self.0))
            .map(|requirement| requirement.id())
            .collect();
        (!rests_on.is_empty()).then(|| PrivilegePart::new(name, rests_on))
    }

    /// The classes of aeroplane the pilot may fly (reg 61.375(3)): the
    /// single-engine class with either aeroplane class rating (reg
    /// 61.375(4)), the multi-engine class with its own. With neither, the
    /// aeroplane category, for a pilot licence in it: the type ratings, which
    /// would serve instead (reg 61.375(5)), are not listed yet (#101).
    fn vfr_aircraft(&self) -> Vec<VfrAircraft> {
        let multi_engine = self.holds(class_rating_id(MULTI_ENGINE));
        if multi_engine || self.holds(class_rating_id(SINGLE_ENGINE)) {
            let mut classes = vec![VfrAircraft::Class(SINGLE_ENGINE)];
            if multi_engine {
                classes.push(VfrAircraft::Class(MULTI_ENGINE));
            }
            classes
        } else if holds_pilot_licence_in(&self.0, AEROPLANE) {
            vec![VfrAircraft::Category]
        } else {
            Vec::new()
        }
    }

    /// The medicals any one of which satisfies a privilege in `category`
    /// (au-casa#159): a class 2 as well as a class 1 only where a licence
    /// other than the multi-crew pilot licence grants the privilege, since
    /// reg 61.415(2) lets a class 2 serve only a holder of a commercial or
    /// air transport pilot licence, and regs 61.405 and 61.410 a recreational
    /// or private pilot's. The multi-crew pilot licence needs a class 1 (reg
    /// 61.415(1)). `without_recreational` is for the privileges the
    /// recreational pilot licence does not grant: at night, under the IFR
    /// and in a multi-engine aeroplane (regs 61.460, 61.975(1)(a),
    /// 61.885(1)(a)).
    fn medicals_in(
        &self,
        category: AircraftCategory,
        without_recreational: bool,
    ) -> Vec<(AuthorityId, TermId)> {
        let licences = pilot_licences_in(&self.0, category);
        let other_licence = licences.iter().any(|licence| {
            *licence != FlightCrewLicence::MultiCrew
                && !(without_recreational && *licence == FlightCrewLicence::Recreational)
        });
        if other_licence || !licences.contains(&FlightCrewLicence::MultiCrew) {
            any_class()
        } else {
            class_1_only()
        }
    }

    /// Whether a class 5 medical self-declaration serves flight by day under
    /// the VFR in `aircraft`: where a private pilot licence is held in the
    /// aeroplane category (CASA EX01/24, s 25(1)), or a recreational one (s
    /// 26(1)), but not for a multi-engine aeroplane, as the exemption is for
    /// "the privileges of the licence" and that licence is for a single-engine
    /// aircraft (reg 61.460). Not on a commercial, multi-crew or air transport
    /// pilot licence alone (the owner, on au-casa#179), nor on a class rating
    /// with no licence recorded. Not listed at night or under the IFR, which s
    /// 28(1)(a) and (2) rule out unless another pilot at the controls lifts them
    /// (s 28(3)): a fact of the flight, which no privilege considers.
    fn class_5_serves(&self, aircraft: VfrAircraft) -> bool {
        pilot_licences_in(&self.0, AEROPLANE)
            .iter()
            .any(|licence| match licence {
                FlightCrewLicence::Private => true,
                FlightCrewLicence::Recreational => aircraft != VfrAircraft::Class(MULTI_ENGINE),
                _ => false,
            })
    }

    /// The VFR privileges' first part: "As co-pilot" where the only pilot
    /// licence held in the aeroplane category is the multi-crew pilot
    /// licence (reg 61.635), and otherwise "As pilot in command or co-pilot"
    /// (regs 61.460, 61.505, 61.665).
    fn vfr_capacity(&self) -> &'static str {
        if pilot_licences_in(&self.0, AEROPLANE) == [FlightCrewLicence::MultiCrew] {
            "As co-pilot"
        } else {
            "As pilot in command or co-pilot"
        }
    }

    /// A VFR privilege's two parts, flying and carrying a passenger, each
    /// resting on `rests_on`, the second on `passenger` too.
    fn vfr_privilege(
        &self,
        name: &str,
        id: &str,
        aircraft: VfrAircraft,
        rests_on: &[R],
        passenger: &[R],
    ) -> Option<Privilege> {
        let parts: Vec<PrivilegePart> = [
            self.part(self.vfr_capacity(), &[], rests_on),
            self.part(
                "Taking off and landing with a passenger",
                passenger,
                &[rests_on, passenger].concat(),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        let term = aircraft.term();
        (!parts.is_empty()).then(|| {
            Privilege::new(
                PrivilegeId::new(format!("{id}|{}", term.id.as_str())),
                name,
                term,
                parts,
            )
            .with_key(id)
        })
    }

    /// "By day under the VFR": the class's flight review (reg 61.745), and
    /// with a passenger reg 61.395(1) too.
    fn by_day(&self, aircraft: VfrAircraft) -> Option<Privilege> {
        let rests_on: Vec<R> = aircraft.flight_review().into_iter().collect();
        self.vfr_privilege(
            "By day under the VFR",
            "by-day-under-the-vfr",
            aircraft,
            &rests_on,
            &PASSENGER_BY_DAY,
        )
    }

    /// "At night under the VFR", through the first of these whose own night
    /// requirement applies to what is held, each resting on the class's
    /// flight review and with a passenger on reg 61.395(2) too; none where
    /// none does:
    ///
    /// - the licence, for a pilot who flies at night on it
    ///   (`at_night_on_the_licence`: the air transport pilot licence, reg
    ///   61.375(8)(b)(ii), or the multi-crew pilot licence as the only
    ///   aeroplane licence, (8)(a)(ii)), on nothing more, whatever rating is
    ///   held too, as the owner decided (regs 61.965 and 61.970 do not apply
    ///   to them);
    /// - the night VFR rating (reg 61.955), on its recent experience (reg
    ///   61.965) and its flight review (reg 61.970(1), or (2) in a
    ///   multi-engine aeroplane), where one of those applies;
    /// - the instrument rating (reg 61.855(b); table 61.375 item 3) with an
    ///   aeroplane instrument endorsement (reg 61.865(1)), the multi-engine
    ///   one for a multi-engine aeroplane (table 61.890 item 2), on the
    ///   instrument proficiency check for aeroplanes (reg 61.880(1)), and for
    ///   multi-engine aeroplanes (reg 61.880(2)(a)), where those apply;
    /// - the multi-crew pilot licence held with another aeroplane licence
    ///   (reg 61.375(8)(a)(ii)), on nothing more, where neither rating's
    ///   route applies.
    ///
    /// The night VFR rating's route is taken where the instrument rating's
    /// is held too, as the owner decided: if its requirements lapse while
    /// the instrument proficiency check is valid, the part shows as not
    /// current, the cautious error.
    fn at_night(&self, aircraft: VfrAircraft) -> Option<Privilege> {
        let multi_engine = aircraft == VfrAircraft::Class(MULTI_ENGINE);
        let applies = |requirements: &[R]| {
            requirements
                .iter()
                .all(|requirement| requirement.applies_to(&self.0))
        };
        let night_vfr = [
            R::NightVfr(TakeOffsOrLandings::TakeOffs),
            R::NightVfr(TakeOffsOrLandings::Landings),
            R::NightVfrFlightReview(if multi_engine {
                NightVfrFlightReviewFor::MultiEngineAeroplanes
            } else {
                NightVfrFlightReviewFor::Aeroplanes
            }),
        ];
        let checks: Vec<R> = [
            Some(ProficiencyCheckFor::Category(AEROPLANE)),
            multi_engine.then_some(ProficiencyCheckFor::MultiEngineAeroplanes),
        ]
        .into_iter()
        .flatten()
        .map(R::InstrumentProficiencyCheck)
        .collect();
        let mut rests_on: Vec<R> = aircraft.flight_review().into_iter().collect();
        if at_night_on_the_licence(&self.0) {
            // The licence's own route, on nothing more.
        } else if night_vfr
            .iter()
            .any(|requirement| requirement.applies_to(&self.0))
        {
            rests_on.extend(night_vfr);
        } else if applies(&checks) {
            rests_on.extend(checks);
        } else if !self.holds("multi-crew-aeroplane") {
            return None;
        }
        self.vfr_privilege(
            "At night under the VFR",
            "at-night-under-the-vfr",
            aircraft,
            &rests_on,
            &PASSENGER_AT_NIGHT,
        )
    }

    /// "Under the IFR" in `category`, for an instrument endorsement in it
    /// (Part 1 of table 61.890, reg 61.865(1)). Every part rests on reg
    /// 61.870(2), reg 61.870(3) for the category and its instrument
    /// proficiency check (reg 61.880(1)), and each on its own requirements
    /// as well. The multi-engine part is for aeroplanes and helicopters
    /// (reg 61.880(2)), and the passenger part for aeroplanes, the only
    /// category reg 61.395 is checked in.
    fn under_the_ifr(&self, category: AircraftCategory) -> Option<Privilege> {
        let check = R::InstrumentProficiencyCheck(ProficiencyCheckFor::Category(category));
        if !check.applies_to(&self.0) {
            return None;
        }
        let rests_on = [
            R::InstrumentApproaches,
            R::InstrumentApproachesInCategory(category),
            check,
        ];
        let multi_engine = match category {
            AircraftCategory::Aeroplane => Some((
                "In a multi-engine aeroplane",
                ProficiencyCheckFor::MultiEngineAeroplanes,
            )),
            AircraftCategory::Helicopter => Some((
                "In a multi-engine helicopter",
                ProficiencyCheckFor::MultiEngineHelicopters,
            )),
            _ => None,
        };
        // A part for `own`, resting on what every part does and on `own`.
        let part = |name, own: &[R]| self.part(name, own, &[rests_on.as_slice(), own].concat());
        let parts: Vec<PrivilegePart> = [
            self.part("Under the IFR", &[], &rests_on),
            part(
                "2D instrument approach operations",
                &[R::InstrumentApproaches2D],
            ),
            part(
                "3D instrument approach operations",
                &[R::InstrumentApproaches3D, R::ThreeDApproachAssessed],
            ),
            part("Azimuth guidance operations", &[R::AzimuthGuidance]),
            part(
                "Course deviation indicator operations",
                &[R::CourseDeviationIndicator],
            ),
            part("Circling approaches", &[R::CirclingApproach]),
            part(
                "Single-pilot operations",
                &[R::SinglePilotIfr, R::SinglePilotOperation],
            ),
        ]
        .into_iter()
        .chain(
            multi_engine
                .map(|(name, check_for)| part(name, &[R::InstrumentProficiencyCheck(check_for)])),
        )
        // Reg 61.395(1), and (2) where the pilot may fly at night.
        .chain((category == AEROPLANE).then(|| {
            self.part(
                "Taking off and landing with a passenger",
                &PASSENGER_BY_DAY,
                &[rests_on.as_slice(), &PASSENGER_BY_DAY, &PASSENGER_AT_NIGHT].concat(),
            )
        }))
        .flatten()
        .collect();
        const KEY: &str = "under-the-ifr";
        let term = term(category_id(category), category.to_string());
        Some(
            Privilege::new(
                PrivilegeId::new(format!("{KEY}|{}", term.id.as_str())),
                "Under the IFR",
                term,
                parts,
            )
            .with_key(KEY),
        )
    }
}

/// The privileges of what is held: "By day under the VFR" for each class of
/// aeroplane the pilot may fly (or the aeroplane category), then "At night
/// under the VFR" for each where night is authorised, then "Under the IFR"
/// for each category of reg 61.015, in its order, with an instrument
/// endorsement. Nothing for the design feature endorsements, which rest on
/// no requirement (reg 61.380(2)), nor for the private instrument rating,
/// which is not checked (#113), nor for categories other than the aeroplane
/// under the VFR, for which no requirement is checked.
///
/// Each lists a class 1 or a class 2 medical certificate, any one of them
/// (regs 61.405(1)(a), 61.410(1)(a)). The privileges are not split by
/// operation, so a commercial operation's need for a class 1 (reg 61.415(1))
/// is not shown here: `medical_cautions` gives it (au-casa#154). Where only the multi-crew pilot licence
/// grants a privilege, in its category, it lists a class 1 alone (reg
/// 61.415(1), (2); au-casa#159): see `Held::medicals_in`. A privilege by day
/// under the VFR lists a class 5 medical self-declaration as well, after those,
/// where a private or recreational pilot licence grants it (au-casa#193): see
/// `Held::class_5_serves`.
pub(super) fn privileges_for(held: &BTreeSet<TermId>) -> Vec<Privilege> {
    let held = Held(with_implied(held));
    let vfr = held.vfr_aircraft();
    let by_day = vfr.iter().filter_map(|aircraft| {
        let multi_engine = *aircraft == VfrAircraft::Class(MULTI_ENGINE);
        let mut medicals = held.medicals_in(AEROPLANE, multi_engine);
        if held.class_5_serves(*aircraft) {
            medicals.push(class_5());
        }
        Some(held.by_day(*aircraft)?.with_medicals(medicals))
    });
    let at_night = vfr.iter().filter_map(|aircraft| {
        Some(
            held.at_night(*aircraft)?
                .with_medicals(held.medicals_in(AEROPLANE, true)),
        )
    });
    let under_the_ifr = CATEGORIES.into_iter().filter_map(|category| {
        Some(
            held.under_the_ifr(category)?
                .with_medicals(held.medicals_in(category, true)),
        )
    });
    by_day.chain(at_night).chain(under_the_ifr).collect()
}

#[cfg(test)]
mod tests {
    use logbook_shared_kernel::RequirementId;
    use rstest::rstest;

    use super::*;
    use crate::logbook::casa;
    use crate::logbook::currency::requirements_for;
    use crate::logbook::ratings_and_endorsements::ratings_and_endorsements;

    /// What is held, from its ids separated by spaces.
    fn held(ids: &str) -> BTreeSet<TermId> {
        ids.split_whitespace().map(TermId::new).collect()
    }

    /// The privileges of what is held whose ids start with `id`, a line for
    /// each, its id, then a line for each part, its name and the ids it
    /// rests on.
    fn shown(ids: &str, id: &str) -> String {
        let mut lines = Vec::new();
        for privilege in privileges_for(&held(ids)) {
            if !privilege.id.as_str().starts_with(id) {
                continue;
            }
            lines.push(privilege.id.as_str().to_owned());
            for part in privilege.parts {
                let rests_on: Vec<&str> = part.rests_on.iter().map(RequirementId::as_str).collect();
                lines.push(format!("  {}: {}", part.name, rests_on.join(" ")));
            }
        }
        lines.join("\n")
    }

    /// What is held in the tests of `requirements_for`, `licence_problems`
    /// and `entry_fields`, each title by its term's id.
    const HELD_IN_THE_TESTS: &[&str] = &[
        "",
        "airline-transport",
        "recreational-aeroplane",
        "private-aeroplane",
        "commercial-aeroplane",
        "multi-crew-aeroplane",
        "air-transport-aeroplane",
        "private-helicopter",
        "recreational-gyroplane",
        "glider",
        "night-vfr-rating",
        "private-aeroplane night-vfr-rating",
        "private-helicopter night-vfr-rating",
        "private-aeroplane single-engine-aeroplane-instrument-endorsement",
        "private-aeroplane instrument-rating",
        "private-aeroplane instrument-rating iap-2d-instrument-endorsement",
        "private-aeroplane instrument-rating single-engine-aeroplane-instrument-endorsement",
        "private-aeroplane instrument-rating night-vfr-rating",
        "air-transport-aeroplane instrument-rating",
        "multi-crew-aeroplane instrument-rating",
        "private-helicopter instrument-rating",
        "private-aeroplane private-helicopter single-engine-helicopter-instrument-endorsement",
        "instrument-rating",
        "instrument-rating single-engine-aeroplane-instrument-endorsement",
        "instrument-rating iap-3d-instrument-endorsement",
        "instrument-rating gyroplane-instrument-endorsement",
        "instrument-rating airship-instrument-endorsement iap-2d-instrument-endorsement",
        "single-engine-aeroplane-instrument-endorsement",
        "multi-engine-aeroplane-instrument-endorsement",
        "single-engine-helicopter-instrument-endorsement",
        "multi-engine-helicopter-instrument-endorsement",
        "powered-lift-aircraft-instrument-endorsement",
        "gyroplane-instrument-endorsement",
        "airship-instrument-endorsement",
        "iap-2d-instrument-endorsement",
        "iap-3d-instrument-endorsement",
        "gyroplane-instrument-endorsement iap-2d-instrument-endorsement",
        "gyroplane-instrument-endorsement iap-3d-instrument-endorsement",
        "single-engine-aeroplane-instrument-endorsement iap-2d-instrument-endorsement",
        "single-engine-aeroplane-instrument-endorsement iap-3d-instrument-endorsement",
        "single-engine-aeroplane-class-rating",
        "multi-engine-aeroplane-class-rating",
        "single-engine-aeroplane-class-rating multi-engine-aeroplane-class-rating",
        "single-engine-helicopter-class-rating",
        "night-vfr-rating multi-engine-aeroplane-class-rating",
        "night-vfr-rating single-engine-aeroplane-class-rating",
        "private-instrument-rating night-vfr-rating",
        "commercial-aeroplane private-aeroplane",
        "private-aeroplane private-helicopter",
        "private-aeroplane private-helicopter multi-engine-aeroplane-class-rating",
        "multi-crew-aeroplane air-transport-aeroplane",
        "multi-crew-aeroplane commercial-aeroplane single-engine-aeroplane-class-rating",
        "multi-crew-aeroplane commercial-aeroplane night-vfr-rating single-engine-aeroplane-class-rating",
        "air-transport-aeroplane night-vfr-rating single-engine-aeroplane-class-rating",
        "flight-instructor-rating",
        "simulator-instructor-rating",
        "flight-examiner-rating",
    ];

    /// The kernel's guarantees (logbook-shared-kernel#66, point 6), for what
    /// the tests hold and for everything CASA lists with an aeroplane
    /// licence: the requirements the parts rest on are those that apply,
    /// every privilege and part rests on something, each privilege's id is
    /// given once, and nothing held gives nothing; and every privilege lists
    /// a class 1 or a class 2 medical certificate (au-casa#155), both unless
    /// the multi-crew pilot licence is held, whose privileges
    /// `a_class_2_serves_a_privilege_only_where_another_licence_grants_it`
    /// settles; and which list a class 5 after those,
    /// `a_class_5_serves_flight_by_day_on_a_private_or_recreational_licence`.
    #[test]
    fn the_kernels_guarantees_hold_for_what_the_tests_hold() {
        let everything: Vec<String> = ratings_and_endorsements()
            .into_iter()
            .map(|term| term.id.as_str().to_owned())
            .chain(["private-aeroplane".to_owned()])
            .collect();
        let everything = everything.join(" ");
        for ids in HELD_IN_THE_TESTS
            .iter()
            .copied()
            .chain([everything.as_str()])
        {
            let held = held(ids);
            let applying: BTreeSet<RequirementId> = requirements_for(&held)
                .into_iter()
                .map(|requirement| requirement.id)
                .collect();
            let privileges = privileges_for(&held);
            let parts = || privileges.iter().flat_map(|privilege| &privilege.parts);
            let rested_on: BTreeSet<RequirementId> =
                parts().flat_map(|part| part.rests_on.clone()).collect();
            assert_eq!(rested_on, applying, "{ids}");
            assert!(
                privileges
                    .iter()
                    .all(|privilege| !privilege.parts.is_empty()),
                "{ids}"
            );
            assert!(parts().all(|part| !part.rests_on.is_empty()), "{ids}");
            let given: BTreeSet<&PrivilegeId> = privileges.iter().map(|p| &p.id).collect();
            assert_eq!(given.len(), privileges.len(), "{ids}");
            for privilege in &privileges {
                let mut medicals = privilege.medicals.clone();
                if medicals.last() == Some(&class_5()) {
                    medicals.pop();
                }
                if ids.contains("multi-crew-aeroplane") {
                    assert!(
                        medicals == any_class() || medicals == class_1_only(),
                        "{ids}"
                    );
                } else {
                    assert_eq!(medicals, any_class(), "{ids}");
                }
            }
        }
        assert!(privileges_for(&BTreeSet::new()).is_empty());
    }

    /// The key groups what a host shows as one privilege (logbook-shared-kernel#74):
    /// privileges with a key share a name, are next to each other, and each
    /// of the three names has a key of its own.
    #[test]
    fn privileges_of_one_name_share_a_key_and_are_next_to_each_other() {
        let everything: Vec<String> = ratings_and_endorsements()
            .into_iter()
            .map(|term| term.id.as_str().to_owned())
            .chain(["private-aeroplane".to_owned()])
            .collect();
        let everything = everything.join(" ");
        let mut keys_by_name = BTreeSet::new();
        for ids in HELD_IN_THE_TESTS
            .iter()
            .copied()
            .chain([everything.as_str()])
        {
            let privileges = privileges_for(&held(ids));
            for (i, privilege) in privileges.iter().enumerate() {
                let key = privilege.key.as_deref().unwrap_or_else(|| panic!("{ids}"));
                assert!(!key.is_empty(), "{ids}");
                keys_by_name.insert((privilege.name.clone(), key.to_owned()));
                for (j, other) in privileges.iter().enumerate() {
                    if other.key.as_deref() == Some(key) {
                        assert_eq!(other.name, privilege.name, "{ids}");
                        if i != j {
                            assert_ne!(other.aircraft, privilege.aircraft, "{ids}");
                        }
                        // Next to each other: nothing of another key between.
                        let between = &privileges[i.min(j)..i.max(j)];
                        assert!(
                            between.iter().all(|p| p.key.as_deref() == Some(key)),
                            "{ids}"
                        );
                    }
                }
            }
        }
        assert_eq!(
            keys_by_name.into_iter().collect::<Vec<_>>(),
            [
                (
                    "At night under the VFR".to_owned(),
                    "at-night-under-the-vfr".to_owned()
                ),
                (
                    "By day under the VFR".to_owned(),
                    "by-day-under-the-vfr".to_owned()
                ),
                ("Under the IFR".to_owned(), "under-the-ifr".to_owned()),
            ]
        );
    }

    /// Per class flown, by day and at night through the night VFR rating
    /// (regs 61.965, 61.970(1) on the single-engine aeroplane and (2) on the
    /// multi-engine one), each part on the class's flight review; a class
    /// rating without a licence on its flight review only.
    #[test]
    fn the_vfr_privileges_are_for_each_class_flown() {
        assert_eq!(
            shown(
                "private-aeroplane multi-engine-aeroplane-class-rating night-vfr-rating",
                ""
            ),
            "by-day-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.395(1)(a) 61.395(1)(b)
by-day-under-the-vfr|multi-engine-aeroplane
  As pilot in command or co-pilot: 61.745|multi-engine-aeroplane
  Taking off and landing with a passenger: 61.745|multi-engine-aeroplane 61.395(1)(a) 61.395(1)(b)
at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane 61.395(2)(a) 61.395(2)(b)
at-night-under-the-vfr|multi-engine-aeroplane
  As pilot in command or co-pilot: 61.745|multi-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(2)
  Taking off and landing with a passenger: 61.745|multi-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(2) 61.395(2)(a) 61.395(2)(b)"
        );
        assert_eq!(
            shown("single-engine-aeroplane-class-rating", ""),
            "by-day-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane"
        );
    }

    /// At night through the instrument rating, each class on the instrument
    /// proficiency check, a multi-engine aeroplane only with its own
    /// endorsement and check; with the night VFR rating too, on that
    /// rating's rules only.
    #[test]
    fn at_night_through_the_instrument_rating() {
        let at_night = |endorsements: &str| {
            let ids = format!("multi-engine-aeroplane-class-rating {endorsements}");
            shown(&ids, "at-night")
        };
        assert_eq!(
            at_night("single-engine-aeroplane-instrument-endorsement"),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.880|aeroplane"
        );
        assert_eq!(
            at_night("multi-engine-aeroplane-instrument-endorsement"),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.880|aeroplane
at-night-under-the-vfr|multi-engine-aeroplane
  As pilot in command or co-pilot: 61.745|multi-engine-aeroplane 61.880|aeroplane 61.880|multi-engine-aeroplane"
        );
        assert_eq!(
            at_night(
                "private-aeroplane multi-engine-aeroplane-instrument-endorsement night-vfr-rating"
            ),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane 61.395(2)(a) 61.395(2)(b)
at-night-under-the-vfr|multi-engine-aeroplane
  As pilot in command or co-pilot: 61.745|multi-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(2)
  Taking off and landing with a passenger: 61.745|multi-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(2) 61.395(2)(a) 61.395(2)(b)"
        );
    }

    /// A route is taken only where its own night requirement applies: the
    /// night VFR rating's rules do not for a class rating held without an
    /// aeroplane licence, so there is no card at night, and with
    /// an aeroplane instrument endorsement the instrument rating's route is
    /// taken instead. The air transport pilot licence's own route comes
    /// first, on the class's flight review and the passenger rules, whatever
    /// rating is held too; a multi-crew pilot licence held with a commercial
    /// one keeps the night VFR rating's route.
    #[test]
    fn at_night_through_a_route_that_applies() {
        let at_night = |ids: &str| shown(ids, "at-night");
        assert_eq!(
            at_night("night-vfr-rating single-engine-aeroplane-class-rating"),
            ""
        );
        assert_eq!(
            at_night("night-vfr-rating multi-engine-aeroplane-class-rating"),
            ""
        );
        assert_eq!(
            at_night(
                "night-vfr-rating single-engine-aeroplane-class-rating \
                 single-engine-aeroplane-instrument-endorsement"
            ),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.880|aeroplane"
        );
        assert_eq!(
            at_night(
                "air-transport-aeroplane multi-engine-aeroplane-class-rating night-vfr-rating \
                 instrument-rating multi-engine-aeroplane-instrument-endorsement"
            ),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.395(2)(a) 61.395(2)(b)
at-night-under-the-vfr|multi-engine-aeroplane
  As pilot in command or co-pilot: 61.745|multi-engine-aeroplane
  Taking off and landing with a passenger: 61.745|multi-engine-aeroplane 61.395(2)(a) 61.395(2)(b)"
        );
        assert_eq!(
            at_night(
                "multi-crew-aeroplane commercial-aeroplane night-vfr-rating \
                 single-engine-aeroplane-class-rating"
            ),
            "at-night-under-the-vfr|single-engine-aeroplane
  As pilot in command or co-pilot: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane 61.395(2)(a) 61.395(2)(b)"
        );
    }

    /// With no aeroplane class rating, an aeroplane licence's privileges are
    /// for the aeroplane category, with only the parts that rest on
    /// something; the first part is "As co-pilot" where the multi-crew pilot
    /// licence is the only aeroplane licence, which with the air transport
    /// pilot licence authorises flight at night (reg 61.375(8)).
    #[test]
    fn a_licence_without_a_class_rating_and_the_multi_crew_licence() {
        assert_eq!(
            shown("private-aeroplane night-vfr-rating", ""),
            "by-day-under-the-vfr|aeroplane
  Taking off and landing with a passenger: 61.395(1)(a) 61.395(1)(b)
at-night-under-the-vfr|aeroplane
  As pilot in command or co-pilot: 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane
  Taking off and landing with a passenger: 61.965(a)(i) 61.965(a)(ii) 61.970(1)|aeroplane 61.395(2)(a) 61.395(2)(b)"
        );
        assert_eq!(
            shown("multi-crew-aeroplane single-engine-aeroplane-class-rating", "at-night"),
            "at-night-under-the-vfr|single-engine-aeroplane
  As co-pilot: 61.745|single-engine-aeroplane
  Taking off and landing with a passenger: 61.745|single-engine-aeroplane 61.395(2)(a) 61.395(2)(b)"
        );
        assert!(shown(
            "multi-crew-aeroplane air-transport-aeroplane single-engine-aeroplane-class-rating",
            ""
        )
        .contains("As pilot in command or co-pilot"));
    }

    /// A class 2 serves a privilege only where a licence other than the
    /// multi-crew pilot licence grants it, in the privilege's category (regs
    /// 61.405, 61.410, 61.415; au-casa#159): the recreational pilot licence
    /// grants none of those at night, under the IFR or in a multi-engine
    /// aeroplane (regs 61.460, 61.975(1)(a), 61.885(1)(a)).
    #[rstest]
    #[case::only_the_multi_crew_licence("multi-crew-aeroplane", "by-day", false)]
    #[case::only_the_multi_crew_licence_at_night("multi-crew-aeroplane", "at-night", false)]
    #[case::with_an_instrument_rating("multi-crew-aeroplane instrument-rating", "", false)]
    #[case::with_a_commercial_licence("multi-crew-aeroplane commercial-aeroplane", "", true)]
    #[case::with_an_air_transport_licence("multi-crew-aeroplane air-transport-aeroplane", "", true)]
    #[case::with_a_private_helicopter_licence_by_day(
        "multi-crew-aeroplane private-helicopter",
        "by-day",
        false
    )]
    #[case::with_a_recreational_licence_by_day(
        "multi-crew-aeroplane recreational-aeroplane",
        "by-day",
        true
    )]
    #[case::with_a_recreational_licence_at_night(
        "multi-crew-aeroplane recreational-aeroplane",
        "at-night",
        false
    )]
    #[case::with_a_recreational_licence_in_a_multi_engine_aeroplane(
        "multi-crew-aeroplane recreational-aeroplane multi-engine-aeroplane-class-rating",
        "by-day-under-the-vfr|multi-engine",
        false
    )]
    fn a_class_2_serves_a_privilege_only_where_another_licence_grants_it(
        #[case] ids: &str,
        #[case] id_start: &str,
        #[case] class_2_serves: bool,
    ) {
        let privileges = privileges_for(&held(ids));
        let class_2 = (casa(), TermId::new("class-2-medical-certificate"));
        let class_1 = (casa(), TermId::new("class-1-medical-certificate"));
        let mut seen = 0;
        for privilege in privileges
            .iter()
            .filter(|privilege| privilege.id.as_str().starts_with(id_start))
        {
            seen += 1;
            assert!(privilege.medicals.contains(&class_1), "{ids}");
            assert_eq!(
                privilege.medicals.contains(&class_2),
                class_2_serves,
                "{ids} {}",
                privilege.id.as_str()
            );
        }
        assert_ne!(seen, 0, "{ids}");
    }

    /// A class 5 serves only flight by day under the VFR, on a private or
    /// recreational pilot licence that is itself held in the aeroplane category
    /// (CASA EX01/24, ss 25, 26 and 28; au-casa#193), the recreational one in
    /// no multi-engine aeroplane (reg 61.460). Each privilege is listed that a
    /// class 5 serves, of what is held with a way to fly at night and under the
    /// IFR in every category.
    #[rstest]
    #[case::private("private-aeroplane", true, true)]
    #[case::recreational("recreational-aeroplane", true, false)]
    #[case::commercial_alone("commercial-aeroplane", false, false)]
    #[case::air_transport_alone("air-transport-aeroplane", false, false)]
    #[case::multi_crew_alone("multi-crew-aeroplane", false, false)]
    #[case::commercial_and_private("commercial-aeroplane private-aeroplane", true, true)]
    #[case::multi_crew_and_private("multi-crew-aeroplane private-aeroplane", true, true)]
    #[case::commercial_and_recreational("commercial-aeroplane recreational-aeroplane", true, false)]
    #[case::private_in_another_category(
        "commercial-aeroplane private-helicopter recreational-gyroplane",
        false,
        false
    )]
    #[case::no_licence("", false, false)]
    fn a_class_5_serves_flight_by_day_on_a_private_or_recreational_licence(
        #[case] licences: &str,
        #[case] single_engine: bool,
        #[case] multi_engine: bool,
    ) {
        let ids = format!(
            "{licences} multi-engine-aeroplane-class-rating night-vfr-rating instrument-rating \
             multi-engine-aeroplane-instrument-endorsement \
             multi-engine-helicopter-instrument-endorsement \
             powered-lift-aircraft-instrument-endorsement gyroplane-instrument-endorsement \
             airship-instrument-endorsement"
        );
        let privileges = privileges_for(&held(&ids));
        for id in [
            "at-night-under-the-vfr|multi-engine-aeroplane",
            "under-the-ifr|aeroplane",
            "under-the-ifr|helicopter",
            "under-the-ifr|powered-lift",
            "under-the-ifr|gyroplane",
            "under-the-ifr|airship",
        ] {
            assert!(privileges.iter().any(|p| p.id.as_str() == id), "{id}");
        }
        let served: Vec<&str> = privileges
            .iter()
            .filter(|privilege| privilege.medicals.contains(&class_5()))
            .map(|privilege| privilege.id.as_str())
            .collect();
        let expected: Vec<&str> = [
            (
                single_engine,
                "by-day-under-the-vfr|single-engine-aeroplane",
            ),
            (multi_engine, "by-day-under-the-vfr|multi-engine-aeroplane"),
        ]
        .into_iter()
        .filter_map(|(serves, id)| serves.then_some(id))
        .collect();
        assert_eq!(served, expected);
        // Last, as `medicals` lists it.
        for privilege in &privileges {
            let (_, before) = privilege.medicals.split_last().unwrap();
            assert!(!before.contains(&class_5()), "{:?}", privilege.id);
        }
        // With no class rating, for the aeroplane category.
        let privileges = privileges_for(&held(&format!("{licences} night-vfr-rating")));
        let served: Vec<&str> = privileges
            .iter()
            .filter(|privilege| privilege.medicals.contains(&class_5()))
            .map(|privilege| privilege.id.as_str())
            .collect();
        let expected: &[&str] = if single_engine {
            assert!(privileges
                .iter()
                .any(|p| p.id.as_str() == "at-night-under-the-vfr|aeroplane"));
            &["by-day-under-the-vfr|aeroplane"]
        } else {
            &[]
        };
        assert_eq!(served, expected);
    }

    /// Each operation under the IFR is a part, on what every part rests on
    /// and its own requirements; a helicopter's has no passenger part, as reg
    /// 61.395 is checked in aeroplanes only.
    #[test]
    fn under_the_ifr_each_operation_is_a_part() {
        let ids = "private-aeroplane multi-engine-aeroplane-instrument-endorsement \
                   iap-3d-instrument-endorsement multi-engine-helicopter-instrument-endorsement";
        let every = |category: &str| format!("61.870(2) 61.870(3)|{category} 61.880|{category}");
        let parts = |category: &str| {
            format!(
                "under-the-ifr|{category}
  Under the IFR: {every}
  2D instrument approach operations: {every} 61.870(4)
  3D instrument approach operations: {every} 61.870(5) 61.900(2)
  Azimuth guidance operations: {every} 61.870(6)
  Course deviation indicator operations: {every} 61.870(7)
  Circling approaches: {every} 61.860(3)
  Single-pilot operations: {every} 61.875 61.860(2)
  In a multi-engine {category}: {every} 61.880|multi-engine-{category}",
                every = every(category)
            )
        };
        assert_eq!(
            shown(ids, "under-the-ifr"),
            format!(
                "{}
  Taking off and landing with a passenger: {} 61.395(1)(a) 61.395(1)(b) 61.395(2)(a) 61.395(2)(b)
{}",
                parts("aeroplane"),
                every("aeroplane"),
                parts("helicopter")
            )
        );
    }
}
