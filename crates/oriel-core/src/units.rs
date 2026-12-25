//! Converting between units.

use crate::region::Region;

/// What a unit measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    Length,
    Mass,
    Volume,
    Area,
    Speed,
    Time,
    Data,
    Energy,
    Power,
    Pressure,
    Angle,
    Temperature,
}

use Measure::{
    Angle, Area, Data, Energy, Length, Mass, Power, Pressure, Speed, Temperature, Time, Volume,
};

struct Unit {
    measure: Measure,
    /// How it is written.
    symbol: &'static str,
    /// What else people call it, in small letters.
    names: &'static [&'static str],
    /// How much of the basic unit of its measure it is.
    size: f64,
    /// What it is turned into if nobody says, or nothing.
    counterpart: &'static str,
}

const fn unit(
    measure: Measure,
    symbol: &'static str,
    names: &'static [&'static str],
    size: f64,
    counterpart: &'static str,
) -> Unit {
    Unit {
        measure,
        symbol,
        names,
        size,
        counterpart,
    }
}

static UNITS: &[Unit] = &[
    unit(Length, "nm", &["nanometer", "nanometre"], 1e-9, ""),
    unit(Length, "µm", &["um", "micron", "micrometer"], 1e-6, "in"),
    unit(Length, "mm", &["millimeter", "millimetre"], 0.001, "in"),
    unit(Length, "cm", &["centimeter", "centimetre"], 0.01, "in"),
    unit(Length, "m", &["meter", "metre"], 1.0, "ft"),
    unit(Length, "km", &["kilometer", "kilometre"], 1000.0, "mi"),
    unit(
        Length,
        "in",
        &["inch", "inches", "\"", "″", "”"],
        0.0254,
        "cm",
    ),
    unit(Length, "ft", &["foot", "feet", "'", "′", "’"], 0.3048, "m"),
    unit(Length, "yd", &["yard"], 0.9144, "m"),
    unit(Length, "mi", &["mile"], 1609.344, "km"),
    unit(Length, "nmi", &["nautical mile"], 1852.0, "km"),
    unit(Mass, "mg", &["milligram"], 1e-6, "oz"),
    unit(Mass, "g", &["gram", "gr"], 0.001, "oz"),
    unit(Mass, "kg", &["kilo", "kilogram"], 1.0, "lb"),
    unit(Mass, "t", &["ton", "tonne"], 1000.0, "lb"),
    unit(Mass, "oz", &["ounce"], 0.028_349_523_125, "g"),
    unit(Mass, "lb", &["pound"], 0.453_592_37, "kg"),
    unit(Mass, "st", &["stone"], 6.350_293_18, "kg"),
    unit(Volume, "ml", &["milliliter", "millilitre"], 0.001, "fl oz"),
    unit(Volume, "cl", &["centiliter", "centilitre"], 0.01, "fl oz"),
    unit(Volume, "dl", &["deciliter", "decilitre"], 0.1, "cup"),
    unit(Volume, "l", &["liter", "litre"], 1.0, "gal"),
    unit(
        Volume,
        "m³",
        &["m3", "cubic meter", "cubic metre"],
        1000.0,
        "gal",
    ),
    unit(Volume, "tsp", &["teaspoon"], 0.004_928_921_593_75, "ml"),
    unit(Volume, "tbsp", &["tablespoon"], 0.014_786_764_781_25, "ml"),
    unit(
        Volume,
        "fl oz",
        &["floz", "fluid ounce"],
        0.029_573_529_562_5,
        "ml",
    ),
    unit(Volume, "cup", &[], 0.236_588_236_5, "ml"),
    unit(Volume, "pt", &["pint"], 0.473_176_473, "ml"),
    unit(Volume, "qt", &["quart"], 0.946_352_946, "l"),
    unit(Volume, "gal", &["gallon"], 3.785_411_784, "l"),
    unit(Area, "cm²", &["cm2", "sqcm"], 1e-4, "sq in"),
    unit(
        Area,
        "m²",
        &["m2", "sqm", "square meter", "square metre"],
        1.0,
        "sq ft",
    ),
    unit(
        Area,
        "km²",
        &["km2", "sqkm", "square kilometer"],
        1e6,
        "sq mi",
    ),
    unit(Area, "ha", &["hectare"], 1e4, "acre"),
    unit(Area, "acre", &[], 4_046.856_422_4, "ha"),
    unit(
        Area,
        "sq in",
        &["sqin", "in2", "square inch"],
        6.4516e-4,
        "cm²",
    ),
    unit(
        Area,
        "sq ft",
        &["sqft", "ft2", "square foot", "square feet"],
        0.092_903_04,
        "m²",
    ),
    unit(
        Area,
        "sq mi",
        &["sqmi", "mi2", "square mile"],
        2_589_988.110_336,
        "km²",
    ),
    unit(Speed, "km/h", &["kmh", "kph"], 1.0 / 3.6, "mph"),
    unit(Speed, "mph", &["mi/h"], 0.44704, "km/h"),
    unit(Speed, "m/s", &["mps"], 1.0, "km/h"),
    unit(Speed, "kn", &["knot", "kt"], 1852.0 / 3600.0, "km/h"),
    unit(Time, "ms", &["millisecond"], 0.001, ""),
    unit(Time, "s", &["sec", "second"], 1.0, ""),
    unit(Time, "min", &["minute"], 60.0, ""),
    unit(Time, "h", &["hr", "hour"], 3600.0, ""),
    unit(Time, "days", &["d", "day"], 86_400.0, ""),
    unit(Time, "weeks", &["week", "wk"], 604_800.0, ""),
    unit(Time, "months", &["month"], 2_629_746.0, ""),
    unit(Time, "years", &["year", "yr"], 31_556_952.0, ""),
    unit(Data, "bit", &[], 0.125, ""),
    unit(Data, "kbit", &["kbps", "kilobit"], 125.0, ""),
    unit(Data, "Mbit", &["mbps", "megabit"], 125_000.0, ""),
    unit(Data, "Gbit", &["gbps", "gigabit"], 1.25e8, ""),
    unit(Data, "B", &["byte"], 1.0, ""),
    unit(Data, "kB", &["kilobyte"], 1e3, ""),
    unit(Data, "MB", &["megabyte"], 1e6, ""),
    unit(Data, "GB", &["gigabyte"], 1e9, ""),
    unit(Data, "TB", &["terabyte"], 1e12, ""),
    unit(Data, "KiB", &["kibibyte"], 1024.0, ""),
    unit(Data, "MiB", &["mebibyte"], 1_048_576.0, ""),
    unit(Data, "GiB", &["gibibyte"], 1_073_741_824.0, ""),
    unit(Data, "TiB", &["tebibyte"], 1_099_511_627_776.0, ""),
    unit(Energy, "J", &["joule"], 1.0, "cal"),
    unit(Energy, "kJ", &["kilojoule"], 1000.0, "kcal"),
    unit(Energy, "cal", &["calorie"], 4.184, "J"),
    unit(Energy, "kcal", &["kilocalorie"], 4184.0, "kJ"),
    unit(Energy, "Wh", &["watt hour"], 3600.0, "kJ"),
    unit(Energy, "kWh", &["kilowatt hour"], 3.6e6, "kJ"),
    unit(Energy, "BTU", &[], 1_055.055_852_62, "kJ"),
    unit(Power, "W", &["watt"], 1.0, "hp"),
    unit(Power, "kW", &["kilowatt"], 1000.0, "hp"),
    unit(Power, "MW", &["megawatt"], 1e6, "hp"),
    unit(Power, "hp", &["horsepower"], 745.699_871_582_270_2, "kW"),
    unit(Power, "PS", &[], 735.498_75, "kW"),
    unit(Pressure, "Pa", &["pascal"], 1.0, "psi"),
    unit(Pressure, "hPa", &["mbar", "millibar"], 100.0, "psi"),
    unit(Pressure, "kPa", &["kilopascal"], 1000.0, "psi"),
    unit(Pressure, "bar", &[], 1e5, "psi"),
    unit(Pressure, "psi", &[], 6_894.757_293_168, "bar"),
    unit(Pressure, "atm", &["atmosphere"], 101_325.0, "bar"),
    unit(Pressure, "mmHg", &["torr"], 133.322_387_415, "psi"),
    unit(Angle, "°", &["deg", "degree"], 1.0, "rad"),
    unit(Angle, "rad", &["radian"], 57.295_779_513_082_32, "°"),
    unit(Angle, "turns", &["turn"], 360.0, "°"),
    unit(Temperature, "°C", &["c", "celsius", "degc"], 1.0, "°F"),
    unit(
        Temperature,
        "°F",
        &["f", "fahrenheit", "degf"],
        5.0 / 9.0,
        "°C",
    ),
    unit(Temperature, "K", &["kelvin"], 1.0, "°C"),
];

/// What something is in another unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Converted {
    pub value: f64,
    pub unit: &'static str,
}

/// Units that a number alone after another unit is in, how many of them make the other one,
/// and how many digits the number needs. `1 m 5` could be two things.
const SMALLER: [(&str, &str, f64, usize); 6] = [
    ("ft", "in", 12.0, 1),
    ("lb", "oz", 16.0, 1),
    ("st", "lb", 14.0, 1),
    ("m", "cm", 100.0, 2),
    ("h", "min", 60.0, 1),
    ("min", "s", 60.0, 1),
];

/// Converts what people type, such as `10 km in miles`, `72 °F` or `5' 11" to cm`.
pub fn convert(text: &str, region: Region) -> Option<Converted> {
    let text = text.trim();
    // The last word that leads to another unit counts: 3 in in cm.
    let joints = [" in ", " to ", " as ", " into ", "->", "→", "="];
    let split = joints.iter().filter_map(|joint| {
        let at = text.rfind(joint)?;
        let target = find(&text[at + joint.len()..])?;
        Some((at, target))
    });
    let (amount, target) = match split.max_by_key(|(at, _)| *at) {
        Some((at, target)) => (&text[..at], Some(target)),
        None => (text, None),
    };
    let (basic, from, last) = read(amount, region)?;
    let target = match target {
        Some(target) => target,
        // That is how tall somebody is, and nobody says that in metres and inches.
        None if (from.symbol, last.symbol) == ("ft", "in") => find("cm")?,
        None => find(from.counterpart)?,
    };
    if target.measure != from.measure || std::ptr::eq(target, from) {
        return None;
    }
    let value = match target.symbol {
        "°C" => basic - 273.15,
        "°F" => basic * 1.8 - 459.67,
        _ => basic / target.size,
    };
    value.is_finite().then_some(Converted {
        value,
        unit: target.symbol,
    })
}

/// Finds a unit by its symbol or by one of its names, of one or of many.
fn find(name: &str) -> Option<&'static Unit> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    // Case tells some apart: Mbit and mbit are the same, but MB is not Mb.
    if let Some(unit) = UNITS.iter().find(|unit| unit.symbol == name) {
        return Some(unit);
    }
    let small = name.to_lowercase();
    let one = small.strip_suffix('s').unwrap_or(&small);
    let named =
        |unit: &&Unit, name: &str| unit.symbol.to_lowercase() == name || unit.names.contains(&name);
    let exact = UNITS.iter().find(|unit| named(unit, &small));
    exact.or_else(|| {
        let long = one.len() > 2;
        UNITS.iter().find(|unit| long && named(unit, one))
    })
}

/// Reads one amount, or several that belong together, such as `5 ft 11 in` or `5 ft 11`.
/// Returns how much of the basic unit it is, and the first unit and the last one.
fn read(text: &str, region: Region) -> Option<(f64, &'static Unit, &'static Unit)> {
    let mut rest = text.trim();
    let mut total: Option<(f64, &Unit, &Unit)> = None;
    while !rest.is_empty() {
        let below = rest.strip_prefix(['-', '−']);
        rest = below.or(rest.strip_prefix('+')).unwrap_or(rest);
        let (number, end) = region.read(rest)?;
        let number = if below.is_some() { -number } else { number };
        rest = rest[end..].trim_start();
        let unit = match total.filter(|_| rest.is_empty()) {
            Some((_, _, last)) => smaller(last, number, end)?,
            None => {
                let end = end_of_unit(rest);
                let unit = find(&rest[..end])?;
                rest = rest[end..].trim_start();
                unit
            }
        };
        let basic = match unit.symbol {
            "°C" => number + 273.15,
            "°F" => (number + 459.67) / 1.8,
            _ => number * unit.size,
        };
        total = match total {
            None => Some((basic, unit, unit)),
            Some((sum, first, _)) if first.measure == unit.measure => {
                // Temperatures cannot be added like this.
                (unit.measure != Temperature).then_some((sum + basic, first, unit))
            }
            Some(_) => None,
        };
        total?;
    }
    total
}

/// The unit that a number with so many digits is in after this one, if nobody says.
fn smaller(last: &Unit, number: f64, digits: usize) -> Option<&'static Unit> {
    let (_, smaller, most, least) = SMALLER.iter().find(|(unit, ..)| *unit == last.symbol)?;
    let fits = (0.0..*most).contains(&number) && digits >= *least;
    fits.then(|| find(smaller)).flatten()
}

/// Where the unit at the beginning of `text` ends: at the next number. The digit
/// in m2 or ft3 is no number.
fn end_of_unit(text: &str) -> usize {
    let mut before = ' ';
    for (at, letter) in text.char_indices() {
        let next = text[at + letter.len_utf8()..].chars().next();
        let is_power = matches!(letter, '2' | '3')
            && before.is_alphabetic()
            && next.is_none_or(char::is_whitespace);
        if letter.is_ascii_digit() && !is_power {
            return at;
        }
        before = letter;
    }
    text.len()
}

/// Writes a converted number with the digits that are worth reading. As from
/// [`calc::show`](crate::calc::show), it has a point.
pub fn show(value: f64) -> String {
    let size = value.abs();
    let digits = if size >= 1000.0 {
        1
    } else if size >= 1.0 {
        2
    } else {
        5
    };
    let scale = 10_f64.powi(digits);
    let rounded = (value * scale).round() / scale;
    // Very small amounts would turn into nothing.
    let value = if rounded == 0.0 { value } else { rounded };
    crate::calc::show(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str, expected: f64, unit: &str) {
        let converted = convert(text, Region::USUAL);
        let converted = converted.unwrap_or_else(|| panic!("{text} was not understood"));
        assert_eq!(converted.unit, unit, "{text}");
        let off = (converted.value - expected).abs();
        assert!(off <= expected.abs() * 1e-4, "{text} = {converted:?}");
    }

    #[test]
    fn units_are_converted() {
        check("10 km in miles", 6.21371, "mi");
        check("5 ft to cm", 152.4, "cm");
        check("100 mph as km/h", 160.934, "km/h");
        check("1 GiB in MB", 1073.74, "MB");
        check("100 Mbit to MB", 12.5, "MB");
        check("90 min in h", 1.5, "h");
        check("2 cups to ml", 473.176, "ml");
        check("1 acre in m2", 4046.86, "m²");
        check("180° in rad", std::f64::consts::PI, "rad");
        check("1,5 kg = g", 1500.0, "g");
        check("1,500 g in kg", 1.5, "kg");
        check("12 000 km in mi", 7456.45, "mi");
        let german = Region::new(false, ",", ".");
        assert_eq!(convert("1.500 g in kg", german).unwrap().value, 1.5);
    }

    #[test]
    fn temperatures_have_different_zeros() {
        check("20 °C in °F", 68.0, "°F");
        check("72f", 22.2222, "°C");
        check("-40 c", -40.0, "°F");
        check("0 K to celsius", -273.15, "°C");
    }

    #[test]
    fn a_unit_alone_has_a_counterpart() {
        check("10km", 6.21371, "mi");
        check("5 in", 12.7, "cm");
        check("3 in in mm", 76.2, "mm");
        check("70 kg", 154.324, "lb");
        let time = convert("90 min", Region::USUAL);
        assert_eq!(time, None, "that is rather a countdown");
    }

    #[test]
    fn feet_and_inches_belong_together() {
        check("5' 11\" to cm", 180.34, "cm");
        check("5 ft 11 in in cm", 180.34, "cm");
        for text in ["5'11\"", "5 ft 11", "5'11", "5’11”", "5 feet 11"] {
            check(text, 180.34, "cm");
        }
        check("6 ft", 1.8288, "m");
        check("5 ft 11 to m", 1.8034, "m");
        check("1 m 80 in ft", 5.90551, "ft");
        check("1 h 30 in min", 90.0, "min");
        check("10 st 7", 66.678, "kg");
        check("5ft2in to cm", 157.48, "cm");
        check("1 m 80 cm in ft", 5.90551, "ft");
        check("100 ft2 in m2", 9.2903, "m²");
        for text in ["5 ft 11 kg", "5 ft 13", "5 ft -1", "1 m 5 in ft", "5 km 11"] {
            assert_eq!(convert(text, Region::USUAL), None, "{text}");
        }
    }

    #[test]
    fn what_makes_no_sense_is_not_converted() {
        for text in [
            "",
            "km",
            "10",
            "10 km in kg",
            "10 km in km",
            "in in in",
            "hello world",
            "10 apples",
            "ten km",
            "1.2.3 km",
            "20 c 3 c in f",
        ] {
            assert_eq!(convert(text, Region::USUAL), None, "{text}");
        }
    }

    #[test]
    fn every_counterpart_is_a_unit_of_the_same_kind() {
        for unit in UNITS {
            let same = UNITS.iter().filter(|other| other.symbol == unit.symbol);
            assert_eq!(same.count(), 1, "{}", unit.symbol);
            if !unit.counterpart.is_empty() {
                let other = find(unit.counterpart).unwrap();
                assert_eq!(other.symbol, unit.counterpart);
                assert_eq!(other.measure, unit.measure, "{}", unit.symbol);
            }
        }
    }

    #[test]
    fn results_are_short() {
        assert_eq!(show(6.213_711_922), "6.21");
        assert_eq!(show(1_609.344), "1609.3");
        assert_eq!(show(0.001_234_567), "0.00123");
        assert_eq!(show(0.000_000_254), "0.000000254");
        assert_eq!(show(180.34), "180.34");
    }
}
