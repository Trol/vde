use crate::sheet::Sheet;

pub fn fill(sheet: &mut Sheet) {
    const MINUTES: [u32; 9] = [1, 2, 5, 10, 15, 30, 45, 60, 120];

    let minutes = [("Never".to_owned(), 0)]
        .into_iter()
        .chain(MINUTES.map(|count| {
            let unit = if count == 1 { "minute" } else { "minutes" };

            (format!("After {count} {unit}"), count)
        }))
        .collect();
    let rows = vec![
        sheet.drops("Turn the screens off", "", minutes, |settings| {
            &mut settings.rest.darkens_after
        }),
        sheet.switch(
            "Lock when the screens turn off",
            "The password is asked for then, and after the machine slept",
            |settings| &mut settings.rest.locks,
        ),
    ];

    sheet.group("", rows);
}
