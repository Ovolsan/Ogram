//! "Go to date": a click on a day pill in the chat opens a month calendar;
//! a picked day jumps to the first message sent that day or later.

use std::cell::Cell;

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use oxigram_core::{chats, tr};
use slint::{ModelRc, VecModel};

use crate::{AppWindow, CalendarDay, run, tg, ui, with_app};

thread_local! {
    /// The month on screen: (year, month 1-12).
    static SHOWN: Cell<(i32, u32)> = const { Cell::new((1970, 1)) };
}

pub fn wire(window: &AppWindow) {
    window.on_open_calendar(open);
    window.on_calendar_shift(|months| {
        let (year, month) = SHOWN.with(Cell::get);
        let index = year * 12 + month as i32 - 1 + months;
        show(index.div_euclid(12), index.rem_euclid(12) as u32 + 1);
    });
    window.on_calendar_pick(pick);
}

/// Opens the calendar on the month of message `id`.
fn open(id: i32) {
    let date = with_app(|app| app.messages.iter().find(|m| m.id == id).map(|m| m.date)).flatten();
    let day = date
        .and_then(|unix| Local.timestamp_opt(unix, 0).single())
        .map(|t| t.date_naive())
        .unwrap_or_else(|| Local::now().date_naive());
    show(day.year(), day.month());
    if let Some(ui) = ui() {
        ui.set_calendar_open(true);
    }
}

fn month_name(month: u32) -> String {
    match month {
        1 => tr!("January"),
        2 => tr!("February"),
        3 => tr!("March"),
        4 => tr!("April"),
        5 => tr!("May"),
        6 => tr!("June"),
        7 => tr!("July"),
        8 => tr!("August"),
        9 => tr!("September"),
        10 => tr!("October"),
        11 => tr!("November"),
        12 => tr!("December"),
        _ => String::new(),
    }
}

/// The weekday names, Monday first.
pub fn weekdays() -> [String; 7] {
    [tr!("Mo"), tr!("Tu"), tr!("We"), tr!("Th"), tr!("Fr"), tr!("Sa"), tr!("Su")]
}

/// The six weeks shown for a month, Monday first: days of the months
/// around it are greyed out and not clickable.
pub fn grid(year: i32, month: u32, today: NaiveDate) -> Vec<CalendarDay> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else { return Vec::new() };
    let lead = first.weekday().num_days_from_monday() as i64;
    let start = first - chrono::Duration::days(lead);
    (0..42)
        .map(|i| {
            let d = start + chrono::Duration::days(i);
            CalendarDay {
                label: d.day().to_string().into(),
                day: d.day() as i32,
                current: d.month() == month && d.year() == year,
                future: d > today,
                today: d == today,
            }
        })
        .collect()
}

fn show(year: i32, month: u32) {
    SHOWN.with(|s| s.set((year, month)));
    let today = Local::now().date_naive();
    if let Some(ui) = ui() {
        ui.set_calendar_title(format!("{} {year}", month_name(month)).into());
        let names: Vec<slint::SharedString> = weekdays().into_iter().map(Into::into).collect();
        ui.set_calendar_weekdays(ModelRc::new(VecModel::from(names)));
        ui.set_calendar_days(ModelRc::new(VecModel::from(grid(year, month, today))));
        let this_month = (today.year(), today.month());
        ui.set_calendar_can_next((year, month) < this_month);
    }
}

fn pick(day: i32) {
    let (year, month) = SHOWN.with(Cell::get);
    let Some(date) = NaiveDate::from_ymd_opt(year, month, day as u32) else { return };
    let Some(midnight) = date.and_hms_opt(0, 0, 0).and_then(|t| Local.from_local_datetime(&t).earliest()) else {
        return;
    };
    let unix = midnight.timestamp() as i32;
    if let Some(ui) = ui() {
        ui.set_calendar_open(false);
    }
    let Some((peer, generation)) = with_app(|app| Some((app.chat?, app.generation))).flatten() else { return };
    run(
        async move { chats::first_message_since(tg(), peer, unix).await },
        move |found| match found {
            Ok(Some(id)) => crate::search::goto_message(peer, id, generation),
            Ok(None) => crate::menus::toast(tr!("No messages since this day")),
            Err(err) => crate::menus::toast(&crate::format::error(&err)),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_starts_on_monday_and_marks_the_month() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let days = grid(2026, 12, today);
        assert_eq!(days.len(), 42);
        // 1 December 2026 is a Tuesday: one day of November before it.
        assert_eq!(days[0].day, 30);
        assert!(!days[0].current);
        assert_eq!(days[1].day, 1);
        assert!(days[1].current);
        assert!(days[30].today);
        assert!(days[31].future);
    }
}
