import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { getLanguage, t, tx } from "./i18n";

export interface ChangelogRelease {
  version: string;
  date: string;
  channel: "stable" | "beta";
  title: string;
  /** Short (max 3 sentence) summary from the `> ...` line under the version header. */
  summary: string;
  highlights: string[];
  notes: string;
}

interface ChangelogResponse {
  version?: number;
  generatedAt?: string;
  releases?: unknown[];
}

const CHANGELOG_URL = "https://viper-mods.com/changelog.json";

const HEADER_RE =
  /^##\s+v?([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)(?:\s*[-–—]\s*([0-9]{4}-[0-9]{2}-[0-9]{2}))?(?:\s+(.*))?$/;

/** Parses CHANGELOG.md into structured releases (newest first). */
export function parseChangelogMarkdown(md: string): ChangelogRelease[] {
  const releases: ChangelogRelease[] = [];
  let current: {
    version: string;
    date: string;
    channel: "stable" | "beta";
    title: string;
    rawLines: string[];
  } | null = null;

  const finalize = () => {
    if (!current) return;
    const highlights: string[] = [];
    const summary: string[] = [];
    for (const raw of current.rawLines) {
      const s = raw.trim();
      if (!s) continue;
      if (s.startsWith(">")) {
        summary.push(s.replace(/^>\s*/, ""));
      } else if (s.startsWith("- ") || s.startsWith("* ")) {
        highlights.push(s.slice(2).trim());
      } else if (highlights.length > 0) {
        highlights[highlights.length - 1] = `${highlights[highlights.length - 1]} ${s}`;
      } else {
        highlights.push(s);
      }
    }
    releases.push({
      version: current.version,
      date: current.date,
      channel: current.channel,
      title: current.title,
      summary: summary.join(" ").trim(),
      highlights,
      notes: highlights.map((h) => `- ${h}`).join("\n"),
    });
  };

  for (const line of md.split(/\r?\n/)) {
    const m = line.trim().match(HEADER_RE);
    if (m) {
      finalize();
      const version = m[1].trim();
      const date = (m[2] ?? "").trim();
      const extra = (m[3] ?? "").trim();
      const channel: "stable" | "beta" = version.includes("-") ? "beta" : "stable";
      current = {
        version,
        date,
        channel,
        title: extra || `VIper v${version}`,
        rawLines: [],
      };
    } else if (current) {
      current.rawLines.push(line);
    }
  }
  finalize();
  return releases;
}

function normalizeReleases(raw: unknown): ChangelogRelease[] {
  const list = Array.isArray(raw)
    ? raw
    : raw && typeof raw === "object" && Array.isArray((raw as ChangelogResponse).releases)
      ? (raw as ChangelogResponse).releases!
      : [];

  const out: ChangelogRelease[] = [];
  for (const item of list) {
    if (!item || typeof item !== "object") continue;
    const r = item as Record<string, unknown>;
    const version = String(r.version ?? "").replace(/^v/i, "").trim();
    if (!version) continue;
    const channel: "stable" | "beta" =
      r.channel === "beta" || (r.channel !== "stable" && version.includes("-"))
        ? "beta"
        : "stable";
    const date = typeof r.date === "string" ? r.date.trim() : "";
    const title =
      typeof r.title === "string" && r.title.trim() ? r.title.trim() : `VIper v${version}`;
    const highlights = Array.isArray(r.highlights)
      ? r.highlights.map((h) => String(h ?? "").trim()).filter(Boolean)
      : [];
    const notes =
      typeof r.notes === "string" && r.notes.trim()
        ? r.notes.trim()
        : highlights.map((h) => `- ${h}`).join("\n");
    const summary = typeof r.summary === "string" ? r.summary.trim() : "";
    out.push({ version, date, channel, title, summary, highlights, notes });
  }
  return out;
}

/** Renders inline **bold**, *italic*, and `code` tokens safely as React nodes. */
function renderInlineMarkdown(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const tokenRe = /(\*\*[^*]+\*\*|`[^`]+`|\*[^*]+\*)/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = tokenRe.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index));
    }
    const token = match[0];
    if (token.startsWith("**") && token.endsWith("**")) {
      nodes.push(<strong key={key++}>{token.slice(2, -2)}</strong>);
    } else if (token.startsWith("`") && token.endsWith("`")) {
      nodes.push(
        <code key={key++} className="cl-code">
          {token.slice(1, -1)}
        </code>,
      );
    } else if (token.startsWith("*") && token.endsWith("*")) {
      nodes.push(<em key={key++}>{token.slice(1, -1)}</em>);
    } else {
      nodes.push(token);
    }
    lastIndex = tokenRe.lastIndex;
  }

  if (lastIndex < text.length) {
    nodes.push(text.slice(lastIndex));
  }
  return nodes;
}

/** A `YYYY-MM-DD` release date in the current language (the raw text if it doesn't parse). */
function formatReleaseDate(date: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  if (!m) return date;
  const d = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  try {
    return new Intl.DateTimeFormat(getLanguage(), { dateStyle: "medium", timeZone: "UTC" }).format(d);
  } catch {
    return date;
  }
}

const EMBEDDED_FALLBACK: ChangelogRelease[] = parseChangelogMarkdown(
  typeof __EMBEDDED_CHANGELOG_MD__ === "string" ? __EMBEDDED_CHANGELOG_MD__ : "",
);

interface ChangelogProps {
  currentVersion: string;
  /** Version to scroll to and highlight when the tab opens (e.g. from "Full changelog"). */
  focusVersion?: string | null;
}

type ChannelFilter = "all" | "stable" | "beta";

export function Changelog({ currentVersion, focusVersion }: ChangelogProps) {
  const [releases, setReleases] = useState<ChangelogRelease[]>(EMBEDDED_FALLBACK);
  const [source, setSource] = useState<"live" | "embedded">("embedded");
  const [loading, setLoading] = useState(false);
  const [fetchError, setFetchError] = useState<string | null>(null);
  const [filter, setFilter] = useState<ChannelFilter>("all");

  const normalizedCurrent = currentVersion.replace(/^v/i, "").trim();

  const loadLive = useCallback(async (signal?: AbortSignal) => {
    setLoading(true);
    setFetchError(null);
    try {
      const res = await fetch(CHANGELOG_URL, {
        cache: "no-store",
        signal,
      });
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = await res.json();
      const parsed = normalizeReleases(data);
      if (parsed.length > 0) {
        setReleases(parsed);
        setSource("live");
      }
    } catch (err) {
      if (signal?.aborted) return;
      // An empty message shows the translated "network error" text.
      const msg = err instanceof Error ? err.message : "";
      setFetchError(msg);
    } finally {
      if (!signal?.aborted) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    const ac = new AbortController();
    void loadLive(ac.signal);
    return () => ac.abort();
  }, [loadLive]);

  const focus = (focusVersion ?? "").replace(/^v/i, "").trim();
  useEffect(() => {
    if (!focus) return;
    document
      .getElementById(`cl-v${focus}`)
      ?.scrollIntoView({ behavior: "smooth", block: "start" });
  }, [focus, releases]);

  const latestStableVersion = useMemo(
    () => releases.find((r) => r.channel === "stable")?.version ?? null,
    [releases],
  );

  const visibleReleases = useMemo(() => {
    if (filter === "all") return releases;
    return releases.filter((r) => r.channel === filter);
  }, [releases, filter]);

  const counts = useMemo(() => {
    let stable = 0;
    let beta = 0;
    for (const r of releases) {
      if (r.channel === "beta") beta++;
      else stable++;
    }
    return { all: releases.length, stable, beta };
  }, [releases]);

  return (
    <div className="view cl-view">
      <div className="view-header">
        <div>
          <h2>{t("changelog.title")}</h2>
          <p className="view-sub">
            {tx("changelog.subtitle", {
              source:
                source === "live" ? (
                  <span className="cl-sync-live">{t("changelog.source.live", { site: "viper-mods.com" })}</span>
                ) : (
                  <span className="cl-sync-offline">
                    {fetchError !== null
                      ? t("changelog.source.offlineError", { error: fetchError || t("changelog.source.networkError") })
                      : t("changelog.source.offline")}
                  </span>
                ),
            })}
          </p>
        </div>

        <div className="cl-header-actions">
          <div className="cl-filter-group" role="tablist" aria-label={t("changelog.filter.ariaLabel")}>
            {(["all", "stable", "beta"] as const).map((ch) => (
              <button
                key={ch}
                type="button"
                role="tab"
                aria-selected={filter === ch}
                className={`cl-filter-pill ${filter === ch ? "active" : ""}`}
                onClick={() => setFilter(ch)}
              >
                {ch === "all" ? t("changelog.filter.all") : ch === "stable" ? t("changelog.channel.stable") : t("changelog.channel.beta")}
                <span className="cl-filter-count">{counts[ch]}</span>
              </button>
            ))}
          </div>

          <button
            type="button"
            className="btn-ghost btn-sm"
            onClick={() => void loadLive()}
            disabled={loading}
          >
            {loading ? t("changelog.refreshing") : t("changelog.refresh")}
          </button>
        </div>
      </div>

      {visibleReleases.length === 0 ? (
        <div className="kb-empty">{t("changelog.empty")}</div>
      ) : (
        <div className="cl-list">
          {visibleReleases.map((rel) => {
            const isCurrent = rel.version === normalizedCurrent;
            const isLatestStable = rel.version === latestStableVersion;
            const items =
              rel.highlights.length > 0
                ? rel.highlights
                : rel.notes
                    .split(/\r?\n/)
                    .map((l) => l.replace(/^\s*[-*]\s*/, "").trim())
                    .filter(Boolean);

            return (
              <article
                key={rel.version}
                id={`cl-v${rel.version}`}
                className={`cl-card ${isCurrent ? "is-current" : ""} ${
                  rel.version === focus ? "is-focus" : ""
                } ${
                  rel.channel === "beta" ? "is-beta" : ""
                }`}
              >
                <div className="cl-card-head">
                  <div className="cl-card-title-row">
                    <span className="cl-version-tag">v{rel.version}</span>
                    {rel.channel === "beta" ? (
                      <span className="cl-badge cl-badge-beta">{t("changelog.channel.beta")}</span>
                    ) : (
                      <span className="cl-badge cl-badge-stable">{t("changelog.channel.stable")}</span>
                    )}
                    {isLatestStable && (
                      <span className="cl-badge cl-badge-latest">{t("changelog.badge.latest")}</span>
                    )}
                    {isCurrent && (
                      <span className="cl-badge cl-badge-current">{t("changelog.badge.installed")}</span>
                    )}
                  </div>
                  {rel.date && (
                    <time className="cl-date" dateTime={rel.date}>
                      {formatReleaseDate(rel.date)}
                    </time>
                  )}
                </div>

                {rel.summary && (
                  <p className="cl-summary">{renderInlineMarkdown(rel.summary)}</p>
                )}

                {items.length > 0 && (
                  <ul className="cl-highlights">
                    {items.map((line, idx) => (
                      <li key={idx}>{renderInlineMarkdown(line)}</li>
                    ))}
                  </ul>
                )}
              </article>
            );
          })}
        </div>
      )}
    </div>
  );
}
