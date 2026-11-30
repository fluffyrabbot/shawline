//! Links: a sheet's whole text carried in a URL's fragment (SPEC §17).
//!
//! Lead-owned signatures (PLAN P12). A fragment is `v1.` followed by the
//! base64url encoding (RFC 4648 §5, no `=` padding) of the raw DEFLATE stream
//! (RFC 1951, no zlib or gzip wrapper) of the text's UTF-8 bytes. Nothing is
//! formatted or checked on the way: [`decode`] gives back exactly the bytes
//! [`encode`] was given, byte-order mark, line endings and errors included.
//!
//! Studio reaches this crate through `shawline-wasm`, and the CLI through
//! `shawline link`. The corpus's fixed links (`corpus/links/`, checked by
//! `shawline-corpus/tests/links.rs`) were encoded by another implementation,
//! so they hold this one to the format rather than to its own output.

use std::fmt;

use miniz_oxide::deflate;
use miniz_oxide::inflate::TINFLStatus;
use miniz_oxide::inflate::core::{self, DecompressorOxide, inflate_flags};

/// The format version this crate writes, and the only one it reads.
pub const VERSION: u32 = 1;

/// The most text a link may carry, in bytes: 1 MiB. [`decode`] stops
/// inflating here rather than after, so a small hostile link can't make it
/// allocate more.
pub const MAX_TEXT: usize = 1 << 20;

/// Why a fragment didn't open. Each message names what is wrong and what
/// the reader can do next; it never mentions a surface, so Studio and the
/// CLI can both show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkError {
    /// The fragment doesn't start with `v`, one or more ASCII digits and
    /// `.`. Studio takes such a fragment to be an example's name
    /// (`#03-double`), so this is the one error it doesn't show.
    NotALink,
    /// The fragment names a version other than [`VERSION`]. A number too
    /// large for `u32` is `UnknownVersion(u32::MAX)`.
    UnknownVersion(u32),
    /// The payload isn't strict base64url (a character outside the
    /// alphabet, `=` padding, a final group of one character, or nonzero
    /// unused bits), isn't one complete DEFLATE stream, or has bytes after
    /// the stream's final block.
    Damaged,
    /// The stream inflates past [`MAX_TEXT`].
    TooLarge,
    /// The stream inflates to bytes that aren't UTF-8.
    NotText,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::NotALink => write!(
                f,
                "This isn’t a link to a sheet: a link’s fragment starts with v{VERSION} and a dot. \
                 Check that the whole link was copied."
            ),
            LinkError::UnknownVersion(version) => write!(
                f,
                "This link was made in a newer format (v{version}) than this Shawline reads. \
                 Open it with the latest Shawline, or ask for the sheet’s text."
            ),
            LinkError::Damaged => f.write_str(
                "This link is damaged: part of it is missing or changed. \
                 Ask for the link again, or for the sheet’s text.",
            ),
            LinkError::TooLarge => write!(
                f,
                "This link holds more than {} MiB of text, the most a link may carry. \
                 Ask for the sheet’s file instead.",
                MAX_TEXT >> 20
            ),
            LinkError::NotText => f.write_str(
                "This link doesn’t hold text: its bytes aren’t UTF-8. \
                 Ask for the link again, or for the sheet’s text.",
            ),
        }
    }
}

impl std::error::Error for LinkError {}

/// The fragment that carries `text`, without its `#`: `v1.` and then the
/// payload. Any text encodes, however long; only [`decode`] enforces
/// [`MAX_TEXT`], so an over-long link fails where it is opened, with a
/// reason, and a caller that wants to refuse earlier compares the text's
/// length itself.
pub fn encode(text: &str) -> String {
    let stream = deflate::compress_to_vec(text.as_bytes(), COMPRESSION_LEVEL);
    let mut fragment = format!("v{VERSION}.");
    base64url::encode(&stream, &mut fragment);
    fragment
}

/// The text `fragment` carries. `fragment` is the URL's fragment without
/// its `#`. `decode(&encode(t)) == Ok(t)` for every text `t` of at most
/// [`MAX_TEXT`] bytes.
pub fn decode(fragment: &str) -> Result<String, LinkError> {
    let (version, payload) = split_version(fragment).ok_or(LinkError::NotALink)?;
    if version != VERSION {
        return Err(LinkError::UnknownVersion(version));
    }
    let stream = base64url::decode(payload).ok_or(LinkError::Damaged)?;
    let bytes = inflate(&stream)?;
    String::from_utf8(bytes).map_err(|_| LinkError::NotText)
}

/// miniz's highest standard level: a link is made once and pasted often.
const COMPRESSION_LEVEL: u8 = 9;

/// The version a fragment names and the payload after its `.`, or `None`
/// unless it starts with `v`, one or more ASCII digits and `.`. A number
/// too large for `u32` saturates to `u32::MAX`.
fn split_version(fragment: &str) -> Option<(u32, &str)> {
    let rest = fragment.strip_prefix('v')?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let payload = rest[digits..].strip_prefix('.')?;
    let version = rest[..digits]
        .bytes()
        .fold(0u32, |n, d| n.saturating_mul(10).saturating_add(u32::from(d - b'0')));
    Some((version, payload))
}

/// The bytes of the one raw DEFLATE stream that is all of `stream`. The
/// output never grows past `MAX_TEXT + 1` bytes: one byte past the limit is
/// enough to know the text is too large.
fn inflate(stream: &[u8]) -> Result<Vec<u8>, LinkError> {
    // The buffer holds the whole text so far, so back-references reach into
    // it directly. No `HAS_MORE_INPUT` flag: running out of input is damage.
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let ceiling = MAX_TEXT + 1;
    let mut decompressor = Box::<DecompressorOxide>::default();
    let mut out = vec![0; stream.len().saturating_mul(4).clamp(64, ceiling)];
    let mut in_pos = 0;
    let mut out_pos = 0;
    loop {
        let (status, in_used, out_used) =
            core::decompress(&mut decompressor, &stream[in_pos..], &mut out, out_pos, flags);
        in_pos += in_used;
        out_pos += out_used;
        match status {
            TINFLStatus::Done if out_pos > MAX_TEXT => return Err(LinkError::TooLarge),
            // The decompressor gives back whole bytes it read ahead, so any
            // input left over lies after the final block.
            TINFLStatus::Done if in_pos != stream.len() => return Err(LinkError::Damaged),
            TINFLStatus::Done => {
                out.truncate(out_pos);
                return Ok(out);
            }
            TINFLStatus::HasMoreOutput if out.len() >= ceiling => return Err(LinkError::TooLarge),
            TINFLStatus::HasMoreOutput => {
                let grown = out.len().saturating_mul(2).min(ceiling);
                out.resize(grown, 0);
            }
            _ => return Err(LinkError::Damaged),
        }
    }
}

/// Base64url without padding (RFC 4648 §5), strict in both directions.
mod base64url {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    /// Appends the encoding of `bytes` to `out`.
    pub fn encode(bytes: &[u8], out: &mut String) {
        out.reserve(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let group = chunk
                .iter()
                .enumerate()
                .fold(0u32, |group, (i, &byte)| group | u32::from(byte) << (16 - 8 * i));
            // A group of n bytes needs n + 1 characters.
            for i in 0..=chunk.len() {
                out.push(char::from(ALPHABET[(group >> (18 - 6 * i) & 63) as usize]));
            }
        }
    }

    /// The bytes `text` encodes, or `None` for a character outside the
    /// alphabet (`=` included), a final group of one character, or nonzero
    /// unused bits in a final short group.
    pub fn decode(text: &str) -> Option<Vec<u8>> {
        let text = text.as_bytes();
        if text.len() % 4 == 1 {
            return None;
        }
        let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
        for chunk in text.chunks(4) {
            let mut group = 0u32;
            for (i, &c) in chunk.iter().enumerate() {
                group |= u32::from(sextet(c)?) << (18 - 6 * i);
            }
            let whole = chunk.len() - 1;
            if group & (0xff_ffff >> (8 * whole)) != 0 {
                return None;
            }
            bytes.extend((0..whole).map(|i| (group >> (16 - 8 * i)) as u8));
        }
        Some(bytes)
    }

    fn sextet(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fragment whose payload is `stream`, whatever `stream` holds.
    fn link(stream: &[u8]) -> String {
        let mut fragment = String::from("v1.");
        base64url::encode(stream, &mut fragment);
        fragment
    }

    fn deflated(bytes: &[u8]) -> Vec<u8> {
        deflate::compress_to_vec(bytes, COMPRESSION_LEVEL)
    }

    /// Text that compresses poorly, so inflating it grows the buffer many
    /// times: a linear congruential sequence of printable ASCII.
    fn noise(len: usize) -> String {
        let mut state = 0x2545_f491_u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                char::from(b' ' + (state >> 24) as u8 % 95)
            })
            .collect()
    }

    #[test]
    fn base64url_matches_rfc_4648_vectors() {
        let vectors = [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
            ("foobar", "Zm9vYmFy"),
        ];
        for (bytes, text) in vectors {
            let mut encoded = String::new();
            base64url::encode(bytes.as_bytes(), &mut encoded);
            assert_eq!(encoded, text);
            assert_eq!(base64url::decode(text).as_deref(), Some(bytes.as_bytes()));
        }
        let mut encoded = String::new();
        base64url::encode(&[0xfb, 0xff], &mut encoded);
        assert_eq!(encoded, "-_8");
        assert_eq!(base64url::decode("-_8"), Some(vec![0xfb, 0xff]));
    }

    #[test]
    fn texts_round_trip() {
        for text in [
            String::new(),
            "\u{feff}·𐑛\r\n".to_owned(),
            "·𐑥𐑱𐑯\n╭──╮\n╰──╯\n".to_owned(),
            "a".repeat(MAX_TEXT),
            noise(MAX_TEXT),
        ] {
            let fragment = encode(&text);
            assert!(fragment.starts_with("v1."), "{fragment}");
            assert_eq!(decode(&fragment).as_deref(), Ok(text.as_str()), "{} bytes", text.len());
        }
    }

    #[test]
    fn the_empty_text_has_a_payload() {
        assert_ne!(encode(""), "v1.");
        assert_eq!(decode("v1.AwA"), Ok(String::new()), "the shortest static block");
    }

    #[test]
    fn fragments_without_a_version_are_not_links() {
        let cases = ["", "03-double", "v", "v.", "v1", "v1AwA", "V1.AwA", "x1.AwA", "v1x.AwA", "v-1.AwA", " v1.AwA"];
        for fragment in cases {
            assert_eq!(decode(fragment), Err(LinkError::NotALink), "{fragment:?}");
        }
    }

    #[test]
    fn other_versions_are_unknown() {
        let cases = [
            ("v0.AwA", 0),
            ("v2.AwA", 2),
            ("v4294967295.AwA", u32::MAX),
            ("v4294967296.AwA", u32::MAX),
            ("v99999999999999999999.AwA", u32::MAX),
            ("v2.", 2),
            ("v2.not base64!", 2),
        ];
        for (fragment, version) in cases {
            assert_eq!(decode(fragment), Err(LinkError::UnknownVersion(version)), "{fragment:?}");
        }
        assert_eq!(decode("v01.AwA"), Ok(String::new()), "leading zeros name the same number");
    }

    #[test]
    fn payloads_outside_strict_base64url_are_damaged() {
        let good = encode("·𐑛𐑳𐑚𐑩𐑤\n");
        assert_eq!(decode(&good).as_deref(), Ok("·𐑛𐑳𐑚𐑩𐑤\n"));
        let payload = &good[3..];
        let rest = &payload[1..];
        let cases = [
            format!("v1.+{rest}"),
            format!("v1./{rest}"),
            format!("v1.é{rest}"),
            format!("v1.{payload}="),
            format!("v1.{payload}=="),
            format!("v1.{payload} "),
            format!("v1.{payload}%"),
            "v1.AwA=".to_owned(),
            "v1.A".to_owned(),
            "v1.AwAAA".to_owned(),
        ];
        for fragment in cases {
            assert_eq!(decode(&fragment), Err(LinkError::Damaged), "{fragment:?}");
        }
    }

    #[test]
    fn nonzero_unused_bits_are_damaged() {
        // `AwA` is 0x03 0x00; its last character carries two unused bits.
        for last in ['B', 'C', 'D'] {
            assert_eq!(decode(&format!("v1.Aw{last}")), Err(LinkError::Damaged), "Aw{last}");
        }
        // A final group of two characters carries four unused bits.
        assert_eq!(base64url::decode("Zg"), Some(vec![b'f']));
        for text in ["Zh", "Zi", "Zo", "Zv"] {
            assert_eq!(base64url::decode(text), None, "{text}");
        }
    }

    #[test]
    fn streams_that_are_not_one_whole_deflate_stream_are_damaged() {
        let stream = deflated(noise(5_000).as_bytes());
        assert_eq!(decode(&link(&stream)).map(|t| t.len()), Ok(5_000));
        assert_eq!(decode("v1."), Err(LinkError::Damaged), "no stream");
        for cut in [1, 2, stream.len() / 2, stream.len() - 1] {
            assert_eq!(decode(&link(&stream[..cut])), Err(LinkError::Damaged), "truncated to {cut}");
        }
        for trailing in [&[0][..], &[0x03, 0x00], b"tail"] {
            let longer = [&stream[..], trailing].concat();
            assert_eq!(decode(&link(&longer)), Err(LinkError::Damaged), "trailing {trailing:?}");
        }
        // BFINAL set, BTYPE 11: a block type RFC 1951 reserves.
        assert_eq!(decode(&link(&[0x07, 0x00])), Err(LinkError::Damaged), "reserved block type");
        // A stored block whose LEN and NLEN disagree.
        assert_eq!(decode(&link(&[0x01, 0x01, 0x00, 0x00, 0x00, b'a'])), Err(LinkError::Damaged), "bad NLEN");
        // A zlib wrapper is not a raw stream.
        let zlib = deflate::compress_to_vec_zlib(b"hello", COMPRESSION_LEVEL);
        assert_eq!(decode(&link(&zlib)), Err(LinkError::Damaged), "zlib wrapper");
    }

    #[test]
    fn a_stream_needs_its_final_block() {
        // A stored, non-final, empty block, and then nothing.
        assert_eq!(decode(&link(&[0x00, 0x00, 0x00, 0xff, 0xff])), Err(LinkError::Damaged));
        // The same, then a final empty stored block: whole.
        let whole = [0x00, 0x00, 0x00, 0xff, 0xff, 0x01, 0x00, 0x00, 0xff, 0xff];
        assert_eq!(decode(&link(&whole)), Ok(String::new()));
    }

    #[test]
    fn texts_over_the_limit_are_too_large() {
        assert_eq!(decode(&encode(&"a".repeat(MAX_TEXT + 1))), Err(LinkError::TooLarge));
        assert_eq!(decode(&encode(&noise(MAX_TEXT + 1))), Err(LinkError::TooLarge));
        // Some kilobytes that would inflate to 64 MiB.
        let bomb = deflated(&vec![0; 64 << 20]);
        assert!(bomb.len() < 100_000, "{} bytes", bomb.len());
        assert_eq!(decode(&link(&bomb)), Err(LinkError::TooLarge));
    }

    #[test]
    fn a_stream_cut_after_the_limit_is_too_large() {
        let bomb = deflated(&vec![0; 4 << 20]);
        assert_eq!(decode(&link(&bomb[..bomb.len() - 4])), Err(LinkError::TooLarge));
    }

    #[test]
    fn bytes_that_are_not_utf8_are_not_text() {
        for bytes in [&[0xff][..], &[0xef, 0xbb], b"ok\xc3", &[0xed, 0xa0, 0x80]] {
            assert_eq!(decode(&link(&deflated(bytes))), Err(LinkError::NotText), "{bytes:?}");
        }
    }

    #[test]
    fn messages_name_no_surface() {
        let errors = [
            LinkError::NotALink,
            LinkError::UnknownVersion(2),
            LinkError::Damaged,
            LinkError::TooLarge,
            LinkError::NotText,
        ];
        for error in errors {
            let message = error.to_string();
            assert!(!message.contains("Studio") && !message.contains("CLI"), "{message}");
            assert!(message.ends_with('.'), "{message}");
        }
        assert!(LinkError::UnknownVersion(2).to_string().contains("(v2)"));
        assert!(LinkError::TooLarge.to_string().contains("1 MiB"));
    }
}
