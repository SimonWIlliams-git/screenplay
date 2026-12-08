//! Pure-Rust TrueType (SFNT) parser and PDF 1.4 Type0 / CIDFontType2 / Identity-H embedder.
//! Enables embedded Courier Prime / Courier New typography and full Unicode support
//! (Latin Extended, Polish, Greek, Cyrillic, Hebrew, Arabic, Euro, typographic quotes)
//! in exported PDFs with proper `/ToUnicode` CMaps for copy/paste and search.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone)]
pub enum FontBytes {
    Static(&'static [u8]),
    Owned(Arc<Vec<u8>>),
}

impl std::ops::Deref for FontBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Owned(v) => v.as_slice(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedTtfFont {
    pub bytes: FontBytes,
    pub postscript_name: String,
    pub units_per_em: u16,
    pub bbox: [i32; 4],
    pub ascent: i32,
    pub descent: i32,
    pub default_width_1000: u16,
    pub italic_angle: i32,
    pub stem_v: i32,
    cmap_subtable_offset: usize,
    cmap_format: u16,
    ascii_gids: [u16; 128],
}

impl ParsedTtfFont {
    pub fn parse(bytes: Vec<u8>, fallback_ps_name: &str, italic: bool, bold: bool) -> Option<Self> {
        Self::parse_bytes(
            FontBytes::Owned(Arc::new(bytes)),
            fallback_ps_name,
            italic,
            bold,
        )
    }

    pub fn parse_static(
        bytes: &'static [u8],
        fallback_ps_name: &str,
        italic: bool,
        bold: bool,
    ) -> Option<Self> {
        Self::parse_bytes(FontBytes::Static(bytes), fallback_ps_name, italic, bold)
    }

    fn parse_bytes(
        font_bytes: FontBytes,
        fallback_ps_name: &str,
        italic: bool,
        bold: bool,
    ) -> Option<Self> {
        let bytes: &[u8] = &font_bytes;
        if bytes.len() < 12 {
            return None;
        }
        let num_tables = read_u16(bytes, 4)? as usize;
        let mut tables: BTreeMap<[u8; 4], (usize, usize)> = BTreeMap::new();
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            if rec + 16 > bytes.len() {
                break;
            }
            let tag = [bytes[rec], bytes[rec + 1], bytes[rec + 2], bytes[rec + 3]];
            let off = read_u32(bytes, rec + 8)? as usize;
            let len = read_u32(bytes, rec + 12)? as usize;
            if off
                .checked_add(len)
                .map(|e| e <= bytes.len())
                .unwrap_or(false)
            {
                tables.insert(tag, (off, len));
            }
        }

        let &(head_off, head_len) = tables.get(b"head")?;
        if head_len < 44 {
            return None;
        }
        let units_per_em = read_u16(bytes, head_off + 18)?.max(1);
        let scale = |v: i16| -> i32 { ((v as i32) * 1000) / (units_per_em as i32) };
        let x_min = scale(read_i16(bytes, head_off + 36)?);
        let y_min = scale(read_i16(bytes, head_off + 38)?);
        let x_max = scale(read_i16(bytes, head_off + 40)?);
        let y_max = scale(read_i16(bytes, head_off + 42)?);

        let (ascent, descent) = if let Some(&(hhea_off, hhea_len)) = tables.get(b"hhea") {
            if hhea_len >= 10 {
                (
                    scale(read_i16(bytes, hhea_off + 4)?),
                    scale(read_i16(bytes, hhea_off + 6)?),
                )
            } else {
                (833, -300)
            }
        } else {
            (833, -300)
        };

        // Monospaced Courier advance width in 1000-unit PDF glyph space (Courier New & Prime = 600)
        let default_width_1000 = if let Some(&(hmtx_off, hmtx_len)) = tables.get(b"hmtx") {
            // Pick glyph 3 (usually space) or glyph 36 ('A') if available, else 600
            let sample_idx = if hmtx_len >= 40 * 4 { 36 } else { 0 };
            let raw_adv = read_u16(bytes, hmtx_off + sample_idx * 4).unwrap_or(0);
            let scaled = ((raw_adv as u32) * 1000) / (units_per_em as u32);
            if (550..=650).contains(&scaled) {
                scaled as u16
            } else {
                600
            }
        } else {
            600
        };

        let &(cmap_off, cmap_len) = tables.get(b"cmap")?;
        if cmap_len < 4 {
            return None;
        }
        let sub_count = read_u16(bytes, cmap_off + 2)? as usize;
        let mut chosen: Option<(usize, u16, u8)> = None; // (offset, format, priority)
        for i in 0..sub_count {
            let rec = cmap_off + 4 + i * 8;
            if rec + 8 > bytes.len() {
                break;
            }
            let platform = read_u16(bytes, rec)?;
            let encoding = read_u16(bytes, rec + 2)?;
            let rel_off = read_u32(bytes, rec + 4)? as usize;
            let abs_off = cmap_off.checked_add(rel_off)?;
            let fmt = read_u16(bytes, abs_off)?;
            let prio = match (platform, encoding, fmt) {
                (3, 10, 12) => 4,
                (0, 4, 12) => 3,
                (3, 1, 4) => 2,
                (0, 3, 4) => 1,
                _ => 0,
            };
            if prio > 0 && chosen.map(|c| prio > c.2).unwrap_or(true) {
                chosen = Some((abs_off, fmt, prio));
            }
        }
        let (cmap_subtable_offset, cmap_format, _) = chosen?;

        let mut parsed = Self {
            bytes: font_bytes,
            postscript_name: fallback_ps_name.to_string(),
            units_per_em,
            bbox: [x_min, y_min, x_max, y_max],
            ascent,
            descent,
            default_width_1000,
            italic_angle: if italic { -12 } else { 0 },
            stem_v: if bold { 110 } else { 80 },
            cmap_subtable_offset,
            cmap_format,
            ascii_gids: [0u16; 128],
        };
        for cp in 0u8..128 {
            parsed.ascii_gids[cp as usize] = parsed.lookup_uncached(cp as u32);
        }
        Some(parsed)
    }

    /// Map a Unicode scalar value to its TrueType Glyph ID (`u16`).
    /// ASCII characters hit the precomputed 256-byte LUT in O(1) without cmap binary search.
    #[inline]
    pub fn glyph_id(&self, ch: char) -> u16 {
        let cp = ch as u32;
        if cp < 128 {
            return self.ascii_gids[cp as usize];
        }
        self.lookup_uncached(cp)
    }

    fn lookup_uncached(&self, cp: u32) -> u16 {
        if self.cmap_format == 12 {
            self.lookup_format_12(cp).unwrap_or(0)
        } else if self.cmap_format == 4 {
            if cp <= 0xFFFF {
                self.lookup_format_4(cp as u16).unwrap_or(0)
            } else {
                0
            }
        } else {
            0
        }
    }

    fn lookup_format_4(&self, cp: u16) -> Option<u16> {
        let base = self.cmap_subtable_offset;
        let seg_count_x2 = read_u16(&self.bytes, base + 6)? as usize;
        let seg_count = seg_count_x2 / 2;
        let end_codes_off = base + 14;
        let start_codes_off = end_codes_off + seg_count_x2 + 2;
        let id_delta_off = start_codes_off + seg_count_x2;
        let id_range_off = id_delta_off + seg_count_x2;

        // Binary search segment containing `cp`
        let mut lo = 0usize;
        let mut hi = seg_count;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let end_c = read_u16(&self.bytes, end_codes_off + mid * 2)?;
            if cp > end_c {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= seg_count {
            return None;
        }
        let start_c = read_u16(&self.bytes, start_codes_off + lo * 2)?;
        if cp < start_c {
            return None;
        }
        let delta = read_i16(&self.bytes, id_delta_off + lo * 2)? as i32;
        let range_field_pos = id_range_off + lo * 2;
        let range_off = read_u16(&self.bytes, range_field_pos)? as usize;
        if range_off == 0 {
            Some(((cp as i32 + delta) & 0xFFFF) as u16)
        } else {
            let glyph_idx_pos = range_field_pos + range_off + ((cp - start_c) as usize) * 2;
            let raw = read_u16(&self.bytes, glyph_idx_pos)?;
            if raw == 0 {
                Some(0)
            } else {
                Some(((raw as i32 + delta) & 0xFFFF) as u16)
            }
        }
    }

    fn lookup_format_12(&self, cp: u32) -> Option<u16> {
        let base = self.cmap_subtable_offset;
        let num_groups = read_u32(&self.bytes, base + 12)? as usize;
        let groups_off = base + 16;
        let mut lo = 0usize;
        let mut hi = num_groups;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let rec = groups_off + mid * 12;
            let end_c = read_u32(&self.bytes, rec + 4)?;
            if cp > end_c {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo >= num_groups {
            return None;
        }
        let rec = groups_off + lo * 12;
        let start_c = read_u32(&self.bytes, rec)?;
        if cp < start_c {
            return None;
        }
        let start_gid = read_u32(&self.bytes, rec + 8)?;
        Some((start_gid + (cp - start_c)) as u16)
    }

    /// Build a compact, PDF 1.4 spec-compliant TrueType subset containing ONLY `.notdef` (GID 0),
    /// the glyphs in `used_gids`, and recursively all component glyphs of composite accented glyphs
    /// (such as `è`, `é`, `à`, `ò`, `ù`, `Ł`). Preserves original GIDs so `Identity-H` hex strings
    /// and `/ToUnicode` CMaps require zero remapping while cutting embedded font size by 80–95%!
    pub fn subset_for_gids(&self, used_gids: &BTreeMap<u16, char>) -> Vec<u8> {
        self.try_subset_for_gids(used_gids)
            .unwrap_or_else(|| self.bytes.to_vec())
    }

    fn try_subset_for_gids(&self, used_gids: &BTreeMap<u16, char>) -> Option<Vec<u8>> {
        let bytes = &self.bytes;
        if bytes.len() < 12 {
            return None;
        }
        let num_tables = read_u16(bytes, 4)? as usize;
        let mut orig_tables: BTreeMap<[u8; 4], (usize, usize)> = BTreeMap::new();
        for i in 0..num_tables {
            let rec = 12 + i * 16;
            if rec + 16 > bytes.len() {
                break;
            }
            let tag = [bytes[rec], bytes[rec + 1], bytes[rec + 2], bytes[rec + 3]];
            let off = read_u32(bytes, rec + 8)? as usize;
            let len = read_u32(bytes, rec + 12)? as usize;
            if off
                .checked_add(len)
                .map(|e| e <= bytes.len())
                .unwrap_or(false)
            {
                orig_tables.insert(tag, (off, len));
            }
        }

        let &(head_off, head_len) = orig_tables.get(b"head")?;
        let &(maxp_off, maxp_len) = orig_tables.get(b"maxp")?;
        let &(loca_off, loca_len) = orig_tables.get(b"loca")?;
        let &(glyf_off, glyf_len) = orig_tables.get(b"glyf")?;
        if head_len < 54 || maxp_len < 6 {
            return None;
        }

        let num_glyphs = read_u16(bytes, maxp_off + 4)? as usize;
        let loc_fmt = read_i16(bytes, head_off + 50)?;
        let glyph_range = |gid: usize| -> Option<(usize, usize)> {
            if gid >= num_glyphs {
                return None;
            }
            let (s, e) = if loc_fmt == 0 {
                if (gid + 2) * 2 > loca_len {
                    return None;
                }
                let o1 = (read_u16(bytes, loca_off + gid * 2)? as usize) * 2;
                let o2 = (read_u16(bytes, loca_off + (gid + 1) * 2)? as usize) * 2;
                (o1, o2)
            } else {
                if (gid + 2) * 4 > loca_len {
                    return None;
                }
                let o1 = read_u32(bytes, loca_off + gid * 4)? as usize;
                let o2 = read_u32(bytes, loca_off + (gid + 1) * 4)? as usize;
                (o1, o2)
            };
            if e >= s && e <= glyf_len {
                Some((s, e))
            } else {
                None
            }
        };

        // Transitive closure of kept glyphs (including composite glyph components for accented chars!)
        let mut kept = vec![false; num_glyphs];
        let mut queue: Vec<u16> = Vec::with_capacity(used_gids.len() + 16);
        if num_glyphs > 0 {
            kept[0] = true;
            queue.push(0);
        }
        for &gid in used_gids.keys() {
            let g = gid as usize;
            if g < num_glyphs && !kept[g] {
                kept[g] = true;
                queue.push(gid);
            }
        }

        while let Some(gid) = queue.pop() {
            let Some((s, e)) = glyph_range(gid as usize) else {
                continue;
            };
            if e - s < 10 {
                continue;
            }
            let gslice = &bytes[glyf_off + s..glyf_off + e];
            let num_contours = read_i16(gslice, 0).unwrap_or(0);
            if num_contours < 0 {
                // Composite glyph: walk component records starting at offset 10
                let mut p = 10usize;
                while p + 4 <= gslice.len() {
                    let flags = read_u16(gslice, p)?;
                    let comp_gid = read_u16(gslice, p + 2)?;
                    p += 4;
                    let cg = comp_gid as usize;
                    if cg < num_glyphs && !kept[cg] {
                        kept[cg] = true;
                        queue.push(comp_gid);
                    }
                    // ARG_1_AND_2_ARE_WORDS (0x0001)
                    p += if (flags & 0x0001) != 0 { 4 } else { 2 };
                    // WE_HAVE_A_SCALE (0x0008), AN_X_AND_Y_SCALE (0x0040), TWO_BY_TWO (0x0080)
                    if (flags & 0x0008) != 0 {
                        p += 2;
                    } else if (flags & 0x0040) != 0 {
                        p += 4;
                    } else if (flags & 0x0080) != 0 {
                        p += 8;
                    }
                    // MORE_COMPONENTS (0x0020)
                    if (flags & 0x0020) == 0 {
                        break;
                    }
                }
            }
        }

        // Rebuild compact `glyf` and Format-1 (`u32`) `loca` preserving original GIDs
        let mut new_glyf: Vec<u8> = Vec::new();
        let mut new_loca: Vec<u8> = Vec::with_capacity((num_glyphs + 1) * 4);
        for (gid, &is_kept) in kept.iter().enumerate() {
            new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
            if is_kept {
                if let Some((s, e)) = glyph_range(gid) {
                    if e > s {
                        new_glyf.extend_from_slice(&bytes[glyf_off + s..glyf_off + e]);
                        while !new_glyf.len().is_multiple_of(4) {
                            new_glyf.push(0);
                        }
                    }
                }
            }
        }
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        if new_glyf.is_empty() {
            new_glyf.extend_from_slice(&[0u8; 4]);
        }

        // Copy `head` and force `indexToLocFormat = 1` (32-bit `loca`) + zero `checkSumAdjustment`
        let mut new_head = bytes[head_off..head_off + head_len].to_vec();
        new_head[8..12].copy_from_slice(&[0, 0, 0, 0]);
        new_head[50..52].copy_from_slice(&1i16.to_be_bytes());

        // Minimal 32-byte `post` Format 3.0 table (strips ~30 KB of unused PostScript glyph names)
        let mut new_post = vec![0u8; 32];
        new_post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
        if let Some(&(post_off, post_len)) = orig_tables.get(b"post") {
            if post_len >= 16 {
                new_post[4..16].copy_from_slice(&bytes[post_off + 4..post_off + 16]);
            }
        }

        // Assemble minimal required PDF TrueType tables (drops GSUB/GPOS/DSIG/hdmx/LTSH/VDMX bloat)
        let mut out_tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
        out_tables.insert(*b"head", new_head);
        out_tables.insert(*b"glyf", new_glyf);
        out_tables.insert(*b"loca", new_loca);
        out_tables.insert(*b"post", new_post);

        for tag in [
            b"hhea", b"maxp", b"hmtx", b"cvt ", b"fpgm", b"prep", b"OS/2", b"name",
        ] {
            if let Some(&(off, len)) = orig_tables.get(tag) {
                out_tables.insert(*tag, bytes[off..off + len].to_vec());
            }
        }

        let n_tbl = out_tables.len() as u16;
        let mut entry_selector = 0u16;
        let mut max_pow2 = 1u16;
        while max_pow2 * 2 <= n_tbl {
            max_pow2 *= 2;
            entry_selector += 1;
        }
        let search_range = max_pow2 * 16;
        let range_shift = n_tbl * 16 - search_range;

        let mut sfnt: Vec<u8> = Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&n_tbl.to_be_bytes());
        sfnt.extend_from_slice(&search_range.to_be_bytes());
        sfnt.extend_from_slice(&entry_selector.to_be_bytes());
        sfnt.extend_from_slice(&range_shift.to_be_bytes());

        let header_end = 12 + (n_tbl as usize) * 16;
        let mut cur_offset = header_end;
        let mut head_file_offset = 0usize;

        for (tag, data) in &out_tables {
            if tag == b"head" {
                head_file_offset = cur_offset;
            }
            let csum = sfnt_checksum(data);
            sfnt.extend_from_slice(tag);
            sfnt.extend_from_slice(&csum.to_be_bytes());
            sfnt.extend_from_slice(&(cur_offset as u32).to_be_bytes());
            sfnt.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let padded = (data.len() + 3) & !3;
            cur_offset += padded;
        }

        for data in out_tables.values() {
            sfnt.extend_from_slice(data);
            while !sfnt.len().is_multiple_of(4) {
                sfnt.push(0);
            }
        }

        // Write final `head.checkSumAdjustment = 0xB1B0AFBA - whole_font_checksum`
        let whole_sum = sfnt_checksum(&sfnt);
        let adj = 0xB1B0_AFBAu32.wrapping_sub(whole_sum);
        if head_file_offset + 12 <= sfnt.len() {
            sfnt[head_file_offset + 8..head_file_offset + 12].copy_from_slice(&adj.to_be_bytes());
        }

        Some(sfnt)
    }
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        let b1 = *data.get(i + 1).unwrap_or(&0);
        let b2 = *data.get(i + 2).unwrap_or(&0);
        let b3 = *data.get(i + 3).unwrap_or(&0);
        sum = sum.wrapping_add(u32::from_be_bytes([b0, b1, b2, b3]));
        i += 4;
    }
    sum
}

/// Loaded 4-face Courier TrueType family (Regular, Bold, Italic, BoldItalic) +
/// live per-face glyph usage tracker for generating compact `/ToUnicode` CMaps.
pub struct EmbeddedCourierFamily {
    pub faces: [ParsedTtfFont; 4],
    pub used_gids: [BTreeMap<u16, char>; 4],
}

static CACHED_BUNDLED_PRIME: OnceLock<Option<[ParsedTtfFont; 4]>> = OnceLock::new();
static CACHED_SYSTEM_COURIER: OnceLock<Option<[ParsedTtfFont; 4]>> = OnceLock::new();

const BUNDLED_COURIER_PRIME_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/CourierPrime-Regular.ttf");
const BUNDLED_COURIER_PRIME_BOLD: &[u8] = include_bytes!("../assets/fonts/CourierPrime-Bold.ttf");
const BUNDLED_COURIER_PRIME_ITALIC: &[u8] =
    include_bytes!("../assets/fonts/CourierPrime-Italic.ttf");
const BUNDLED_COURIER_PRIME_BOLD_ITALIC: &[u8] =
    include_bytes!("../assets/fonts/CourierPrime-BoldItalic.ttf");

fn load_bundled_courier_prime_faces() -> Option<&'static [ParsedTtfFont; 4]> {
    CACHED_BUNDLED_PRIME
        .get_or_init(|| {
            let reg = ParsedTtfFont::parse_static(
                BUNDLED_COURIER_PRIME_REGULAR,
                "CourierPrime",
                false,
                false,
            )?;
            let bold = ParsedTtfFont::parse_static(
                BUNDLED_COURIER_PRIME_BOLD,
                "CourierPrime-Bold",
                false,
                true,
            )
            .unwrap_or_else(|| reg.clone());
            let italic = ParsedTtfFont::parse_static(
                BUNDLED_COURIER_PRIME_ITALIC,
                "CourierPrime-Italic",
                true,
                false,
            )
            .unwrap_or_else(|| reg.clone());
            let bold_italic = ParsedTtfFont::parse_static(
                BUNDLED_COURIER_PRIME_BOLD_ITALIC,
                "CourierPrime-BoldItalic",
                true,
                true,
            )
            .unwrap_or_else(|| reg.clone());
            Some([reg, bold, italic, bold_italic])
        })
        .as_ref()
}

static CACHED_BROAD_UNICODE_COURIER: OnceLock<Option<[ParsedTtfFont; 4]>> = OnceLock::new();

fn load_broad_unicode_system_courier_faces() -> Option<&'static [ParsedTtfFont; 4]> {
    CACHED_BROAD_UNICODE_COURIER
        .get_or_init(|| {
            let search_dirs = font_search_dirs();

            // Broad-Unicode system monospace (Courier New / Liberation Mono / DejaVu Sans Mono):
            // intentionally skips system Courier Prime so Greek, Cyrillic, Hebrew, and Arabic
            // upgrade cleanly even when Courier Prime is installed in OS fonts.
            let cour_candidates = [
                ["cour.ttf", "Courier New.ttf", "LiberationMono-Regular.ttf"],
                [
                    "courbd.ttf",
                    "Courier New Bold.ttf",
                    "LiberationMono-Bold.ttf",
                ],
                [
                    "couri.ttf",
                    "Courier New Italic.ttf",
                    "LiberationMono-Italic.ttf",
                ],
                [
                    "courbi.ttf",
                    "Courier New Bold Italic.ttf",
                    "LiberationMono-BoldItalic.ttf",
                ],
            ];
            if let Some(fam) = try_load_family(
                &search_dirs,
                &cour_candidates,
                [
                    "CourierNewPSMT",
                    "CourierNewPS-BoldMT",
                    "CourierNewPS-ItalicMT",
                    "CourierNewPS-BoldItalicMT",
                ],
            ) {
                return Some(fam.faces);
            }

            let dejavu_candidates = [
                [
                    "DejaVuSansMono.ttf",
                    "DejaVuSansMono.ttf",
                    "DejaVuSansMono.ttf",
                ],
                [
                    "DejaVuSansMono-Bold.ttf",
                    "DejaVuSansMono-Bold.ttf",
                    "DejaVuSansMono-Bold.ttf",
                ],
                [
                    "DejaVuSansMono-Oblique.ttf",
                    "DejaVuSansMono-Oblique.ttf",
                    "DejaVuSansMono-Oblique.ttf",
                ],
                [
                    "DejaVuSansMono-BoldOblique.ttf",
                    "DejaVuSansMono-BoldOblique.ttf",
                    "DejaVuSansMono-BoldOblique.ttf",
                ],
            ];
            try_load_family(
                &search_dirs,
                &dejavu_candidates,
                [
                    "DejaVuSansMono",
                    "DejaVuSansMono-Bold",
                    "DejaVuSansMono-Oblique",
                    "DejaVuSansMono-BoldOblique",
                ],
            )
            .map(|f| f.faces)
        })
        .as_ref()
}

fn load_system_courier_faces() -> Option<&'static [ParsedTtfFont; 4]> {
    CACHED_SYSTEM_COURIER
        .get_or_init(|| {
            let search_dirs = font_search_dirs();

            // User-installed Courier Prime override (in <exe>/fonts or system fonts)
            let prime_candidates = [
                [
                    "CourierPrime-Regular.ttf",
                    "Courier Prime.ttf",
                    "courierprime.ttf",
                ],
                [
                    "CourierPrime-Bold.ttf",
                    "Courier Prime Bold.ttf",
                    "courierprimeb.ttf",
                ],
                [
                    "CourierPrime-Italic.ttf",
                    "Courier Prime Italic.ttf",
                    "courierprimei.ttf",
                ],
                [
                    "CourierPrime-BoldItalic.ttf",
                    "Courier Prime Bold Italic.ttf",
                    "courierprimebi.ttf",
                ],
            ];
            if let Some(fam) = try_load_family(
                &search_dirs,
                &prime_candidates,
                [
                    "CourierPrime",
                    "CourierPrime-Bold",
                    "CourierPrime-Italic",
                    "CourierPrime-BoldItalic",
                ],
            ) {
                return Some(fam.faces);
            }
            load_broad_unicode_system_courier_faces().cloned()
        })
        .as_ref()
}

impl EmbeddedCourierFamily {
    fn from_faces(faces: [ParsedTtfFont; 4]) -> Self {
        Self {
            faces,
            used_gids: [
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
                BTreeMap::new(),
            ],
        }
    }

    /// Load the best Courier TrueType family for cross-platform PDF embedding:
    /// - Uses bundled **Courier Prime (SIL OFL)** by default for 100% identical typography
    ///   across Windows, macOS, and Linux (even in minimal containers with zero system fonts).
    /// - Automatically upgrades to a broader-coverage system monospace font (Courier New /
    ///   Liberation Mono / DejaVu Sans Mono) if `chars_iter` contains non-Latin glyphs
    ///   (e.g. Greek, Cyrillic, Hebrew, Arabic) missing from Courier Prime.
    pub fn load_for_chars<I>(chars_iter: I) -> Option<Self>
    where
        I: IntoIterator<Item = char>,
    {
        if let Some(prime) = load_bundled_courier_prime_faces() {
            let mut missing_in_prime = false;
            for ch in chars_iter {
                // Bundled Courier Prime covers all printable ASCII (0x20..=0x7E)
                if ch.is_ascii() {
                    continue;
                }
                if !ch.is_control() && prime[0].glyph_id(ch) == 0 {
                    missing_in_prime = true;
                    break;
                }
            }
            if !missing_in_prime {
                return Some(Self::from_faces(prime.clone()));
            }
            if let Some(sys) = load_broad_unicode_system_courier_faces() {
                return Some(Self::from_faces(sys.clone()));
            }
            return Some(Self::from_faces(prime.clone()));
        }
        load_system_courier_faces().map(|f| Self::from_faces(f.clone()))
    }

    /// Discover bundled Courier Prime (SIL OFL) or system Courier New / Liberation Mono TTF files.
    /// Parsed font faces are cached globally in RAM via `OnceLock` + `FontBytes` so repeated
    /// PDF / Diff PDF exports incur zero disk I/O and zero font re-parsing overhead!
    pub fn load_system_courier() -> Option<Self> {
        if let Some(sys) = load_system_courier_faces() {
            return Some(Self::from_faces(sys.clone()));
        }
        load_bundled_courier_prime_faces().map(|f| Self::from_faces(f.clone()))
    }

    /// Encode UTF-8 text as a PDF Identity-H 2-byte hex string `<GGGG...>` and append directly
    /// into `out`, recording every glyph in the face's `/ToUnicode` map with zero `core::fmt`.
    pub fn encode_hex_into(&mut self, face_idx: usize, text: &str, out: &mut String) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let idx = face_idx.min(3);
        let face = &self.faces[idx];
        let used = &mut self.used_gids[idx];
        out.reserve(text.len() * 4 + 2);
        out.push('<');
        for ch in text.chars() {
            let mut gid = face.glyph_id(ch);
            let mapped_ch = if gid == 0 && ch != ' ' {
                gid = face.glyph_id('?');
                '?'
            } else {
                ch
            };
            used.entry(gid).or_insert(mapped_ch);
            let b0 = HEX[((gid >> 12) & 0xF) as usize] as char;
            let b1 = HEX[((gid >> 8) & 0xF) as usize] as char;
            let b2 = HEX[((gid >> 4) & 0xF) as usize] as char;
            let b3 = HEX[(gid & 0xF) as usize] as char;
            out.push(b0);
            out.push(b1);
            out.push(b2);
            out.push(b3);
        }
        out.push('>');
    }

    /// Encode UTF-8 text as a PDF Identity-H 2-byte hex string `<GGGG...>` and record every glyph
    /// in the face's `/ToUnicode` map.
    pub fn encode_hex(&mut self, face_idx: usize, text: &str) -> String {
        let mut out = String::with_capacity(text.len() * 4 + 2);
        self.encode_hex_into(face_idx, text, &mut out);
        out
    }

    /// Build a PDF `/ToUnicode` CMap stream for face `idx` so Acrobat/Chrome/Edge/pdftotext
    /// copy-paste and search every Unicode character accurately.
    pub fn build_tounicode_cmap(&self, face_idx: usize) -> String {
        let idx = face_idx.min(3);
        let mut s = String::from(
            "/CIDInit /ProcSet findresource begin\n\
12 dict begin\n\
begincmap\n\
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
/CMapName /Adobe-Identity-UCS def\n\
/CMapType 2 def\n\
1 begincodespacerange\n\
<0000> <FFFF>\n\
endcodespacerange\n",
        );

        let entries: Vec<(u16, char)> = self.used_gids[idx].iter().map(|(&g, &c)| (g, c)).collect();

        for chunk in entries.chunks(100) {
            use std::fmt::Write;
            let _ = writeln!(&mut s, "{} beginbfchar", chunk.len());
            for &(gid, ch) in chunk {
                let mut u16_buf = [0u16; 2];
                let units = ch.encode_utf16(&mut u16_buf);
                let _ = write!(&mut s, "<{:04X}> <", gid);
                for &u in units.iter() {
                    let _ = write!(&mut s, "{:04X}", u);
                }
                s.push_str(">\n");
            }
            s.push_str("endbfchar\n");
        }

        s.push_str(
            "endcmap\n\
CMapName currentdict /CMap defineresource pop\n\
end\n\
end\n",
        );
        s
    }
}

fn font_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            dirs.push(p.join("fonts"));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        dirs.push(PathBuf::from(&local).join("Screenplay").join("fonts"));
        dirs.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home);
        dirs.push(h.join("Library").join("Fonts"));
        dirs.push(h.join(".local").join("share").join("fonts"));
        dirs.push(h.join(".fonts"));
    }
    dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
    dirs.push(PathBuf::from("/Library/Fonts"));
    dirs.push(PathBuf::from("/System/Library/Fonts/Supplemental"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/liberation"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/liberation2"));
    dirs.push(PathBuf::from("/usr/share/fonts/truetype/dejavu"));
    dirs.push(PathBuf::from("/usr/share/fonts/liberation"));
    dirs.push(PathBuf::from("/usr/share/fonts/TTF"));
    dirs
}

fn find_first_font(dirs: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn try_load_family(
    dirs: &[PathBuf],
    candidates: &[[&str; 3]; 4],
    ps_names: [&str; 4],
) -> Option<EmbeddedCourierFamily> {
    let reg_path = find_first_font(dirs, &candidates[0])?;
    let reg_bytes = std::fs::read(&reg_path).ok()?;
    let reg = ParsedTtfFont::parse(reg_bytes, ps_names[0], false, false)?;

    let load_or_fallback = |idx: usize, italic: bool, bold: bool| -> ParsedTtfFont {
        if let Some(p) = find_first_font(dirs, &candidates[idx]) {
            if let Ok(b) = std::fs::read(&p) {
                if let Some(parsed) = ParsedTtfFont::parse(b, ps_names[idx], italic, bold) {
                    return parsed;
                }
            }
        }
        let mut clone = reg.clone();
        clone.postscript_name = ps_names[idx].to_string();
        clone.italic_angle = if italic { -12 } else { 0 };
        clone.stem_v = if bold { 110 } else { 80 };
        clone
    };

    let bold = load_or_fallback(1, false, true);
    let italic = load_or_fallback(2, true, false);
    let bold_italic = load_or_fallback(3, true, true);

    Some(EmbeddedCourierFamily {
        faces: [reg, bold, italic, bold_italic],
        used_gids: [
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            BTreeMap::new(),
        ],
    })
}

/// Returns `true` if `s` contains any character outside Windows-1252 (WinAnsi),
/// such as Greek, Cyrillic, Polish, Czech, Hebrew, Arabic, or East Asian characters.
pub fn needs_unicode_font(s: &str) -> bool {
    s.chars().any(|ch| !is_winansi_char(ch))
}

pub fn is_winansi_char(ch: char) -> bool {
    matches!(
        ch,
        '\n' | '\r' | '\t'
        | ' '..='~'
        | '\u{00A0}'..='\u{00FF}'
        | '\u{20AC}' | '\u{201A}' | '\u{0192}' | '\u{201E}' | '\u{2026}'
        | '\u{2020}' | '\u{2021}' | '\u{02C6}' | '\u{2030}' | '\u{0160}'
        | '\u{2039}' | '\u{0152}' | '\u{017D}' | '\u{2018}' | '\u{2019}'
        | '\u{201C}' | '\u{201D}' | '\u{2022}' | '\u{2013}' | '\u{2014}'
        | '\u{02DC}' | '\u{2122}' | '\u{0161}' | '\u{203A}' | '\u{0153}'
        | '\u{017E}' | '\u{0178}'
    )
}

fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    let slice = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([slice[0], slice[1]]))
}

fn read_i16(b: &[u8], off: usize) -> Option<i16> {
    let slice = b.get(off..off + 2)?;
    Some(i16::from_be_bytes([slice[0], slice[1]]))
}

fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let slice = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
