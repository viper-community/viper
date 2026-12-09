//! Self-contained dark-mode Snapmatic HTML gallery generator (`mods/viper-snapmatic/gallery.html`).
//!
//! Renders `@jason_duval` and `@lucia_caminos` profile tabs, captured `.bmp` photos,
//! playable frame-looping `.bmp` Reels, captions, coordinates, likes, and contact ❤️ reactions.

use alloc::format;
use alloc::string::String;

use crate::feed::{PostKind, ProfileId, SnapmaticFeed, SnapmaticPost};

/// Escapes special HTML characters so captions, handles, and paths render safely.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn render_emoji_html(emoji: &str) -> String {
    if emoji == "<3" {
        String::from("&#10084;&#65039;")
    } else {
        escape_html(emoji)
    }
}

fn render_post_card(post: &SnapmaticPost) -> String {
    let slug = post.profile.slug();
    let handle = escape_html(post.profile.handle());
    let caption = escape_html(&post.caption);
    let clock = escape_html(&post.clock);
    let kind_label = post.kind.label();
    let is_reel = post.kind == PostKind::Reel;

    let media_html = if post.media_files.is_empty() {
        format!(
            "<div class=\"media-placeholder\"><div class=\"ph-icon\">{}</div><div class=\"ph-text\">{} #{} (Metadata Only)</div></div>",
            if is_reel { "REEL" } else { "CAM" },
            kind_label,
            post.id
        )
    } else if is_reel && post.media_files.len() > 1 {
        let first = escape_html(&post.media_files[0]);
        let mut joined = String::new();
        for (i, mf) in post.media_files.iter().enumerate() {
            if i > 0 {
                joined.push('|');
            }
            joined.push_str(&escape_html(mf));
        }
        format!(
            "<div class=\"media-box reel-box\" data-frames=\"{joined}\" data-playing=\"1\">\
             <img class=\"post-img\" src=\"{first}\" alt=\"{caption}\" onerror=\"this.style.display='none'\"/>\
             <span class=\"badge badge-reel\">REEL</span>\
             <button class=\"reel-toggle\" type=\"button\" onclick=\"toggleReel(this)\">Pause</button>\
             <span class=\"frame-pill\">1/{}</span>\
             </div>",
            post.media_files.len()
        )
    } else {
        let first = escape_html(&post.media_files[0]);
        let badge = if is_reel {
            "<span class=\"badge badge-reel\">REEL</span>"
        } else {
            "<span class=\"badge\">PHOTO</span>"
        };
        format!(
            "<div class=\"media-box\">\
             <img class=\"post-img\" src=\"{first}\" alt=\"{caption}\" onerror=\"this.style.display='none'\"/>\
             {badge}\
             </div>"
        )
    };

    let mut reactions_html = String::new();
    if !post.reactions.is_empty() {
        reactions_html.push_str("<div class=\"reactions\">");
        for r in &post.reactions {
            reactions_html.push_str(&format!(
                "<span class=\"rx-chip\">{} {}</span>",
                escape_html(&r.contact),
                render_emoji_html(&r.emoji)
            ));
        }
        reactions_html.push_str("</div>");
    }

    format!(
        "<article class=\"card\" data-profile=\"{slug}\">\
         <header class=\"card-head\">\
           <div class=\"avatar avatar-{slug}\">{}</div>\
           <div class=\"head-meta\">\
             <div class=\"handle\">{handle}</div>\
             <div class=\"submeta\">{clock} &middot; X:{:.0} Y:{:.0} Z:{:.0}</div>\
           </div>\
           <div class=\"post-id\">#{}</div>\
         </header>\
         {media_html}\
         <div class=\"card-body\">\
           <div class=\"likes-row\"><span>&#10084;&#65039; {} likes</span><span class=\"kind-tag\">{kind_label}</span></div>\
           <p class=\"caption\"><strong>{handle}</strong> {caption}</p>\
           {reactions_html}\
         </div>\
         </article>\n",
        match post.profile {
            ProfileId::Jason => "JD",
            ProfileId::Lucia => "LC",
            ProfileId::LeonidaLocal => "LL",
        },
        post.x,
        post.y,
        post.z,
        post.id,
        post.likes,
    )
}

/// Generates the full standalone `gallery.html` document for `feed`.
pub fn render_gallery_html(feed: &SnapmaticFeed) -> String {
    let jason_stats = feed.stats_for_profile(ProfileId::Jason);
    let lucia_stats = feed.stats_for_profile(ProfileId::Lucia);
    let local_stats = feed.stats_for_profile(ProfileId::LeonidaLocal);

    let mut cards = String::new();
    for post in feed.posts.iter().rev() {
        cards.push_str(&render_post_card(post));
    }

    let empty_block = if feed.posts.is_empty() {
        "<div class=\"empty\">No Snapmatic posts yet. Press <code>Alt+K</code> for a Photo or <code>Alt+R</code> for a Reel in GTA VI!</div>"
    } else {
        ""
    };

    let local_tab = if local_stats.total_posts() > 0 {
        format!(
            "<button class=\"tab\" data-tab=\"leonida\" onclick=\"selectProfile('leonida')\">@leonida_local ({})</button>",
            local_stats.total_posts()
        )
    } else {
        String::new()
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>Better Snapmatic — Leonida Feed</title>
<style>
:root {{
  --bg: #0b0d12;
  --surface: #141821;
  --surface2: #1c2230;
  --border: #283044;
  --text: #f3f5fa;
  --muted: #9aa6be;
  --accent: #ff4d8d;
  --accent2: #ffb84d;
  --jason: #3b82f6;
  --lucia: #ec4899;
}}
* {{ box-sizing: border-box; }}
body {{
  margin: 0;
  background: radial-gradient(circle at top, #171d2c 0%, var(--bg) 55%);
  color: var(--text);
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  min-height: 100vh;
}}
.topbar {{
  position: sticky; top: 0; z-index: 20;
  backdrop-filter: blur(12px);
  background: rgba(11, 13, 18, 0.86);
  border-bottom: 1px solid var(--border);
  padding: 14px 20px;
  display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 12px;
}}
.brand {{
  font-size: 20px; font-weight: 800; letter-spacing: 0.3px;
  background: linear-gradient(90deg, var(--accent), var(--accent2));
  -webkit-background-clip: text; -webkit-text-fill-color: transparent;
}}
.tabs {{ display: flex; gap: 8px; flex-wrap: wrap; }}
.tab {{
  background: var(--surface); color: var(--muted); border: 1px solid var(--border);
  padding: 8px 14px; border-radius: 999px; cursor: pointer; font-weight: 600; font-size: 13px;
}}
.tab.active {{
  background: linear-gradient(90deg, var(--accent), #ff7a59);
  color: #fff; border-color: transparent;
}}
.container {{ max-width: 1080px; margin: 24px auto; padding: 0 16px 48px; }}
.profile-banner {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 16px;
  padding: 18px 20px; margin-bottom: 22px; display: none;
  align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap;
}}
.profile-banner.visible {{ display: flex; }}
.profile-left {{ display: flex; align-items: center; gap: 14px; }}
.avatar {{
  width: 40px; height: 40px; border-radius: 50%; display: flex; align-items: center;
  justify-content: center; font-weight: 800; font-size: 14px; color: #fff; flex-shrink: 0;
}}
.avatar-lg {{ width: 58px; height: 58px; font-size: 20px; }}
.avatar-jason {{ background: linear-gradient(135deg, #2563eb, #06b6d4); }}
.avatar-lucia {{ background: linear-gradient(135deg, #db2777, #f97316); }}
.avatar-leonida {{ background: linear-gradient(135deg, #7c3aed, #14b8a6); }}
.profile-name {{ font-size: 18px; font-weight: 700; }}
.profile-bio {{ color: var(--muted); font-size: 13px; margin-top: 3px; }}
.stats {{ display: flex; gap: 18px; }}
.stat {{ text-align: center; }}
.stat-val {{ font-size: 18px; font-weight: 800; }}
.stat-lbl {{ font-size: 11px; text-transform: uppercase; color: var(--muted); letter-spacing: 0.6px; }}
.grid {{
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(310px, 1fr));
  gap: 18px;
}}
.card {{
  background: var(--surface); border: 1px solid var(--border); border-radius: 16px;
  overflow: hidden; display: flex; flex-direction: column;
}}
.card.hidden {{ display: none; }}
.card-head {{
  display: flex; align-items: center; gap: 10px; padding: 12px 14px;
}}
.head-meta {{ flex: 1; min-width: 0; }}
.handle {{ font-weight: 700; font-size: 14px; }}
.submeta {{ color: var(--muted); font-size: 11px; margin-top: 2px; }}
.post-id {{ color: var(--muted); font-size: 12px; font-weight: 600; }}
.media-box {{
  position: relative; background: #090b0f; aspect-ratio: 16 / 9; overflow: hidden;
}}
.post-img {{ width: 100%; height: 100%; object-fit: cover; display: block; }}
.media-placeholder {{
  aspect-ratio: 16 / 9; background: linear-gradient(135deg, #1b2234, #111520);
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  color: var(--muted); gap: 6px;
}}
.ph-icon {{ font-weight: 800; letter-spacing: 2px; font-size: 14px; color: var(--accent2); }}
.ph-text {{ font-size: 12px; }}
.badge {{
  position: absolute; top: 10px; left: 10px; background: rgba(11,13,18,0.78);
  color: #fff; font-size: 10px; font-weight: 800; letter-spacing: 0.8px;
  padding: 4px 8px; border-radius: 999px; border: 1px solid rgba(255,255,255,0.16);
}}
.badge-reel {{ background: rgba(236, 72, 153, 0.9); border-color: transparent; }}
.reel-toggle {{
  position: absolute; bottom: 10px; right: 10px; background: rgba(11,13,18,0.82);
  color: #fff; border: 1px solid rgba(255,255,255,0.22); border-radius: 999px;
  padding: 4px 10px; font-size: 11px; font-weight: 600; cursor: pointer;
}}
.frame-pill {{
  position: absolute; bottom: 10px; left: 10px; background: rgba(11,13,18,0.82);
  color: #e2e8f0; border-radius: 999px; padding: 3px 8px; font-size: 11px;
}}
.card-body {{ padding: 12px 14px 14px; display: flex; flex-direction: column; gap: 8px; }}
.likes-row {{ display: flex; justify-content: space-between; align-items: center; font-size: 13px; font-weight: 700; }}
.kind-tag {{ color: var(--muted); font-size: 11px; font-weight: 600; text-transform: uppercase; }}
.caption {{ margin: 0; font-size: 13px; line-height: 1.45; color: #e6ebf5; }}
.reactions {{ display: flex; flex-wrap: wrap; gap: 6px; margin-top: 2px; }}
.rx-chip {{
  background: var(--surface2); border: 1px solid var(--border); border-radius: 999px;
  padding: 3px 9px; font-size: 12px; color: #f8fafc;
}}
.empty {{
  text-align: center; padding: 48px 20px; color: var(--muted);
  background: var(--surface); border: 1px dashed var(--border); border-radius: 16px;
}}
</style>
</head>
<body>
<header class="topbar">
  <div class="brand">Better Snapmatic</div>
  <nav class="tabs">
    <button class="tab active" data-tab="all" onclick="selectProfile('all')">All ({total_all})</button>
    <button class="tab" data-tab="jason" onclick="selectProfile('jason')">@jason_duval ({jason_total})</button>
    <button class="tab" data-tab="lucia" onclick="selectProfile('lucia')">@lucia_caminos ({lucia_total})</button>
    {local_tab}
  </nav>
</header>
<main class="container">
  <section class="profile-banner" id="banner-jason">
    <div class="profile-left">
      <div class="avatar avatar-lg avatar-jason">JD</div>
      <div>
        <div class="profile-name">Jason Duval <span style="color:var(--muted);font-weight:500">@jason_duval</span></div>
        <div class="profile-bio">{jason_bio}</div>
      </div>
    </div>
    <div class="stats">
      <div class="stat"><div class="stat-val">{jason_photos}</div><div class="stat-lbl">Photos</div></div>
      <div class="stat"><div class="stat-val">{jason_reels}</div><div class="stat-lbl">Reels</div></div>
      <div class="stat"><div class="stat-val">{jason_likes}</div><div class="stat-lbl">Likes</div></div>
    </div>
  </section>
  <section class="profile-banner" id="banner-lucia">
    <div class="profile-left">
      <div class="avatar avatar-lg avatar-lucia">LC</div>
      <div>
        <div class="profile-name">Lucia Caminos <span style="color:var(--muted);font-weight:500">@lucia_caminos</span></div>
        <div class="profile-bio">{lucia_bio}</div>
      </div>
    </div>
    <div class="stats">
      <div class="stat"><div class="stat-val">{lucia_photos}</div><div class="stat-lbl">Photos</div></div>
      <div class="stat"><div class="stat-val">{lucia_reels}</div><div class="stat-lbl">Reels</div></div>
      <div class="stat"><div class="stat-val">{lucia_likes}</div><div class="stat-lbl">Likes</div></div>
    </div>
  </section>
  {empty_block}
  <section class="grid" id="feed-grid">
{cards}  </section>
</main>
<script>
function selectProfile(slug) {{
  document.querySelectorAll('.tab').forEach(function(btn) {{
    btn.classList.toggle('active', btn.dataset.tab === slug);
  }});
  document.querySelectorAll('.profile-banner').forEach(function(b) {{
    b.classList.remove('visible');
  }});
  var banner = document.getElementById('banner-' + slug);
  if (banner) banner.classList.add('visible');
  document.querySelectorAll('.card').forEach(function(card) {{
    var show = (slug === 'all') || (card.dataset.profile === slug);
    card.classList.toggle('hidden', !show);
  }});
}}
function toggleReel(btn) {{
  var box = btn.closest('.reel-box');
  if (!box) return;
  var playing = box.dataset.playing === '1';
  box.dataset.playing = playing ? '0' : '1';
  btn.textContent = playing ? 'Play' : 'Pause';
}}
document.querySelectorAll('.reel-box').forEach(function(box) {{
  var frames = (box.dataset.frames || '').split('|').filter(Boolean);
  if (frames.length <= 1) return;
  var img = box.querySelector('img');
  var pill = box.querySelector('.frame-pill');
  var idx = 0;
  setInterval(function() {{
    if (box.dataset.playing !== '1') return;
    idx = (idx + 1) % frames.length;
    if (img) img.src = frames[idx];
    if (pill) pill.textContent = (idx + 1) + '/' + frames.length;
  }}, 400);
}});
</script>
</body>
</html>
"#,
        total_all = feed.posts.len(),
        jason_total = jason_stats.total_posts(),
        lucia_total = lucia_stats.total_posts(),
        jason_bio = escape_html(ProfileId::Jason.bio()),
        lucia_bio = escape_html(ProfileId::Lucia.bio()),
        jason_photos = jason_stats.photo_count,
        jason_reels = jason_stats.reel_count,
        jason_likes = jason_stats.total_likes,
        lucia_photos = lucia_stats.photo_count,
        lucia_reels = lucia_stats.reel_count,
        lucia_likes = lucia_stats.total_likes,
    )
}
