use cosmic_text::{Attrs, AttrsList, Family};
use unicode_segmentation::UnicodeSegmentation as _;

const FAMILY: &str = "Noto Color Emoji";

pub(crate) fn prefer_color_font(text: &str, attrs_list: &mut AttrsList) {
    if text.is_ascii() {
        return;
    }
    for (start, cluster) in text.grapheme_indices(true) {
        if !is_emoji(cluster) {
            continue;
        }
        let span = attrs_list.get_span(start);
        let attrs = Attrs::new()
            .family(Family::Name(FAMILY))
            .metadata(span.metadata);
        attrs_list.add_span(start..start + cluster.len(), &attrs);
    }
}

fn is_emoji(cluster: &str) -> bool {
    !cluster.contains('\u{fe0e}')
        && (cluster.contains(['\u{fe0f}', '\u{20e3}'])
            || cluster.chars().next().is_some_and(is_picture_by_default))
}

/// https://www.unicode.org/Public/UCD/latest/ucd/emoji/emoji-data.txt, plus
/// the bare heart, which WhatsApp draws in colour.
fn is_picture_by_default(c: char) -> bool {
    matches!(c,
        '\u{231a}'..='\u{231b}' | '\u{23e9}'..='\u{23ec}' | '\u{23f0}' | '\u{23f3}'
        | '\u{25fd}'..='\u{25fe}' | '\u{2614}'..='\u{2615}' | '\u{2648}'..='\u{2653}'
        | '\u{267f}' | '\u{2693}' | '\u{26a1}' | '\u{26aa}'..='\u{26ab}'
        | '\u{26bd}'..='\u{26be}' | '\u{26c4}'..='\u{26c5}' | '\u{26ce}' | '\u{26d4}'
        | '\u{26ea}' | '\u{26f2}'..='\u{26f3}' | '\u{26f5}' | '\u{26fa}' | '\u{26fd}'
        | '\u{2705}' | '\u{270a}'..='\u{270b}' | '\u{2728}' | '\u{274c}' | '\u{274e}'
        | '\u{2753}'..='\u{2755}' | '\u{2757}' | '\u{2764}' | '\u{2795}'..='\u{2797}'
        | '\u{27b0}' | '\u{27bf}' | '\u{2b1b}'..='\u{2b1c}' | '\u{2b50}' | '\u{2b55}'
        | '\u{1f004}' | '\u{1f0cf}' | '\u{1f18e}' | '\u{1f191}'..='\u{1f19a}'
        | '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f201}' | '\u{1f21a}' | '\u{1f22f}'
        | '\u{1f232}'..='\u{1f236}' | '\u{1f238}'..='\u{1f23a}' | '\u{1f250}'..='\u{1f251}'
        | '\u{1f300}'..='\u{1f64f}' | '\u{1f680}'..='\u{1f6ff}' | '\u{1f7e0}'..='\u{1f7f0}'
        | '\u{1f90c}'..='\u{1f9ff}' | '\u{1fa70}'..='\u{1faff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_emoji_clusters_take_the_color_font_and_text_keeps_its_own() {
        let emoji = "😀 👍🏽 👨‍👩‍👧 🇵🇱 ❤️ ❤ ☺️ 1️⃣ 🏳️‍🌈 🧑🏽‍💻";
        let text = format!("Hej 1 # © ☠ ❤\u{fe0e} {emoji}");
        let mut attrs_list = AttrsList::new(&Attrs::new().metadata(7));
        prefer_color_font(&text, &mut attrs_list);
        let taken: Vec<&str> = attrs_list
            .spans_iter()
            .map(|(range, attrs)| {
                assert_eq!(attrs.metadata, 7);
                &text[range.clone()]
            })
            .collect();
        assert_eq!(taken, emoji.split(' ').collect::<Vec<_>>());
    }
}
