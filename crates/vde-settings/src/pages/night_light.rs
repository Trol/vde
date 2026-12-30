use vde_config::{NightLight, Settings, When};
use vde_dates::Place;

use crate::{
    SettingsApp,
    sheet::{Reach, Row, Sheet},
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let night = app.settings.night_light;
    let mut rows = vec![sheet.switch(
        "Night light",
        "Warmer colours in the evening",
        |settings: &mut Settings| &mut settings.night_light.is_on,
    )];

    if night.is_on {
        rows.extend(of_the_night(sheet, night, app.place.as_ref()));
    }

    sheet.group("Night light", rows);
}

fn of_the_night(sheet: &mut Sheet, night: NightLight, place: Option<&Place>) -> Vec<Row> {
    const HOURS: Reach<u32> = Reach {
        least: 0,
        most: 23,
        step: 1.0,
        unit: "h",
    };

    let mut options = vec![("Always", When::Always)];

    if place.is_some() {
        options.push(("Sunset to sunrise", When::Sunset));
    }

    options.push(("Chosen hours", When::Hours));

    let mut rows = vec![
        sheet.choice("When", &about_when(place), &options, |settings| {
            &mut settings.night_light.when
        }),
    ];

    let goes_by_hours = match night.when {
        When::Always => false,
        When::Sunset => place.is_none(),
        When::Hours => true,
    };

    if goes_by_hours {
        rows.push(sheet.number("From", "", HOURS, |settings| &mut settings.night_light.from));
        rows.push(sheet.number("Until", "", HOURS, |settings| &mut settings.night_light.to));
    }

    rows.push(sheet.number(
        "Warmth",
        "Lower is warmer. Shown for a moment when changed by day",
        Reach {
            least: NightLight::WARMEST,
            most: NightLight::COOLEST,
            step: 100.0,
            unit: "K",
        },
        |settings| &mut settings.night_light.warmth,
    ));

    rows
}

fn about_when(place: Option<&Place>) -> String {
    place.map_or_else(
        || "Sunset needs a place, and the time zone names none".to_owned(),
        |Place { city, .. }| format!("Sunset as it is in {city}, the city of the time zone"),
    )
}
