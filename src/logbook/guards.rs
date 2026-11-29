// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The classification guards CASA's checks share.
//!
//! An entry's aircraft is classified by [`classify`], as pilot-logbook
//! classified it: from the table's description of its type designator (the
//! flight's aircraft, or the type a session's device represented) or, for a
//! designator the table does not catalogue, from the description the entry
//! carries, with the characteristics the entry records (a flight's, or those
//! of the configuration a session's device represented). Where a guard
//! *requires* a category, an entry with neither does not have it: a currency
//! claim needs positive evidence, and "the type could not be described" is
//! not evidence that it was an aeroplane.

use aircraft_type_descriptions::DesignatorTable;
use logbook_shared_kernel::{AircraftDescription, Entry, Subject};

use crate::aircraft::{classify, AircraftCategory, AircraftClassRating};

/// The category and class of the aircraft the entry was flown in, or of
/// the type its session represented, from the type's description (the
/// table's, else the entry's) and the entry's characteristics (a session's
/// are those of the configuration its device represented); `None` when
/// neither has a description, or a session's type was not recorded.
fn classified(entry: &Entry) -> Option<(AircraftCategory, Option<AircraftClassRating>)> {
    let (designator, description, characteristics) = match entry.subject() {
        Subject::Flight {
            aircraft,
            description,
            characteristics,
            ..
        } => (&aircraft.aircraft_type, *description, characteristics),
        Subject::Session { simulated, .. } => {
            let simulated = simulated.as_ref()?;
            (
                &simulated.aircraft_type,
                simulated.description,
                &simulated.characteristics,
            )
        }
    };
    let description = tabled(designator.as_str()).or(description)?;
    Some(classify(description, characteristics))
}

/// The table's description of a type designator.
pub(crate) fn tabled(designator: &str) -> Option<AircraftDescription> {
    DesignatorTable::packaged()
        .lookup(designator)
        .map(|facts| facts.description)
}

/// The category the type is *known* to be of (reg 61.015, or reg 61.007(2)
/// for a registered sailplane); `None` when it is not known.
pub(crate) fn category_of(entry: &Entry) -> Option<AircraftCategory> {
    classified(entry).map(|(category, _)| category)
}

/// Whether the type is *known* to be of this category (reg 61.015, or reg
/// 61.007(2) for a registered sailplane).
pub(crate) fn is_category(entry: &Entry, category: AircraftCategory) -> bool {
    category_of(entry) == Some(category)
}

/// Whether the entry is a flight in an aircraft *known* to be of this
/// category: a session does not count, as it is not in an aircraft (for a
/// regulation that says "in an aircraft of that category" and names no
/// flight simulator, as reg 61.965(a) does).
pub(crate) fn is_aircraft_of_category(entry: &Entry, category: AircraftCategory) -> bool {
    matches!(entry.subject(), Subject::Flight { .. }) && is_category(entry, category)
}

/// The class the type is *known* to be of (reg 61.020); `None` when it is not
/// known, or the category is known but has no class: reg 61.020 lists no
/// multi-engine helicopter or gyroplane class.
pub(crate) fn class_of(entry: &Entry) -> Option<AircraftClassRating> {
    classified(entry).and_then(|(_, class)| class)
}

/// Whether the type is *known* to be of this class (reg 61.020), as
/// [`class_of`] has it.
pub(crate) fn is_class_rating(entry: &Entry, class_rating: AircraftClassRating) -> bool {
    class_of(entry) == Some(class_rating)
}

/// Whether the type is *known* to be a multi-engine helicopter (reg
/// 61.880(2)(b)), which Part 61 does not define: a helicopter with 2 or
/// more engines. Reg 61.020 has a class for single-engine helicopters only,
/// and [`classify`] puts every other helicopter in none, so it is a
/// helicopter outside that class.
pub(crate) fn is_multi_engine_helicopter(entry: &Entry) -> bool {
    classified(entry).is_some_and(|(category, class)| {
        category == AircraftCategory::Helicopter
            && class != Some(AircraftClassRating::SingleEngineHelicopter)
    })
}

#[cfg(test)]
mod tests {
    use aircraft_type_descriptions::{AirframeKind, EngineType};
    use logbook_shared_kernel::Subject;
    use time::macros::date;

    use super::*;
    use crate::logbook::test_support::{aeroplane, entry, unclassified};

    const ON: time::Date = date!(2024 - 08 - 20);

    /// The parts, with `description` as the flight's description.
    fn describing(
        mut parts: logbook_shared_kernel::EntryParts,
        with: Option<AircraftDescription>,
    ) -> Entry {
        if let Subject::Flight { description, .. } = &mut parts.subject {
            *description = with;
        }
        entry(parts)
    }

    fn helicopter() -> Option<AircraftDescription> {
        Some(AircraftDescription::new(
            AirframeKind::Helicopter,
            1,
            EngineType::Piston,
        ))
    }

    #[test]
    fn with_no_description_the_tables_description_of_the_designator_is_used() {
        let entry = describing(aeroplane("a", ON), None);
        assert!(is_category(&entry, AircraftCategory::Aeroplane));
    }

    #[test]
    fn the_tables_description_is_used_over_the_entrys() {
        // A C172, which the table catalogues, described as a helicopter.
        let entry = describing(aeroplane("a", ON), helicopter());
        assert!(is_category(&entry, AircraftCategory::Aeroplane));
        assert!(!is_category(&entry, AircraftCategory::Helicopter));
    }

    #[test]
    fn for_an_uncatalogued_designator_the_entrys_description_is_used() {
        let entry = describing(unclassified("a", ON), helicopter());
        assert!(is_category(&entry, AircraftCategory::Helicopter));
        assert!(!is_category(&entry, AircraftCategory::Aeroplane));
    }
}
