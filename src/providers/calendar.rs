use chrono::{Datelike, Local, NaiveDate};

#[derive(Debug, Clone, Copy)]
pub struct CalendarCell {
    pub day: u32,
    pub in_current_month: bool,
    pub is_today: bool,
}

#[derive(Debug, Clone)]
pub struct MonthGrid {
    pub year: i32,
    pub month: u32, // 1..=12
    pub cells: Vec<CalendarCell>, // 42 cells (6 weeks x 7 days, Monday-first)
}

pub fn build_month_grid(year: i32, month: u32) -> MonthGrid {
    let today = Local::now().date_naive();
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today);
    let start_offset = first.weekday().num_days_from_monday() as i64;
    let grid_start = first - chrono::Duration::days(start_offset);

    let mut cells = Vec::with_capacity(42);
    for i in 0..42 {
        let d = grid_start + chrono::Duration::days(i);
        cells.push(CalendarCell {
            day: d.day(),
            in_current_month: d.month() == month && d.year() == year,
            is_today: d == today,
        });
    }

    MonthGrid { year, month, cells }
}

pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let new_year = total.div_euclid(12);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    (new_year, new_month)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_shifting_wraps_years() {
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        let grid = build_month_grid(2026, 12);
        assert_eq!(grid.cells.len(), 42);
    }
}
