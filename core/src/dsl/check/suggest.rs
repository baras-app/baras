/// The option closest to a misspelled word, when one is close enough to be what was meant
pub(super) fn closest<'a>(word: &str, options: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let word = word.to_lowercase();
    let limit = (word.chars().count() / 3).max(1);
    options
        .into_iter()
        .map(|option| (distance(&word, &option.to_lowercase()), option))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, option)| option)
}

/// `"; did you mean \`x\`?"`, or nothing
pub(super) fn hint<'a>(word: &str, options: impl IntoIterator<Item = &'a str>) -> String {
    closest(word, options).map_or(String::new(), |found| format!("; did you mean `{found}`?"))
}

/// Edits between two words. `duration` for `duration_secs` counts as one
fn distance(a: &str, b: &str) -> usize {
    if a.len() >= 4 && b.len() >= 4 && (a.starts_with(b) || b.starts_with(a)) {
        return usize::from(a != b);
    }
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let edit = diagonal + usize::from(x != *y);
            diagonal = row[j + 1];
            row[j + 1] = edit.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}
