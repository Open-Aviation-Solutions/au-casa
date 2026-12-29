// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The titles of licence CASA issues, and the minimum ages it sets, for
//! logbook-shared-kernel's [`LicensingAuthority`](logbook_shared_kernel::LicensingAuthority).
//!
//! Annex 1's titles come from [`part61_term`], each under its Part 61 name;
//! the pairs Annex 1 has no title for are the [`NationalTitle`]s, each with
//! its licence's minimum age.
//!
//! Each title has a stable id, which a host may keep, so once released one
//! does not change: the licence's name and the category rating's joined by
//! `-`, or the licence's alone for the glider pilot licence, which has no
//! category rating (`glider`). The five national titles' ids are
//! pilot-logbook's stored licence and category pair joined
//! (`recreational-aeroplane`, `private-gyroplane`). Annex 1's follow Part 61's
//! names (`air-transport-aeroplane`, where pilot-logbook stores
//! `airline-transport`) and are not stored by pilot-logbook, which stores the
//! kernel's `LicenceTitle`. A pair belongs to one licence and one category
//! rating, so no two titles share an id.

use std::collections::BTreeSet;

use icao_shared_kernel::{
    AirlineTransportCategory, LicenceTitle, MinimumAges, PrivateOrCommercialCategory,
};
use logbook_shared_kernel::{LicenceTitleId, LicenceTitleTerm, Term, TermId};

use super::category_id;
use crate::aircraft::AircraftCategory;
use crate::licence::{part61_term, FlightCrewLicence, NationalTitle, Part61Term};

/// Every title of licence CASA issues, Annex 1's and the national ones alike,
/// each under its Part 61 name, in the order a pilot looks for them
/// ([`place`]; au-casa#198).
pub(crate) fn licence_titles() -> Vec<LicenceTitleTerm> {
    let annex_1 = ANNEX_1_TITLES.into_iter().filter_map(|title| {
        part61_term(title).map(|part61| {
            let term = term(part61);
            (place(part61), LicenceTitleTerm::Annex1 { title, term })
        })
    });
    let national = NATIONAL_TITLES.into_iter().map(|title| {
        let part61 = title.part61_term();
        let title = LicenceTitleTerm::National {
            term: term(part61),
            minimum_age: title.minimum_age(),
        };
        (place(part61), title)
    });
    let mut titles: Vec<_> = annex_1.chain(national).collect();
    titles.sort_by_key(|(place, _)| *place);
    titles.into_iter().map(|(_, title)| title).collect()
}

/// A title's place in [`licence_titles`]: by its category, aeroplane first and
/// the glider pilot licence, which has none, last; and in each category by
/// its licence, from the recreational to the air transport pilot licence.
fn place(part61: Part61Term) -> (u8, u8) {
    // Exhaustive, so a category or a licence added here is a decision.
    let category = match part61.category_rating {
        Some(AircraftCategory::Aeroplane) => 0,
        Some(AircraftCategory::Helicopter) => 1,
        Some(AircraftCategory::Gyroplane) => 2,
        Some(AircraftCategory::PoweredLift) => 3,
        Some(AircraftCategory::Airship) => 4,
        // No title is in this category: a sailplane is flown on the glider
        // pilot licence, which has no category rating.
        Some(AircraftCategory::RegisteredSailplane) | None => 5,
    };
    let licence = match part61.licence {
        FlightCrewLicence::Recreational => 0,
        FlightCrewLicence::Private => 1,
        FlightCrewLicence::Commercial => 2,
        FlightCrewLicence::MultiCrew => 3,
        FlightCrewLicence::AirTransport => 4,
        FlightCrewLicence::Glider => 5,
    };
    (category, licence)
}

/// Whether `held` holds a pilot licence with the category rating for
/// `category`: a title of licence, by its id, of a pilot licence (reg
/// 61.010, which the glider pilot licence is not) whose category rating it
/// is.
pub(crate) fn holds_pilot_licence_in(held: &BTreeSet<TermId>, category: AircraftCategory) -> bool {
    !pilot_licences_in(held, category).is_empty()
}

/// Whether `held` holds a pilot licence (reg 61.010, which the glider pilot
/// licence is not), whatever its category rating: its title, by its id.
pub(crate) fn holds_pilot_licence(held: &BTreeSet<TermId>) -> bool {
    titles_with_part61_terms()
        .into_iter()
        .any(|(_, part61)| part61.licence.is_pilot_licence() && held.contains(&term(part61).id))
}

/// The pilot licences (reg 61.010) of the titles in `held`, by their ids,
/// with the category rating for `category`.
pub(crate) fn pilot_licences_in(
    held: &BTreeSet<TermId>,
    category: AircraftCategory,
) -> Vec<FlightCrewLicence> {
    let annex_1 = ANNEX_1_TITLES.into_iter().filter_map(part61_term);
    let national = NATIONAL_TITLES.into_iter().map(NationalTitle::part61_term);
    annex_1
        .chain(national)
        .filter(|part61| {
            part61.licence.is_pilot_licence()
                && part61.category_rating == Some(category)
                && held.contains(&term(*part61).id)
        })
        .map(|part61| part61.licence)
        .collect()
}

/// Every title of the kernel and of CASA's own, each with its Part 61 term,
/// to look one up: Annex 1's in its order and then the national titles, not
/// the order of [`licence_titles`].
pub(super) fn titles_with_part61_terms() -> Vec<(LicenceTitleId, Part61Term)> {
    let annex_1 = ANNEX_1_TITLES.into_iter().filter_map(|title| {
        part61_term(title).map(|part61| (LicenceTitleId::Annex1(title), part61))
    });
    let national = NATIONAL_TITLES.into_iter().map(|title| {
        let part61 = title.part61_term();
        (LicenceTitleId::National(term(part61).id), part61)
    });
    annex_1.chain(national).collect()
}

/// The title of `licence` with the category rating for `category`, by its
/// id in [`licence_titles`]; `None` when CASA issues no such title (a
/// recreational pilot licence for a powered-lift aircraft, say).
pub(crate) fn title_of(
    licence: FlightCrewLicence,
    category: AircraftCategory,
) -> Option<LicenceTitleId> {
    titles_with_part61_terms()
        .into_iter()
        .find(|(_, part61)| part61.licence == licence && part61.category_rating == Some(category))
        .map(|(id, _)| id)
}

/// The ids `titles` are held under with the ratings and endorsements, as
/// `requirements_for` reads them: each title's term id.
pub(crate) fn held_term_ids(titles: &[LicenceTitleId]) -> Vec<TermId> {
    let all = titles_with_part61_terms();
    titles
        .iter()
        .filter_map(|held| all.iter().find(|(id, _)| id == held))
        .map(|(_, part61)| term(*part61).id)
        .collect()
}

/// Those of `titles` that are a pilot licence (reg 61.010) with a category
/// rating, each with its Part 61 term, in the order given, but for the
/// multi-crew pilot licence: its holder holds a multi-crew aeroplane type
/// rating (reg 61.655(2)(e)) and it is for work as co-pilot in aircraft that
/// need a type rating (regs 61.635 and 61.375(5)(a)), so a class rating is
/// not looked for.
pub(crate) fn pilot_licences_with_category(
    titles: &[LicenceTitleId],
) -> Vec<(LicenceTitleId, Part61Term)> {
    let all = titles_with_part61_terms();
    titles
        .iter()
        .filter_map(|held| all.iter().find(|(id, _)| id == held).cloned())
        .filter(|(_, part61)| {
            part61.licence.is_pilot_licence()
                && part61.licence != FlightCrewLicence::MultiCrew
                && part61.category_rating.is_some()
        })
        .collect()
}

/// CASA's minimum ages for Annex 1's titles: Annex 1's own. Private 17 (reg
/// 61.515(1)), commercial 18 (reg 61.580(1)), multi-crew 18 (reg 61.655(1)),
/// air transport 21 (reg 61.700(1)) and glider 16 (reg 61.1540(1)). The free
/// balloon's is Annex 1's 16, unused: CASA issues no free balloon licence.
pub(crate) fn minimum_ages() -> MinimumAges {
    MinimumAges::default()
}

/// Every title of the kernel, in Annex 1's order.
const ANNEX_1_TITLES: [LicenceTitle; 14] = {
    use LicenceTitle as T;
    type Pc = PrivateOrCommercialCategory;
    type At = AirlineTransportCategory;
    [
        T::Private(Pc::Aeroplane),
        T::Private(Pc::Airship),
        T::Private(Pc::Helicopter),
        T::Private(Pc::PoweredLift),
        T::Commercial(Pc::Aeroplane),
        T::Commercial(Pc::Airship),
        T::Commercial(Pc::Helicopter),
        T::Commercial(Pc::PoweredLift),
        T::MultiCrew,
        T::AirlineTransport(At::Aeroplane),
        T::AirlineTransport(At::Helicopter),
        T::AirlineTransport(At::PoweredLift),
        T::Glider,
        T::FreeBalloon,
    ]
};

/// Every national title, in the order `NationalTitle` declares them.
const NATIONAL_TITLES: [NationalTitle; 5] = [
    NationalTitle::CommercialGyroplane,
    NationalTitle::PrivateGyroplane,
    NationalTitle::RecreationalAeroplane,
    NationalTitle::RecreationalHelicopter,
    NationalTitle::RecreationalGyroplane,
];

/// A title's term: its id, and its Part 61 name.
fn term(part61: Part61Term) -> Term {
    Term {
        id: TermId::new(id(part61)),
        name: part61.to_string(),
    }
}

/// The licence's stored name and the category rating's, joined by `-`.
fn id(part61: Part61Term) -> String {
    let licence = licence_id(part61.licence);
    match part61.category_rating {
        Some(category) => format!("{licence}-{}", category_id(category)),
        None => licence.to_owned(),
    }
}

/// A licence's name in an id: Part 61's (`air-transport`, where the kernel
/// says airline transport). For the recreational, private and commercial
/// pilot licences it is also pilot-logbook's stored spelling.
fn licence_id(licence: FlightCrewLicence) -> &'static str {
    match licence {
        FlightCrewLicence::AirTransport => "air-transport",
        FlightCrewLicence::Commercial => "commercial",
        FlightCrewLicence::MultiCrew => "multi-crew",
        FlightCrewLicence::Private => "private",
        FlightCrewLicence::Recreational => "recreational",
        FlightCrewLicence::Glider => "glider",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A title's place in [`ANNEX_1_TITLES`]. Exhaustive, with no wildcard,
    /// so a title the kernel adds does not compile until it is listed.
    fn annex_1_position(title: LicenceTitle) -> usize {
        use LicenceTitle as T;
        type Pc = PrivateOrCommercialCategory;
        type At = AirlineTransportCategory;
        match title {
            T::Private(Pc::Aeroplane) => 0,
            T::Private(Pc::Airship) => 1,
            T::Private(Pc::Helicopter) => 2,
            T::Private(Pc::PoweredLift) => 3,
            T::Commercial(Pc::Aeroplane) => 4,
            T::Commercial(Pc::Airship) => 5,
            T::Commercial(Pc::Helicopter) => 6,
            T::Commercial(Pc::PoweredLift) => 7,
            T::MultiCrew => 8,
            T::AirlineTransport(At::Aeroplane) => 9,
            T::AirlineTransport(At::Helicopter) => 10,
            T::AirlineTransport(At::PoweredLift) => 11,
            T::Glider => 12,
            T::FreeBalloon => 13,
        }
    }

    /// A national title's place in [`NATIONAL_TITLES`], exhaustive as above.
    fn national_position(title: NationalTitle) -> usize {
        match title {
            NationalTitle::CommercialGyroplane => 0,
            NationalTitle::PrivateGyroplane => 1,
            NationalTitle::RecreationalAeroplane => 2,
            NationalTitle::RecreationalHelicopter => 3,
            NationalTitle::RecreationalGyroplane => 4,
        }
    }

    #[test]
    fn the_lists_hold_every_title_where_the_matches_say() {
        for (at, title) in ANNEX_1_TITLES.into_iter().enumerate() {
            assert_eq!(annex_1_position(title), at);
        }
        for (at, title) in NATIONAL_TITLES.into_iter().enumerate() {
            assert_eq!(national_position(title), at);
        }
    }
}
