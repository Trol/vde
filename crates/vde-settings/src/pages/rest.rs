use vde_config::{Lid, WhenEmpty};
use vde_status::PowerProfiles;
use vde_toolkit::{Element, Setting};

use crate::{
    Message, SettingsApp,
    sheet::{Row, Sheet},
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    if let Some(profiles) = app
        .power_profiles
        .as_ref()
        .filter(|profiles| !profiles.offered.is_empty())
    {
        sheet.group("Power", vec![profile_row(profiles)]);
    }

    let sleep = screen_and_sleep(sheet, app.has_a_battery);

    sheet.group("Screen and sleep", sleep);

    if app.has_a_battery {
        let battery = battery(sheet, app.can_hibernate);

        sheet.group("Battery", battery);
    }

    if app.has_a_lid {
        let lid = lid(sheet);

        sheet.group("Lid", lid);
    }
}

fn profile_row(profiles: &PowerProfiles) -> Row {
    let chosen = profiles
        .offered
        .iter()
        .position(|profile| *profile == profiles.active);
    let options = profiles
        .offered
        .iter()
        .map(|profile| {
            (
                PowerProfiles::label_of(profile).to_owned(),
                Message::ChooseProfile(profile.clone()),
            )
        })
        .collect();

    Row::of(
        "Power profile",
        "",
        Element::setting(
            "Power profile",
            "",
            Setting::Choice { chosen, options },
            None,
        ),
    )
}

fn screen_and_sleep(sheet: &mut Sheet, has_a_battery: bool) -> Vec<Row> {
    const SCREEN_MINUTES: [u32; 9] = [1, 2, 5, 10, 15, 30, 45, 60, 120];
    const SLEEP_MINUTES: [u32; 9] = [5, 10, 15, 20, 30, 45, 60, 90, 120];

    let mut rows = vec![
        sheet.drops(
            "Turn the screens off",
            "",
            minutes(&SCREEN_MINUTES),
            |settings| &mut settings.rest.darkens_after,
        ),
        sheet.switch(
            "Lock when the screens turn off",
            "The password is asked for then, and after the machine slept",
            |settings| &mut settings.rest.locks,
        ),
    ];

    if has_a_battery {
        rows.push(sheet.drops(
            "Sleep on battery",
            "",
            minutes(&SLEEP_MINUTES),
            |settings| &mut settings.rest.sleeps_on_battery,
        ));
    }

    let plugged_in = if has_a_battery {
        "Sleep when plugged in"
    } else {
        "Go to sleep"
    };

    rows.push(
        sheet.drops(plugged_in, "", minutes(&SLEEP_MINUTES), |settings| {
            &mut settings.rest.sleeps_on_power
        }),
    );
    rows
}

fn battery(sheet: &mut Sheet, can_hibernate: bool) -> Vec<Row> {
    let mut options = vec![("Sleep", WhenEmpty::Sleep)];

    if can_hibernate {
        options.push(("Hibernate", WhenEmpty::Hibernate));
    }

    options.push(("Nothing", WhenEmpty::Nothing));

    vec![sheet.choice(
        "When the battery is nearly empty",
        "Warnings are shown at 15% and 5%",
        &options,
        |settings| &mut settings.rest.when_empty,
    )]
}

fn lid(sheet: &mut Sheet) -> Vec<Row> {
    const ACTIONS: [(&str, Lid); 4] = [
        ("Sleep", Lid::Sleep),
        ("Lock", Lid::Lock),
        ("Turn the screens off", Lid::ScreensOff),
        ("Nothing", Lid::Nothing),
    ];

    let actions = ACTIONS
        .into_iter()
        .map(|(name, action)| (name.to_owned(), action))
        .collect();

    vec![
        sheet.drops("When the lid closes", "", actions, |settings| {
            &mut settings.rest.lid
        }),
        sheet.switch(
            "Do nothing while another screen is connected",
            "Closing the lid is ignored when another screen is plugged in",
            |settings| &mut settings.rest.ignores_lid_with_screen,
        ),
    ]
}

fn minutes(choices: &[u32]) -> Vec<(String, u32)> {
    [("Never".to_owned(), 0)]
        .into_iter()
        .chain(choices.iter().copied().map(|count| {
            let unit = if count == 1 { "minute" } else { "minutes" };

            (format!("After {count} {unit}"), count)
        }))
        .collect()
}

#[cfg(test)]
mod tests {
    use vde_config::Settings;
    use vde_status::PowerProfiles;

    use super::fill;
    use crate::{
        SettingsApp,
        sheet::{Body, Sheet},
    };

    fn group_names(app: &SettingsApp) -> Vec<String> {
        let mut sheet = Sheet::of(&app.settings);

        fill(&mut sheet, app);
        sheet.groups.into_iter().map(|group| group.name).collect()
    }

    #[test]
    fn power_profiles_are_shown_only_when_the_service_is_present() {
        let without = SettingsApp {
            settings: Settings::default(),
            has_a_battery: true,
            has_a_lid: true,
            ..SettingsApp::default()
        };

        assert_eq!(
            group_names(&without),
            ["Screen and sleep", "Battery", "Lid"]
        );

        let with = SettingsApp {
            power_profiles: Some(PowerProfiles {
                active: "balanced".to_owned(),
                offered: vec!["power-saver".to_owned(), "balanced".to_owned()],
            }),
            ..without
        };

        assert_eq!(
            group_names(&with),
            ["Power", "Screen and sleep", "Battery", "Lid"]
        );

        let mut sheet = Sheet::of(&with.settings);

        fill(&mut sheet, &with);

        let Body::Rows(rows) = &sheet.groups[0].body else {
            panic!("expected rows");
        };

        assert!(rows[0].is_about(&["profile".to_owned()]));
    }

    #[test]
    fn what_a_machine_has_not_got_is_not_offered() {
        let on_a_desk = SettingsApp {
            settings: Settings::default(),
            ..SettingsApp::default()
        };

        assert_eq!(group_names(&on_a_desk), ["Screen and sleep"]);
    }
}
