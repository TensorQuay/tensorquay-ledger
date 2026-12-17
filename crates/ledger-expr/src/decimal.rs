//! Exact decimals (M5 design, section 6.2): a signed 128-bit whole number of units and a scale from 0 to 18. No
//! floating point: `0.1 + 0.2` is exactly `0.3`. A result outside the range is an error, never a wrapped value.

use std::cmp::Ordering;
use std::fmt;

/// The most places a decimal has.
pub const MAX_SCALE: u8 = 18;

/// The largest number of units, either way. `i128::MIN` is left out, so negation never overflows.
const MAX_UNITS: u128 = i128::MAX as u128;

/// Why a number cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberError {
    /// Not a number as the language writes one.
    Syntax,
    /// More than eighteen places.
    Scale,
    /// Outside the range of 128 bits.
    OutOfRange,
    /// Division by zero.
    DivisionByZero,
}

impl fmt::Display for NumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NumberError::Syntax => "not a number",
            NumberError::Scale => "more than 18 places",
            NumberError::OutOfRange => "a number out of range (more than 128 bits)",
            NumberError::DivisionByZero => "division by zero",
        })
    }
}

/// A decimal: `12.50` is 1250 units at scale 2. Two decimals are equal when their values are: `1.0 == 1.00`. Each
/// keeps its scale when printed.
#[derive(Debug, Clone, Copy)]
pub struct Decimal {
    units: i128,
    scale: u8,
}

/// Ten to a power, up to 38.
fn ten_to(power: u8) -> u128 {
    10u128.pow(u32::from(power))
}

/// A 256-bit whole number, for the work between two 128-bit numbers and their result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Wide {
    high: u128,
    low: u128,
}

const HALF: u128 = u64::MAX as u128;

impl Wide {
    fn of(value: u128) -> Wide {
        Wide {
            high: 0,
            low: value,
        }
    }

    /// The full product of two 128-bit numbers.
    fn product(a: u128, b: u128) -> Wide {
        let (a1, a0) = (a >> 64, a & HALF);
        let (b1, b0) = (b >> 64, b & HALF);
        let (p00, p01, p10, p11) = (a0 * b0, a0 * b1, a1 * b0, a1 * b1);
        let middle = (p00 >> 64) + (p01 & HALF) + (p10 & HALF);
        Wide {
            high: p11 + (p01 >> 64) + (p10 >> 64) + (middle >> 64),
            low: (p00 & HALF) | (middle << 64),
        }
    }

    fn bit(self, index: u32) -> u128 {
        if index >= 128 {
            (self.high >> (index - 128)) & 1
        } else {
            (self.low >> index) & 1
        }
    }

    fn with_bit(mut self, index: u32) -> Wide {
        if index >= 128 {
            self.high |= 1 << (index - 128);
        } else {
            self.low |= 1 << index;
        }
        self
    }

    /// The quotient and the remainder of a division by a number that is not zero.
    fn divide(self, divisor: u128) -> (Wide, u128) {
        let mut quotient = Wide::of(0);
        let mut remainder: u128 = 0;
        for index in (0..256).rev() {
            // The remainder stays below the divisor, so twice it plus one is below 2^129: the carry is that bit.
            let carry = remainder >> 127;
            remainder = (remainder << 1) | self.bit(index);
            if carry == 1 || remainder >= divisor {
                remainder = remainder.wrapping_sub(divisor);
                quotient = quotient.with_bit(index);
            }
        }
        (quotient, remainder)
    }

    /// Divided by a number that is not zero, rounded half to even.
    fn divide_rounded(self, divisor: u128) -> Wide {
        let (quotient, remainder) = self.divide(divisor);
        let up = match remainder.cmp(&(divisor - remainder)) {
            Ordering::Greater => true,
            Ordering::Less => false,
            Ordering::Equal => quotient.low & 1 == 1,
        };
        if up { quotient.plus_one() } else { quotient }
    }

    fn plus_one(self) -> Wide {
        match self.low.checked_add(1) {
            Some(low) => Wide { low, ..self },
            None => Wide {
                high: self.high + 1,
                low: 0,
            },
        }
    }

    fn fits(self) -> Option<u128> {
        (self.high == 0 && self.low <= MAX_UNITS).then_some(self.low)
    }
}

impl Decimal {
    /// Units at a scale: refused past 18 places, and at `i128::MIN`.
    pub fn new(units: i128, scale: u8) -> Result<Decimal, NumberError> {
        if scale > MAX_SCALE {
            return Err(NumberError::Scale);
        }
        if units == i128::MIN {
            return Err(NumberError::OutOfRange);
        }
        Ok(Decimal { units, scale })
    }

    /// A number as the parser keeps it: its digits as a whole number, and its scale.
    pub fn written(units: u128, scale: u8) -> Result<Decimal, NumberError> {
        if scale > MAX_SCALE {
            return Err(NumberError::Scale);
        }
        Decimal::signed(false, units, scale)
    }

    /// Zero at a scale.
    pub fn zero(scale: u8) -> Decimal {
        Decimal {
            units: 0,
            scale: scale.min(MAX_SCALE),
        }
    }

    fn signed(negative: bool, magnitude: u128, scale: u8) -> Result<Decimal, NumberError> {
        if magnitude > MAX_UNITS {
            return Err(NumberError::OutOfRange);
        }
        let units = magnitude as i128;
        Ok(Decimal {
            units: if negative { -units } else { units },
            scale,
        })
    }

    /// Read a number from text exactly: an optional sign, digits, and optionally a point and up to 18 more digits.
    pub fn parse(text: &str) -> Result<Decimal, NumberError> {
        let (negative, rest) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let (whole, fraction) = match rest.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (rest, None),
        };
        let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || fraction.is_some_and(|part| !digits(part)) {
            return Err(NumberError::Syntax);
        }
        let fraction = fraction.unwrap_or("");
        if fraction.len() > usize::from(MAX_SCALE) {
            return Err(NumberError::Scale);
        }
        let mut magnitude: u128 = 0;
        for byte in whole.bytes().chain(fraction.bytes()) {
            magnitude = magnitude
                .checked_mul(10)
                .and_then(|m| m.checked_add(u128::from(byte - b'0')))
                .ok_or(NumberError::OutOfRange)?;
        }
        Decimal::signed(negative, magnitude, fraction.len() as u8)
    }

    /// Its units: `12.50` has 1250.
    pub fn units(&self) -> i128 {
        self.units
    }

    /// Its scale: `12.50` has 2.
    pub fn scale(&self) -> u8 {
        self.scale
    }

    pub fn is_zero(&self) -> bool {
        self.units == 0
    }

    pub fn is_negative(&self) -> bool {
        self.units < 0
    }

    fn magnitude(&self) -> u128 {
        self.units.unsigned_abs()
    }

    /// The same value at a larger scale, exactly.
    pub fn at_scale(self, scale: u8) -> Result<Decimal, NumberError> {
        if scale > MAX_SCALE {
            return Err(NumberError::Scale);
        }
        if scale <= self.scale {
            return if scale == self.scale {
                Ok(self)
            } else {
                Err(NumberError::Scale)
            };
        }
        let units = self
            .units
            .checked_mul(ten_to(scale - self.scale) as i128)
            .ok_or(NumberError::OutOfRange)?;
        Decimal::new(units, scale)
    }

    /// The sum, at the larger scale.
    pub fn plus(self, other: Decimal) -> Result<Decimal, NumberError> {
        let scale = self.scale.max(other.scale);
        let (a, b) = (self.at_scale(scale)?, other.at_scale(scale)?);
        let units = a
            .units
            .checked_add(b.units)
            .ok_or(NumberError::OutOfRange)?;
        Decimal::new(units, scale)
    }

    /// The difference, at the larger scale.
    pub fn minus(self, other: Decimal) -> Result<Decimal, NumberError> {
        self.plus(other.negated())
    }

    /// The negative. Never out of range, as `i128::MIN` is never a decimal.
    pub fn negated(self) -> Decimal {
        Decimal {
            units: -self.units,
            scale: self.scale,
        }
    }

    /// The product: the scales add, and past 18 places it rounds half to even at 18.
    pub fn times(self, other: Decimal) -> Result<Decimal, NumberError> {
        let product = Wide::product(self.magnitude(), other.magnitude());
        let scale = self.scale + other.scale;
        let (product, scale) = if scale > MAX_SCALE {
            (product.divide_rounded(ten_to(scale - MAX_SCALE)), MAX_SCALE)
        } else {
            (product, scale)
        };
        let magnitude = product.fits().ok_or(NumberError::OutOfRange)?;
        Decimal::signed(self.is_negative() != other.is_negative(), magnitude, scale)
    }

    /// The quotient at scale 18, rounded half to even.
    pub fn divided_by(self, other: Decimal) -> Result<Decimal, NumberError> {
        if other.is_zero() {
            return Err(NumberError::DivisionByZero);
        }
        // a / b at scale 18 is (a's units × 10^(18 + b's scale − a's scale)) / b's units.
        let power = MAX_SCALE + other.scale - self.scale;
        let numerator = Wide::product(self.magnitude(), ten_to(power));
        let quotient = numerator.divide_rounded(other.magnitude());
        let magnitude = quotient.fits().ok_or(NumberError::OutOfRange)?;
        Decimal::signed(
            self.is_negative() != other.is_negative(),
            magnitude,
            MAX_SCALE,
        )
    }

    /// Rounded half to even to a number of places from 0 to 18; more places than it has are added exactly.
    pub fn rounded(self, places: u8) -> Result<Decimal, NumberError> {
        if places > MAX_SCALE {
            return Err(NumberError::Scale);
        }
        if places >= self.scale {
            return self.at_scale(places);
        }
        let magnitude = Wide::of(self.magnitude())
            .divide_rounded(ten_to(self.scale - places))
            .fits()
            .ok_or(NumberError::OutOfRange)?;
        Decimal::signed(self.is_negative(), magnitude, places)
    }

    /// The magnitude at a scale from this one's up to 18, wide enough never to overflow.
    fn wide_at(&self, scale: u8) -> Wide {
        Wide::product(self.magnitude(), ten_to(scale - self.scale))
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// By value, whatever the scales: both are brought to the larger, wide enough never to overflow.
impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let sign = |d: &Decimal| d.units.signum();
        match sign(self).cmp(&sign(other)) {
            Ordering::Equal => {}
            unequal => return unequal,
        }
        let scale = self.scale.max(other.scale);
        let by_size = self.wide_at(scale).cmp(&other.wide_at(scale));
        if self.is_negative() {
            by_size.reverse()
        } else {
            by_size
        }
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.magnitude().to_string();
        let scale = usize::from(self.scale);
        let sign = if self.is_negative() { "-" } else { "" };
        if scale == 0 {
            return write!(f, "{sign}{digits}");
        }
        let padded = if digits.len() <= scale {
            format!("{}{digits}", "0".repeat(scale + 1 - digits.len()))
        } else {
            digits
        };
        let point = padded.len() - scale;
        write!(f, "{sign}{}.{}", &padded[..point], &padded[point..])
    }
}
