#include "ben_common.hpp"

ben::String server__content_security_policy() {
  BEN_TRACE_FN("server__content_security_policy", "src/server.ben", 15);
  BEN_TRACE_LINE(16);
  return ben::String("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; media-src 'self' blob: https:; connect-src 'self' ws: wss:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'");
}

ben::String server__ui_version_header() {
  BEN_TRACE_FN("server__ui_version_header", "src/server.ben", 18);
  BEN_TRACE_LINE(19);
  return ben::String("x-matinee-ui");
}

ben::String server___kv_raw(const ben::String& k, const ben::String& raw_val) {
  BEN_TRACE_FN("server___kv_raw", "src/server.ben", 21);
  BEN_TRACE_LINE(22);
  return (ben::to_str(json__quote(k)) + ben::String(":") + ben::to_str(raw_val));
}

int64_t server___bound_port(int64_t fd) {
  BEN_TRACE_FN("server___bound_port", "src/server.ben", 24);
  BEN_TRACE_LINE(25);
  auto h = ben::ffi_dlopen(ben::String(""));
  auto fn_gsn = ben::ffi_dlsym(h, ben::String("getsockname"));
  if ((fn_gsn == static_cast<int64_t>(0LL))) {
    return static_cast<int64_t>(0LL);
  }
  auto addr = ben::ffi_alloc(static_cast<int64_t>(16LL));
  auto len_p = ben::ffi_alloc(static_cast<int64_t>(8LL));
  ben::ffi_memset(addr, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL));
  ben::ffi_write_i32(len_p, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL));
  auto rc = ben::ffi_call3(fn_gsn, fd, addr, len_p);
  int64_t port = static_cast<int64_t>(0LL);
  if ((rc == static_cast<int64_t>(0LL))) {
    auto hi = ben::ffi_read_u8(addr, static_cast<int64_t>(2LL));
    auto lo = ben::ffi_read_u8(addr, static_cast<int64_t>(3LL));
    port = ((hi * static_cast<int64_t>(256LL)) + lo);
  }
  ben::ffi_free(addr);
  ben::ffi_free(len_p);
  return port;
}

ben::Array<ben::String> server___parse_listen(const ben::String& addr) {
  BEN_TRACE_FN("server___parse_listen", "src/server.ben", 44);
  BEN_TRACE_LINE(45);
  auto host = ben::String("127.0.0.1");
  BEN_TRACE_LINE(46);
  auto port_s = ben::String("8797");
  BEN_TRACE_LINE(47);
  auto parts = ben::str_split(addr.trim(), ben::String(":"));
  BEN_TRACE_LINE(48);
  if ((__ben_field_or_len(parts) >= static_cast<int64_t>(2LL))) {
    if ((!ben::get_idx<0>(parts).empty())) {
      host = ben::get_idx<0>(parts);
    }
    if ((!ben::get_idx<1>(parts).empty())) {
      port_s = ben::get_idx<1>(parts);
    }
  }
  BEN_TRACE_LINE(53);
  return ben::make_arr_or_tup(ben::move(host), ben::move(port_s));
}

ben::String server___title_json(const TitleCard& t) {
  BEN_TRACE_FN("server___title_json", "src/server.ben", 55);
  BEN_TRACE_LINE(56);
  return json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), t.id), json__kv(ben::String("kind"), t.kind), json__kv(ben::String("title"), t.title), json__kv(ben::String("subtitle"), t.subtitle), json__kv_int(ben::String("year"), t.year), json__kv(ben::String("certification"), t.certification), json__kv(ben::String("rating"), t.rating), json__kv(ben::String("overview"), t.overview), json__kv_int(ben::String("runtime"), t.runtime), json__kv_int(ben::String("position"), t.position), json__kv_int(ben::String("watched"), t.watched), json__kv_bool(ben::String("playable"), t.playable), json__kv_bool(ben::String("on_disk"), t.on_disk), json__kv_bool(ben::String("locked"), t.locked)));
}

ben::String server___titles_json(const ben::Array<TitleCard>& list) {
  BEN_TRACE_FN("server___titles_json", "src/server.ben", 73);
  BEN_TRACE_LINE(74);
  ben::Array<ben::String> arr;
  BEN_TRACE_LINE(75);
  { auto __ben_iter = list;
  for (const auto& t : __ben_iter) {
    arr.push_back(server___title_json(t));
  } }
  BEN_TRACE_LINE(77);
  return json__arr(arr);
}

ben::String server___query_param(const ben::String& path, const ben::String& key) {
  BEN_TRACE_FN("server___query_param", "src/server.ben", 79);
  BEN_TRACE_LINE(80);
  auto parts = ben::str_split(path, ben::String("?"));
  BEN_TRACE_LINE(81);
  if ((__ben_field_or_len(parts) < static_cast<int64_t>(2LL))) {
    return ben::String("");
  }
  BEN_TRACE_LINE(83);
  auto qs = ben::get_idx<1>(parts);
  BEN_TRACE_LINE(84);
  { auto __ben_iter = ben::str_split(qs, ben::String("&"));
  for (const auto& pair : __ben_iter) {
    auto kv = ben::str_split(pair, ben::String("="));
    if (((__ben_field_or_len(kv) >= static_cast<int64_t>(2LL)) && (ben::get_idx<0>(kv) == key))) {
      return ben::get_idx<1>(kv);
    }
  } }
  BEN_TRACE_LINE(88);
  return ben::String("");
}

ben::String server___strip_query(const ben::String& path) {
  BEN_TRACE_FN("server___strip_query", "src/server.ben", 90);
  BEN_TRACE_LINE(91);
  auto parts = ben::str_split(path, ben::String("?"));
  BEN_TRACE_LINE(92);
  return ben::get_idx<0>(parts);
}

ben::String server___resp_with_headers(int64_t status, const ben::String& ctype, const ben::String& body, const ben::String& etag) {
  BEN_TRACE_FN("server___resp_with_headers", "src/server.ben", 94);
  BEN_TRACE_LINE(95);
  auto reason = http__http_reason(status);
  BEN_TRACE_LINE(96);
  auto blen = __ben_field_or_len(body);
  BEN_TRACE_LINE(97);
  auto vhdr = server__ui_version_header();
  BEN_TRACE_LINE(98);
  auto csp = server__content_security_policy();
  BEN_TRACE_LINE(99);
  return (ben::String("HTTP/1.1 ") + ben::to_str(status) + ben::String(" ") + ben::to_str(reason) + ben::String("\r\nContent-Type: ") + ben::to_str(ctype) + ben::String("\r\nContent-Length: ") + ben::to_str(blen) + ben::String("\r\nETag: ") + ben::to_str(etag) + ben::String("\r\n") + ben::to_str(vhdr) + ben::String(": 0.1.0\r\nContent-Security-Policy: ") + ben::to_str(csp) + ben::String("\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n") + ben::to_str(body));
}

ben::String server__handle_http_request(const MatineeStore& store, const HttpRequest& req) {
  BEN_TRACE_FN("server__handle_http_request", "src/server.ben", 101);
  BEN_TRACE_LINE(102);
  auto p = server___strip_query(req.path);
  BEN_TRACE_LINE(103);
  auto m = req.method.to_upper();
  BEN_TRACE_LINE(105);
  if ((p == ben::String("/healthz"))) {
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("text/plain; charset=utf-8"), ben::String("ok"), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(108);
  if ((p == ben::String("/api/setup"))) {
    if ((m == ben::String("GET"))) {
      auto users = core__list_users(store);
      return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv_bool(ben::String("needs_setup"), users.empty()); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
    }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv_bool(ben::String("ok"), true); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(114);
  if ((p == ben::String("/api/login"))) {
    auto u = core__get_active_user(store, ben::String("demo"));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj(ben::make_arr_or_tup(json__kv_bool(ben::String("ok"), true), json__kv(ben::String("token"), ben::String("matinee-local-session")), json__kv(ben::String("username"), u.username), json__kv(ben::String("role"), u.role))), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(118);
  if ((p == ben::String("/api/me"))) {
    auto u = core__get_active_user(store, ben::String("demo"));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), u.id), json__kv(ben::String("username"), u.username), json__kv(ben::String("display_name"), u.display_name), json__kv(ben::String("role"), u.role), json__kv_bool(ben::String("private"), u.private_mode))), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(122);
  if (((p == ben::String("/api/me/private")) && (m == ben::String("POST")))) {
    auto on_b = (ben::or_else(json__get(req.body, ben::String("on")), ben::String("false")) == ben::String("true"));
    core__set_user_private(store, ben::String("demo"), on_b);
    auto u = core__get_active_user(store, ben::String("demo"));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv_bool(ben::String("private"), u.private_mode); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(128);
  if (((p == ben::String("/api/profiles")) || (p == ben::String("/api/users")))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_users(store);
    for (const auto& u : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), u.id), json__kv(ben::String("username"), u.username), json__kv(ben::String("display_name"), u.display_name), json__kv(ben::String("role"), u.role), json__kv_bool(ben::String("has_pin"), u.has_pin))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr(arr), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(134);
  if ((p == ben::String("/api/switch"))) {
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv_bool(ben::String("ok"), true); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(137);
  if ((p == ben::String("/api/library/home"))) {
    auto all = core__list_titles(store, ben::String(""), ben::String(""), false, ben::String("title"));
    ben::Array<TitleCard> cont;
    ben::Array<TitleCard> rec;
    { auto __ben_iter = all;
    for (const auto& t : __ben_iter) {
      if ((t.position > static_cast<int64_t>(0LL))) {
        cont.push_back(t);
      }
      rec.push_back(t);
    } }
    auto rows = json__arr(ben::make_arr_or_tup(json__obj(ben::make_arr_or_tup(json__kv(ben::String("key"), ben::String("continue")), json__kv(ben::String("title"), ben::String("Continue watching")), server___kv_raw(ben::String("items"), server___titles_json(cont)))), json__obj(ben::make_arr_or_tup(json__kv(ben::String("key"), ben::String("recent")), json__kv(ben::String("title"), ben::String("Recently added")), server___kv_raw(ben::String("items"), server___titles_json(rec))))));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), rows, ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(151);
  if ((p == ben::String("/api/library"))) {
    auto kind = server___query_param(req.path, ben::String("kind"));
    auto q = server___query_param(req.path, ben::String("q"));
    auto sort = server___query_param(req.path, ben::String("sort"));
    auto on_disk = (server___query_param(req.path, ben::String("on_disk")) == ben::String("true"));
    auto items = core__list_titles(store, kind, q, on_disk, sort);
    auto body = json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("total"), __ben_field_or_len(items)), server___kv_raw(ben::String("items"), server___titles_json(items))));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), body, ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(160);
  if (ben::str_starts_with(p, ben::String("/api/titles/"))) {
    auto rest = ben::ben_slice(p, static_cast<int64_t>(12LL), static_cast<int64_t>(p.size()));
    auto segs = ben::str_split(rest, ben::String("/"));
    auto sid_str = ben::get_idx<0>(segs);
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(sid_str)), static_cast<int64_t>(0LL));
    auto ot = core__get_title_by_id(store, tid);
    if (ot.is_some()) {
      auto t = ot.unwrap();
      auto eps = core__list_episodes(store, tid);
      ben::Array<ben::String> ep_arr;
      { auto __ben_iter = eps;
      for (const auto& e : __ben_iter) {
        ep_arr.push_back(json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), e.id), json__kv_int(ben::String("season"), e.season), json__kv_int(ben::String("number"), e.number), json__kv(ben::String("name"), e.name), json__kv(ben::String("air_date"), e.air_date), json__kv_bool(ben::String("played"), e.played), json__kv_bool(ben::String("present"), e.present))));
      } }
      auto body = json__obj(ben::make_arr_or_tup(server___kv_raw(ben::String("card"), server___title_json(t)), server___kv_raw(ben::String("episodes"), json__arr(ep_arr))));
      return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), body, ben::String("\"matinee-ben-0.1.0\""));
    }
    return server___resp_with_headers(static_cast<int64_t>(404LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv(ben::String("error"), ben::String("Title not found")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(176);
  if (((p == ben::String("/api/discover")) || ben::str_starts_with(p, ben::String("/api/discover/")))) {
    auto items = core__list_titles(store, ben::String(""), ben::String(""), false, ben::String("rating"));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr([&]() { auto _v0 = json__obj(ben::make_arr_or_tup(json__kv(ben::String("key"), ben::String("trending")), json__kv(ben::String("title"), ben::String("Trending")), server___kv_raw(ben::String("items"), server___titles_json(items)))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(180);
  if ((p == ben::String("/api/calendar"))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_calendar(store);
    for (const auto& ev : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), ev.id), json__kv_int(ben::String("title_id"), ev.title_id), json__kv(ben::String("title"), ev.title), json__kv(ben::String("subtitle"), ev.subtitle), json__kv(ben::String("start"), ev.day), json__kv(ben::String("status"), ben::RsValue::field_or_status(ev)), json__kv_bool(ben::String("live"), ev.live))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr(arr), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(186);
  if ((p == ben::String("/api/requests"))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_requests(store, ben::String("all"));
    for (const auto& r : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), r.id), json__kv(ben::String("user_name"), r.user_name), json__kv(ben::String("kind"), r.kind), json__kv(ben::String("name"), r.name), json__kv_int(ben::String("year"), r.year), json__kv(ben::String("status"), ben::RsValue::field_or_status(r)))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr(arr), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(192);
  if ((p == ben::String("/api/downloads"))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_downloads(store);
    for (const auto& d : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv(ben::String("id"), d.id), json__kv(ben::String("title"), d.title), json__kv(ben::String("what"), d.what), json__kv(ben::String("source"), d.source), json__kv(ben::String("state"), d.state), json__kv_int(ben::String("progress"), d.progress_pct))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = server___kv_raw(ben::String("items"), json__arr(arr)); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(198);
  if ((p == ben::String("/api/downloads/mine"))) {
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = server___kv_raw(ben::String("categories"), json__arr(ben::make_arr_or_tup(json__quote(ben::String("matinee-movies")), json__quote(ben::String("matinee-shows"))))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(201);
  if (ben::str_starts_with(p, ben::String("/api/qbit/"))) {
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv_bool(ben::String("ok"), true); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(204);
  if ((p == ben::String("/api/indexers"))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_indexers(store);
    for (const auto& ix : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv_int(ben::String("id"), ix.id), json__kv(ben::String("name"), ix.name), json__kv(ben::String("protocol"), ix.protocol), json__kv_bool(ben::String("enabled"), ix.enabled))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr(arr), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(210);
  if (ben::str_starts_with(p, ben::String("/torznab/"))) {
    auto q = server___query_param(req.path, ben::String("q"));
    auto xml = core__torznab_xml_response(static_cast<int64_t>(1LL), q, core__default_sources_for_title(ben::String("Matinee")));
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/xml; charset=utf-8"), xml, ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(215);
  if (((p == ben::String("/api/stream")) || ben::str_starts_with(p, ben::String("/api/stream/")))) {
    auto plan = core__build_playback_plan(static_cast<int64_t>(1LL), static_cast<int64_t>(105LL), ben::String(""), static_cast<int64_t>(3120LL), static_cast<int64_t>(1480LL), true);
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj(ben::make_arr_or_tup(json__kv(ben::String("method"), plan.method), json__kv(ben::String("hwdec"), plan.hwdec), json__kv(ben::String("url"), plan.url))), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(219);
  if (((p == ben::String("/api/subtitles")) || ben::str_starts_with(p, ben::String("/api/subtitles/")))) {
    auto sc = core__score_subtitle(ben::String("eng"), ben::String("eng"), ben::String("FLUX"), ben::String("The.Institute.S02E05.FLUX.srt"), false, false);
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr([&]() { auto _v0 = json__obj(ben::make_arr_or_tup(json__kv(ben::String("lang"), ben::String("eng")), json__kv_int(ben::String("score"), sc))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(223);
  if (((p == ben::String("/api/img")) || ben::str_starts_with(p, ben::String("/api/img/")))) {
    auto svg = ben::String("<svg xmlns='http://www.w3.org/2000/svg' width='300' height='450'><rect width='300' height='450' fill='#15151c'/><rect x='20' y='20' width='260' height='410' rx='12' fill='#c0172f' opacity='0.25'/></svg>");
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("image/svg+xml"), svg, ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(227);
  if ((p == ben::String("/api/backups"))) {
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr([&]() { auto _v0 = json__obj(ben::make_arr_or_tup(json__kv(ben::String("filename"), ben::String("matinee-2026-12-12.db.zst")), json__kv(ben::String("created_at"), ben::String("2026-12-12 03:00")))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(230);
  if ((p == ben::String("/api/health/vpn"))) {
    auto vh = core__check_vpn_health();
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__obj(ben::make_arr_or_tup(json__kv(ben::String("level"), vh.level), json__kv(ben::String("headline"), vh.headline), json__kv_bool(ben::String("vpn_up"), vh.vpn_up), json__kv_bool(ben::String("kill_switch"), vh.kill_switch), json__kv_int(ben::String("forwarded_port"), vh.forwarded_port))), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(234);
  if ((p == ben::String("/api/settings"))) {
    ben::Array<ben::String> arr;
    { auto __ben_iter = core__list_settings(store);
    for (const auto& s : __ben_iter) {
      arr.push_back(json__obj(ben::make_arr_or_tup(json__kv(ben::String("key"), s.key), json__kv(ben::String("section"), s.section), json__kv(ben::String("label"), s.label), json__kv(ben::String("value"), s.value))));
    } }
    return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("application/json; charset=utf-8"), json__arr(arr), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(240);
  if (ben::str_starts_with(p, ben::String("/api/"))) {
    return server___resp_with_headers(static_cast<int64_t>(404LL), ben::String("application/json; charset=utf-8"), json__obj([&]() { auto _v0 = json__kv(ben::String("error"), ben::String("Not found")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ben::String("\"matinee-ben-0.1.0\""));
  }
  BEN_TRACE_LINE(243);
  auto web_dir = ben::or_else(ben::env_get(ben::String("MATINEE_WEB_DIR")), ben::String(""));
  BEN_TRACE_LINE(244);
  if (((!web_dir.empty()) && fs__path_exists((ben::to_str(web_dir) + ben::String("/index.html"))))) {
    auto html = ben::or_else(fs__read_text((ben::to_str(web_dir) + ben::String("/index.html"))), ben::String(""));
    if ((!html.empty())) {
      return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("text/html; charset=utf-8"), html, ben::String("\"matinee-ben-0.1.0\""));
    }
  }
  BEN_TRACE_LINE(248);
  auto html = web_ui__render_spa_index(store);
  BEN_TRACE_LINE(249);
  return server___resp_with_headers(static_cast<int64_t>(200LL), ben::String("text/html; charset=utf-8"), html, ben::String("\"matinee-ben-0.1.0\""));
}

int64_t server__serve_http(const MatineeStore& store) {
  BEN_TRACE_FN("server__serve_http", "src/server.ben", 251);
  BEN_TRACE_LINE(252);
  auto listen_addr = ben::or_else(ben::env_get(ben::String("MATINEE_LISTEN")), ben::String("127.0.0.1:8797"));
  BEN_TRACE_LINE(253);
  auto hp = server___parse_listen(listen_addr);
  BEN_TRACE_LINE(254);
  auto host = ben::get_idx<0>(hp);
  BEN_TRACE_LINE(255);
  auto port = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::get_idx<1>(hp))), static_cast<int64_t>(8797LL));
  BEN_TRACE_LINE(256);
  auto lfd = ben::or_else(net__net_listen(host, port), (-static_cast<int64_t>(1LL)));
  BEN_TRACE_LINE(257);
  if ((lfd < static_cast<int64_t>(0LL))) {
    ben::print((ben::String("matinee-server: failed to listen on ") + ben::to_str(listen_addr)));
    return static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(260);
  auto actual_port = server___bound_port(lfd);
  BEN_TRACE_LINE(261);
  ben::print((ben::String("matinee listening on http://") + ben::to_str(host) + ben::String(":") + ben::to_str(actual_port)));
  BEN_TRACE_LINE(262);
  while (true) {
    auto cfd = ben::or_else(net__net_accept(lfd), (-static_cast<int64_t>(1LL)));
    if ((cfd < static_cast<int64_t>(0LL))) {
      break;
    }
    auto raw = net__net_read(cfd, static_cast<int64_t>(65536LL));
    if ((!raw.empty())) {
      auto req = http__http_parse_request(raw);
      auto resp = server__handle_http_request(store, req);
      (void)(net__net_write(cfd, resp));
    }
    net__net_close(cfd);
  }
  BEN_TRACE_LINE(272);
  net__net_close(lfd);
  BEN_TRACE_LINE(273);
  return static_cast<int64_t>(0LL);
}

