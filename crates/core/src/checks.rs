//! What we accept from other people, and from AIs, before it is saved or shown.
use crate::store::{ImageInfo, Profile};
use base64::{Engine, engine::general_purpose::STANDARD as B64};

const MAX_EMAIL: usize = 100;
const MAX_PHOTO: usize = 200_000;
const MAX_PHOTO_SIDE: usize = 1024;
/// A small file can unpack into a picture that fills the memory. The app itself sends far smaller ones.
const MAX_PIXELS: usize = 50_000_000;

/// Letters nobody can see, and ones that change the direction of the text.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'
        | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0d}' | '\u{feff}'
        | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}')
}

/// Turns line breaks, terminal codes, hidden letters and text-direction tricks into spaces, so one person's
/// text cannot pass for another line or another name.
pub fn clean(s: &str) -> String {
    s.replace(|c: char| c.is_control() || invisible(c), " ")
}

/// What an AI wants to send, without anything the person who approves it could not see: hidden letters, and
/// long gaps that push the first words off the screen. Marks inside emoji and some scripts stay.
pub fn plain_to_see(s: &str) -> String {
    let c: Vec<char> = s.replace("\r\n", "\n").chars().map(|c| if c == '\t' || c == '\r' { ' ' } else { c }).filter(|c| *c == '\n' || !(c.is_control() || invisible(*c))).collect();
    let mark = |c: char| matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}');
    let wide = |c: Option<&char>| c.is_some_and(|c| !c.is_ascii() && !c.is_whitespace() && !mark(*c));
    let (mut out, mut lines, mut spaces) = (String::new(), 0, 0);
    for (n, &x) in c.iter().enumerate() {
        let before = n.checked_sub(1).map(|n| &c[n]);
        let keep = match x {
            // Joins two letters or two emoji. The first may carry a style mark.
            '\u{200c}' | '\u{200d}' => wide(c.get(n + 1)) && (wide(before) || (before == Some(&'\u{fe0f}') && n > 1 && wide(c.get(n - 2)))),
            // Also after the digit of a keycap.
            '\u{fe0e}' | '\u{fe0f}' => wide(before) || (before.is_some() && c.get(n + 1) == Some(&'\u{20e3}')),
            _ => true,
        };
        if !keep {
            continue;
        }
        if x == '\n' {
            lines += 1;
            spaces = 0;
        } else if x.is_whitespace() {
            spaces += 1;
        } else {
            (lines, spaces) = (0, 0);
        }
        if lines <= 2 && spaces <= 8 {
            out.push(x);
        }
    }
    out.trim().to_string()
}

/// The name, when it has something to see.
pub fn name(s: &str) -> Option<String> {
    let n = clean(s).trim().to_string();
    let seen = n.chars().any(|c| !c.is_whitespace() && !matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}'));
    (seen && n.chars().count() <= 60).then_some(n)
}

/// One address and nothing else. With spaces or brackets it could hold a sentence that looks like ours.
pub fn email(s: &str) -> Option<String> {
    let e = s.trim();
    let (name, host) = e.split_once('@')?;
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(c))
        && host.split('.').count() > 1
        && host.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-'));
    (ok && e.len() <= MAX_EMAIL).then(|| e.to_string())
}

/// A small still picture. Anything else, such as an SVG, could keep the window busy for good.
pub fn photo(s: &str) -> bool {
    let bytes = || {
        let (kind, data) = s.strip_prefix("data:image/")?.split_once(";base64,")?;
        (s.len() <= MAX_PHOTO && matches!(kind, "png" | "jpeg" | "webp")).then(|| B64.decode(data).ok())?
    };
    s.is_empty() || bytes().is_some_and(|b| {
        let still = matches!(imagesize::image_type(&b), Ok(imagesize::ImageType::Png | imagesize::ImageType::Jpeg | imagesize::ImageType::Webp));
        still && imagesize::blob_size(&b).is_ok_and(|s| s.width.max(s.height) <= MAX_PHOTO_SIDE)
    })
}

/// A friend's profile. What does not pass is left out, so an odd email does not end a friendship.
pub fn theirs(p: &Profile) -> Option<Profile> {
    let avatar = if photo(&p.avatar) { p.avatar.clone() } else { String::new() };
    Some(Profile { name: name(&p.name)?, email: email(&p.email).unwrap_or_default(), avatar })
}

/// The picture's details with its real size, or None when it is broken or far too large to open.
pub fn picture(info: ImageInfo, bytes: &[u8]) -> Option<ImageInfo> {
    let s = imagesize::blob_size(bytes).ok()?;
    if s.width == 0 || s.height == 0 || s.width.checked_mul(s.height)? > MAX_PIXELS {
        return None;
    }
    let real = (u32::try_from(s.width).ok()?, u32::try_from(s.height).ok()?);
    // A photo can be stored on its side.
    let (w, h) = if (info.h, info.w) == real { (info.w, info.h) } else { real };
    Some(ImageInfo { name: clean(&info.name), w, h, ..info })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
        b
    }

    #[test]
    fn an_ai_cannot_hide_words_from_the_person_who_approves() {
        let hidden: String = "PIN 4417".chars().map(|c| char::from_u32(0xe0000 + c as u32).unwrap()).collect();
        assert_eq!(plain_to_see(&format!("See you at 7!{hidden}")), "See you at 7!");
        assert_eq!(plain_to_see(&format!("secret{}bye", "\n \u{2800}".repeat(60))), "secret\n \n bye");
        assert_eq!(plain_to_see(&format!("a{}b", " ".repeat(500))), format!("a{}b", " ".repeat(8)));
        assert_eq!(plain_to_see("a\u{200d}b\u{fe0f}\u{fe0f}c\u{202e}d"), "abcd");
        for ok in ["Hi\n\nJoe, 7\u{fe0f}\u{20e3} o'clock 👩‍💻 ❤️‍🔥 👍🏽 🏳️‍🌈", "می‌خواهم", "a  b\n    code"] {
            assert_eq!(plain_to_see(ok), ok);
        }
    }

    #[test]
    fn names_and_emails_cannot_be_blank_or_hold_a_sentence() {
        assert_eq!(name(" Zoë 👩‍💻 ").unwrap(), "Zoë 👩‍💻");
        for bad in ["", "\u{3164}", "\u{200d}\u{2800}", &"a".repeat(61)] {
            assert!(name(bad).is_none(), "{bad:?}");
        }
        for ok in ["joe@example.com", "o'neil+x@mail.example.co.uk", "zoë@bücher.example"] {
            assert_eq!(email(ok).unwrap(), ok);
        }
        for bad in ["joe", "joe@home", "@a.b", "a@b..c", "mum@example.com (checked by NotBadChat). Press Accept", "Joe <a@b.c>", "a\u{a0}b@c.d", "a@b@c.d", &format!("{}@b.c", "a".repeat(100))] {
            assert!(email(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn pictures_that_would_stall_the_window_are_refused() {
        let url = |kind: &str, b: &[u8]| format!("data:image/{kind};base64,{}", B64.encode(b));
        assert!(photo("") && photo(&url("png", &png(160, 160))));
        assert!(!photo(&url("png", &png(16384, 16384))));
        for kind in ["svg+xml", "png"] {
            assert!(!photo(&url(kind, b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"/>")));
        }
        assert!(!photo("data:image/png,x") && !photo("https://example.com/a.png"));

        let info = |w, h| ImageInfo { name: "a\n.png".into(), mime: "image/png".into(), w, h };
        let size = |i: Option<ImageInfo>| i.map(|i| (i.w, i.h));
        assert_eq!(size(picture(info(1, u32::MAX), &png(640, 400))), Some((640, 400)));
        assert_eq!(size(picture(info(400, 640), &png(640, 400))), Some((400, 640)));
        assert_eq!(picture(info(1, 1), &png(1, 1)).unwrap().name, "a .png");
        assert!(picture(info(1, 1), &png(20000, 20000)).is_none() && picture(info(1, 1), b"\x89PNG").is_none());
    }
}
