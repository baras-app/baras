//! Separators are removed because SWTOR often loses them at raid-frame sizes.

/// ASCII fold for U+00C0..=U+00FF, indexed by `c - 0xC0`. `×`/`÷` keep the table dense and are stripped
/// by [`is_kept`]; `ß` is deliberately unfolded (see [`fold_char`]).
const LATIN1_FOLD: &[u8; 64] = b"AAAAAAACEEEEIIIIDNOOOOOxOUUUUYP\0aaaaaaaceeeeiiiidnoooooxouuuuypy";

fn fold_char(c: char) -> char {
    let cp = c as u32;

    // `ß` is left for `to_uppercase` ("SS"), as SWTOR renders it on screen; folding to 's' would make the
    // log name one character shorter than the OCR reading.
    if c == 'ß' {
        return c;
    }

    if (0xC0..=0xFF).contains(&cp) {
        return LATIN1_FOLD[(cp - 0xC0) as usize] as char;
    }

    // Latin Extended-A: only characters plausible in a SWTOR name, spelled out (a partial table risks
    // silent off-by-one errors).
    match c {
        'Ā' | 'Ă' | 'Ą' => 'A',
        'ā' | 'ă' | 'ą' => 'a',
        'Ć' | 'Ĉ' | 'Ċ' | 'Č' => 'C',
        'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'Ď' | 'Đ' => 'D',
        'ď' | 'đ' => 'd',
        'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => 'G',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'Ĥ' | 'Ħ' => 'H',
        'ĥ' | 'ħ' => 'h',
        'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => 'I',
        'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'Ĵ' => 'J',
        'ĵ' => 'j',
        'Ķ' => 'K',
        'ķ' => 'k',
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ł' => 'L',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'Ń' | 'Ņ' | 'Ň' => 'N',
        'ń' | 'ņ' | 'ň' => 'n',
        'Ō' | 'Ŏ' | 'Ő' => 'O',
        'ō' | 'ŏ' | 'ő' => 'o',
        'Ŕ' | 'Ŗ' | 'Ř' => 'R',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => 'S',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'Ţ' | 'Ť' | 'Ŧ' => 'T',
        'ţ' | 'ť' | 'ŧ' => 't',
        'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => 'U',
        'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'Ŵ' => 'W',
        'ŵ' => 'w',
        'Ŷ' | 'Ÿ' => 'Y',
        'ŷ' => 'y',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

/// Letters only: SWTOR names never contain digits, so a digit is noise from an icon at the crop edge.
fn is_kept(c: char) -> bool {
    c.is_ascii_alphabetic()
}

fn strip_log_decoration(name: &str) -> &str {
    let name = name.strip_prefix('@').unwrap_or(name);
    match name.find('#') {
        Some(idx) => &name[..idx],
        None => name,
    }
}

/// OCR's marker for a detected but unidentified glyph; SWTOR names cannot contain it.
pub(crate) const WILDCARD: u8 = b'?';

pub fn normalize(name: &str) -> String {
    normalize_impl(name, false)
}

/// `?` survives as a [`WILDCARD`]: dropping it would turn "one unreadable letter" into "one letter short".
pub fn normalize_ocr(name: &str) -> String {
    normalize_impl(name, true)
}

pub fn identified_len(normalized: &str) -> usize {
    normalized.bytes().filter(|&b| b != WILDCARD).count()
}

fn normalize_impl(name: &str, keep_wildcard: bool) -> String {
    let stripped = strip_log_decoration(name);
    let mut out = String::with_capacity(stripped.len());

    for c in stripped.chars() {
        if keep_wildcard && c == WILDCARD as char {
            out.push(c);
            continue;
        }
        let folded = fold_char(c);
        for upper in folded.to_uppercase() {
            if is_kept(upper) {
                out.push(upper);
            }
        }
    }

    out
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let a = a.as_bytes();
    let b = b.as_bytes();

    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }

    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];

    for (i, &ac) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[b.len()]
}

pub fn similarity(a: &str, b: &str) -> f32 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.0;
    }
    1.0 - (edit_distance(a, b) as f32 / longest as f32)
}
