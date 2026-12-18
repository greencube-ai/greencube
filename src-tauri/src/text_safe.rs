//! Lowercase that keeps every letter at the same byte position, so a position found in
//! the lowercased text can cut the original. A few letters change length when lowercased
//! (Turkish "İ" becomes "i" plus a dot): sliced with the lowercased positions, the cut
//! landed inside a letter and the app crashed (review, 13 Nov). Those letters stay as
//! they are; lists of words to match are lowercase ASCII anyway.

pub fn lower(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut low = c.to_lowercase();
            match (low.next(), low.next()) {
                (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
                _ => c,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn positions_stay_where_they_were() {
        let text = "İSTANBUL Türkiye ÇAY";
        let low = super::lower(text);
        assert_eq!(low.len(), text.len());
        let at = low.find("türkiye").unwrap();
        assert_eq!(&text[at..at + "Türkiye".len()], "Türkiye");
        assert_eq!(super::lower("Hello WORLD"), "hello world");
    }
}
