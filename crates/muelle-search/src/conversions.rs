//! Strict, offline unit conversions for the calculator result.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dimension {
    Length,
    Mass,
    Duration,
    Storage,
    Speed,
    Temperature,
}

struct Unit {
    dimension: Dimension,
    label: &'static str,
    scale: f64,
}

fn unit(name: &str) -> Option<Unit> {
    use Dimension::*;
    // Keep storage prefixes case sensitive: "Mb" is not "MB".
    let (dimension, label, scale) = match name {
        "B" | "Б" => (Storage, "B", 1.),
        "KB" | "kB" | "КБ" => (Storage, "kB", 1e3),
        "MB" | "МБ" => (Storage, "MB", 1e6),
        "GB" | "ГБ" => (Storage, "GB", 1e9),
        "TB" | "ТБ" => (Storage, "TB", 1e12),
        "KiB" | "КиБ" => (Storage, "KiB", 1024.),
        "MiB" | "МиБ" => (Storage, "MiB", 1048576.),
        "GiB" | "ГиБ" => (Storage, "GiB", 1073741824.),
        "TiB" | "ТиБ" => (Storage, "TiB", 1099511627776.),
        _ => return physical_unit(&name.to_lowercase()),
    };
    Some(Unit {
        dimension,
        label,
        scale,
    })
}

fn physical_unit(name: &str) -> Option<Unit> {
    use Dimension::*;
    let (dimension, label, scale) = match name {
        "mm" | "мм" => (Length, "mm", 0.001),
        "cm" | "см" => (Length, "cm", 0.01),
        "m" | "м" => (Length, "m", 1.),
        "km" | "км" => (Length, "km", 1000.),
        "in" | "inch" | "inches" | "дюйм" | "дюймов" => (Length, "in", 0.0254),
        "ft" | "feet" | "foot" | "фут" | "футов" => (Length, "ft", 0.3048),
        "mi" | "mile" | "miles" | "миля" | "миль" => (Length, "mi", 1609.344),
        "g" | "г" => (Mass, "g", 0.001),
        "kg" | "кг" => (Mass, "kg", 1.),
        "lb" | "lbs" | "фунт" | "фунтов" => (Mass, "lb", 0.45359237),
        "oz" | "унция" | "унций" => (Mass, "oz", 0.028349523125),
        "ms" | "мс" => (Duration, "ms", 0.001),
        "s" | "sec" | "с" | "сек" => (Duration, "s", 1.),
        "min" | "мин" => (Duration, "min", 60.),
        "h" | "hr" | "ч" => (Duration, "h", 3600.),
        "d" | "days" | "дней" | "д" => (Duration, "d", 86400.),
        "km/h" | "км/ч" => (Speed, "km/h", 1.),
        "m/s" | "м/с" => (Speed, "m/s", 3.6),
        "mph" => (Speed, "mph", 1.609344),
        "°c" | "c" | "°с" => (Temperature, "°C", 1.),
        "°f" | "f" => (Temperature, "°F", 5. / 9.),
        _ => return None,
    };
    Some(Unit {
        dimension,
        label,
        scale,
    })
}

impl Unit {
    fn offset(&self) -> f64 {
        if self.label == "°F" { 32. } else { 0. }
    }
}

/// Require a complete number, unit, relation and unit (e.g. `1.5 km to mi`).
pub fn convert(input: &str) -> Option<(f64, &'static str)> {
    let text = input.trim();
    let text = text.strip_prefix('=').unwrap_or(text).trim_start();
    let end = text.find(|c: char| !c.is_ascii_digit() && !matches!(c, '+' | '-' | '.' | ','))?;
    if end == 0 {
        return None;
    }
    let value = text[..end].replace(',', ".").parse::<f64>().ok()?;
    let mut terms = text[end..].split_whitespace();
    let from = unit(terms.next()?)?;
    if !matches!(
        terms.next()?.to_lowercase().as_str(),
        "to" | "in" | "в" | "→"
    ) {
        return None;
    }
    let to = unit(terms.next()?)?;
    if from.dimension != to.dimension || terms.next().is_some() {
        return None;
    }
    let answer = (value - from.offset()) * (from.scale / to.scale) + to.offset();
    answer.is_finite().then_some((answer, to.label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_metric_imperial_temperature_duration_and_storage() {
        for (query, expected, unit) in [
            ("1,5 км в м", 1500., "m"),
            ("1 mi to km", 1.609344, "km"),
            ("= 12 in to ft", 1., "ft"),
            ("1 lb to kg", 0.45359237, "kg"),
            ("-40°C to °F", -40., "°F"),
            ("32 F in C", 0., "°C"),
            ("100 °C в °F", 212., "°F"),
            ("2 ч в мин", 120., "min"),
            ("1 GiB to MiB", 1024., "MiB"),
            ("1 ГБ в МБ", 1000., "MB"),
            ("36 км/ч в м/с", 10., "m/s"),
            ("1 mph to km/h", 1.609344, "km/h"),
            ("1 cm to mm", 10., "mm"),
            ("1 oz to g", 28.349523125, "g"),
            ("1 d to h", 24., "h"),
            ("1 с в мс", 1000., "ms"),
            ("1 TB to GB", 1000., "GB"),
            ("1 TiB to KiB", 1073741824., "KiB"),
            ("1 kB to B", 1000., "B"),
        ] {
            let (value, label) = convert(query).unwrap_or_else(|| panic!("{query}"));
            assert_eq!(label, unit);
            assert!((value - expected).abs() < 1e-9, "{query}: {value}");
        }
    }

    #[test]
    fn rejects_mixed_dimensions_ambiguous_searches_and_malformed_queries() {
        for input in [
            "",
            "km to ft",
            "5 km",
            "4 kg in m",
            "5 ft to mp3",
            "1 GB to MB notes",
            "inf kg in g",
            "1.3,1 lb to g",
            "12+5",
            "convert 1 km to m",
            "20 °C in kg",
            "1 km km to m",
            "1 Mb in MB",
        ] {
            assert_eq!(convert(input), None, "{input}");
        }
    }
}
