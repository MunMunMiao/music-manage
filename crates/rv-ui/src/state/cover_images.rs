//! Cover cache, decode pipeline, and scoped cover-ready tick entity.

use gpui_kit::{AppContext, Context, RenderImage};
use rv_app::AppService;
use rv_plugin_api::{CoverLoad, HostEvent};
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use super::WorkbenchState;

const MEDIA_SCHEME_PREFIX: &str = "rv-media://";

const COVER_THUMBNAIL_MAX_EDGE: u32 = 128;
const MAX_COVER_CACHE_ENTRIES: usize = 256;
const MAX_THUMB_HASH_ENTRIES: usize = 256;
const MAX_FULL_COVERS: usize = 4;

/// Light entity notified when background cover decoding populates the cache,
/// so cover-rendering views update without re-rendering the full workbench.
#[derive(Debug)]
pub struct CoverTick(pub u64);

pub(super) type CoverKey = (i64, Option<String>);

#[derive(Clone)]
pub(super) struct CachedCover {
    pub image: Option<Arc<RenderImage>>,
    pub full_res: bool,
}

#[derive(Clone)]
pub(super) struct CachedThumb {
    pub image: Arc<RenderImage>,
    pub full_res: bool,
}

/// Bounded cover caches with lazy LRU eviction.
///
/// Every hit stamps the entry from a logical clock, through `&self` too (render-time lookups
/// via `cached_cover_image` count as uses). The eviction queues hold the stamp an entry had
/// when queued; eviction pops the front and re-queues it once if it was used since, so a hit
/// is O(1) and a hot cover is never evicted ahead of a cold one.
#[derive(Default)]
pub(super) struct CoverCacheStore {
    entries: HashMap<i64, Vec<(Option<String>, CachedCover)>>,
    order: VecDeque<(CoverKey, u64)>,
    /// Last use of each track's entries.
    used: HashMap<i64, Cell<u64>>,
    inflight: HashMap<i64, Vec<(Option<String>, u64)>>,
    thumbs_by_hash: HashMap<String, CachedThumb>,
    thumb_order: VecDeque<(String, u64)>,
    thumb_used: HashMap<String, Cell<u64>>,
    inflight_hashes: HashMap<String, Vec<(i64, u64)>>,
    full_covers: VecDeque<(CoverKey, Option<Arc<RenderImage>>)>,
    full_inflight: HashMap<CoverKey, u64>,
    clock: Cell<u64>,
    count: usize,
}

impl CoverCacheStore {
    fn tick(&self) -> u64 {
        let next = self.clock.get().wrapping_add(1);
        self.clock.set(next);
        next
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.used.clear();
        self.inflight.clear();
        self.thumbs_by_hash.clear();
        self.thumb_order.clear();
        self.thumb_used.clear();
        self.inflight_hashes.clear();
        self.full_covers.clear();
        self.full_inflight.clear();
        self.count = 0;
    }

    pub(super) fn retain_not_in(&mut self, track_ids: &[i64]) {
        let removed: HashSet<i64> = track_ids.iter().copied().collect();
        let mut removed_hashes = Vec::new();
        self.entries.retain(|track_id, items| {
            if removed.contains(track_id) {
                self.count = self.count.saturating_sub(items.len());
                removed_hashes.extend(items.iter().filter_map(|(hash, _)| hash.clone()));
                false
            } else {
                true
            }
        });
        self.order
            .retain(|((track_id, _), _)| !removed.contains(track_id));
        self.used.retain(|track_id, _| !removed.contains(track_id));
        self.inflight
            .retain(|track_id, _| !removed.contains(track_id));
        self.full_covers
            .retain(|((track_id, _), _)| !removed.contains(track_id));
        self.full_inflight
            .retain(|(track_id, _), _| !removed.contains(track_id));
        for waiters in self.inflight_hashes.values_mut() {
            waiters.retain(|(track_id, _)| !removed.contains(track_id));
        }
        if !removed_hashes.is_empty() {
            let referenced: HashSet<&str> = self
                .entries
                .values()
                .flatten()
                .filter_map(|(hash, _)| hash.as_deref())
                .collect();
            let orphaned = removed_hashes
                .into_iter()
                .filter(|hash| !referenced.contains(hash.as_str()))
                .collect::<HashSet<_>>();
            for hash in &orphaned {
                self.thumbs_by_hash.remove(hash);
                self.thumb_used.remove(hash);
            }
            self.thumb_order
                .retain(|(hash, _)| !orphaned.contains(hash));
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.count
    }

    /// Looks up a cover and records the hit for LRU purposes.
    pub(super) fn get(&self, track_id: i64, hash: Option<&str>) -> Option<&CachedCover> {
        let hit = self
            .entries
            .get(&track_id)?
            .iter()
            .find(|(entry_hash, _)| entry_hash.as_deref() == hash)
            .map(|(_, entry)| entry)?;
        if let Some(used) = self.used.get(&track_id) {
            used.set(self.tick());
        }
        Some(hit)
    }

    pub(super) fn touch(&mut self, track_id: i64, _hash: Option<&str>) {
        let stamp = self.tick();
        if let Some(used) = self.used.get(&track_id) {
            used.set(stamp);
        }
    }

    /// Looks up a decoded thumbnail by content hash and records the hit.
    pub(super) fn get_thumb_by_hash(&self, hash: &str) -> Option<&CachedThumb> {
        let thumb = self.thumbs_by_hash.get(hash)?;
        if let Some(used) = self.thumb_used.get(hash) {
            used.set(self.tick());
        }
        Some(thumb)
    }

    pub(super) fn touch_thumb_by_hash(&mut self, hash: &str) -> Option<CachedThumb> {
        self.get_thumb_by_hash(hash).cloned()
    }

    pub(super) fn insert_thumb(&mut self, hash: String, thumb: CachedThumb) -> CachedThumb {
        if let Some(existing) = self.thumbs_by_hash.get_mut(&hash) {
            if !existing.full_res && thumb.full_res {
                *existing = thumb;
            }
            let result = existing.clone();
            let stamp = self.tick();
            if let Some(used) = self.thumb_used.get(&hash) {
                used.set(stamp);
            }
            return result;
        }
        while self.thumbs_by_hash.len() >= MAX_THUMB_HASH_ENTRIES {
            let Some((evicted, queued)) = self.thumb_order.pop_front() else {
                break;
            };
            let last = self.thumb_used.get(&evicted).map_or(0, Cell::get);
            if last > queued && self.thumbs_by_hash.contains_key(&evicted) {
                // Used since it was queued: give it another lap instead of evicting it.
                self.thumb_order.push_back((evicted, last));
                continue;
            }
            self.thumbs_by_hash.remove(&evicted);
            self.thumb_used.remove(&evicted);
        }
        let stamp = self.tick();
        self.thumb_order.push_back((hash.clone(), stamp));
        self.thumb_used.insert(hash.clone(), Cell::new(stamp));
        self.thumbs_by_hash.insert(hash, thumb.clone());
        thumb
    }

    pub(super) fn is_inflight(&self, track_id: i64, hash: Option<&str>) -> bool {
        self.inflight.get(&track_id).is_some_and(|items| {
            items
                .iter()
                .any(|(item_hash, _)| item_hash.as_deref() == hash)
        })
    }

    pub(super) fn is_inflight_rev(&self, track_id: i64, hash: Option<&str>, revision: u64) -> bool {
        self.inflight.get(&track_id).is_some_and(|items| {
            items
                .iter()
                .any(|(item_hash, rev)| item_hash.as_deref() == hash && *rev == revision)
        })
    }

    pub(super) fn is_hash_inflight(&self, hash: &str) -> bool {
        self.inflight_hashes.contains_key(hash)
    }

    pub(super) fn register_hash_leader(&mut self, hash: String) {
        self.inflight_hashes.entry(hash).or_default();
    }

    pub(super) fn register_hash_waiter(&mut self, hash: &str, track_id: i64, revision: u64) {
        if let Some(waiters) = self.inflight_hashes.get_mut(hash) {
            waiters.push((track_id, revision));
        }
    }

    pub(super) fn take_hash_waiters(&mut self, hash: &str) -> Vec<(i64, u64)> {
        self.inflight_hashes.remove(hash).unwrap_or_default()
    }

    pub(super) fn begin_inflight(&mut self, track_id: i64, hash: Option<String>, revision: u64) {
        let items = self.inflight.entry(track_id).or_default();
        if let Some((_, slot)) = items.iter_mut().find(|(item_hash, _)| *item_hash == hash) {
            *slot = revision;
        } else {
            items.push((hash, revision));
        }
    }

    pub(super) fn finish_inflight(
        &mut self,
        track_id: i64,
        hash: Option<&str>,
        revision: u64,
    ) -> bool {
        let Some(items) = self.inflight.get_mut(&track_id) else {
            return false;
        };
        let Some(pos) = items
            .iter()
            .position(|(item_hash, rev)| item_hash.as_deref() == hash && *rev == revision)
        else {
            return false;
        };
        items.swap_remove(pos);
        if items.is_empty() {
            self.inflight.remove(&track_id);
        }
        true
    }

    pub(super) fn complete_thumbnail_decode(
        &mut self,
        track_id: i64,
        requested: Option<&str>,
        revision: u64,
        decoded: Option<(Arc<RenderImage>, bool)>,
    ) -> (bool, Vec<(i64, u64)>) {
        let waiters = requested
            .map(|hash| self.take_hash_waiters(hash))
            .unwrap_or_default();
        let leader_valid = self.finish_inflight(track_id, requested, revision);
        let requested_owned = requested.map(str::to_owned);
        match (leader_valid, decoded) {
            (true, Some((image, full_res))) => {
                let shared = if let Some(hash) = requested_owned.clone() {
                    self.insert_thumb(hash, CachedThumb { image, full_res })
                } else {
                    CachedThumb { image, full_res }
                };
                if self.get(track_id, requested).is_none() {
                    self.insert(
                        track_id,
                        requested_owned.clone(),
                        CachedCover {
                            image: Some(Arc::clone(&shared.image)),
                            full_res: shared.full_res,
                        },
                    );
                }
                for (waiter_id, waiter_rev) in waiters {
                    if self.finish_inflight(waiter_id, requested, waiter_rev)
                        && self.get(waiter_id, requested).is_none()
                    {
                        self.insert(
                            waiter_id,
                            requested_owned.clone(),
                            CachedCover {
                                image: Some(Arc::clone(&shared.image)),
                                full_res: shared.full_res,
                            },
                        );
                    }
                }
                (true, Vec::new())
            }
            (true, None) => {
                if self.get(track_id, requested).is_none() {
                    self.insert(
                        track_id,
                        requested_owned,
                        CachedCover {
                            image: None,
                            full_res: true,
                        },
                    );
                }
                let retries = waiters
                    .into_iter()
                    .filter(|&(waiter_id, waiter_rev)| {
                        self.is_inflight_rev(waiter_id, requested, waiter_rev)
                    })
                    .collect();
                (true, retries)
            }
            (false, _) => {
                let retries = waiters
                    .into_iter()
                    .filter(|&(waiter_id, waiter_rev)| {
                        self.is_inflight_rev(waiter_id, requested, waiter_rev)
                    })
                    .collect();
                (false, retries)
            }
        }
    }

    pub(super) fn clear_inflight(&mut self, track_id: i64, hash: Option<&str>) {
        if let Some(items) = self.inflight.get_mut(&track_id) {
            items.retain(|(item_hash, _)| item_hash.as_deref() != hash);
            if items.is_empty() {
                self.inflight.remove(&track_id);
            }
        }
    }

    pub(super) fn insert(&mut self, track_id: i64, hash: Option<String>, entry: CachedCover) {
        if self.get(track_id, hash.as_deref()).is_none() {
            while self.count >= MAX_COVER_CACHE_ENTRIES {
                let Some(((evicted_id, evicted_hash), queued)) = self.order.pop_front() else {
                    break;
                };
                let last = self.used.get(&evicted_id).map_or(0, Cell::get);
                if last > queued && self.contains(evicted_id, evicted_hash.as_deref()) {
                    // Used since it was queued: give it another lap instead of evicting it.
                    self.order.push_back(((evicted_id, evicted_hash), last));
                    continue;
                }
                if self.remove_entry(evicted_id, evicted_hash.as_deref()) {
                    self.count -= 1;
                }
            }
            let stamp = self.tick();
            self.order.push_back(((track_id, hash.clone()), stamp));
            match self.used.get(&track_id) {
                Some(used) => used.set(stamp),
                None => {
                    self.used.insert(track_id, Cell::new(stamp));
                }
            }
            self.count += 1;
            self.entries
                .entry(track_id)
                .or_default()
                .push((hash, entry));
            return;
        }
        if let Some(items) = self.entries.get_mut(&track_id)
            && let Some((_, slot)) = items
                .iter_mut()
                .find(|(entry_hash, _)| entry_hash.as_deref() == hash.as_deref())
        {
            *slot = entry;
            self.touch(track_id, hash.as_deref());
        }
    }

    fn remove_entry(&mut self, track_id: i64, hash: Option<&str>) -> bool {
        let Some(items) = self.entries.get_mut(&track_id) else {
            return false;
        };
        let Some(pos) = items
            .iter()
            .position(|(entry_hash, _)| entry_hash.as_deref() == hash)
        else {
            return false;
        };
        items.swap_remove(pos);
        if items.is_empty() {
            self.entries.remove(&track_id);
            self.used.remove(&track_id);
        }
        true
    }

    fn contains(&self, track_id: i64, hash: Option<&str>) -> bool {
        self.entries.get(&track_id).is_some_and(|items| {
            items
                .iter()
                .any(|(entry_hash, _)| entry_hash.as_deref() == hash)
        })
    }
}

pub(super) fn media_cover_request(src: &str) -> Option<CoverKey> {
    if !src
        .get(..MEDIA_SCHEME_PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(MEDIA_SCHEME_PREFIX))
    {
        return None;
    }
    let url = url::Url::parse(src).ok()?;
    if url.scheme() != "rv-media"
        || url.host_str() != Some("cover")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let id: i64 = url.path().strip_prefix('/')?.parse().ok()?;
    let version = url
        .query_pairs()
        .find(|(name, _)| name == "v")
        .map(|(_, value)| value.into_owned());
    (id > 0).then_some((id, version))
}

pub(crate) fn viewer_source_allowed(src: &str) -> bool {
    media_cover_request(src).is_some() || inline_image_payload(src).is_some()
}

pub(super) fn inline_image_payload(src: &str) -> Option<(bool, &str)> {
    const MAX_INLINE_URI_BYTES: usize = 32 * 1024 * 1024;
    if src.len() > MAX_INLINE_URI_BYTES {
        return None;
    }
    let data = src.get(5..).filter(|_| {
        src.get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    })?;
    let (header, payload) = data.split('#').next()?.split_once(',')?;
    let mime = header.split(';').next()?;
    if !mime
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("image/"))
        || mime.len() == 6
    {
        return None;
    }
    let is_base64 = header
        .rsplit_once(';')
        .is_some_and(|(_, encoding)| encoding.eq_ignore_ascii_case("base64"));
    Some((is_base64, payload))
}

const B64_INVALID: u8 = 0xFF;
const B64_PAD: u8 = 0xFE;
const B64_WS: u8 = 0xFD;

const BASE64_LUT: [u8; 256] = {
    let mut lut = [B64_INVALID; 256];
    let mut b = b'A';
    while b <= b'Z' {
        lut[b as usize] = b - b'A';
        b += 1;
    }
    b = b'a';
    while b <= b'z' {
        lut[b as usize] = b - b'a' + 26;
        b += 1;
    }
    b = b'0';
    while b <= b'9' {
        lut[b as usize] = b - b'0' + 52;
        b += 1;
    }
    lut[b'+' as usize] = 62;
    lut[b'/' as usize] = 63;
    lut[b'=' as usize] = B64_PAD;
    lut[b' ' as usize] = B64_WS;
    lut[b'\t' as usize] = B64_WS;
    lut[b'\n' as usize] = B64_WS;
    lut[b'\r' as usize] = B64_WS;
    lut[0x0C] = B64_WS;
    lut
};

const HEX_INVALID: u8 = 0xFF;

const HEX_LUT: [u8; 256] = {
    let mut lut = [HEX_INVALID; 256];
    let mut b = b'0';
    while b <= b'9' {
        lut[b as usize] = b - b'0';
        b += 1;
    }
    b = b'A';
    while b <= b'F' {
        lut[b as usize] = b - b'A' + 10;
        b += 1;
    }
    b = b'a';
    while b <= b'f' {
        lut[b as usize] = b - b'a' + 10;
        b += 1;
    }
    lut
};

#[inline(always)]
fn pack_b64_group(group: [u8; 4]) -> [u8; 3] {
    [
        (group[0] << 2) | (group[1] >> 4),
        (group[1] << 4) | (group[2] >> 2),
        (group[2] << 6) | group[3],
    ]
}

#[derive(Default)]
struct Base64DecoderState {
    group: [u8; 4],
    group_len: usize,
    pad_digits: usize,
    saw_pad: bool,
    done_after_pad: bool,
}

impl Base64DecoderState {
    #[inline]
    fn fast_block(&self) -> bool {
        self.group_len == 0 && !self.saw_pad && !self.done_after_pad
    }

    #[inline]
    fn step(&mut self, byte: u8, mut emit: impl FnMut(&[u8])) -> Option<()> {
        let code = BASE64_LUT[byte as usize];
        if code == B64_WS {
            return Some(());
        }
        if code == B64_INVALID || self.done_after_pad {
            return None;
        }
        if code == B64_PAD {
            if self.group_len < 2 || self.group_len >= 4 {
                return None;
            }
            if !self.saw_pad {
                self.pad_digits = self.group_len;
                self.saw_pad = true;
            }
            self.group[self.group_len] = 0;
            self.group_len += 1;
            if self.group_len == 4 {
                let bytes = pack_b64_group(self.group);
                emit(&bytes[..self.pad_digits - 1]);
                self.group = [0; 4];
                self.group_len = 0;
                self.saw_pad = false;
                self.done_after_pad = true;
            }
            return Some(());
        }
        if self.saw_pad {
            return None;
        }
        self.group[self.group_len] = code;
        self.group_len += 1;
        if self.group_len == 4 {
            let bytes = pack_b64_group(self.group);
            emit(&bytes);
            self.group = [0; 4];
            self.group_len = 0;
        }
        Some(())
    }

    #[inline]
    fn finish(mut self, mut emit: impl FnMut(&[u8])) -> Option<()> {
        if self.saw_pad || self.group_len == 1 {
            return None;
        }
        if self.group_len >= 2 {
            self.group[self.group_len..].fill(0);
            let bytes = pack_b64_group(self.group);
            emit(&bytes[..self.group_len - 1]);
        }
        Some(())
    }
}

fn decode_base64_slice(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((input.len() / 4 + 1) * 3);
    let mut state = Base64DecoderState::default();
    let mut i = 0;
    while i < input.len() {
        if state.fast_block() && i + 4 <= input.len() {
            let a = BASE64_LUT[input[i] as usize];
            let b = BASE64_LUT[input[i + 1] as usize];
            let c = BASE64_LUT[input[i + 2] as usize];
            let d = BASE64_LUT[input[i + 3] as usize];
            if (a | b | c | d) < 64 {
                out.extend_from_slice(&pack_b64_group([a, b, c, d]));
                i += 4;
                continue;
            }
        }
        state.step(input[i], |chunk| out.extend_from_slice(chunk))?;
        i += 1;
    }
    state.finish(|chunk| out.extend_from_slice(chunk))?;
    Some(out)
}

fn decode_base64_in_place(buf: &mut Vec<u8>) -> Option<()> {
    let mut state = Base64DecoderState::default();
    let mut r = 0;
    let mut w = 0;
    while r < buf.len() {
        if state.fast_block() && r + 4 <= buf.len() {
            let a = BASE64_LUT[buf[r] as usize];
            let b = BASE64_LUT[buf[r + 1] as usize];
            let c = BASE64_LUT[buf[r + 2] as usize];
            let d = BASE64_LUT[buf[r + 3] as usize];
            if (a | b | c | d) < 64 {
                let packed = pack_b64_group([a, b, c, d]);
                buf[w..w + 3].copy_from_slice(&packed);
                w += 3;
                r += 4;
                continue;
            }
        }
        let byte = buf[r];
        state.step(byte, |chunk| {
            buf[w..w + chunk.len()].copy_from_slice(chunk);
            w += chunk.len();
        })?;
        r += 1;
    }
    state.finish(|chunk| {
        buf[w..w + chunk.len()].copy_from_slice(chunk);
        w += chunk.len();
    })?;
    buf.truncate(w);
    Some(())
}

fn percent_decode_bytes(raw: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let byte = raw[i];
        if byte == b'%' {
            let hi = HEX_LUT[*raw.get(i + 1)? as usize];
            let lo = HEX_LUT[*raw.get(i + 2)? as usize];
            if (hi | lo) >= 16 {
                return None;
            }
            bytes.push((hi << 4) | lo);
            i += 3;
        } else {
            bytes.push(byte);
            i += 1;
        }
    }
    Some(bytes)
}

pub(super) fn decode_inline_image(src: &str) -> Option<Arc<RenderImage>> {
    let (base64, payload) = inline_image_payload(src)?;
    let raw = payload.as_bytes();
    if !raw.contains(&b'%') {
        return if base64 {
            let decoded = decode_base64_slice(raw)?;
            decode_cover_full(&decoded)
        } else {
            decode_cover_full(raw)
        };
    }
    let mut bytes = percent_decode_bytes(raw)?;
    if base64 {
        decode_base64_in_place(&mut bytes)?;
    }
    decode_cover_full(&bytes)
}

pub(super) fn read_verified_cover_bytes(
    app: &AppService,
    track_id: i64,
    requested: Option<&str>,
) -> Option<Vec<u8>> {
    let resolved = app.resolve_cover(track_id).ok().flatten()?;
    let bytes = std::fs::read(resolved.file_path).ok()?;
    // Track rows carry the full hash. The audio cache also exposes its shorter version.
    if let Some(version) = requested
        && version != resolved.version
        && version != rv_db::cover_hash(&bytes)
    {
        return None;
    }
    Some(bytes)
}

fn decode_dynamic_image(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

fn render_image_from_dynamic(image: image::DynamicImage) -> Arc<RenderImage> {
    let mut rgba = image.to_rgba8();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.as_mut_slice().swap(0, 2);
    }
    let frame = image::Frame::new(rgba);
    Arc::new(RenderImage::new([frame]))
}

fn decode_cover_full(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    decode_dynamic_image(bytes).map(render_image_from_dynamic)
}

pub(super) fn decode_cover_thumbnail(bytes: &[u8]) -> Option<(Arc<RenderImage>, bool)> {
    let image = decode_dynamic_image(bytes)?;
    if image.width() <= COVER_THUMBNAIL_MAX_EDGE && image.height() <= COVER_THUMBNAIL_MAX_EDGE {
        return Some((render_image_from_dynamic(image), true));
    }
    let resized = image.resize(
        COVER_THUMBNAIL_MAX_EDGE,
        COVER_THUMBNAIL_MAX_EDGE,
        image::imageops::FilterType::Triangle,
    );
    Some((render_image_from_dynamic(resized), false))
}

pub(super) fn decode_cover_full_and_thumb(bytes: &[u8]) -> Option<(Arc<RenderImage>, CachedCover)> {
    let image = decode_dynamic_image(bytes)?;
    if image.width() <= COVER_THUMBNAIL_MAX_EDGE && image.height() <= COVER_THUMBNAIL_MAX_EDGE {
        let full = render_image_from_dynamic(image);
        let entry = CachedCover {
            image: Some(full.clone()),
            full_res: true,
        };
        return Some((full, entry));
    }
    let resized = image.resize(
        COVER_THUMBNAIL_MAX_EDGE,
        COVER_THUMBNAIL_MAX_EDGE,
        image::imageops::FilterType::Triangle,
    );
    let thumb = render_image_from_dynamic(resized);
    let full = render_image_from_dynamic(image);
    Some((
        full,
        CachedCover {
            image: Some(thumb),
            full_res: false,
        },
    ))
}

impl WorkbenchState {
    #[cfg(test)]
    pub(crate) fn cover_cache_len_for_test(&self) -> usize {
        self.covers.len()
    }

    /// Seed an already-decoded cover image synchronously (for playground fixtures and layout tests).
    pub fn seed_cover_image(
        &mut self,
        track_id: i64,
        cover_hash: Option<&str>,
        image: Arc<RenderImage>,
        cx: &mut Context<Self>,
    ) {
        self.covers.clear_inflight(track_id, cover_hash);
        self.covers.insert(
            track_id,
            cover_hash.map(str::to_owned),
            CachedCover {
                image: Some(image),
                full_res: true,
            },
        );
        self.notify_covers_changed(cx);
        cx.notify();
    }

    fn notify_covers_changed(&self, cx: &mut Context<Self>) {
        self.cover_tick.update(cx, |tick, cx| {
            tick.0 = tick.0.wrapping_add(1);
            cx.notify();
        });
        self.plugin_services.emit(HostEvent::CoversChanged, cx);
    }

    pub(crate) fn resolve_full_cover(
        &mut self,
        track_id: i64,
        hash: Option<&str>,
        cx: &mut Context<Self>,
    ) -> CoverLoad {
        if let Some(hit) = self
            .covers
            .get(track_id, hash)
            .filter(|entry| entry.full_res)
        {
            return hit
                .image
                .clone()
                .map_or(CoverLoad::Missing, CoverLoad::Ready);
        }
        let key = (track_id, hash.map(str::to_owned));
        if let Some(index) = self
            .covers
            .full_covers
            .iter()
            .position(|(cached, _)| *cached == key)
        {
            let cached = self
                .covers
                .full_covers
                .remove(index)
                .expect("cache hit has an index");
            let result = cached
                .1
                .clone()
                .map_or(CoverLoad::Missing, CoverLoad::Ready);
            self.covers.full_covers.push_back(cached);
            return result;
        }
        if self.covers.full_inflight.contains_key(&key) {
            return CoverLoad::Loading;
        }
        let revision = self.backend_event_revision;
        self.covers.full_inflight.insert(key.clone(), revision);
        let app = self.app.clone();
        let task = cx.background_spawn(async move {
            let decoded = read_verified_cover_bytes(&app, track_id, key.1.as_deref())
                .and_then(|bytes| decode_cover_full_and_thumb(&bytes));
            (key, decoded)
        });
        cx.spawn(async move |this, cx| {
            let (key, decoded) = task.await;
            let _ = this.update(cx, |state, cx| {
                if state.covers.full_inflight.get(&key) != Some(&revision) {
                    return;
                }
                state.covers.full_inflight.remove(&key);
                let full = decoded.map(|(full, thumb)| {
                    state.covers.insert(track_id, key.1.clone(), thumb);
                    full
                });
                if state.covers.full_covers.len() == MAX_FULL_COVERS {
                    state.covers.full_covers.pop_front();
                }
                state.covers.full_covers.push_back((key, full));
                state.notify_covers_changed(cx);
            });
        })
        .detach();
        CoverLoad::Loading
    }

    /// Look up a cached (or currently loading) cover without mutating state.
    pub fn cached_cover_image(
        &self,
        track_id: i64,
        cover_hash: Option<&str>,
    ) -> Option<Option<Arc<RenderImage>>> {
        if let Some(hit) = self.covers.get(track_id, cover_hash) {
            return Some(hit.image.clone());
        }
        if let Some(hash) = cover_hash
            && let Some(thumb) = self.covers.get_thumb_by_hash(hash)
        {
            return Some(Some(Arc::clone(&thumb.image)));
        }
        if self.covers.is_inflight(track_id, cover_hash) {
            return Some(None);
        }
        None
    }

    pub fn resolve_cover_image(
        &mut self,
        track_id: i64,
        cover_hash: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(hit) = self.covers.get(track_id, cover_hash) {
            let image = hit.image.clone();
            self.covers.touch(track_id, cover_hash);
            return image;
        }
        if let Some(hash) = cover_hash
            && let Some(thumb) = self.covers.touch_thumb_by_hash(hash)
        {
            self.covers.insert(
                track_id,
                Some(hash.to_owned()),
                CachedCover {
                    image: Some(Arc::clone(&thumb.image)),
                    full_res: thumb.full_res,
                },
            );
            return Some(thumb.image);
        }
        if self.covers.is_inflight(track_id, cover_hash) {
            return None;
        }
        let revision = self.backend_event_revision;
        let requested = cover_hash.map(str::to_owned);
        self.covers
            .begin_inflight(track_id, requested.clone(), revision);
        if let Some(hash) = requested.as_deref() {
            if self.covers.is_hash_inflight(hash) {
                self.covers.register_hash_waiter(hash, track_id, revision);
                return None;
            }
            self.covers.register_hash_leader(hash.to_owned());
        }
        self.spawn_cover_thumbnail_decode(track_id, requested, revision, cx);
        None
    }

    fn spawn_cover_thumbnail_decode(
        &mut self,
        track_id: i64,
        requested: Option<String>,
        revision: u64,
        cx: &mut Context<Self>,
    ) {
        let app = self.app.clone();
        let task = cx.background_spawn(async move {
            let decoded = read_verified_cover_bytes(&app, track_id, requested.as_deref())
                .and_then(|bytes| decode_cover_thumbnail(&bytes));
            (decoded, requested)
        });
        cx.spawn(async move |this, cx| {
            let (decoded, requested) = task.await;
            let _ = this.update(cx, |state, cx| {
                let (notify, retries) = state.covers.complete_thumbnail_decode(
                    track_id,
                    requested.as_deref(),
                    revision,
                    decoded,
                );
                for (waiter_id, waiter_rev) in retries {
                    state.spawn_cover_thumbnail_decode(
                        waiter_id,
                        requested.clone(),
                        waiter_rev,
                        cx,
                    );
                }
                if notify {
                    state.notify_covers_changed(cx);
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        let image = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_pixel(
            width,
            height,
            image::Rgba(rgba),
        );
        let mut cursor = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .unwrap();
        cursor.into_inner()
    }

    #[test]
    fn media_cover_request_accepts_only_current_scheme_without_panicking() {
        assert_eq!(
            media_cover_request("RV-MEDIA://cover/7?v=abc"),
            Some((7, Some("abc".to_owned())))
        );
        assert_eq!(media_cover_request(concat!("mm", "-media://cover/7")), None);
        assert_eq!(media_cover_request("rv://1"), None);
    }

    #[test]
    fn thumbnail_decode_caps_max_edge_at_128_while_keeping_full_res_viewer() {
        let big = test_png(400, 200, [10, 20, 30, 255]);
        let (thumb, full_res) = decode_cover_thumbnail(&big).expect("thumb");
        assert!(!full_res);
        assert_eq!(thumb.size(0).width.0, 128);
        assert_eq!(thumb.size(0).height.0, 64);

        let (viewer_full, cached_thumb) = decode_cover_full_and_thumb(&big).expect("full+thumb");
        assert_eq!(viewer_full.size(0).width.0, 400);
        assert_eq!(viewer_full.size(0).height.0, 200);
        assert!(!cached_thumb.full_res);
        assert_eq!(cached_thumb.image.unwrap().size(0).width.0, 128);

        let small = test_png(96, 64, [40, 50, 60, 255]);
        let (small_thumb, small_full_res) = decode_cover_thumbnail(&small).expect("small");
        assert!(small_full_res);
        assert_eq!(small_thumb.size(0).width.0, 96);
        assert_eq!(small_thumb.size(0).height.0, 64);
    }

    #[test]
    fn read_only_hits_keep_covers_recent_and_removal_uses_a_set() {
        let mut store = CoverCacheStore::default();
        let cover = || CachedCover {
            image: None,
            full_res: true,
        };
        for id in 0..MAX_COVER_CACHE_ENTRIES as i64 {
            store.insert(id, Some(format!("h{id}")), cover());
        }
        // A render-time lookup (`&self`) is a use: the oldest cover survives the next insert.
        assert!(store.get(0, Some("h0")).is_some());
        store.insert(10_000, Some("new".into()), cover());
        assert_eq!(store.len(), MAX_COVER_CACHE_ENTRIES);
        assert!(
            store.contains(0, Some("h0")),
            "hot cover must not be evicted"
        );
        assert!(
            !store.contains(1, Some("h1")),
            "the coldest cover goes instead"
        );
        store.retain_not_in(&[0, 2, 3]);
        assert_eq!(store.len(), MAX_COVER_CACHE_ENTRIES - 3);
        assert!(!store.contains(0, Some("h0")));
        assert!(store.contains(4, Some("h4")));
    }

    #[test]
    fn thumb_hash_table_deduplicates_tracks_and_evicts_lru() {
        let mut store = CoverCacheStore::default();
        let (img1, _) = decode_cover_thumbnail(&test_png(300, 300, [1, 2, 3, 255])).unwrap();
        store.begin_inflight(1, Some("h0".into()), 1);
        store.register_hash_leader("h0".into());
        store.begin_inflight(2, Some("h0".into()), 1);
        store.register_hash_waiter("h0", 2, 1);

        let (notify, retries) =
            store.complete_thumbnail_decode(1, Some("h0"), 1, Some((img1.clone(), false)));
        assert!(notify);
        assert!(retries.is_empty());

        let c1 = store.get(1, Some("h0")).unwrap().image.as_ref().unwrap();
        let c2 = store.get(2, Some("h0")).unwrap().image.as_ref().unwrap();
        assert!(Arc::ptr_eq(&img1, c1));
        assert!(Arc::ptr_eq(c1, c2));

        for idx in 1..MAX_THUMB_HASH_ENTRIES {
            let hash = format!("h{idx}");
            store.insert_thumb(
                hash,
                CachedThumb {
                    image: Arc::clone(&img1),
                    full_res: false,
                },
            );
        }
        assert!(store.touch_thumb_by_hash("h0").is_some());
        store.insert_thumb(
            "h_overflow".into(),
            CachedThumb {
                image: Arc::clone(&img1),
                full_res: false,
            },
        );
        assert!(
            store.get_thumb_by_hash("h0").is_some(),
            "LRU touch keeps h0"
        );
        assert!(
            store.get_thumb_by_hash("h1").is_none(),
            "oldest untouched hash evicted"
        );
    }

    #[test]
    fn lut_base64_and_inline_image_match_rfc_edge_cases() {
        assert_eq!(decode_base64_slice(b"TWFu").unwrap(), b"Man");
        assert_eq!(decode_base64_slice(b"TWE=").unwrap(), b"Ma");
        assert_eq!(decode_base64_slice(b"TQ==").unwrap(), b"M");
        assert_eq!(decode_base64_slice(b"SGVsbG8").unwrap(), b"Hello");
        assert_eq!(decode_base64_slice(b"T W\nF\tu\r\x0c").unwrap(), b"Man");
        assert!(decode_base64_slice(b"=").is_none());
        assert!(decode_base64_slice(b"A").is_none());
        assert!(decode_base64_slice(b"A===").is_none());
        assert!(decode_base64_slice(b"AB=").is_none());
        assert!(decode_base64_slice(b"AB=C").is_none());
        assert!(decode_base64_slice(b"AB==C").is_none());
        assert!(decode_base64_slice(b"TWF!").is_none());

        let mut pct = b"TW%46u%20SGVs%0AbG8=".to_vec();
        pct = percent_decode_bytes(&pct).unwrap();
        decode_base64_in_place(&mut pct).unwrap();
        assert_eq!(pct, b"ManHello");

        let gif = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==";
        let decoded = decode_inline_image(gif).expect("valid gif data uri");
        assert_eq!(decoded.size(0).width.0, 1);
        assert_eq!(decoded.size(0).height.0, 1);

        let wrapped = "data:image/gif;base64,R0lGODlhAQAB%20AIAAAAAA\nAP///ywAAAAAAQABAAACAUwAOw==";
        assert!(decode_inline_image(wrapped).is_some());
        assert!(decode_inline_image("data:image/png,%ZZ").is_none());
    }
}
