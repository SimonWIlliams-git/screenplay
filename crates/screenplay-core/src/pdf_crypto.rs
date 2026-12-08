//! Pure-Rust PDF Standard Security Handler decryption (ISO 32000-1 §7.6).
//!
//! Automatically decrypts PDFs protected with an **empty user password** (owner-password-only
//! permission restrictions, very common in distributed screenplay PDFs):
//! - **V=1, R=2**: 40-bit RC4
//! - **V=2, R=3**: 40–128-bit RC4 (50-round MD5 key derivation)
//! - **V=4, R=4**: 128-bit RC4 (`/CFM /V2`) and AES-128-CBC (`/CFM /AESV2`)
//!
//! Zero external dependencies; includes RFC 1321 MD5, RC4, and FIPS 197 AES-128-CBC.

/// Standard 32-byte PDF password padding string (ISO 32000-1 §7.6.3.3, Algorithm 2).
const PDF_PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamCipher {
    None,
    Rc4,
    Aes128,
}

#[derive(Debug, Clone)]
pub struct PdfDecryptor {
    file_key: Vec<u8>,
    stream_cipher: StreamCipher,
    encrypt_metadata: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdfCryptoError {
    /// PDF is encrypted and requires a non-empty user password to open.
    PasswordRequired,
    /// PDF uses an unsupported security handler or encryption version (e.g. V=5 AES-256).
    UnsupportedEncryption(String),
}

impl std::fmt::Display for PdfCryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PdfCryptoError::PasswordRequired => write!(
                f,
                "This PDF is password-protected and requires a password to open."
            ),
            PdfCryptoError::UnsupportedEncryption(detail) => write!(
                f,
                "This PDF uses an unsupported encryption scheme ({detail})."
            ),
        }
    }
}

impl PdfDecryptor {
    /// Parse a raw PDF `/Encrypt` dictionary byte slice together with the trailer's first `/ID`
    /// element (`id0`), derive the file encryption key for an empty user password `""`, and verify
    /// it against `/U`.
    pub fn from_encrypt_dict(
        encrypt_dict_bytes: &[u8],
        id0: &[u8],
    ) -> Result<Self, PdfCryptoError> {
        let dict_lossy = String::from_utf8_lossy(encrypt_dict_bytes);

        // Ensure `/Filter /Standard` (if `/Filter` is present)
        if let Some(filter) = parse_name_field(&dict_lossy, "/Filter") {
            if filter != "Standard" {
                return Err(PdfCryptoError::UnsupportedEncryption(format!(
                    "Filter /{filter}"
                )));
            }
        }

        let v = parse_i64_field(&dict_lossy, "/V").unwrap_or(0);
        let r = parse_i64_field(&dict_lossy, "/R").unwrap_or(0);

        if !matches!((v, r), (1, 2) | (2, 2) | (2, 3) | (4, 4)) {
            return Err(PdfCryptoError::UnsupportedEncryption(format!(
                "V={v}, R={r}"
            )));
        }

        let o_bytes = parse_raw_pdf_string_field(encrypt_dict_bytes, b"/O")
            .ok_or_else(|| PdfCryptoError::UnsupportedEncryption("missing /O entry".to_string()))?;
        let u_bytes = parse_raw_pdf_string_field(encrypt_dict_bytes, b"/U")
            .ok_or_else(|| PdfCryptoError::UnsupportedEncryption("missing /U entry".to_string()))?;
        if o_bytes.len() < 32 || u_bytes.len() < 32 {
            return Err(PdfCryptoError::UnsupportedEncryption(
                "truncated /O or /U entry".to_string(),
            ));
        }

        let p_val = parse_i64_field(&dict_lossy, "/P")
            .ok_or_else(|| PdfCryptoError::UnsupportedEncryption("missing /P entry".to_string()))?;

        let encrypt_metadata = !dict_lossy
            .find("/EncryptMetadata")
            .and_then(|pos| {
                dict_lossy[pos + "/EncryptMetadata".len()..]
                    .split_whitespace()
                    .next()
            })
            .map(|tok| tok.starts_with("false"))
            .unwrap_or(false);

        // Determine key length (in bytes) and stream cipher
        let (key_len, stream_cipher) = match v {
            1 => (5usize, StreamCipher::Rc4),
            2 => {
                let bits = parse_i64_field(&dict_lossy, "/Length").unwrap_or(40);
                let bytes = ((bits.clamp(40, 128) / 8) as usize).clamp(5, 16);
                (bytes, StreamCipher::Rc4)
            }
            4 => resolve_v4_cipher(&dict_lossy),
            _ => unreachable!(),
        };

        // ISO 32000-1 Algorithm 2: Computing an encryption key for empty user password ""
        let mut md5_input = Vec::with_capacity(32 + 32 + 4 + id0.len() + 4);
        md5_input.extend_from_slice(&PDF_PADDING);
        md5_input.extend_from_slice(&o_bytes[..32]);
        md5_input.extend_from_slice(&(p_val as u32).to_le_bytes());
        md5_input.extend_from_slice(id0);
        if r >= 4 && !encrypt_metadata {
            md5_input.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
        }

        let mut digest = md5(&md5_input);
        if r >= 3 {
            for _ in 0..50 {
                digest = md5(&digest[..key_len]);
            }
        }
        let file_key = digest[..key_len].to_vec();

        // Verify empty user password against /U (Algorithms 4 & 5)
        let verified = if r == 2 {
            let computed = rc4(&file_key, &PDF_PADDING);
            computed.as_slice() == &u_bytes[..32]
        } else {
            let mut h_in = Vec::with_capacity(32 + id0.len());
            h_in.extend_from_slice(&PDF_PADDING);
            h_in.extend_from_slice(id0);
            let mut buf = rc4(&file_key, &md5(&h_in));
            for i in 1u8..=19u8 {
                let k: Vec<u8> = file_key.iter().map(|&b| b ^ i).collect();
                buf = rc4(&k, &buf);
            }
            buf.len() >= 16 && buf[..16] == u_bytes[..16]
        };

        if !verified {
            return Err(PdfCryptoError::PasswordRequired);
        }

        Ok(Self {
            file_key,
            stream_cipher,
            encrypt_metadata,
        })
    }

    pub fn encrypt_metadata(&self) -> bool {
        self.encrypt_metadata
    }

    /// Decrypt an indirect object's raw stream bytes using ISO 32000-1 Algorithm 1.
    pub fn decrypt_stream(&self, obj_num: usize, gen_num: u16, raw: &[u8]) -> Option<Vec<u8>> {
        match self.stream_cipher {
            StreamCipher::None => Some(raw.to_vec()),
            StreamCipher::Rc4 => {
                let key = self.derive_object_key(obj_num, gen_num, false);
                Some(rc4(&key, raw))
            }
            StreamCipher::Aes128 => {
                let key = self.derive_object_key(obj_num, gen_num, true);
                if key.len() != 16 {
                    return None;
                }
                let mut key_arr = [0u8; 16];
                key_arr.copy_from_slice(&key);
                // If an unresolved indirect /Length left trailing EOL bytes before `endstream`,
                // trim at most 2 trailing CR/LF bytes so AES-CBC block length is a multiple of 16.
                let mut data = raw;
                if !data.len().is_multiple_of(16) {
                    if data.ends_with(b"\r\n") && (data.len() - 2).is_multiple_of(16) {
                        data = &data[..data.len() - 2];
                    } else if (data.ends_with(b"\n") || data.ends_with(b"\r"))
                        && (data.len() - 1).is_multiple_of(16)
                    {
                        data = &data[..data.len() - 1];
                    }
                }
                aes128_cbc_decrypt(&key_arr, data)
            }
        }
    }

    fn derive_object_key(&self, obj_num: usize, gen_num: u16, aes: bool) -> Vec<u8> {
        let mut buf = Vec::with_capacity(self.file_key.len() + 9);
        buf.extend_from_slice(&self.file_key);
        let obj_le = (obj_num as u32).to_le_bytes();
        buf.extend_from_slice(&obj_le[..3]);
        buf.extend_from_slice(&gen_num.to_le_bytes());
        if aes {
            buf.extend_from_slice(b"sAlT");
        }
        let digest = md5(&buf);
        let out_len = (self.file_key.len() + 5).min(16);
        digest[..out_len].to_vec()
    }
}

/// Resolve V=4 stream cipher & key length from `/StmF` and `/CF << /StdCF << /CFM ... >> >>`.
fn resolve_v4_cipher(dict: &str) -> (usize, StreamCipher) {
    let stmf = parse_name_field(dict, "/StmF").unwrap_or_else(|| "Identity".to_string());
    if stmf == "Identity" {
        let bits = parse_i64_field(dict, "/Length").unwrap_or(128);
        let bytes = ((bits.clamp(40, 128) / 8) as usize).clamp(5, 16);
        return (bytes, StreamCipher::None);
    }

    // Look up `/CF << ... /<stmf> << ... /CFM /AESV2|/V2|/None ... >> ... >>`
    let cf_block = extract_subdict_str(dict, "/CF").unwrap_or_default();
    let stmf_key = format!("/{stmf}");
    let cf_entry = extract_subdict_str(&cf_block, &stmf_key).unwrap_or(cf_block);

    let cipher = match parse_name_field(&cf_entry, "/CFM").as_deref() {
        Some("AESV2") => StreamCipher::Aes128,
        Some("None") => StreamCipher::None,
        _ => StreamCipher::Rc4,
    };

    // Top-level `/Length` in `/Encrypt` is in bits (e.g. 128); `/CF` entry `/Length` is in bytes (e.g. 16).
    let key_bytes = if let Some(top_bits) = parse_i64_field(dict, "/Length") {
        if (40..=128).contains(&top_bits) {
            (top_bits / 8) as usize
        } else if (5..=16).contains(&top_bits) {
            top_bits as usize
        } else {
            16
        }
    } else if let Some(cf_len) = parse_i64_field(&cf_entry, "/Length") {
        if (5..=16).contains(&cf_len) {
            cf_len as usize
        } else if (40..=128).contains(&cf_len) {
            (cf_len / 8) as usize
        } else {
            16
        }
    } else {
        16
    };

    (key_bytes.clamp(5, 16), cipher)
}

/// Extract the first element `ID[0]` from a trailer or XRef dictionary's `/ID [ <hex> <hex> ]`
/// or `/ID [ (raw) (raw) ]` array, directly from raw bytes.
pub fn parse_trailer_id0(raw_slice: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    while let Some(rel) = find_bytes(&raw_slice[pos..], b"/ID") {
        let mut i = pos + rel + 3;
        // Make sure `/ID` is a standalone name (not `/Identity` etc.)
        if let Some(&b) = raw_slice.get(i) {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                pos = i;
                continue;
            }
        }
        while i < raw_slice.len() && raw_slice[i].is_ascii_whitespace() {
            i += 1;
        }
        if raw_slice.get(i) != Some(&b'[') {
            pos = i;
            continue;
        }
        i += 1;
        while i < raw_slice.len() && raw_slice[i].is_ascii_whitespace() {
            i += 1;
        }
        if let Some((val, _)) = parse_raw_pdf_string_at(raw_slice, i) {
            return Some(val);
        }
        pos = i;
    }
    None
}

/// Parse a raw PDF string (either literal `(...)` or hex `<...>`) following `key` (e.g. `b"/O"`).
fn parse_raw_pdf_string_field(buf: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    while let Some(rel) = find_bytes(&buf[pos..], key) {
        let mut i = pos + rel + key.len();
        if let Some(&b) = buf.get(i) {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b'-' {
                pos = i;
                continue;
            }
        }
        while i < buf.len() && buf[i].is_ascii_whitespace() {
            i += 1;
        }
        if let Some((val, _)) = parse_raw_pdf_string_at(buf, i) {
            return Some(val);
        }
        pos = i;
    }
    None
}

/// Parse a PDF literal string `(...)` or hex string `<...>` starting at `buf[start]`.
fn parse_raw_pdf_string_at(buf: &[u8], start: usize) -> Option<(Vec<u8>, usize)> {
    let &first = buf.get(start)?;
    if first == b'(' {
        let mut out = Vec::new();
        let mut i = start + 1;
        let mut depth = 1usize;
        while i < buf.len() && depth > 0 {
            let b = buf[i];
            if b == b'\\' {
                i += 1;
                if i >= buf.len() {
                    break;
                }
                let nb = buf[i];
                match nb {
                    b'n' => {
                        out.push(b'\n');
                        i += 1;
                    }
                    b'r' => {
                        out.push(b'\r');
                        i += 1;
                    }
                    b't' => {
                        out.push(b'\t');
                        i += 1;
                    }
                    b'b' => {
                        out.push(0x08);
                        i += 1;
                    }
                    b'f' => {
                        out.push(0x0C);
                        i += 1;
                    }
                    b'(' | b')' | b'\\' => {
                        out.push(nb);
                        i += 1;
                    }
                    b'\r' => {
                        i += 1;
                        if buf.get(i) == Some(&b'\n') {
                            i += 1;
                        }
                    }
                    b'\n' => {
                        i += 1;
                    }
                    b'0'..=b'7' => {
                        let mut val = (nb - b'0') as u16;
                        i += 1;
                        for _ in 0..2 {
                            if let Some(&d) = buf.get(i) {
                                if (b'0'..=b'7').contains(&d) {
                                    val = val * 8 + (d - b'0') as u16;
                                    i += 1;
                                    continue;
                                }
                            }
                            break;
                        }
                        out.push((val & 0xFF) as u8);
                    }
                    _ => {
                        out.push(nb);
                        i += 1;
                    }
                }
            } else if b == b'(' {
                depth += 1;
                out.push(b);
                i += 1;
            } else if b == b')' {
                depth -= 1;
                if depth > 0 {
                    out.push(b);
                }
                i += 1;
            } else {
                out.push(b);
                i += 1;
            }
        }
        return Some((out, i));
    }

    if first == b'<' && buf.get(start + 1) != Some(&b'<') {
        let mut nibbles = Vec::new();
        let mut i = start + 1;
        while i < buf.len() && buf[i] != b'>' {
            if let Some(v) = hex_nibble(buf[i]) {
                nibbles.push(v);
            }
            i += 1;
        }
        let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
        let mut j = 0;
        while j < nibbles.len() {
            let hi = nibbles[j];
            let lo = if j + 1 < nibbles.len() {
                nibbles[j + 1]
            } else {
                0
            };
            out.push((hi << 4) | lo);
            j += 2;
        }
        return Some((out, (i + 1).min(buf.len())));
    }

    None
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_i64_field(dict: &str, key: &str) -> Option<i64> {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find(key) {
        let after_idx = pos + rel + key.len();
        let rest = &dict[after_idx..];
        if let Some(ch) = rest.chars().next() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                pos = after_idx;
                continue;
            }
        }
        let mut toks = rest.split_whitespace();
        let first = toks.next()?;
        if let Ok(n) = first.parse::<i64>() {
            // Skip indirect references (`N G R`)
            let second = toks.next();
            let third = toks.next();
            if second.and_then(|s| s.parse::<u32>().ok()).is_some() && third == Some("R") {
                pos = after_idx;
                continue;
            }
            return Some(n);
        }
        pos = after_idx;
    }
    None
}

fn parse_name_field(dict: &str, key: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find(key) {
        let after_idx = pos + rel + key.len();
        let rest = &dict[after_idx..];
        if let Some(ch) = rest.chars().next() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                pos = after_idx;
                continue;
            }
        }
        let trimmed = rest.trim_start();
        if let Some(after_slash) = trimmed.strip_prefix('/') {
            let name: String = after_slash
                .chars()
                .take_while(|c| {
                    !c.is_whitespace() && !matches!(c, '/' | '>' | '<' | '[' | ']' | '(' | ')')
                })
                .collect();
            if !name.is_empty() {
                return Some(name);
            }
        }
        pos = after_idx;
    }
    None
}

fn skip_pdf_space_and_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '\0' || c == '\x0C');
        if let Some(after_pct) = s.strip_prefix('%') {
            match after_pct.find(['\r', '\n']) {
                Some(nl) => s = &after_pct[nl + 1..],
                None => return "",
            }
        } else {
            return s;
        }
    }
}

fn extract_subdict_str(dict: &str, key: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(rel) = dict[pos..].find(key) {
        let after_idx = pos + rel + key.len();
        let rest = &dict[after_idx..];
        if let Some(ch) = rest.chars().next() {
            if !ch.is_whitespace()
                && !matches!(
                    ch,
                    '\0' | '/' | '<' | '>' | '[' | ']' | '(' | ')' | '{' | '}' | '%'
                )
            {
                pos = after_idx;
                continue;
            }
        }
        let trimmed = skip_pdf_space_and_comments(rest);
        if !trimmed.starts_with("<<") {
            pos = after_idx;
            continue;
        }
        let bytes = trimmed.as_bytes();
        let mut depth = 0i32;
        let mut i = 0;
        while i + 1 < bytes.len() {
            if bytes[i] == b'<' && bytes[i + 1] == b'<' {
                depth += 1;
                i += 2;
            } else if bytes[i] == b'>' && bytes[i + 1] == b'>' {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Some(trimmed[..i].to_string());
                }
            } else {
                i += 1;
            }
        }
        return None;
    }
    None
}

// ============================================================================
// Pure-Rust MD5 (RFC 1321)
// ============================================================================

pub(crate) fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

// ============================================================================
// Pure-Rust RC4
// ============================================================================

pub(crate) fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return data.to_vec();
    }
    let mut s = [0u8; 256];
    for (i, slot) in s.iter_mut().enumerate() {
        *slot = i as u8;
    }
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }

    let mut out = Vec::with_capacity(data.len());
    let mut i: u8 = 0;
    j = 0;
    for &b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        let k = s[s[i as usize].wrapping_add(s[j as usize]) as usize];
        out.push(b ^ k);
    }
    out
}

// ============================================================================
// Pure-Rust AES-128-CBC Decrypt (FIPS 197)
// ============================================================================

const AES_SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const AES_INV_SBOX: [u8; 256] = [
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
];

fn aes128_expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];
    let mut rk = [[0u8; 16]; 11];
    rk[0] = *key;
    for r in 1..=10 {
        let prev = rk[r - 1];
        let mut t = [
            AES_SBOX[prev[13] as usize] ^ RCON[r - 1],
            AES_SBOX[prev[14] as usize],
            AES_SBOX[prev[15] as usize],
            AES_SBOX[prev[12] as usize],
        ];
        let mut cur = [0u8; 16];
        for col in 0..4 {
            for row in 0..4 {
                let b = prev[col * 4 + row] ^ t[row];
                cur[col * 4 + row] = b;
                t[row] = b;
            }
        }
        rk[r] = cur;
    }
    rk
}

#[inline]
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p: u8 = 0;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn aes128_decrypt_block(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
    let mut st = *block;
    for i in 0..16 {
        st[i] ^= rk[10][i];
    }

    for round in (1..=9).rev() {
        // InvShiftRows
        let t = st;
        st[1] = t[13];
        st[5] = t[1];
        st[9] = t[5];
        st[13] = t[9];
        st[2] = t[10];
        st[6] = t[14];
        st[10] = t[2];
        st[14] = t[6];
        st[3] = t[7];
        st[7] = t[11];
        st[11] = t[15];
        st[15] = t[3];

        // InvSubBytes + AddRoundKey
        for i in 0..16 {
            st[i] = AES_INV_SBOX[st[i] as usize] ^ rk[round][i];
        }

        // InvMixColumns
        for c in 0..4 {
            let base = c * 4;
            let (s0, s1, s2, s3) = (st[base], st[base + 1], st[base + 2], st[base + 3]);
            st[base] = gf_mul(s0, 0x0e) ^ gf_mul(s1, 0x0b) ^ gf_mul(s2, 0x0d) ^ gf_mul(s3, 0x09);
            st[base + 1] =
                gf_mul(s0, 0x09) ^ gf_mul(s1, 0x0e) ^ gf_mul(s2, 0x0b) ^ gf_mul(s3, 0x0d);
            st[base + 2] =
                gf_mul(s0, 0x0d) ^ gf_mul(s1, 0x09) ^ gf_mul(s2, 0x0e) ^ gf_mul(s3, 0x0b);
            st[base + 3] =
                gf_mul(s0, 0x0b) ^ gf_mul(s1, 0x0d) ^ gf_mul(s2, 0x09) ^ gf_mul(s3, 0x0e);
        }
    }

    // Final round: InvShiftRows + InvSubBytes + AddRoundKey(0)
    let t = st;
    st[1] = t[13];
    st[5] = t[1];
    st[9] = t[5];
    st[13] = t[9];
    st[2] = t[10];
    st[6] = t[14];
    st[10] = t[2];
    st[14] = t[6];
    st[3] = t[7];
    st[7] = t[11];
    st[11] = t[15];
    st[15] = t[3];
    for i in 0..16 {
        st[i] = AES_INV_SBOX[st[i] as usize] ^ rk[0][i];
    }
    st
}

/// Decrypt AES-128-CBC ciphertext prefixed with its 16-byte IV and remove PKCS#7 padding.
pub(crate) fn aes128_cbc_decrypt(key: &[u8; 16], iv_and_ciphertext: &[u8]) -> Option<Vec<u8>> {
    if iv_and_ciphertext.len() < 32 || !iv_and_ciphertext.len().is_multiple_of(16) {
        return None;
    }
    let rk = aes128_expand_key(key);
    let mut prev = [0u8; 16];
    prev.copy_from_slice(&iv_and_ciphertext[..16]);

    let mut out = Vec::with_capacity(iv_and_ciphertext.len() - 16);
    for ct in iv_and_ciphertext[16..].as_chunks::<16>().0 {
        let mut pt = aes128_decrypt_block(&rk, ct);
        for i in 0..16 {
            pt[i] ^= prev[i];
        }
        out.extend_from_slice(&pt);
        prev = *ct;
    }

    // Strip PKCS#7 padding if valid
    if let Some(&pad) = out.last() {
        let pad_len = pad as usize;
        if (1..=16).contains(&pad_len)
            && out.len() >= pad_len
            && out[out.len() - pad_len..].iter().all(|&b| b == pad)
        {
            out.truncate(out.len() - pad_len);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn md5_matches_rfc1321_vectors() {
        assert_eq!(to_hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(to_hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            to_hex(&md5(b"message digest")),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    #[test]
    fn rc4_matches_standard_vector() {
        assert_eq!(to_hex(&rc4(b"Key", b"Plaintext")), "bbf316e8d940af0ad3");
    }

    #[test]
    fn aes128_block_decrypt_matches_fips197_c1() {
        let key: [u8; 16] = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f,
        ];
        let ciphertext: [u8; 16] = [
            0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4,
            0xc5, 0x5a,
        ];
        let expected_pt: [u8; 16] = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        let rk = aes128_expand_key(&key);
        assert_eq!(aes128_decrypt_block(&rk, &ciphertext), expected_pt);
    }

    #[test]
    fn r2_empty_password_decryptor_verifies_and_decrypts_stream() {
        let id0 = [0x11u8; 16];
        let o_bytes = [0x42u8; 32];
        let p_val: i64 = -4;

        // Compute R2 file key + /U for empty user password
        let mut h_in = Vec::new();
        h_in.extend_from_slice(&PDF_PADDING);
        h_in.extend_from_slice(&o_bytes);
        h_in.extend_from_slice(&(p_val as u32).to_le_bytes());
        h_in.extend_from_slice(&id0);
        let file_key = &md5(&h_in)[..5];
        let u_bytes = rc4(file_key, &PDF_PADDING);

        let dict = format!(
            "<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&u_bytes),
            p_val
        );

        let dec = PdfDecryptor::from_encrypt_dict(dict.as_bytes(), &id0)
            .expect("empty password R2 should verify");

        // Encrypt a synthetic stream for object 7 0
        let mut obj_in = Vec::from(file_key);
        obj_in.extend_from_slice(&7u32.to_le_bytes()[..3]);
        obj_in.extend_from_slice(&0u16.to_le_bytes());
        let obj_key = &md5(&obj_in)[..10];
        let plain = b"BT /F1 12 Tf (INT. LAB - DAY) Tj ET";
        let encrypted = rc4(obj_key, plain);

        assert_eq!(
            dec.decrypt_stream(7, 0, &encrypted).as_deref(),
            Some(plain.as_slice())
        );

        // Wrong /U must return PasswordRequired
        let bad_dict = format!(
            "<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&[0x99u8; 32]),
            p_val
        );
        assert_eq!(
            PdfDecryptor::from_encrypt_dict(bad_dict.as_bytes(), &id0).unwrap_err(),
            PdfCryptoError::PasswordRequired
        );
    }

    fn aes128_encrypt_block_for_test(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
        let mut st = *block;
        for i in 0..16 {
            st[i] ^= rk[0][i];
        }
        for rk_round in &rk[1..=9] {
            for b in &mut st {
                *b = AES_SBOX[*b as usize];
            }
            let t = st;
            st[1] = t[5];
            st[5] = t[9];
            st[9] = t[13];
            st[13] = t[1];
            st[2] = t[10];
            st[6] = t[14];
            st[10] = t[2];
            st[14] = t[6];
            st[3] = t[15];
            st[7] = t[3];
            st[11] = t[7];
            st[15] = t[11];
            for c in 0..4 {
                let b = c * 4;
                let (s0, s1, s2, s3) = (st[b], st[b + 1], st[b + 2], st[b + 3]);
                st[b] = gf_mul(s0, 2) ^ gf_mul(s1, 3) ^ s2 ^ s3;
                st[b + 1] = s0 ^ gf_mul(s1, 2) ^ gf_mul(s2, 3) ^ s3;
                st[b + 2] = s0 ^ s1 ^ gf_mul(s2, 2) ^ gf_mul(s3, 3);
                st[b + 3] = gf_mul(s0, 3) ^ s1 ^ s2 ^ gf_mul(s3, 2);
            }
            for i in 0..16 {
                st[i] ^= rk_round[i];
            }
        }
        for b in &mut st {
            *b = AES_SBOX[*b as usize];
        }
        let t = st;
        st[1] = t[5];
        st[5] = t[9];
        st[9] = t[13];
        st[13] = t[1];
        st[2] = t[10];
        st[6] = t[14];
        st[10] = t[2];
        st[14] = t[6];
        st[3] = t[15];
        st[7] = t[3];
        st[11] = t[7];
        st[15] = t[11];
        for i in 0..16 {
            st[i] ^= rk[10][i];
        }
        st
    }

    fn aes128_cbc_encrypt_for_test(key: &[u8; 16], iv: &[u8; 16], plain: &[u8]) -> Vec<u8> {
        let rk = aes128_expand_key(key);
        let pad_len = 16 - (plain.len() % 16);
        let mut padded = plain.to_vec();
        padded.extend(std::iter::repeat_n(pad_len as u8, pad_len));
        let mut out = iv.to_vec();
        let mut prev = *iv;
        for chunk in padded.as_chunks::<16>().0 {
            let mut blk = [0u8; 16];
            for i in 0..16 {
                blk[i] = chunk[i] ^ prev[i];
            }
            let ct = aes128_encrypt_block_for_test(&rk, &blk);
            out.extend_from_slice(&ct);
            prev = ct;
        }
        out
    }

    fn build_synthetic_encrypted_pdf(
        enc_dict: &str,
        id0: &[u8],
        encrypted_stream: &[u8],
        indirect_length: bool,
    ) -> Vec<u8> {
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F0 4 0 R >> >> /Contents 5 0 R >>\nendobj\n",
        );
        pdf.extend_from_slice(
            b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>\nendobj\n",
        );
        if indirect_length {
            pdf.extend_from_slice(b"5 0 obj\n<< /Length 6 0 R /Filter /FlateDecode >>\nstream\n");
        } else {
            pdf.extend_from_slice(
                format!(
                    "5 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
                    encrypted_stream.len()
                )
                .as_bytes(),
            );
        }
        pdf.extend_from_slice(encrypted_stream);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        if indirect_length {
            pdf.extend_from_slice(
                format!("6 0 obj\n{}\nendobj\n", encrypted_stream.len()).as_bytes(),
            );
        }
        pdf.extend_from_slice(format!("7 0 obj\n{enc_dict}\nendobj\n").as_bytes());
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size 8 /Root 1 0 R /Encrypt 7 0 R /ID [<{0}><{0}>] >>\nstartxref\n0\n%%EOF\n",
                to_hex(id0)
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn end_to_end_import_pdf_supports_r2_r3_and_r4_aes128_empty_password() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        let raw_content = concat!(
            "BT\n",
            "/F0 12 Tf\n",
            "108 708 Td (INT. OBSERVATORY - NIGHT) Tj\n",
            "0 -24 Td (Starlight spills across the brass telescope.) Tj\n",
            "158.4 -24 Td (MARA) Tj\n",
            "-86.4 -12 Td (We finally cracked the signal.) Tj\n",
            "ET\n"
        );
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(raw_content.as_bytes()).expect("compress");
        let compressed = enc.finish().expect("finish zlib");

        let id0 = [
            0x2du8, 0x35, 0x5e, 0x74, 0x19, 0xc1, 0x67, 0xd2, 0x7d, 0xe0, 0x38, 0xad, 0x6d, 0xf2,
            0x85, 0x28,
        ];
        let o_bytes = [0x55u8; 32];
        let p_r2: i64 = 65476;

        // 1. V=1, R=2 (40-bit RC4) with indirect `/Length 6 0 R`
        let mut h2 = Vec::new();
        h2.extend_from_slice(&PDF_PADDING);
        h2.extend_from_slice(&o_bytes);
        h2.extend_from_slice(&(p_r2 as u32).to_le_bytes());
        h2.extend_from_slice(&id0);
        let fk2 = &md5(&h2)[..5];
        let u2 = rc4(fk2, &PDF_PADDING);
        let mut ok2_in = Vec::from(fk2);
        ok2_in.extend_from_slice(&5u32.to_le_bytes()[..3]);
        ok2_in.extend_from_slice(&0u16.to_le_bytes());
        let stream2 = rc4(&md5(&ok2_in)[..10], &compressed);
        let enc2 = format!(
            "<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&u2),
            p_r2
        );
        let pdf_r2 = build_synthetic_encrypted_pdf(&enc2, &id0, &stream2, true);
        let doc2 = crate::pdf_import::import_pdf(&pdf_r2).expect("import R2 encrypted PDF");
        assert!(doc2.blocks.len() >= 4);
        assert!(doc2
            .blocks
            .iter()
            .any(|b| matches!(b, crate::model::ContentBlock::Paragraph(p) if p.element_type == crate::model::ElementType::SceneHeading && p.plain_text().contains("INT. OBSERVATORY - NIGHT"))));

        // 2. V=2, R=3 (128-bit RC4, 50-round MD5)
        let p_r3: i64 = -3904;
        let mut h3 = Vec::new();
        h3.extend_from_slice(&PDF_PADDING);
        h3.extend_from_slice(&o_bytes);
        h3.extend_from_slice(&(p_r3 as u32).to_le_bytes());
        h3.extend_from_slice(&id0);
        let mut d3 = md5(&h3);
        for _ in 0..50 {
            d3 = md5(&d3);
        }
        let fk3 = d3;
        let mut uh_in = Vec::from(PDF_PADDING);
        uh_in.extend_from_slice(&id0);
        let mut u3_head = rc4(&fk3, &md5(&uh_in));
        for i in 1u8..=19u8 {
            let k: Vec<u8> = fk3.iter().map(|&b| b ^ i).collect();
            u3_head = rc4(&k, &u3_head);
        }
        let mut u3 = u3_head;
        u3.resize(32, 0x00);
        let mut ok3_in = Vec::from(fk3);
        ok3_in.extend_from_slice(&5u32.to_le_bytes()[..3]);
        ok3_in.extend_from_slice(&0u16.to_le_bytes());
        let stream3 = rc4(&md5(&ok3_in), &compressed);
        let enc3 = format!(
            "<< /Filter /Standard /V 2 /R 3 /Length 128 /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&u3),
            p_r3
        );
        let pdf_r3 = build_synthetic_encrypted_pdf(&enc3, &id0, &stream3, false);
        let doc3 = crate::pdf_import::import_pdf(&pdf_r3).expect("import R3 encrypted PDF");
        assert!(doc3
            .blocks
            .iter()
            .any(|b| matches!(b, crate::model::ContentBlock::Paragraph(p) if p.plain_text().contains("We finally cracked the signal."))));

        // 3. V=4, R=4 (AES-128-CBC /CFM /AESV2) with indirect `/Length 6 0 R`
        let mut ok4_in = Vec::from(fk3);
        ok4_in.extend_from_slice(&5u32.to_le_bytes()[..3]);
        ok4_in.extend_from_slice(&0u16.to_le_bytes());
        ok4_in.extend_from_slice(b"sAlT");
        let ok4 = md5(&ok4_in);
        let iv = [0xA5u8; 16];
        let stream4 = aes128_cbc_encrypt_for_test(&ok4, &iv, &compressed);
        let enc4 = format!(
            "<< /Filter /Standard /V 4 /R 4 /Length 128 /CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&u3),
            p_r3
        );
        let pdf_r4 = build_synthetic_encrypted_pdf(&enc4, &id0, &stream4, true);
        let doc4 = crate::pdf_import::import_pdf(&pdf_r4).expect("import R4 AES-128 PDF");
        assert!(doc4
            .blocks
            .iter()
            .any(|b| matches!(b, crate::model::ContentBlock::Paragraph(p) if p.element_type == crate::model::ElementType::Character && p.plain_text() == "MARA")));

        // 3b. `/CF` subdict lookup must ignore prefix collisions like `/CFM` or `/CF2` appearing earlier
        //     and must allow PDF `%` comments between `/CF` and `<<`.
        let enc4_prefix = format!(
            "<< /Filter /Standard /V 4 /R 4 /Length 128 /CFM /V2 /CF2 << /Foo /Bar >> /CF % crypt filter\n << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&u3),
            p_r3
        );
        let pdf_r4_prefix = build_synthetic_encrypted_pdf(&enc4_prefix, &id0, &stream4, true);
        let doc4_prefix = crate::pdf_import::import_pdf(&pdf_r4_prefix)
            .expect("import R4 AES-128 PDF with /CFM /CF2 preceding /CF");
        assert!(doc4_prefix
            .blocks
            .iter()
            .any(|b| matches!(b, crate::model::ContentBlock::Paragraph(p) if p.element_type == crate::model::ElementType::Character && p.plain_text() == "MARA")));

        // 4. Non-empty user password must fail with clear password-protected message
        let enc_locked = format!(
            "<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P {} >>",
            to_hex(&o_bytes),
            to_hex(&[0xEEu8; 32]),
            p_r2
        );
        let pdf_locked = build_synthetic_encrypted_pdf(&enc_locked, &id0, &stream2, false);
        let err = crate::pdf_import::import_pdf(&pdf_locked).unwrap_err();
        assert!(
            err.to_lowercase().contains("password"),
            "expected password-protected error, got: {err}"
        );
    }
}
