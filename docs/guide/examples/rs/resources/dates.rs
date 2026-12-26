use kompoz::prelude::*;
use kompoz::runtime::kt::DateFormat;
use kompoz::ui::text_format::{DateUtils, relative_time_span_string, remember_date_format};

#[kompozable]
pub fn FileRow(name: String, modified: i64, now: i64) {
    // A date and time in the app's language, the system's time zone and its clock: made again as they change.
    let format = remember_date_format(Some(DateFormat::MEDIUM), Some(DateFormat::SHORT));
    Column(
        content = {
            Text(name.clone());
            Text(format.format(modified));
            // "5 minutes ago", "Yesterday", or the date a week or more away.
            Text(relative_time_span_string(modified, now, DateUtils::MINUTE_IN_MILLIS, DateUtils::FORMAT_ABBREV_MONTH));
        },
    );
}
