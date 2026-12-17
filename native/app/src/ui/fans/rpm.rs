//! Read-only sensor fan RPM preview and deterministic fallback simulation.

#[derive(Clone, Debug)]
pub(super) struct FanReading {
    pub label: String,
    pub rpm: Option<u32>, // None means unavailable/missing, Some(0) means stopped.
}

/// Convert the helper's already-cached row format into individual fan readings.
pub(super) fn readings(rows: &[String]) -> Vec<FanReading> {
    rows.iter()
        .filter_map(|row| {
            let (label, value) = row.rsplit_once(':')?;
            let value = value.trim();
            if !value.to_ascii_lowercase().contains("rpm") {
                return None;
            }
            let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
            let rpm = if digits.is_empty() {
                None
            } else {
                digits.parse().ok()
            };
            Some(FanReading {
                label: label.trim().to_owned(),
                rpm,
            })
        })
        .collect()
}

pub(super) fn average(readings: &[FanReading]) -> Option<u32> {
    let mut values = readings.iter().filter_map(|r| r.rpm.filter(|&n| n > 0));
    let (mut sum, mut count) = (0u64, 0u64);
    for rpm in &mut values {
        sum += rpm as u64;
        count += 1;
    }
    (count > 0).then(|| (sum / count) as u32)
}

#[test]
fn average_is_only_for_known_spinning_fans() {
    let rows = [
        "Fan #1: 712 RPM",
        "Fan #2: 0 RPM",
        "Fan #3: 1440 RPM",
        "GPU: unavailable RPM",
        "CPU: 34 °C",
    ]
    .map(str::to_string);
    let fans = readings(&rows);
    assert_eq!(fans.len(), 4);
    assert_eq!(average(&fans), Some(1076));
    assert_eq!(average(&fans[3..]), None);
}
