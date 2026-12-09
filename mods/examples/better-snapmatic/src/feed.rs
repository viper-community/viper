//! Snapmatic feed data model, protagonist detection, caption presets, delayed contact
//! reactions, and freestanding `#![no_std]` JSON persistence for Better Snapmatic.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Verified GTA VI 1.0.2.1 protagonist model hashes.
pub const JASON_MODEL_HASH: u64 = 0xFBF1_DAE4_1545_B75D;
pub const LUCIA_MODEL_HASH: u64 = 0x6B13_B6B4_3F95_9856;

/// Contacts players can send Snapmatic posts and Reels to.
pub const CONTACTS: &[&str] = &[
    "Lucia",
    "Jason",
    "Cal Hampton",
    "Boobie Ike",
    "Dre'Quan",
    "Brian Heder",
    "Raul Bautista",
];

/// Reel max length presets in seconds.
pub const REEL_DURATIONS_SECS: [u32; 3] = [4, 6, 10];
pub const DEFAULT_REEL_DURATION_IDX: usize = 0; // 4s
pub const REEL_FRAME_INTERVAL_MS: u64 = 400;

/// Realistic delayed contact reaction window (2.5s - 5.0s).
pub const REACTION_DELAY_MIN_MS: u64 = 2_500;
pub const REACTION_DELAY_MAX_MS: u64 = 5_000;

/// Maximum persisted posts kept in `feed.json` (oldest trimmed beyond this).
pub const MAX_POSTS: usize = 120;

/// Protagonist Snapmatic profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileId {
    Jason,
    Lucia,
    LeonidaLocal,
}

impl ProfileId {
    pub fn from_model_hash(hash: u64) -> Self {
        match hash {
            JASON_MODEL_HASH => Self::Jason,
            LUCIA_MODEL_HASH => Self::Lucia,
            _ => Self::LeonidaLocal,
        }
    }

    pub fn from_slug(s: &str) -> Self {
        if s.eq_ignore_ascii_case("jason") || s.eq_ignore_ascii_case("@jason_duval") {
            Self::Jason
        } else if s.eq_ignore_ascii_case("lucia") || s.eq_ignore_ascii_case("@lucia_caminos") {
            Self::Lucia
        } else {
            Self::LeonidaLocal
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Jason => "jason",
            Self::Lucia => "lucia",
            Self::LeonidaLocal => "leonida",
        }
    }

    pub fn handle(self) -> &'static str {
        match self {
            Self::Jason => "@jason_duval",
            Self::Lucia => "@lucia_caminos",
            Self::LeonidaLocal => "@leonida_local",
        }
    }

    pub fn bio(self) -> &'static str {
        match self {
            Self::Jason => "Vice City to the Keys. Fast cars, late nights, Lucia.",
            Self::Lucia => "Trust? Trust. Leonida born, Vice City made.",
            Self::LeonidaLocal => "Snapshots from across the State of Leonida.",
        }
    }

    /// Returns the partner contact name for Auto-Send New Posts to Partner.
    pub fn partner_contact(self) -> &'static str {
        match self {
            Self::Jason => "Lucia",
            Self::Lucia => "Jason",
            Self::LeonidaLocal => "Lucia",
        }
    }
}

/// Post media type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostKind {
    Photo,
    Reel,
}

impl PostKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Reel => "reel",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("reel") {
            Self::Reel
        } else {
            Self::Photo
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Photo => "Photo",
            Self::Reel => "Reel",
        }
    }
}

/// Configurable caption generation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionStyle {
    AutoLocation,
    ViceVibes,
    BonnieAndClyde,
    Minimal,
}

impl CaptionStyle {
    pub const ALL: [Self; 4] = [
        Self::AutoLocation,
        Self::ViceVibes,
        Self::BonnieAndClyde,
        Self::Minimal,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL[idx % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        match self {
            Self::AutoLocation => 0,
            Self::ViceVibes => 1,
            Self::BonnieAndClyde => 2,
            Self::Minimal => 3,
        }
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AutoLocation => "Auto Location",
            Self::ViceVibes => "Vice Vibes",
            Self::BonnieAndClyde => "Bonnie & Clyde",
            Self::Minimal => "Minimal",
        }
    }
}

/// Generates a clean, GTA VI HUD-safe caption for a newly captured post.
pub fn generate_caption(
    style: CaptionStyle,
    profile: ProfileId,
    kind: PostKind,
    x: f32,
    y: f32,
    hour: u32,
    seed: u64,
) -> String {
    let time_tag = match hour {
        5..=11 => "Morning in",
        12..=16 => "Afternoon in",
        17..=20 => "Golden hour in",
        _ => "Late night in",
    };
    let area = approximate_leonida_area(x, y);

    match style {
        CaptionStyle::AutoLocation => match kind {
            PostKind::Photo => format!("{time_tag} {area}"),
            PostKind::Reel => format!("{time_tag} {area} [Reel]"),
        },
        CaptionStyle::ViceVibes => {
            const POOL: &[&str] = &[
                "Neon lights & palm trees #ViceCity",
                "Sun, chrome, and Leonida heat",
                "Cruising Ocean Beach at full throttle",
                "Nothing beats a Vice City skyline",
                "Palm shadows and midnight basslines",
                "Only in Leonida #Snapmatic",
            ];
            let pick = POOL[(seed as usize) % POOL.len()];
            pick.to_string()
        }
        CaptionStyle::BonnieAndClyde => {
            const JASON_POOL: &[&str] = &[
                "Ride or die with Lucia",
                "Just us against Leonida",
                "Next score's on the horizon",
                "Trust? Always.",
            ];
            const LUCIA_POOL: &[&str] = &[
                "Bad luck I guess... good view though",
                "Me and Jason vs the whole state",
                "Vice City looks better from the fast lane",
                "Trust? Trust.",
            ];
            let pool = match profile {
                ProfileId::Lucia => LUCIA_POOL,
                _ => JASON_POOL,
            };
            pool[(seed as usize) % pool.len()].to_string()
        }
        CaptionStyle::Minimal => match kind {
            PostKind::Photo => format!("Snapmatic #{seed}"),
            PostKind::Reel => format!("Reel #{seed}"),
        },
    }
}

/// Coarse coordinate-based Leonida region label for flavor captions.
fn approximate_leonida_area(x: f32, y: f32) -> &'static str {
    if y < -1500.0 {
        "Leonida Keys"
    } else if x > 1200.0 && y > -800.0 {
        "Vice Beach"
    } else if x < -1000.0 && y > 500.0 {
        "Grassrivers"
    } else if y > 1800.0 {
        "Port Gellhorn"
    } else {
        "Vice City"
    }
}

/// Computes a realistic starting like count (18–145) for a new post.
pub fn initial_likes(post_id: u64, kind: PostKind, now_ms: u64) -> u32 {
    let mix = post_id
        .wrapping_mul(6364136223846793005)
        .wrapping_add(now_ms ^ 0x9E37_79B9);
    let base = 18 + ((mix >> 16) % 95) as u32;
    match kind {
        PostKind::Photo => base,
        PostKind::Reel => base + 24,
    }
}

/// A reaction left by a contact on a Snapmatic post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactReaction {
    pub contact: String,
    /// Stored as `"<3"` (ASCII-safe for GTA VI HUD font; rendered as ❤️ in gallery.html).
    pub emoji: String,
}

/// A single Snapmatic Photo or Reel post.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapmaticPost {
    pub id: u64,
    pub profile: ProfileId,
    pub kind: PostKind,
    /// Relative paths under `mods/viper-snapmatic/` (e.g. `media/snap_1.bmp` or `media/reel_2_00.bmp`).
    pub media_files: Vec<String>,
    pub caption: String,
    pub clock: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub heading: f32,
    pub likes: u32,
    pub reactions: Vec<ContactReaction>,
}

impl SnapmaticPost {
    pub fn has_reaction_from(&self, contact: &str) -> bool {
        self.reactions
            .iter()
            .any(|r| r.contact.eq_ignore_ascii_case(contact))
    }

    pub fn add_reaction(&mut self, contact: &str, emoji: &str) -> bool {
        if self.has_reaction_from(contact) {
            return false;
        }
        self.reactions.push(ContactReaction {
            contact: contact.to_string(),
            emoji: emoji.to_string(),
        });
        self.likes = self.likes.saturating_add(1);
        true
    }

    pub fn reactions_summary(&self) -> String {
        if self.reactions.is_empty() {
            return String::from("No reactions yet");
        }
        let mut out = String::new();
        for (i, r) in self.reactions.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&r.contact);
            out.push(' ');
            out.push_str(&r.emoji);
        }
        out
    }
}

/// Summary statistics for a protagonist's Snapmatic profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProfileStats {
    pub photo_count: usize,
    pub reel_count: usize,
    pub total_likes: u32,
    pub total_reactions: usize,
}

impl ProfileStats {
    pub fn total_posts(self) -> usize {
        self.photo_count + self.reel_count
    }
}

/// Persistent Snapmatic feed across restarts.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapmaticFeed {
    pub next_id: u64,
    pub posts: Vec<SnapmaticPost>,
}

impl Default for SnapmaticFeed {
    fn default() -> Self {
        Self {
            next_id: 1,
            posts: Vec::new(),
        }
    }
}

impl SnapmaticFeed {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn add_post(&mut self, post: SnapmaticPost) {
        if post.id >= self.next_id {
            self.next_id = post.id + 1;
        }
        self.posts.push(post);
        if self.posts.len() > MAX_POSTS {
            let excess = self.posts.len() - MAX_POSTS;
            self.posts.drain(0..excess);
        }
    }

    pub fn latest_post(&self) -> Option<&SnapmaticPost> {
        self.posts.last()
    }

    pub fn find_post(&self, id: u64) -> Option<&SnapmaticPost> {
        self.posts.iter().find(|p| p.id == id)
    }

    pub fn find_post_mut(&mut self, id: u64) -> Option<&mut SnapmaticPost> {
        self.posts.iter_mut().find(|p| p.id == id)
    }

    pub fn delete_post(&mut self, id: u64) -> Option<SnapmaticPost> {
        let idx = self.posts.iter().position(|p| p.id == id)?;
        Some(self.posts.remove(idx))
    }

    /// Returns posts for `profile` ordered newest-first.
    pub fn posts_for_profile(&self, profile: ProfileId) -> Vec<&SnapmaticPost> {
        self.posts
            .iter()
            .rev()
            .filter(|p| p.profile == profile)
            .collect()
    }

    pub fn stats_for_profile(&self, profile: ProfileId) -> ProfileStats {
        let mut stats = ProfileStats::default();
        for p in self.posts.iter().filter(|p| p.profile == profile) {
            match p.kind {
                PostKind::Photo => stats.photo_count += 1,
                PostKind::Reel => stats.reel_count += 1,
            }
            stats.total_likes = stats.total_likes.saturating_add(p.likes);
            stats.total_reactions += p.reactions.len();
        }
        stats
    }

    /// Serializes the entire feed to clean, human-readable JSON (`feed.json`).
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(256 + self.posts.len() * 256);
        out.push_str("{\n  \"version\": 1,\n  \"next_id\": ");
        out.push_str(&format!("{}", self.next_id));
        out.push_str(",\n  \"posts\": [");

        for (i, p) in self.posts.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("\n    {\n");
            out.push_str(&format!("      \"id\": {},\n", p.id));
            out.push_str("      \"profile\": ");
            push_json_str(&mut out, p.profile.slug());
            out.push_str(",\n      \"kind\": ");
            push_json_str(&mut out, p.kind.as_str());
            out.push_str(",\n      \"media_files\": [");
            for (j, mf) in p.media_files.iter().enumerate() {
                if j > 0 {
                    out.push_str(", ");
                }
                push_json_str(&mut out, mf);
            }
            out.push_str("],\n      \"caption\": ");
            push_json_str(&mut out, &p.caption);
            out.push_str(",\n      \"clock\": ");
            push_json_str(&mut out, &p.clock);
            out.push_str(&format!(
                ",\n      \"x\": {:.2},\n      \"y\": {:.2},\n      \"z\": {:.2},\n      \"heading\": {:.1},\n      \"likes\": {},\n      \"reactions\": [",
                p.x, p.y, p.z, p.heading, p.likes
            ));
            for (k, r) in p.reactions.iter().enumerate() {
                if k > 0 {
                    out.push_str(", ");
                }
                out.push_str("{\"contact\": ");
                push_json_str(&mut out, &r.contact);
                out.push_str(", \"emoji\": ");
                push_json_str(&mut out, &r.emoji);
                out.push('}');
            }
            out.push_str("]\n    }");
        }

        if !self.posts.is_empty() {
            out.push_str("\n  ");
        }
        out.push_str("]\n}\n");
        out
    }

    /// Parses a `SnapmaticFeed` from JSON. Returns `None` on malformed root JSON.
    pub fn from_json(input: &str) -> Option<Self> {
        let mut p = JsonParser::new(input);
        p.skip_ws();
        if !p.consume_byte(b'{') {
            return None;
        }

        let mut feed = SnapmaticFeed::default();
        let mut first = true;
        loop {
            p.skip_ws();
            if p.consume_byte(b'}') {
                break;
            }
            if !first && !p.consume_byte(b',') {
                return None;
            }
            first = false;
            p.skip_ws();
            let key = p.parse_string()?;
            p.skip_ws();
            if !p.consume_byte(b':') {
                return None;
            }
            p.skip_ws();
            match key.as_str() {
                "next_id" => {
                    feed.next_id = p.parse_u64()?.max(1);
                }
                "posts" => {
                    feed.posts = p.parse_posts_array()?;
                }
                _ => {
                    p.skip_value()?;
                }
            }
        }

        for post in &feed.posts {
            if post.id >= feed.next_id {
                feed.next_id = post.id + 1;
            }
        }
        Some(feed)
    }
}

// ---------------------------------------------------------------------------
// Delayed Contact Reaction Queue
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReaction {
    pub post_id: u64,
    pub contact: String,
    pub due_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveredReaction {
    pub post_id: u64,
    pub post_kind: PostKind,
    pub contact: String,
    pub emoji: String,
}

impl DeliveredReaction {
    /// Clean ASCII HUD toast safe for GTA VI's notification font.
    pub fn toast_text(&self) -> String {
        let noun = match self.post_kind {
            PostKind::Photo => "Snapmatic post",
            PostKind::Reel => "Reel",
        };
        format!("{} reacted {} to your {}!", self.contact, self.emoji, noun)
    }
}

#[derive(Clone, Debug, Default)]
pub struct ReactionQueue {
    pub pending: Vec<PendingReaction>,
}

impl ReactionQueue {
    /// Schedules a delayed `<3` reaction from `contact` on `post_id` (2.5s–5.0s from `now_ms`).
    /// Deduplicates against both already-delivered reactions on the post and pending queue entries.
    /// Returns `Some(delay_ms)` if scheduled, or `None` if the post doesn't exist or already has
    /// a reaction/pending reaction from `contact`.
    pub fn schedule(
        &mut self,
        feed: &SnapmaticFeed,
        post_id: u64,
        contact: &str,
        now_ms: u64,
    ) -> Option<u64> {
        let post = feed.find_post(post_id)?;
        if post.has_reaction_from(contact) {
            return None;
        }
        if self
            .pending
            .iter()
            .any(|p| p.post_id == post_id && p.contact.eq_ignore_ascii_case(contact))
        {
            return None;
        }
        let delay = compute_reaction_delay_ms(post_id, contact, now_ms);
        self.pending.push(PendingReaction {
            post_id,
            contact: contact.to_string(),
            due_ms: now_ms.saturating_add(delay),
        });
        Some(delay)
    }

    /// Removes any pending reactions for a deleted post.
    pub fn purge_post(&mut self, post_id: u64) {
        self.pending.retain(|p| p.post_id != post_id);
    }

    /// Pops all pending reactions with `due_ms <= now_ms` and applies them to `feed`.
    pub fn process_due(&mut self, feed: &mut SnapmaticFeed, now_ms: u64) -> Vec<DeliveredReaction> {
        let mut delivered = Vec::new();
        let mut i = 0;
        while i < self.pending.len() {
            if self.pending[i].due_ms <= now_ms {
                let item = self.pending.remove(i);
                if let Some(post) = feed.find_post_mut(item.post_id) {
                    if post.add_reaction(&item.contact, "<3") {
                        delivered.push(DeliveredReaction {
                            post_id: item.post_id,
                            post_kind: post.kind,
                            contact: item.contact,
                            emoji: "<3".to_string(),
                        });
                    }
                }
            } else {
                i += 1;
            }
        }
        delivered
    }
}

pub fn compute_reaction_delay_ms(post_id: u64, contact: &str, now_ms: u64) -> u64 {
    let mut h = post_id.wrapping_mul(131) ^ now_ms;
    for b in contact.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as u64);
    }
    let span = REACTION_DELAY_MAX_MS - REACTION_DELAY_MIN_MS + 1;
    REACTION_DELAY_MIN_MS + (h % span)
}

// ---------------------------------------------------------------------------
// Minimal Freestanding JSON Escaper & Parser (`#![no_std]`)
// ---------------------------------------------------------------------------

fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.consume_byte(b'"') {
            return None;
        }
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = self.peek()?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'u' => {
                            if self.pos + 4 > self.bytes.len() {
                                return None;
                            }
                            let hex = core::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .ok()?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            if let Some(ch) = char::from_u32(code) {
                                out.push(ch);
                            }
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // Decode UTF-8 character starting at `self.pos - 1`.
                    let start = self.pos - 1;
                    let rest = core::str::from_utf8(&self.bytes[start..]).ok()?;
                    let ch = rest.chars().next()?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        None
    }

    fn parse_number_str(&mut self) -> Option<&'a str> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let mut has_digit = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                has_digit = true;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !has_digit {
            return None;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
        core::str::from_utf8(&self.bytes[start..self.pos]).ok()
    }

    fn parse_u64(&mut self) -> Option<u64> {
        let s = self.parse_number_str()?;
        s.parse::<u64>().ok()
    }

    fn parse_f32(&mut self) -> Option<f32> {
        let s = self.parse_number_str()?;
        s.parse::<f32>().ok()
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                let mut first = true;
                loop {
                    self.skip_ws();
                    if self.consume_byte(b'}') {
                        return Some(());
                    }
                    if !first && !self.consume_byte(b',') {
                        return None;
                    }
                    first = false;
                    self.skip_ws();
                    let _ = self.parse_string()?;
                    self.skip_ws();
                    if !self.consume_byte(b':') {
                        return None;
                    }
                    self.skip_value()?;
                }
            }
            b'[' => {
                self.pos += 1;
                let mut first = true;
                loop {
                    self.skip_ws();
                    if self.consume_byte(b']') {
                        return Some(());
                    }
                    if !first && !self.consume_byte(b',') {
                        return None;
                    }
                    first = false;
                    self.skip_value()?;
                }
            }
            b't' => self.consume_literal(b"true"),
            b'f' => self.consume_literal(b"false"),
            b'n' => self.consume_literal(b"null"),
            b'-' | b'0'..=b'9' => {
                let _ = self.parse_number_str()?;
                Some(())
            }
            _ => None,
        }
    }

    fn consume_literal(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_string_array(&mut self) -> Option<Vec<String>> {
        if !self.consume_byte(b'[') {
            return None;
        }
        let mut out = Vec::new();
        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume_byte(b']') {
                return Some(out);
            }
            if !first && !self.consume_byte(b',') {
                return None;
            }
            first = false;
            self.skip_ws();
            out.push(self.parse_string()?);
        }
    }

    fn parse_reactions_array(&mut self) -> Option<Vec<ContactReaction>> {
        if !self.consume_byte(b'[') {
            return None;
        }
        let mut out = Vec::new();
        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume_byte(b']') {
                return Some(out);
            }
            if !first && !self.consume_byte(b',') {
                return None;
            }
            first = false;
            self.skip_ws();
            if !self.consume_byte(b'{') {
                return None;
            }
            let mut contact = String::new();
            let mut emoji = String::from("<3");
            let mut r_first = true;
            loop {
                self.skip_ws();
                if self.consume_byte(b'}') {
                    break;
                }
                if !r_first && !self.consume_byte(b',') {
                    return None;
                }
                r_first = false;
                self.skip_ws();
                let k = self.parse_string()?;
                self.skip_ws();
                if !self.consume_byte(b':') {
                    return None;
                }
                self.skip_ws();
                match k.as_str() {
                    "contact" => contact = self.parse_string()?,
                    "emoji" => emoji = self.parse_string()?,
                    _ => self.skip_value()?,
                }
            }
            if !contact.is_empty() {
                out.push(ContactReaction { contact, emoji });
            }
        }
    }

    fn parse_posts_array(&mut self) -> Option<Vec<SnapmaticPost>> {
        if !self.consume_byte(b'[') {
            return None;
        }
        let mut posts = Vec::new();
        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume_byte(b']') {
                return Some(posts);
            }
            if !first && !self.consume_byte(b',') {
                return None;
            }
            first = false;
            self.skip_ws();
            posts.push(self.parse_post()?);
        }
    }

    fn parse_post(&mut self) -> Option<SnapmaticPost> {
        if !self.consume_byte(b'{') {
            return None;
        }
        let mut id = 0u64;
        let mut profile = ProfileId::LeonidaLocal;
        let mut kind = PostKind::Photo;
        let mut media_files = Vec::new();
        let mut caption = String::new();
        let mut clock = String::from("12:00");
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut z = 0.0f32;
        let mut heading = 0.0f32;
        let mut likes = 0u32;
        let mut reactions = Vec::new();

        let mut first = true;
        loop {
            self.skip_ws();
            if self.consume_byte(b'}') {
                break;
            }
            if !first && !self.consume_byte(b',') {
                return None;
            }
            first = false;
            self.skip_ws();
            let k = self.parse_string()?;
            self.skip_ws();
            if !self.consume_byte(b':') {
                return None;
            }
            self.skip_ws();
            match k.as_str() {
                "id" => id = self.parse_u64()?,
                "profile" => profile = ProfileId::from_slug(&self.parse_string()?),
                "kind" => kind = PostKind::from_str(&self.parse_string()?),
                "media_files" => media_files = self.parse_string_array()?,
                "caption" => caption = self.parse_string()?,
                "clock" => clock = self.parse_string()?,
                "x" => x = self.parse_f32()?,
                "y" => y = self.parse_f32()?,
                "z" => z = self.parse_f32()?,
                "heading" => heading = self.parse_f32()?,
                "likes" => likes = self.parse_u64()? as u32,
                "reactions" => reactions = self.parse_reactions_array()?,
                _ => self.skip_value()?,
            }
        }

        Some(SnapmaticPost {
            id,
            profile,
            kind,
            media_files,
            caption,
            clock,
            x,
            y,
            z,
            heading,
            likes,
            reactions,
        })
    }
}
