//! Number texts exactly as .NET writes them (invariant culture), so the bar reads the same as before.

/// `v.ToString("F<d>")`: the exact value of the double, rounded to `d` decimals.
pub fn fixed(v: f64, d: usize) -> String {
    format!("{v:.d$}")
}

/// `v.ToString("0.00")` and friends: .NET first takes 15 significant digits, then rounds half away from zero.
pub fn custom(v: f64, d: usize) -> String {
    let e = format!("{:.14e}", v.abs());
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut digits: Vec<u8> = mant.bytes().filter(|b| b.is_ascii_digit()).map(|b| b - b'0').collect();
    let mut int_len = exp + 1; // digits before the decimal point
    while int_len < 1 {
        digits.insert(0, 0);
        int_len += 1;
    }
    let keep = int_len as usize + d;
    let up = digits.get(keep).is_some_and(|&x| x >= 5);
    digits.resize(keep, 0);
    if up {
        let mut i = keep;
        loop {
            if i == 0 {
                digits.insert(0, 1);
                int_len += 1;
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let mut s = String::new();
    if v.is_sign_negative() {
        s.push('-');
    }
    for (i, b) in digits.iter().enumerate() {
        if i == int_len as usize {
            s.push('.');
        }
        s.push((b + b'0') as char);
    }
    s
}

/// Puts a comma between every three digits of a whole number.
fn group(s: &str) -> String {
    let (sign, digits) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let mut out = String::from(sign);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `v.ToString("N0")` for whole numbers.
pub fn n0(v: i64) -> String {
    group(&v.to_string())
}

/// `v.ToString("#,0")` for a price.
pub fn n0f(v: f64) -> String {
    group(&custom(v, 0))
}

/// The first `n` UTF-16 units of a text (what `Substring(0, n)` gives).
pub fn cut(s: &str, n: usize) -> String {
    let mut used = 0;
    s.chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= n
        })
        .collect()
}

/// Length in UTF-16 units.
pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}
