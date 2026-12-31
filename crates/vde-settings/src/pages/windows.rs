use vde_config::{Desks, Switcher, TitleBars, TitleButtons, Typing};

use crate::{
    SettingsApp,
    sheet::{Reach, Row, Sheet},
    words,
};

pub fn fill(sheet: &mut Sheet, app: &SettingsApp) {
    let bars = title_bars(sheet);
    let typing = typed_into(sheet, app.settings.windows.typing);
    let switcher = sheet.choice(
        words::windows_alt_tab_show(),
        words::windows_alt_tab_show_about(),
        &[
            (words::pictures(), Switcher::Pictures),
            (words::windows_icons_and_names(), Switcher::Icons),
        ],
        |settings| &mut settings.windows.switcher,
    );
    let desks = sheet.number(
        words::windows_how_many_desktops(),
        words::windows_how_many_desktops_about(),
        Reach {
            least: 1,
            most: Desks::MOST,
            step: 1.0,
            unit: "",
        },
        |settings| &mut settings.desks.count,
    );
    let are_apart = sheet.switch(
        words::windows_desktops_apart(),
        words::windows_desktops_apart_about(),
        |settings| &mut settings.desks.are_apart,
    );

    sheet.group(words::windows_group_title_bars(), bars);
    sheet.group(words::windows_group_typing(), typing);
    sheet.group(words::windows_group_switching(), vec![switcher]);
    sheet.group(words::group_desktops(), vec![desks, are_apart]);
}

fn typed_into(sheet: &mut Sheet, typing: Typing) -> Vec<Row> {
    let mut rows = vec![sheet.choice(
        words::windows_typing(),
        words::windows_typing_about(),
        &[
            (words::windows_typing_click(), Typing::Click),
            (words::windows_typing_follows(), Typing::Follows),
        ],
        |settings| &mut settings.windows.typing,
    )];

    if typing == Typing::Follows {
        rows.push(sheet.switch(
            words::windows_comes_forward(),
            words::windows_comes_forward_about(),
            |settings| &mut settings.windows.comes_forward,
        ));
    }

    rows
}

pub fn title_bars(sheet: &mut Sheet) -> Vec<Row> {
    let heights = [
        (words::size_slim(), TitleBars::Small),
        (words::speed_normal(), TitleBars::Usual),
        (words::size_tall(), TitleBars::Large),
    ];

    vec![
        sheet.choice(
            words::windows_title_bar_height(),
            "",
            &heights,
            |settings| &mut settings.windows.title_bars,
        ),
        sheet.choice(
            words::windows_buttons(),
            words::windows_buttons_about(),
            &[
                (words::edge_left(), TitleButtons::Left),
                (words::edge_right(), TitleButtons::Right),
            ],
            |settings| &mut settings.windows.buttons,
        ),
        sheet.switch(
            words::windows_icon_in_title_bar(),
            words::windows_icon_in_title_bar_about(),
            |settings| &mut settings.windows.shows_icons,
        ),
    ]
}
