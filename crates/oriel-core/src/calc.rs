//! A calculator for what people type.

use std::f64::consts::{E, PI, TAU};

/// The deepest that brackets and signs can be nested.
const DEEPEST: u32 = 60;

/// Works out `text`, or returns nothing if that is no calculation. A number
/// alone is none either.
///
/// Percentages work as on a pocket calculator: `80 + 10%` is 88.
pub fn evaluate(text: &str) -> Option<f64> {
    let tokens = tokens(text)?;
    if tokens.len() < 2 {
        return None;
    }
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth: 0,
    };
    let value = parser.sum()?.plain();
    let complete = parser.at == tokens.len();
    (complete && value.is_finite()).then_some(value)
}

/// Writes a number with at most ten digits after the point, and with commas
/// between thousands if `grouped`.
pub fn show(number: f64, grouped: bool) -> String {
    let size = number.abs();
    if size != 0.0 && !(1e-9..1e15).contains(&size) {
        return format!("{number:.6e}");
    }
    // Numbers have 15 digits or so that can be trusted.
    let before = if size < 1.0 {
        1
    } else {
        size.log10() as usize + 1
    };
    let digits = 14_usize.saturating_sub(before).min(10);
    let text = format!("{size:.digits$}");
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let mut result = String::new();
    if number < 0.0 && (whole != "0" || !part.is_empty()) {
        result.push('-');
    }
    for (index, digit) in whole.chars().enumerate() {
        if grouped && index > 0 && (whole.len() - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    if !part.is_empty() {
        result.push('.');
        result.push_str(part);
    }
    result
}

#[derive(Clone, Copy)]
enum Token {
    Number(f64),
    /// One of the signs below, or a bracket.
    Sign(char),
    Function(Function),
    /// Between two numbers: the rest of a division, or a part of something.
    Rest,
    Of,
}

type Function = fn(f64) -> f64;

/// Names of functions, the longer ones first.
const FUNCTIONS: [(&str, Function); 18] = [
    ("asin", f64::asin),
    ("acos", f64::acos),
    ("atan", f64::atan),
    ("sqrt", f64::sqrt),
    ("cbrt", f64::cbrt),
    ("round", f64::round),
    ("floor", f64::floor),
    ("ceil", f64::ceil),
    ("log10", f64::log10),
    ("log2", f64::log2),
    ("sin", f64::sin),
    ("cos", f64::cos),
    ("tan", f64::tan),
    ("exp", f64::exp),
    ("abs", f64::abs),
    ("log", f64::log10),
    ("ln", f64::ln),
    ("√", f64::sqrt),
];

fn tokens(text: &str) -> Option<Vec<Token>> {
    let text = text.trim().trim_end_matches('=').to_lowercase();
    let text = text.replace("**", "^");
    let mut tokens = Vec::new();
    let mut rest = text.as_str();
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = rest.trim_start();
            continue;
        }
        let (token, length) = if first.is_ascii_digit() || first == '.' {
            let end = rest.find(|c: char| !c.is_ascii_digit() && !".,_'".contains(c));
            let (number, length) = number(&rest[..end.unwrap_or(rest.len())], rest)?;
            (Token::Number(number), length)
        } else if let Some((name, function)) = FUNCTIONS
            .iter()
            .find(|(name, _)| rest.starts_with(name))
            .filter(|(name, _)| !continues(&rest[name.len()..]))
        {
            (Token::Function(*function), name.len())
        } else if let Some((name, token)) = [
            ("mod", Token::Rest),
            ("of", Token::Of),
            ("pi", Token::Number(PI)),
            ("π", Token::Number(PI)),
            ("tau", Token::Number(TAU)),
            ("e", Token::Number(E)),
        ]
        .iter()
        .find(|(name, _)| rest.starts_with(name) && !continues(&rest[name.len()..]))
        {
            (*token, name.len())
        } else {
            let sign = match first {
                '+' | '-' | '*' | '/' | '^' | '%' | '!' | '(' | ')' => first,
                '×' | '·' => '*',
                // Many people write 3x4.
                'x' if matches!(tokens.last(), Some(Token::Number(_) | Token::Sign(')'))) => '*',
                '÷' => '/',
                '−' | '–' => '-',
                _ => return None,
            };
            (Token::Sign(sign), first.len_utf8())
        };
        tokens.push(token);
        rest = &rest[length..];
    }
    Some(tokens)
}

/// Whether a word goes on here.
fn continues(rest: &str) -> bool {
    rest.starts_with(|c: char| c.is_alphabetic())
}

/// Reads the digits at the beginning of `rest`, and says how much of it they are.
fn number(digits: &str, rest: &str) -> Option<(f64, usize)> {
    for (prefix, base) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(digits) = rest.strip_prefix(prefix) {
            let end = digits
                .find(|c: char| !c.is_digit(base))
                .unwrap_or(digits.len());
            let number = i64::from_str_radix(&digits[..end], base).ok()?;
            return Some((number as f64, prefix.len() + end));
        }
    }
    let plain: String = digits.chars().filter(|c| !"_'".contains(*c)).collect();
    let (points, commas) = (plain.matches('.').count(), plain.matches(',').count());
    let groups = |mark: char| {
        let mut parts = plain.split(['.', ',']).skip(1);
        parts.all(|part| part.len() == 3) && !plain.starts_with([mark, '0'])
    };
    let text = match (points, commas) {
        (_, 0) if points < 2 => plain.clone(),
        // The last mark comes before the digits that are less than one.
        (1.., 1..) if plain.rfind(',') > plain.rfind('.') => {
            plain.replace('.', "").replace(',', ".")
        }
        (1.., 1..) => plain.replace(',', ""),
        (0, 1) if !groups(',') => plain.replace(',', "."),
        (0, _) if groups(',') => plain.replace(',', ""),
        (_, 0) if groups('.') => plain.replace('.', ""),
        _ => return None,
    };
    Some((text.parse().ok()?, digits.len()))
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
                Amount::new(function(self.power()?.plain()))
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

    fn check(text: &str, expected: f64) {
        let value = evaluate(text).unwrap_or_else(|| panic!("{text} is no calculation"));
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
    }

    #[test]
    fn percentages_work_like_on_a_pocket_calculator() {
        check("80 + 10%", 88.0);
        check("80 - 25%", 60.0);
        check("20% of 50", 10.0);
        check("50 * 10%", 5.0);
        check("10% + 5%", 0.15);
        check("19%", 0.19);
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
        ] {
            assert_eq!(evaluate(text), None, "{text}");
        }
        assert_eq!(evaluate(&"(".repeat(5000)), None);
        assert_eq!(evaluate(&format!("{}1", "-".repeat(5000))), None);
    }

    #[test]
    fn numbers_are_written_with_the_digits_that_count() {
        assert_eq!(show(0.1 + 0.2, true), "0.3");
        assert_eq!(show(1_234_567.891, true), "1,234,567.891");
        assert_eq!(show(1_234_567.891, false), "1234567.891");
        assert_eq!(show(-1000.0, true), "-1,000");
        assert_eq!(show(-0.0, true), "0");
        assert_eq!(show(1.0 / 3.0, true), "0.3333333333");
        assert_eq!(show(2e20, true), "2.000000e20");
    }
}
