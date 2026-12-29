/// Sort key for showing names alphabetically: letters compare without accents and
/// case first, punctuation precedes digits and digits precede letters. Plain string
/// order would put "Zofia" before "adam" and "łukasz" last.
pub fn collation_key(text: &str) -> impl Ord + use<> {
    let lower: Vec<char> = text.to_lowercase().chars().collect();
    let letters: Vec<_> = lower.iter().map(|&c| (class(c), without_accent(c))).collect();
    let accents: Vec<_> = lower.iter().map(|&c| without_accent(c) != c).collect();
    let capitals: Vec<_> = text.chars().map(char::is_uppercase).collect();
    (letters, accents, capitals)
}

fn class(c: char) -> u8 {
    match c {
        _ if c.is_alphabetic() => 2,
        _ if c.is_numeric() => 1,
        _ => 0,
    }
}

const fn without_accent(c: char) -> char {
    match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_names_like_a_person_would() {
        let mut names = ["zofia", "Łukasz", "adam", "lucy", "Adam", "a_b", "a1", "ab"];
        names.sort_by_key(|name| collation_key(name));
        assert_eq!(names, ["a_b", "a1", "ab", "adam", "Adam", "lucy", "Łukasz", "zofia"]);
    }
}
