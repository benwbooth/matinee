export const navigation = {"home": {"icon": "go-home", "tip": "What you're watching and what's new", "owner": false}, "discover": {"icon": "compass|applications-internet", "tip": "Trending, popular and coming soon, in the library or not: add or stream anything", "owner": false}, "movies": {"icon": "video-x-generic", "tip": "Every movie", "owner": false}, "shows": {"icon": "video-television|video-x-generic", "tip": "Every show", "owner": false}, "sports": {"icon": "applications-games|trophy", "tip": "Leagues and events", "owner": false}, "calendar": {"icon": "view-calendar|office-calendar", "tip": "Episodes, movies and games coming up", "owner": false}, "history": {"icon": "document-open-recent|appointment-recurring", "tip": "What you watched, and Clear History", "owner": false}, "requests": {"icon": "mail-message|dialog-question", "tip": "What the family asked for", "owner": false}, "downloads": {"icon": "folder-download|download", "tip": "What qBittorrent and Premiumize are fetching", "owner": true}, "server": {"icon": "preferences-system|configure", "tip": "Everything the server does, explained", "owner": true}};
export function size(b) {
        b = Number(b || 0)
        if (b >= 1e12) return (b / 1e12).toFixed(1) + " TB"
        if (b >= 1e9) return (b / 1e9).toFixed(1) + " GB"
        if (b >= 1e6) return Math.round(b / 1e6) + " MB"
        return Math.round(b / 1e3) + " KB"
    }
export function duration(min) {
        min = Math.round(min || 0)
        if (min <= 0) return ""
        return min >= 60 ? Math.floor(min / 60) + " h " + (min % 60 ? (min % 60) + " min" : "") : min + " min"
    }
export function episodeCode(s, e) { return "S" + (s < 10 ? "0" : "") + s + "E" + (e < 10 ? "0" : "") + e }
export function ref(s) { return { title: s.title, magnet: s.magnet, download: s.download, infohash: s.infohash, indexer_id: s.indexer_id } }
export function quality(s) {
        const res = s.resolution >= 2160 ? "4K" : s.resolution >= 1080 ? "1080p" : s.resolution >= 720 ? "720p" : s.resolution > 0 ? s.resolution + "p" : ""
        return [res, (s.hdr || []).join(" "), s.source, s.codec, s.audio].filter(x => x).join(" · ")
    }
export function retired(k) {
        return /^library\.(sonarr|radarr|sportarr)_/.test(k) || ["library.jellyfin_url", "library.jellyfin_username", "library.jellyfin_password", "requests.seerr_dir"].indexOf(k) >= 0
            || /^requests\.(radarr|sonarr)_/.test(k) || /^acquire\..*_mode$/.test(k)
    }
export function isAdvanced(k) {
        return retired(k) || /^(vpn|metadata|indexers)\./.test(k) || ["health.docker_url", "health.containers", "health.media_path", "qbit.url", "qbit.username", "qbit.password",
            "notify.ntfy_reply_url", "cleanup.legacy_dir", "cleanup.categories_movies", "cleanup.categories_shows", "cleanup.categories_sports", "downloads.debrid_dir",
            "downloads.debrid_retries", "downloads.debrid_lifetime_hours", "downloads.debrid_cleanup_minutes", "downloads.debrid_parallel", "subtitles.whisper_model",
            "subtitles.addons", "subtitles.searches_per_pass", "logs.level", "library.path_map", "library.stremio_storage", "library.jellyfin_db",
            "library.jellyfin_metadata", "acquire.searches_per_hour"].indexOf(k) >= 0
    }
export function featured(rows) {
        for (const key of ["continue", "next", "recent"]) {
            const r = rows.find(x => x.key === key)
            const it = r ? r.items.find(i => i.fanart) : null
            if (it) return it
        }
        for (const r of rows) { const it = r.items.find(i => i.fanart); if (it) return it }
        return null
}
export function upNextEpisode(detail,isShow) {
        if (!detail || !isShow) return null
        const eps = (detail.episodes || []).filter(e => e.season > 0)
        const inProg = eps.find(e => e.position > 0 && !e.played)
        if (inProg) return inProg
        let lastWatched = -1
        for (let i = 0; i < eps.length; i++) if (eps[i].played) lastWatched = i
        for (let i = lastWatched + 1; i < eps.length; i++) if (!eps[i].played) return eps[i]
        return eps.find(e => !e.played) || null
}
export function playable(ep) {return !!ep.file && ep.file.present !== false}
export function episodeTips(ep){const r={ep,playable:playable(ep),frac:ep.runtime>0?ep.position/(60*ep.runtime):0};return {mark:r.ep.played ? "Watched: click to mark it not watched" : "Mark watched (right-click row for 'Up to here')",restart:"Play from the start",play:r.frac > 0 ? "Resume" : "Play",find:"Search indexers and download this episode now",manage:"Search for a better copy, replace or delete this episode's file",stream:r.playable ? "Other releases: stream or download" : "Stream it from your indexers (nothing is saved on the drive)"}}
