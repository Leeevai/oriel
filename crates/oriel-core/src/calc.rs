//! A calculator for what people type.

use crate::region::Region;
use std::f64::consts::{E, PI, TAU};

/// The deepest that brackets and signs can be nested.
const DEEPEST: u32 = 60;

/// What a calculation comes to.
#[derive(Debug, PartialEq)]
pub struct Answer {
    /// The number, as [`show`] writes it.
    pub digits: String,
    /// What has to be said about it, if anything.
    pub note: &'static str,
}

/// Works out `text`. There is nothing if that is no calculation, and more than one answer if
/// it can mean several things: nobody knows what the 90 in `sin(90)` is measured in.
///
/// Percentages work as on a pocket calculator: `80 + 10%` is 88.
pub fn answers(text: &str, region: Region) -> Vec<Answer> {
    if let Some(digits) = rebased(text, region) {
        return vec![Answer { digits, note: "" }];
    }
    let tokens = tokens(text, region).unwrap_or_default();
    let has_angles = tokens
        .iter()
        .any(|token| matches!(token, Token::Function(function) if function.angle != Angle::None));
    let is_in_degrees = tokens.iter().any(|token| matches!(token, Token::Sign('°')));
    let has_pi = tokens
        .iter()
        .any(|token| matches!(token, Token::Number(number) if [PI, TAU].contains(number)));
    let ways: &[(bool, &str)] = match (has_angles, is_in_degrees || has_pi) {
        (true, false) => &[(false, "In radians"), (true, "In degrees")],
        // An angle alone is something to convert.
        (false, _) if is_in_degrees => &[],
        _ => &[(false, "")],
    };
    let answer = |(in_degrees, note): &(bool, &'static str)| {
        let digits = show(evaluate(&tokens, *in_degrees)?);
        Some(Answer { digits, note })
    };
    ways.iter().filter_map(answer).collect()
}

/// Writes a number with another base, as in `255 in hex`. One like `0x1f` does not have to
/// say with which.
fn rebased(text: &str, region: Region) -> Option<String> {
    const BASES: [(&str, u32); 8] = [
        ("hex", 16),
        ("hexadecimal", 16),
        ("dec", 10),
        ("decimal", 10),
        ("oct", 8),
        ("octal", 8),
        ("bin", 2),
        ("binary", 2),
    ];
    let text = text.trim().to_lowercase();
    let mut joints = [" in ", " to ", " as "].iter();
    let (amount, base) = match joints.find_map(|joint| text.rsplit_once(joint)) {
        Some((amount, wanted)) => {
            let known = BASES.iter().find(|(name, _)| *name == wanted.trim())?;
            (amount, known.1)
        }
        None => (&*text, 10),
    };
    let tokens = tokens(amount, region)?;
    let number = match tokens[..] {
        [Token::Number(number)] if amount.len() < text.len() || in_base(&text).is_some() => number,
        _ if amount.len() < text.len() => evaluate(&tokens, false)?,
        _ => return None,
    };
    if base == 10 {
        return Some(show(number));
    }
    // Larger numbers have digits that are not right any more.
    let is_exact = number.fract() == 0.0 && number.abs() < 9e15;
    let size = number.abs() as u64;
    let digits = match base {
        16 => format!("{size:#x}"),
        8 => format!("{size:#o}"),
        _ => format!("{size:#b}"),
    };
    let sign = if number < 0.0 { "-" } else { "" };
    is_exact.then(|| format!("{sign}{digits}"))
}

/// A number alone is no calculation.
fn evaluate(tokens: &[Token], in_degrees: bool) -> Option<f64> {
    if tokens.len() < 2 {
        return None;
    }
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
        in_degrees,
    };
    let value = parser.sum()?.plain();
    let complete = parser.at == tokens.len();
    (complete && value.is_finite()).then_some(value)
}

/// Writes a number with at most ten digits after the point. [`Region::number`] gives it
/// the signs that people know.
pub fn show(number: f64) -> String {
    let size = number.abs();
    if size != 0.0 && !(1e-9..1e15).contains(&size) {
        let text = format!("{number:.9e}");
        let (digits, exponent) = text.split_once('e').unwrap_or((&text, "0"));
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        return format!("{digits}e{exponent}");
    }
    // Numbers have 15 digits or so that can be trusted.
    let before = if size < 1.0 {
        1
    } else {
        size.log10() as usize + 1
    };
    let digits = 14_usize.saturating_sub(before).min(10);
    let text = format!("{size:.digits$}");
    let text = match text.split_once('.') {
        Some((whole, part)) if part.trim_end_matches('0').is_empty() => whole,
        Some(_) => text.trim_end_matches('0'),
        None => &text,
    };
    let sign = if number < 0.0 && text != "0" { "-" } else { "" };
    format!("{sign}{text}")
}

#[derive(Clone, Copy)]
enum Token {
    Number(f64),
    /// One of the signs below, or a bracket.
    Sign(char),
    Function(Function),
    /// Between two numbers: the rest of a division, a part of something, or what is left
    /// without that part.
    Rest,
    Of,
    Off,
}

#[derive(Clone, Copy)]
struct Function {
    name: &'static str,
    run: fn(f64) -> f64,
    angle: Angle,
}

/// Where a function has to do with an angle.
#[derive(Clone, Copy, PartialEq)]
enum Angle {
    None,
    Before,
    After,
}

const fn function(name: &'static str, run: fn(f64) -> f64, angle: Angle) -> Function {
    Function { name, run, angle }
}

/// The longer names come first.
const FUNCTIONS: [Function; 18] = [
    function("asin", f64::asin, Angle::After),
    function("acos", f64::acos, Angle::After),
    function("atan", f64::atan, Angle::After),
    function("sqrt", f64::sqrt, Angle::None),
    function("cbrt", f64::cbrt, Angle::None),
    function("round", f64::round, Angle::None),
    function("floor", f64::floor, Angle::None),
    function("ceil", f64::ceil, Angle::None),
    function("log10", f64::log10, Angle::None),
    function("log2", f64::log2, Angle::None),
    function("sin", |angle| even(angle.sin()), Angle::Before),
    function("cos", |angle| even(angle.cos()), Angle::Before),
    function(
        "tan",
        |angle| even(angle.sin()) / even(angle.cos()),
        Angle::Before,
    ),
    function("exp", f64::exp, Angle::None),
    function("abs", f64::abs, Angle::None),
    function("log", f64::log10, Angle::None),
    function("ln", f64::ln, Angle::None),
    function("√", f64::sqrt, Angle::None),
];

/// The sine of pi is not quite nothing, since pi has more digits than fit.
fn even(value: f64) -> f64 {
    if value.abs() < 1e-14 { 0.0 } else { value }
}

fn tokens(text: &str, region: Region) -> Option<Vec<Token>> {
    let text = text.trim().trim_end_matches('=').to_lowercase();
    let text = text.replace("**", "^");
    let mut tokens = Vec::new();
    let mut rest = text.as_str();
    // Whether there is a space before this, and whether there was one before a percent sign.
    let (mut is_apart, mut was_apart) = (false, false);
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = rest.trim_start();
            is_apart = true;
            continue;
        }
        let (token, length) = if first.is_ascii_digit() || first == '.' {
            let decimal = || {
                let (number, length) = region.read(rest)?;
                let (exponent, more) = exponent(&rest[length..]);
                Some((number * 10_f64.powi(exponent), length + more))
            };
            let (number, length) = in_base(rest).or_else(decimal)?;
            (Token::Number(number), length)
        } else if let Some(function) = FUNCTIONS
            .iter()
            .find(|function| rest.starts_with(function.name))
            .filter(|function| !continues(&rest[function.name.len()..]))
        {
            (Token::Function(*function), function.name.len())
        } else if let Some((name, token)) = [
            ("mod", Token::Rest),
            ("of", Token::Of),
            ("off", Token::Off),
            ("pi", Token::Number(PI)),
            ("π", Token::Number(PI)),
            ("tau", Token::Number(TAU)),
            ("e", Token::Number(E)),
            ("degrees", Token::Sign('°')),
            ("deg", Token::Sign('°')),
        ]
        .iter()
        .find(|(name, _)| rest.starts_with(name) && !continues(&rest[name.len()..]))
        {
            (*token, name.len())
        } else {
            let sign = match first {
                '+' | '-' | '*' | '/' | '^' | '%' | '!' | '°' | '(' | ')' => first,
                '×' | '·' => '*',
                // Many people write 3x4.
                'x' if matches!(
                    tokens.last(),
                    Some(Token::Number(_) | Token::Sign(')' | '%'))
                ) =>
                {
                    '*'
                }
                '÷' => '/',
                '−' | '–' => '-',
                _ => return None,
            };
            (Token::Sign(sign), first.len_utf8())
        };
        let begins = matches!(
            token,
            Token::Number(_) | Token::Function(_) | Token::Sign('(')
        );
        if let Some(before @ Token::Sign('%')) = tokens.last_mut().filter(|_| begins) {
            // 10 % 3 is the rest of a division, but 10% 3 could be anything.
            if is_apart != was_apart {
                return None;
            }
            *before = Token::Rest;
        }
        if matches!(token, Token::Sign('%')) {
            was_apart = is_apart;
        }
        is_apart = false;
        tokens.push(token);
        rest = &rest[length..];
    }
    Some(tokens)
}

/// Reads what comes after the 1 in `1e20`, and says how long it is.
fn exponent(text: &str) -> (i32, usize) {
    let digits = text.strip_prefix('e').unwrap_or_default();
    let start = usize::from(digits.starts_with(['+', '-']));
    let end = digits[start..].find(|c: char| !c.is_ascii_digit());
    let end = end.map_or(digits.len(), |end| start + end);
    match digits[..end].parse() {
        Ok(exponent) => (exponent, 1 + end),
        Err(_) => (0, 0),
    }
}

/// Whether a word goes on here.
fn continues(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_alphabetic())
}

/// Reads a number such as `0xff` at the beginning of a text, and says how long it is.
fn in_base(text: &str) -> Option<(f64, usize)> {
    let bases = [("0x", 16), ("0b", 2), ("0o", 8)];
    let mut found = bases.iter().filter_map(|(prefix, base)| {
        let digits = text.strip_prefix(prefix)?;
        let end = digits.find(|c: char| !c.is_digit(*base));
        let end = end.unwrap_or(digits.len());
        let number = i64::from_str_radix(&digits[..end], *base).ok()?;
        Some((number as f64, prefix.len() + end))
    });
    found.next()
}

/// A number, and whether it counts hundredths of something.
#[derive(Clone, Copy)]
struct Amount {
    number: f64,
    percent: bool,
}

impl Amount {
    fn new(number: f64) -> Self {
        Self {
            number,
            percent: false,
        }
    }

    fn plain(self) -> f64 {
        if self.percent {
            self.number / 100.0
        } else {
            self.number
        }
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    at: usize,
    depth: u32,
    /// Whether angles are in degrees if nobody says so.
    in_degrees: bool,
}

impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).copied()
    }

    /// Goes on if the next token is this sign.
    fn eat(&mut self, sign: char) -> bool {
        let found = matches!(self.peek(), Some(Token::Sign(found)) if found == sign);
        self.at += usize::from(found);
        found
    }

    fn sum(&mut self) -> Option<Amount> {
        let mut left = self.product()?;
        loop {
            let sign = if self.eat('+') {
                1.0
            } else if self.eat('-') {
                -1.0
            } else {
                return Some(left);
            };
            let right = self.product()?;
            left = match (left.percent, right.percent) {
                (true, true) => Amount {
                    number: left.number + sign * right.number,
                    percent: true,
                },
                // So much of the number before is added or taken away.
                (false, true) => Amount::new(left.number * (1.0 + sign * right.plain())),
                _ => Amount::new(left.plain() + sign * right.plain()),
            };
        }
    }

    fn product(&mut self) -> Option<Amount> {
        let mut left = self.power()?;
        loop {
            let operation: fn(f64, f64) -> f64 = match self.peek() {
                Some(Token::Sign('*') | Token::Of) => |a, b| a * b,
                Some(Token::Sign('/')) => |a, b| a / b,
                Some(Token::Rest) => f64::rem_euclid,
                Some(Token::Off) if left.percent => |a, b| b * (1.0 - a),
                // Nothing in between means times: 2pi, 3(4 + 5).
                Some(Token::Number(_) | Token::Function(_) | Token::Sign('(')) => {
                    if matches!(self.tokens[self.at - 1], Token::Number(_))
                        && matches!(self.peek(), Some(Token::Number(number)) if !is_constant(number))
                    {
                        return None;
                    }
                    self.at -= 1;
                    |a, b| a * b
                }
                _ => return Some(left),
            };
            self.at += 1;
            let right = self.power()?;
            left = Amount::new(operation(left.plain(), right.plain()));
        }
    }

    fn power(&mut self) -> Option<Amount> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return None;
        }
        let value = if self.eat('-') {
            let value = self.power()?;
            Amount {
                number: -value.number,
                ..value
            }
        } else if self.eat('+') {
            self.power()?
        } else {
            let base = self.single()?;
            if self.eat('^') {
                let exponent = self.power()?;
                Amount::new(base.plain().powf(exponent.plain()))
            } else {
                base
            }
        };
        self.depth -= 1;
        Some(value)
    }

    fn single(&mut self) -> Option<Amount> {
        let mut value = match self.peek()? {
            Token::Number(number) => {
                self.at += 1;
                Amount::new(number)
            }
            Token::Sign('(') => {
                self.at += 1;
                self.depth += 1;
                let value = self.sum()?;
                self.depth -= 1;
                // The last bracket may still be missing while someone types.
                if !self.eat(')') && self.peek().is_some() {
                    return None;
                }
                value
            }
            Token::Function(function) => {
                self.at += 1;
                let value = self.power()?.plain();
                Amount::new(match function.angle {
                    Angle::Before if self.in_degrees => (function.run)(value.to_radians()),
                    Angle::After if self.in_degrees => (function.run)(value).to_degrees(),
                    _ => (function.run)(value),
                })
            }
            _ => return None,
        };
        loop {
            if self.eat('%') {
                value = Amount {
                    number: value.plain(),
                    percent: true,
                };
            } else if self.eat('!') {
                value = Amount::new(factorial(value.plain())?);
            } else if self.eat('°') {
                value = Amount::new(value.plain().to_radians());
            } else {
                return Some(value);
            }
        }
    }
}

/// Whether a number was written as a name, such as pi.
fn is_constant(number: f64) -> bool {
    [PI, TAU, E].contains(&number)
}

fn factorial(number: f64) -> Option<f64> {
    let fits = (0.0..=170.0).contains(&number) && number.fract() == 0.0;
    fits.then(|| (1..=number as u32).map(f64::from).product())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(text: &str, region: Region) -> Option<f64> {
        evaluate(&tokens(text, region)?, false)
    }

    fn check(text: &str, expected: f64) {
        let value = result(text, Region::USUAL);
        let value = value.unwrap_or_else(|| panic!("{text} is no calculation"));
        assert!((value - expected).abs() < 1e-9, "{text} = {value}");
    }

    #[test]
    fn products_come_before_sums() {
        check("1 + 2 * 3", 7.0);
        check("(1 + 2) * 3", 9.0);
        check("10 - 4 - 3", 3.0);
        check("2 ^ 3 ^ 2", 512.0);
        check("-2 ^ 2", -4.0);
        check("2 ^ -1", 0.5);
        check("2 ** 10 =", 1024.0);
        check("17 mod 5", 2.0);
        check("10 % 3", 1.0);
        check("10%4 + 1", 3.0);
        check("17 % (2 + 3)", 2.0);
        check("5!", 120.0);
    }

    #[test]
    fn signs_can_be_written_in_many_ways() {
        check("3 × 4 ÷ 2", 6.0);
        check("3x4", 12.0);
        check("7 − 2", 5.0);
        check("2pi", TAU);
        check("3(4 + 5)", 27.0);
        check("sqrt(16) + √9", 7.0);
        check("sqrt 16", 4.0);
        check("ln e", 1.0);
        check("log10(100) + log2 8", 5.0);
        check("(1 + 2", 3.0);
        check("0xff + 0b11", 258.0);
        check("1e3 + 2.5e-1", 1000.25);
        check("2e+3 / 2", 1000.0);
        check("2e", 2.0 * E);
        check("2e - 3", 2.0 * E - 3.0);
    }

    #[test]
    fn percentages_work_like_on_a_pocket_calculator() {
        check("80 + 10%", 88.0);
        check("80 - 25%", 60.0);
        check("20% of 50", 10.0);
        check("50 * 10%", 5.0);
        check("10% + 5%", 0.15);
        check("19%", 0.19);
        check("10% x 80", 8.0);
        check("10 % - 3", -2.9);
        check("20% off 80", 64.0);
        check("20% off 80 + 6", 70.0);
    }

    #[test]
    fn angles_say_what_they_are_in_or_mean_both() {
        let found = |text| {
            let answers = answers(text, Region::USUAL).into_iter();
            let words = answers.map(|answer| format!("{} {}", answer.digits, answer.note));
            words.collect::<Vec<_>>()
        };
        let both = ["0.8939966636 In radians", "1 In degrees"];
        assert_eq!(found("sin(90)"), both);
        assert_eq!(found("atan 1")[1], "45 In degrees");
        for (text, only) in [
            ("sin(90°)", "1 "),
            ("cos 60 deg", "0.5 "),
            ("tan(45 degrees)", "1 "),
            ("sin(180°)", "0 "),
            ("sin(pi)", "0 "),
            ("cos(2π)", "1 "),
            ("sqrt(16)", "4 "),
        ] {
            assert_eq!(found(text), [only], "{text}");
        }
        assert!(found("tan(90°)").is_empty(), "there is none");
        assert!(found("90°").is_empty());
    }

    #[test]
    fn numbers_can_have_other_bases() {
        let found = |text| {
            let answers = answers(text, Region::USUAL).into_iter();
            answers.map(|answer| answer.digits).next()
        };
        for (text, digits) in [
            ("0x1f", "31"),
            ("0b101", "5"),
            ("0o17 in decimal", "15"),
            ("255 in hex", "0xff"),
            ("1,000 to Binary", "0b1111101000"),
            ("-8 as octal", "-0o10"),
            ("2^8 - 1 in hex", "0xff"),
            ("0x10 in hex", "0x10"),
        ] {
            assert_eq!(found(text).as_deref(), Some(digits), "{text}");
        }
        for text in [
            "31",
            "0x",
            "0xyz",
            "2.5 in hex",
            "1e30 in hex",
            "in hex",
            "5 in cm",
        ] {
            assert_eq!(found(text), None, "{text}");
        }
    }

    #[test]
    fn numbers_can_have_marks() {
        check("1,000 + 1", 1001.0);
        check("1.000.000 + 1", 1_000_001.0);
        check("1,5 * 2", 3.0);
        check("1,234.5 * 2", 2469.0);
        check("1.234,5 * 2", 2469.0);
        check("0,125 * 8", 1.0);
        check("1_000 * 2", 2000.0);
        check("1 000 000 / 4", 250_000.0);
        let german = Region::new(false, ",", ".");
        assert_eq!(result("1.234 * 2", german), Some(2468.0));
        assert_eq!(result("1,5 * 2", german), Some(3.0));
    }

    #[test]
    fn what_is_no_calculation_has_no_result() {
        for text in [
            "",
            "42",
            "pi",
            "hello",
            "2 +",
            "* 3",
            "1 / 0",
            "()",
            "3 4",
            "1,2,3 + 1",
            "sqrt -1",
            "exposure 2",
            "x",
            "%",
            "1 2 + 3",
            "-",
            "171!",
            "2.5!",
            "20 off 80",
            "20% 80",
            "20% offer 80",
        ] {
            assert_eq!(result(text, Region::USUAL), None, "{text}");
        }
        for deep in ["(".repeat(5000), format!("{}1", "-".repeat(5000))] {
            assert_eq!(result(&deep, Region::USUAL), None);
        }
    }

    #[test]
    fn numbers_are_written_with_the_digits_that_count() {
        assert_eq!(show(0.1 + 0.2), "0.3");
        assert_eq!(show(1_234_567.891), "1234567.891");
        assert_eq!(show(-1000.0), "-1000");
        assert_eq!(show(-0.0), "0");
        assert_eq!(show(-0.25), "-0.25");
        assert_eq!(show(1.0 / 3.0), "0.3333333333");
        for (number, text) in [
            (1e20, "1e20"),
            (-2.5e20, "-2.5e20"),
            (1.0 / 3e9, "3.333333333e-10"),
            (1e100, "1e100"),
        ] {
            assert_eq!(show(number), text);
        }
    }
}
