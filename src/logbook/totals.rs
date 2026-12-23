// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! CASA's own totals, each a kernel [`Total`] over a [`Measure`] of its
//! own. The totals the kernel's common part answers alone (the hours by
//! capacity, by day and night, instrument time) are not CASA's, and are
//! not here.

use icao_shared_kernel::{Capacity, FlightDuration};
use logbook_shared_kernel::{
    run, AuthorityTotal, DateRange, Entry, EntryAccumulator, Logbook, Measure, Subject, TermId,
    Total,
};
use time::Date;

use crate::aircraft::{AircraftCategory, AircraftClassRating};
use crate::logbook::guards::{is_aircraft_of_category, is_category, is_class_rating};
use crate::logbook::{category_id, class_id, information, Casa};

/// An entry's flight time, in minutes, when `counts`; otherwise none.
fn flight_time_if(entry: &Entry, counts: bool) -> u64 {
    if counts {
        entry.flight_time().total_minutes().unsigned_abs()
    } else {
        0
    }
}

/// The flight time of an entry known to be in an aeroplane (reg 61.015):
/// an unknown type is not counted, as the checks' guards have it.
struct Aeroplane;
impl Measure for Aeroplane {
    fn measure(entry: &Entry) -> u64 {
        flight_time_if(entry, is_category(entry, AircraftCategory::Aeroplane))
    }
}

/// The same, for a single-engine aeroplane (reg 61.020).
struct SingleEngineAeroplane;
impl Measure for SingleEngineAeroplane {
    fn measure(entry: &Entry) -> u64 {
        flight_time_if(
            entry,
            is_class_rating(entry, AircraftClassRating::SingleEngineAeroplane),
        )
    }
}

/// The same, for a multi-engine aeroplane (reg 61.020).
struct MultiEngineAeroplane;
impl Measure for MultiEngineAeroplane {
    fn measure(entry: &Entry) -> u64 {
        flight_time_if(
            entry,
            is_class_rating(entry, AircraftClassRating::MultiEngineAeroplane),
        )
    }
}

/// The same, for a registered sailplane (reg 61.007(2)).
struct RegisteredSailplane;
impl Measure for RegisteredSailplane {
    fn measure(entry: &Entry) -> u64 {
        flight_time_if(
            entry,
            is_category(entry, AircraftCategory::RegisteredSailplane),
        )
    }
}

/// A session's time: "time spent in a flight simulation training device
/// during which a pilot is performing the duties of a pilot" (reg 61.010,
/// *simulated flight time*). Only a session in an approved flight
/// simulation training device reaches a total, since `counts` refuses the
/// rest.
struct SimulatedFlightTime;
impl Measure for SimulatedFlightTime {
    fn measure(entry: &Entry) -> u64 {
        flight_time_if(entry, matches!(entry.subject(), Subject::Session { .. }))
    }
}

/// A flight's time when the pilot was "the sole occupant of the aircraft"
/// (reg 61.010, *solo*). Whatever the entry's capacity: no rule here makes
/// solo count as pilot in command, or the reverse.
struct SoloFlightTime;
impl Measure for SoloFlightTime {
    fn measure(entry: &Entry) -> u64 {
        let solo = matches!(
            entry.subject(),
            Subject::Flight {
                sole_occupant: true,
                ..
            }
        );
        flight_time_if(entry, solo)
    }
}

/// A flight's time when it was a "cross-country flight" (reg 61.010), as
/// CASA's information on it answers: "cross-country flight time means
/// flight time accrued during a cross-country flight". An unanswered flight
/// is not one, and a session's answer, to a question that does not apply to
/// it, is not read. Whatever the entry's capacity, as solo flight time is.
struct CrossCountryFlightTime;
impl Measure for CrossCountryFlightTime {
    fn measure(entry: &Entry) -> u64 {
        let cross_country = information(entry)
            .is_some_and(|information| information.cross_country_flight == Some(true));
        flight_time_if(entry, cross_country)
    }
}

/// CASA's totals of the entries dated in `range`, through the kernel's
/// `run`, so over the entries `Casa::counts` lets through: aeroplane time,
/// then single-engine and multi-engine aeroplane time, registered
/// sailplane time, simulated flight time, solo flight time and
/// cross-country flight time. A category's
/// or a class's total has its id, and each class is part of aeroplane time.
///
/// A session counts towards the category and class of the type its device
/// represented, with the characteristics recorded for the configuration it
/// represented, as pilot-logbook counted it, as well as towards simulated
/// flight time.
pub(super) fn totals(casa: &Casa, logbook: &Logbook, range: DateRange) -> Vec<AuthorityTotal> {
    let mut aeroplane = Total::<Aeroplane>::new(range);
    let mut single_engine = Total::<SingleEngineAeroplane>::new(range);
    let mut multi_engine = Total::<MultiEngineAeroplane>::new(range);
    let mut sailplane = Total::<RegisteredSailplane>::new(range);
    let mut simulated = Total::<SimulatedFlightTime>::new(range);
    let mut solo = Total::<SoloFlightTime>::new(range);
    let mut cross_country = Total::<CrossCountryFlightTime>::new(range);
    run(
        casa,
        &logbook.entries,
        &mut [
            &mut aeroplane as &mut dyn EntryAccumulator,
            &mut single_engine,
            &mut multi_engine,
            &mut sailplane,
            &mut simulated,
            &mut solo,
            &mut cross_country,
        ],
    );
    let aeroplane_id = category_id(AircraftCategory::Aeroplane);
    let class = |class| (class_id(class), Some(aeroplane_id));
    [
        ((aeroplane_id, None), "Aeroplane", aeroplane.total()),
        (
            class(AircraftClassRating::SingleEngineAeroplane),
            "Single-engine aeroplane",
            single_engine.total(),
        ),
        (
            class(AircraftClassRating::MultiEngineAeroplane),
            "Multi-engine aeroplane",
            multi_engine.total(),
        ),
        (
            (category_id(AircraftCategory::RegisteredSailplane), None),
            "Registered sailplane",
            sailplane.total(),
        ),
        (
            ("simulated-flight-time", None),
            "Simulated flight time",
            simulated.total(),
        ),
        (("solo-flight-time", None), "Solo flight time", solo.total()),
        (
            ("cross-country-flight-time", None),
            "Cross-country flight time",
            cross_country.total(),
        ),
    ]
    .into_iter()
    .map(|((id, part_of), name, minutes)| AuthorityTotal {
        id: TermId::new(id),
        name: name.to_owned(),
        time: duration(minutes),
        part_of: part_of.map(TermId::new),
    })
    .collect()
}

/// The solo flight time of the entries dated in `range`, as [`totals`] counts
/// it, for the limit of reg 61.115(1)(b).
pub(super) fn solo_flight_time(casa: &Casa, logbook: &Logbook, range: DateRange) -> FlightDuration {
    let mut solo = Total::<SoloFlightTime>::new(range);
    run(
        casa,
        &logbook.entries,
        &mut [&mut solo as &mut dyn EntryAccumulator],
    );
    duration(solo.total())
}

/// A flight's time in an aeroplane, as pilot (reg 61.080), of a person who
/// holds no pilot licence. That is every capacity an entry records but two,
/// which such a person cannot have. Pilot in command under supervision is only
/// for one who "holds a pilot licence" (reg 61.095(1)(a)). Co-pilot is only in
/// an aircraft that "must be flown with a flight crew of at least 2 pilots"
/// (reg 61.085), and reg 61.112(1) authorises them to pilot an aircraft only
/// in flight training, on a flight test or solo under supervision. A session is
/// not flight time, and is not counted.
struct AeroplaneFlight;
impl Measure for AeroplaneFlight {
    fn measure(entry: &Entry) -> u64 {
        let counts = is_aircraft_of_category(entry, AircraftCategory::Aeroplane)
            && !matches!(
                entry.capacity(),
                Capacity::CoPilot | Capacity::PilotInCommandUnderSupervision
            );
        flight_time_if(entry, counts)
    }
}

/// The part of [`AeroplaneFlight`] that is "dual flight" (reg 61.010).
struct AeroplaneDualFlight;
impl Measure for AeroplaneDualFlight {
    fn measure(entry: &Entry) -> u64 {
        if entry.capacity() == Capacity::DualInstruction {
            AeroplaneFlight::measure(entry)
        } else {
            0
        }
    }
}

/// The part of [`AeroplaneFlight`] that is [`SoloFlightTime`].
struct AeroplaneSoloFlight;
impl Measure for AeroplaneSoloFlight {
    fn measure(entry: &Entry) -> u64 {
        SoloFlightTime::measure(entry).min(AeroplaneFlight::measure(entry))
    }
}

/// Flight time in aeroplanes of a person who holds no pilot licence, for reg
/// 61.475(2)(d).
pub(super) struct AeroplaneFlightTime {
    pub as_pilot: FlightDuration,
    /// Part of `as_pilot`.
    pub dual: FlightDuration,
    /// Part of `as_pilot`, and none of it `dual`.
    pub solo: FlightDuration,
}

/// The flight time in aeroplanes of the entries dated up to `until`.
pub(super) fn aeroplane_flight_time(
    casa: &Casa,
    logbook: &Logbook,
    until: Date,
) -> AeroplaneFlightTime {
    let range = DateRange {
        from: None,
        until: Some(until),
    };
    let mut as_pilot = Total::<AeroplaneFlight>::new(range);
    let mut dual = Total::<AeroplaneDualFlight>::new(range);
    let mut solo = Total::<AeroplaneSoloFlight>::new(range);
    run(
        casa,
        &logbook.entries,
        &mut [
            &mut as_pilot as &mut dyn EntryAccumulator,
            &mut dual,
            &mut solo,
        ],
    );
    AeroplaneFlightTime {
        as_pilot: duration(as_pilot.total()),
        dual: duration(dual.total()),
        solo: duration(solo.total()),
    }
}

/// `minutes` as a duration: a sum more than one can hold is held at the most
/// it can.
fn duration(minutes: u64) -> FlightDuration {
    FlightDuration::new(i64::try_from(minutes).unwrap_or(i64::MAX)).expect("not negative")
}

#[cfg(test)]
mod tests {
    use logbook_shared_kernel::{AircraftCharacteristic, EntryParts};
    use time::macros::date;

    use super::*;
    use crate::logbook::test_support::{
        aeroplane, entry, flown, informed, sailplane, simulated, unclassified,
    };
    use crate::logbook::EntryInformation;

    const ON: Date = date!(2024 - 08 - 20);

    /// Each total's minutes, by name.
    fn named_totals(entries: Vec<Entry>, range: DateRange) -> Vec<(String, i64)> {
        let logbook = Logbook {
            entries,
            assessments: Vec::new(),
        };
        totals(&Casa::new(), &logbook, range)
            .into_iter()
            .map(|total| (total.name, total.time.total_minutes()))
            .collect()
    }

    /// The minutes of each total, in their order.
    fn minutes(entries: Vec<Entry>) -> Vec<i64> {
        named_totals(entries, DateRange::default())
            .into_iter()
            .map(|(_, minutes)| minutes)
            .collect()
    }

    fn approved(parts: EntryParts) -> EntryParts {
        informed(
            EntryInformation {
                approved_fstd: Some(true),
                ..EntryInformation::default()
            },
            parts,
        )
    }

    #[test]
    fn the_totals_are_named_in_order() {
        let names: Vec<String> = named_totals(Vec::new(), DateRange::default())
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(
            names,
            [
                "Aeroplane",
                "Single-engine aeroplane",
                "Multi-engine aeroplane",
                "Registered sailplane",
                "Simulated flight time",
                "Solo flight time",
                "Cross-country flight time",
            ]
        );
    }

    #[test]
    fn each_total_has_its_id_and_the_classes_are_part_of_aeroplane_time() {
        let layout: Vec<(String, Option<String>)> =
            totals(&Casa::new(), &Logbook::default(), DateRange::default())
                .into_iter()
                .map(|total| {
                    (
                        total.id.as_str().to_owned(),
                        total.part_of.map(|id| id.as_str().to_owned()),
                    )
                })
                .collect();
        let aeroplane = || Some("aeroplane".to_owned());
        assert_eq!(
            layout,
            [
                ("aeroplane".to_owned(), None),
                ("single-engine-aeroplane".to_owned(), aeroplane()),
                ("multi-engine-aeroplane".to_owned(), aeroplane()),
                ("registered-sailplane".to_owned(), None),
                ("simulated-flight-time".to_owned(), None),
                ("solo-flight-time".to_owned(), None),
                ("cross-country-flight-time".to_owned(), None),
            ]
        );
    }

    /// Reg 61.020(2)(a), from the characteristics the flight records.
    #[test]
    fn a_centre_line_thrust_flight_counts_as_single_engine() {
        let mut parts = flown("a", ON, "PA44");
        if let Subject::Flight {
            characteristics, ..
        } = &mut parts.subject
        {
            characteristics.insert(AircraftCharacteristic::MultiEngineCentreLineThrust);
        }
        assert_eq!(minutes(vec![entry(parts)]), [60, 60, 0, 0, 0, 0, 0]);
    }

    /// Reg 61.020(2)(a), from the characteristics the session's device
    /// represented: the same type is the same class, flown or simulated.
    #[test]
    fn a_session_of_a_centre_line_thrust_configuration_counts_as_single_engine() {
        let session = |characteristics: &[AircraftCharacteristic]| {
            let mut parts = approved(simulated("s", ON, "PA44"));
            if let Subject::Session {
                simulated: Some(simulated),
                ..
            } = &mut parts.subject
            {
                simulated.characteristics.extend(characteristics);
            }
            minutes(vec![entry(parts)])
        };
        assert_eq!(session(&[]), [60, 0, 60, 0, 60, 0, 0]);
        assert_eq!(
            session(&[AircraftCharacteristic::MultiEngineCentreLineThrust]),
            [60, 60, 0, 0, 60, 0, 0]
        );
    }

    #[test]
    fn each_type_counts_towards_its_category_and_class_only() {
        // (aeroplane, single-engine, multi-engine, sailplane, simulated, solo,
        // cross-country)
        assert_eq!(
            minutes(vec![entry(aeroplane("a", ON))]),
            [60, 60, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            minutes(vec![entry(flown("a", ON, "PA44"))]),
            [60, 0, 60, 0, 0, 0, 0]
        );
        assert_eq!(
            minutes(vec![entry(sailplane("a", ON))]),
            [0, 0, 0, 60, 0, 0, 0]
        );
        // A helicopter, and a type of no known category.
        assert_eq!(minutes(vec![entry(flown("a", ON, "R44"))]), [0; 7]);
        assert_eq!(minutes(vec![entry(unclassified("a", ON))]), [0; 7]);
    }

    #[test]
    fn a_session_counts_only_in_an_approved_device() {
        let session = || simulated("s", ON, "C172");
        assert_eq!(minutes(vec![entry(session())]), [0; 7]);
        assert_eq!(
            minutes(vec![entry(approved(session()))]),
            [60, 60, 0, 0, 60, 0, 0]
        );
    }

    #[test]
    fn solo_flight_time_is_the_flights_with_the_pilot_the_sole_occupant() {
        let mut parts = aeroplane("a", ON);
        if let Subject::Flight { sole_occupant, .. } = &mut parts.subject {
            *sole_occupant = true;
        }
        assert_eq!(minutes(vec![entry(parts)]), [60, 60, 0, 0, 0, 60, 0]);
    }

    /// Reg 61.010, *cross-country flight time*: the flight time of a flight
    /// answered as a cross-country flight, whatever the capacity, and none
    /// of an unanswered one or of a session.
    #[test]
    fn cross_country_flight_time_is_the_flights_answered_cross_country() {
        let cross_country = |answer, parts| {
            informed(
                EntryInformation {
                    approved_fstd: Some(true),
                    cross_country_flight: answer,
                    ..EntryInformation::default()
                },
                parts,
            )
        };
        let mut dual = cross_country(Some(true), aeroplane("a", ON));
        dual.capacity = Capacity::DualInstruction;
        assert_eq!(minutes(vec![entry(dual)]), [60, 60, 0, 0, 0, 0, 60]);
        assert_eq!(
            minutes(vec![entry(cross_country(Some(false), aeroplane("a", ON)))]),
            [60, 60, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            minutes(vec![entry(cross_country(None, aeroplane("a", ON)))]),
            [60, 60, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            minutes(vec![entry(cross_country(
                Some(true),
                simulated("s", ON, "C172")
            ))]),
            [60, 60, 0, 0, 60, 0, 0]
        );
    }

    #[test]
    fn only_the_entries_dated_in_the_range_are_totalled() {
        let range = DateRange {
            from: Some(ON),
            until: Some(ON),
        };
        let entries = vec![
            entry(aeroplane("a", ON.previous_day().unwrap())),
            entry(aeroplane("b", ON)),
            entry(aeroplane("c", ON.next_day().unwrap())),
        ];
        assert_eq!(
            named_totals(entries, range)[0],
            ("Aeroplane".to_owned(), 60)
        );
    }
}
