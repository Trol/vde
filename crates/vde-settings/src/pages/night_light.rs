use vde_config::{NightLight, Settings, When};
use vde_dates::Place;

use crate::{
    SettingsApp,
    sheet::{Reach, Row, Sheet},
    words,
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let night = app.settings.night_light;
    let mut rows = vec![sheet.switch(
        words::night_light(),
        words::night_light_about(),
        |settings: &mut Settings| &mut settings.night_light.is_on,
    )];

    if night.is_on {
        rows.extend(of_the_night(sheet, night, app.place.as_ref()));
    }

    sheet.group(words::night_light(), rows);
}

fn of_the_night(sheet: &mut Sheet, night: NightLight, place: Option<&Place>) -> Vec<Row> {
    const HOURS: Reach<u32> = Reach {
        least: 0,
        most: 23,
        step: 1.0,
        unit: "h",
    };

    let mut options = vec![(words::always(), When::Always)];

    if place.is_some() {
        options.push((words::night_light_sunset(), When::Sunset));
    }

    options.push((words::night_light_chosen_hours(), When::Hours));

    let mut rows = vec![sheet.choice(
        words::night_light_when(),
        &about_when(place),
        &options,
        |settings| &mut settings.night_light.when,
    )];

    let goes_by_hours = match night.when {
        When::Always => false,
        When::Sunset => place.is_none(),
        When::Hours => true,
    };

    if goes_by_hours {
        rows.push(sheet.number(words::from(), "", HOURS, |settings| {
            &mut settings.night_light.from
        }));
        rows.push(sheet.number(words::until(), "", HOURS, |settings| {
            &mut settings.night_light.to
        }));
    }

    rows.push(sheet.number(
        words::night_light_warmth(),
        words::night_light_warmth_about(),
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
        || words::night_light_no_place().to_owned(),
        |Place { city, .. }| words::night_light_sunset_city(city),
    )
}
