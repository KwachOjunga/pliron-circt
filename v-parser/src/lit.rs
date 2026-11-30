//! Number literal parsing (IEEE 1800-2017 §5.7.1), at any width.
//!
//! The parser works on the literal's source text, so it does not depend on how
//! `sv-parser` splits a number into size, base and digits.

use crate::ast::Literal;

/// Why a literal was rejected. The caller turns this into a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralError {
    /// FE702: the value needs more bits than the size gives.
    TooWide { text: String, size: u32 },
    /// The text is not a number this parser understands (FE100).
    Malformed(String),
    /// A zero size, `0'h1` (FE703).
    ZeroSize(String),
}

/// Widest literal accepted, to bound memory on hostile input.
const MAX_WIDTH: u32 = 1 << 20;

/// Parse an integral literal such as `8'hFF`, `4'b10?x`, `'o17`, `12'sd5`, `42`.
pub fn parse_literal(text: &str) -> Result<Literal, LiteralError> {
    let clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .collect();
    let malformed = || LiteralError::Malformed(text.to_string());

    let Some(tick) = clean.find('\'') else {
        // Unsized decimal: signed, at least 32 bits.
        if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_digit()) {
            return Err(malformed());
        }
        let bits = decimal_to_bits(&clean).ok_or_else(malformed)?;
        // At least 32 bits; a longer value keeps all its bits.
        let width = (bits.len() as u32).max(32);
        return Ok(make(None, true, width, bits, vec![], vec![], text));
    };

    let size_txt = &clean[..tick];
    let rest = &clean[tick + 1..];
    let size = if size_txt.is_empty() {
        None
    } else {
        let s: u32 = size_txt.parse().map_err(|_| malformed())?;
        if s == 0 {
            return Err(LiteralError::ZeroSize(text.to_string()));
        }
        if s > MAX_WIDTH {
            return Err(malformed());
        }
        Some(s)
    };

    let mut chars = rest.chars();
    let mut signed = false;
    let mut base = chars.next().ok_or_else(malformed)?;
    if base == 's' || base == 'S' {
        signed = true;
        base = chars.next().ok_or_else(malformed)?;
    }
    let digits: String = chars.collect();
    if digits.is_empty() {
        return Err(malformed());
    }

    // Digits as (value, x, z) triples, least significant bit first.
    let mut v = Vec::new();
    let mut x = Vec::new();
    let mut z = Vec::new();
    match base.to_ascii_lowercase() {
        'b' | 'o' | 'h' => {
            let per = match base.to_ascii_lowercase() {
                'b' => 1,
                'o' => 3,
                _ => 4,
            };
            for c in digits.chars().rev() {
                let (val, xb, zb) = match c.to_ascii_lowercase() {
                    'x' => (0, true, false),
                    'z' | '?' => (0, false, true),
                    d => {
                        let n = d.to_digit(16).ok_or_else(malformed)?;
                        if n >= (1 << per) {
                            return Err(malformed());
                        }
                        (n, false, false)
                    }
                };
                for i in 0..per {
                    v.push((val >> i) & 1 == 1);
                    x.push(xb);
                    z.push(zb);
                }
            }
        }
        'd' => {
            let lower = digits.to_ascii_lowercase();
            if lower == "x" || lower == "z" || lower == "?" {
                // `8'dx`: every bit is x (or z).
                let w = size.unwrap_or(32) as usize;
                v = vec![false; w];
                x = vec![lower == "x"; w];
                z = vec![lower != "x"; w];
            } else {
                if !digits.chars().all(|c| c.is_ascii_digit()) {
                    return Err(malformed());
                }
                v = decimal_to_bits(&digits).ok_or_else(malformed)?;
                x = vec![false; v.len()];
                z = vec![false; v.len()];
            }
        }
        _ => return Err(malformed()),
    }

    // Drop leading zero (not x/z) digits beyond what is needed.
    while v.len() > 1 && !v[v.len() - 1] && !x[x.len() - 1] && !z[z.len() - 1] {
        v.pop();
        x.pop();
        z.pop();
    }

    let width = match size {
        Some(s) => s,
        None => (v.len() as u32).max(32),
    };
    if (v.len() as u32) > width {
        return Err(LiteralError::TooWide {
            text: text.to_string(),
            size: width,
        });
    }
    // Extend: x/z in the leading digit extends as x/z, otherwise zeros.
    let top_x = *x.last().unwrap_or(&false);
    let top_z = *z.last().unwrap_or(&false);
    while (v.len() as u32) < width {
        v.push(false);
        x.push(top_x);
        z.push(top_z);
    }
    Ok(make(size, signed, width, v, x, z, text))
}

fn make(
    size: Option<u32>,
    signed: bool,
    width: u32,
    mut value: Vec<bool>,
    mut x: Vec<bool>,
    mut z: Vec<bool>,
    text: &str,
) -> Literal {
    value.resize(width as usize, false);
    x.resize(width as usize, false);
    z.resize(width as usize, false);
    Literal {
        size,
        signed,
        width,
        value,
        x_mask: x,
        z_mask: z,
        text: text.to_string(),
    }
}

/// Convert a decimal digit string to bits, least significant first, with no
/// leading zeros (but at least one bit).
fn decimal_to_bits(digits: &str) -> Option<Vec<bool>> {
    // Little-endian base-2^32 limbs.
    let mut limbs: Vec<u32> = vec![0];
    for c in digits.chars() {
        let d = c.to_digit(10)? as u64;
        let mut carry = d;
        for limb in limbs.iter_mut() {
            let t = (*limb as u64) * 10 + carry;
            *limb = t as u32;
            carry = t >> 32;
        }
        if carry > 0 {
            limbs.push(carry as u32);
        }
        if limbs.len() as u32 * 32 > MAX_WIDTH {
            return None;
        }
    }
    let mut bits = Vec::with_capacity(limbs.len() * 32);
    for limb in limbs {
        for i in 0..32 {
            bits.push((limb >> i) & 1 == 1);
        }
    }
    while bits.len() > 1 && !bits[bits.len() - 1] {
        bits.pop();
    }
    Some(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(l: &Literal) -> u128 {
        l.value
            .iter()
            .enumerate()
            .fold(0u128, |acc, (i, b)| acc | ((*b as u128) << i))
    }

    #[test]
    fn sized_bases() {
        let l = parse_literal("8'hFF").unwrap();
        assert_eq!((l.width, bits(&l), l.signed), (8, 0xff, false));
        let l = parse_literal("4'b1010").unwrap();
        assert_eq!((l.width, bits(&l)), (4, 0b1010));
        let l = parse_literal("12'd7").unwrap();
        assert_eq!((l.width, bits(&l)), (12, 7));
        let l = parse_literal("6'o17").unwrap();
        assert_eq!((l.width, bits(&l)), (6, 0o17));
        let l = parse_literal("8'shF0").unwrap();
        assert!(l.signed);
    }

    #[test]
    fn unsized_literals() {
        let l = parse_literal("42").unwrap();
        assert_eq!((l.width, bits(&l), l.signed, l.size), (32, 42, true, None));
        let l = parse_literal("'hFF").unwrap();
        assert_eq!((l.width, l.signed), (32, false));
    }

    #[test]
    fn wide_literals_are_exact() {
        let l = parse_literal("72'hFF_0000_0000_0000_0001").unwrap();
        assert_eq!(l.width, 72);
        assert!(l.value[0] && l.value[64] && l.value[71] && !l.value[63]);
        // 2^100 - 1 fits in 100 bits; 2^100 does not.
        let l = parse_literal("100'd1267650600228229401496703205375").unwrap();
        assert!(l.value.iter().all(|b| *b));
        assert!(parse_literal("100'd1267650600228229401496703205376").is_err());
    }

    #[test]
    fn too_wide_is_an_error() {
        assert!(matches!(
            parse_literal("4'h1F"),
            Err(LiteralError::TooWide { size: 4, .. })
        ));
        // Leading zero digits are fine.
        assert!(parse_literal("4'h0F").is_ok());
    }

    #[test]
    fn four_state_digits() {
        let l = parse_literal("4'b10x1").unwrap();
        assert_eq!(bits(&l), 0b1001);
        assert!(l.x_mask[1] && !l.x_mask[0]);
        let l = parse_literal("4'b1?z0").unwrap();
        assert!(l.z_mask[1] && l.z_mask[2]);
        // Leading x extends.
        let l = parse_literal("8'bx").unwrap();
        assert!(l.x_mask.iter().all(|b| *b));
        assert!(parse_literal("0'h1").is_err());
    }
}
