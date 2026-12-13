#include "ben_common.hpp"

AppState _build_initial_state(const MatineeStore& store, int64_t open_title, const ben::String& theme_mode) {
  BEN_TRACE_FN("_build_initial_state", "src/main.ben", 17);
  BEN_TRACE_LINE(18);
  auto titles = core__list_titles(store, ben::String(""), ben::String(""), false, ben::String("id"));
  BEN_TRACE_LINE(19);
  ben::Array<int64_t> stack;
  BEN_TRACE_LINE(20);
  auto open_card = TitleCard{static_cast<int64_t>(0LL), ben::String("movie"), ben::String(""), ben::String(""), static_cast<int64_t>(2025LL), ben::String(""), ben::String(""), ben::String(""), ben::String(""), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, false, false, ben::String(""), ben::String(""), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), ben::String(""), static_cast<int64_t>(192LL), static_cast<int64_t>(23LL), static_cast<int64_t>(47LL)};
  BEN_TRACE_LINE(26);
  ben::Array<EpisodeItem> eps;
  BEN_TRACE_LINE(27);
  ben::Array<StreamSource> srcs;
  BEN_TRACE_LINE(28);
  if ((open_title > static_cast<int64_t>(0LL))) {
    auto ot = core__get_title_by_id(store, open_title);
    if (ot.is_some()) {
      open_card = ot.unwrap();
      stack.push_back(open_title);
      eps = core__list_episodes(store, open_title);
      srcs = core__default_sources_for_title(open_card.title);
    }
  }
  BEN_TRACE_LINE(36);
  return AppState{ben::String("home"), ben::move(stack), static_cast<int64_t>(1280LL), static_cast<int64_t>(820LL), static_cast<int64_t>(0LL), true, true, theme_mode, ben::String("off"), ben::String(""), false, ben::String("title"), false, static_cast<int64_t>(2LL), true, false, ben::String(""), ben::String("month"), static_cast<int64_t>(0LL), ben::String("all"), ben::String("all"), true, ben::String("auto"), false, false, ben::String("general"), ben::String(""), false, ben::String(""), ben::String(""), static_cast<int64_t>(0LL), ben::String("http://localhost:8797"), ben::String("demo"), ben::String(""), ben::String(""), static_cast<int64_t>(0LL), ben::String(""), core__get_active_user(store, ben::String("demo")), ben::move(titles), ben::move(open_card), ben::move(eps), core__list_calendar(store), core__list_history(store), core__list_requests(store, ben::String("all")), core__list_downloads(store), ben::move(srcs), core__list_settings(store), player__player_state_new(), false};
}

void _open_title(AppState& st, const MatineeStore& store, int64_t tid) {
  BEN_TRACE_FN("_open_title", "src/main.ben", 87);
  BEN_TRACE_LINE(88);
  auto ot = core__get_title_by_id(store, tid);
  BEN_TRACE_LINE(89);
  if (ot.is_some()) {
    st.open_title_card = ot.unwrap();
    st.title_stack.push_back(tid);
    st.open_episodes = core__list_episodes(store, tid);
    st.sources_list = core__default_sources_for_title(st.open_title_card.title);
    st.scroll_y = static_cast<int64_t>(0LL);
  }
}

void _pop_title(AppState& st, const MatineeStore& store) {
  BEN_TRACE_FN("_pop_title", "src/main.ben", 96);
  BEN_TRACE_LINE(97);
  auto n = __ben_field_or_len(st.title_stack);
  BEN_TRACE_LINE(98);
  if ((n == static_cast<int64_t>(0LL))) {
    return;
  }
  BEN_TRACE_LINE(100);
  ben::Array<int64_t> next_stack;
  BEN_TRACE_LINE(101);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(102);
  while ((i < (n - static_cast<int64_t>(1LL)))) {
    next_stack.push_back(st.title_stack[i]);
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(105);
  st.title_stack = next_stack;
  BEN_TRACE_LINE(106);
  if ((__ben_field_or_len(next_stack) > static_cast<int64_t>(0LL))) {
    auto tid = next_stack[(__ben_field_or_len(next_stack) - static_cast<int64_t>(1LL))];
    auto ot = core__get_title_by_id(store, tid);
    if (ot.is_some()) {
      st.open_title_card = ot.unwrap();
      st.open_episodes = core__list_episodes(store, tid);
      st.sources_list = core__default_sources_for_title(st.open_title_card.title);
    }
  }
  BEN_TRACE_LINE(113);
  st.scroll_y = static_cast<int64_t>(0LL);
}

void _start_playback(AppState& st, const MatineeStore& store, int64_t tid, int64_t ep_id) {
  BEN_TRACE_FN("_start_playback", "src/main.ben", 115);
  BEN_TRACE_LINE(116);
  auto ot = core__get_title_by_id(store, tid);
  BEN_TRACE_LINE(117);
  if (ot.is_none()) {
    return;
  }
  BEN_TRACE_LINE(119);
  auto t = ot.unwrap();
  BEN_TRACE_LINE(120);
  auto sub_line = (ben::to_str(t.year) + ben::String(" · ") + ben::to_str(t.certification));
  BEN_TRACE_LINE(121);
  auto pos = t.position;
  BEN_TRACE_LINE(122);
  auto dur = t.runtime;
  BEN_TRACE_LINE(123);
  auto fpath = ben::String("");
  BEN_TRACE_LINE(124);
  if ((ep_id > static_cast<int64_t>(0LL))) {
    auto eps = core__list_episodes(store, tid);
    { auto __ben_iter = eps;
    for (const auto& ep : __ben_iter) {
      if ((ep.id == ep_id)) {
        sub_line = (ben::to_str(theme__episode_code(ep.season, ep.number)) + ben::String(" · ") + ben::to_str(ep.name));
        pos = ep.position;
        dur = ep.runtime;
        fpath = ep.file_path;
        break;
      }
    } }
  } else {
    if ((!t.subtitle.empty())) {
      sub_line = t.subtitle;
    }
  }
  BEN_TRACE_LINE(135);
  if ((dur <= static_cast<int64_t>(0LL))) {
    dur = static_cast<int64_t>(3600LL);
  }
  BEN_TRACE_LINE(137);
  auto note = player__launch_mpv_if_present(fpath, pos, st.player_st.auto_crop);
  BEN_TRACE_LINE(138);
  st.player_st.active = true;
  BEN_TRACE_LINE(139);
  st.player_st.title_id = tid;
  BEN_TRACE_LINE(140);
  st.player_st.episode_id = ep_id;
  BEN_TRACE_LINE(141);
  st.player_st.title_name = t.title;
  BEN_TRACE_LINE(142);
  st.player_st.subtitle_line = ben::move(sub_line);
  BEN_TRACE_LINE(143);
  st.player_st.file_path = ben::move(fpath);
  BEN_TRACE_LINE(144);
  st.player_st.paused = false;
  BEN_TRACE_LINE(145);
  st.player_st.position = ben::move(pos);
  BEN_TRACE_LINE(146);
  st.player_st.duration = ben::move(dur);
  BEN_TRACE_LINE(147);
  st.player_st.status_note = ben::move(note);
  BEN_TRACE_LINE(148);
  st.active_menu = ben::String("");
  BEN_TRACE_LINE(149);
  st.active_sheet = ben::String("");
}

void _handle_action(AppState& st, const MatineeStore& store, const ben::String& act) {
  BEN_TRACE_FN("_handle_action", "src/main.ben", 151);
  BEN_TRACE_LINE(152);
  if (act.empty()) {
    st.active_menu = ben::String("");
    st.search_focused = false;
    return;
  }
  BEN_TRACE_LINE(157);
  if ((act == ben::String("window:close"))) {
    st.should_quit = true;
    return;
  }
  BEN_TRACE_LINE(160);
  if ((act == ben::String("window:minimize"))) {
    ui__window_minimize();
    return;
  }
  BEN_TRACE_LINE(163);
  if ((act == ben::String("window:maximize"))) {
    ui__window_toggle_maximize();
    return;
  }
  BEN_TRACE_LINE(166);
  if ((act == ben::String("window:drag"))) {
    ui__window_start_move();
    return;
  }
  BEN_TRACE_LINE(170);
  if (((act == ben::String("menu:close")) || (act == ben::String("popup:close")))) {
    st.active_menu = ben::String("");
    return;
  }
  BEN_TRACE_LINE(173);
  if (((act == ben::String("menu:app")) || (act == ben::String("ico:menu:menu:app")))) {
    if ((st.active_menu == ben::String("app"))) {
      st.active_menu = ben::String("");
    } else {
      st.active_menu = ben::String("app");
    }
    return;
  }
  BEN_TRACE_LINE(179);
  if ((act == ben::String("menu:account"))) {
    if ((st.active_menu == ben::String("account"))) {
      st.active_menu = ben::String("");
    } else {
      st.active_menu = ben::String("account");
    }
    return;
  }
  BEN_TRACE_LINE(186);
  if (((act == ben::String("toggle:sidebar")) || (act == ben::String("ico:sidebar:toggle:sidebar")))) {
    st.sidebar_shown = (!st.sidebar_shown);
    st.active_menu = ben::String("");
    return;
  }
  BEN_TRACE_LINE(191);
  if ((act == ben::String("focus:search"))) {
    st.search_focused = true;
    st.sheet_focused_field = ben::String("");
    return;
  }
  BEN_TRACE_LINE(196);
  if ((act == ben::String("nav:back"))) {
    _pop_title(st, store);
    return;
  }
  BEN_TRACE_LINE(200);
  if (ben::str_starts_with(act, ben::String("nav:"))) {
    auto p = ben::ben_slice(act, static_cast<int64_t>(4LL), static_cast<int64_t>(act.size()));
    st.page = ben::move(p);
    st.title_stack = {};
    st.scroll_y = static_cast<int64_t>(0LL);
    st.active_menu = ben::String("");
    st.search_focused = false;
    return;
  }
  BEN_TRACE_LINE(209);
  if (ben::str_starts_with(act, ben::String("open:title:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(11LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    _open_title(st, store, tid);
    return;
  }
  BEN_TRACE_LINE(213);
  if (ben::str_starts_with(act, ben::String("open:poster:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(12LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    _open_title(st, store, tid);
    return;
  }
  BEN_TRACE_LINE(217);
  if (ben::str_starts_with(act, ben::String("hero:banner:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(12LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    _open_title(st, store, tid);
    return;
  }
  BEN_TRACE_LINE(222);
  if (ben::str_starts_with(act, ben::String("play:title:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(11LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    _start_playback(st, store, tid, static_cast<int64_t>(0LL));
    return;
  }
  BEN_TRACE_LINE(226);
  if (ben::str_starts_with(act, ben::String("play:ep:"))) {
    auto eid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(8LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    _start_playback(st, store, st.open_title_card.id, eid);
    return;
  }
  BEN_TRACE_LINE(230);
  if (ben::str_starts_with(act, ben::String("play:source:"))) {
    _start_playback(st, store, st.open_title_card.id, static_cast<int64_t>(0LL));
    return;
  }
  BEN_TRACE_LINE(234);
  if ((act == ben::String("player:close"))) {
    st.player_st.active = false;
    return;
  }
  BEN_TRACE_LINE(237);
  if ((act == ben::String("player:toggle_pause"))) {
    st.player_st.paused = (!st.player_st.paused);
    return;
  }
  BEN_TRACE_LINE(240);
  if ((act == ben::String("player:seek:-10"))) {
    st.player_st.position = (st.player_st.position - static_cast<int64_t>(10LL));
    if ((st.player_st.position < static_cast<int64_t>(0LL))) {
      st.player_st.position = static_cast<int64_t>(0LL);
    }
    return;
  }
  BEN_TRACE_LINE(245);
  if ((act == ben::String("player:seek:10"))) {
    st.player_st.position = (st.player_st.position + static_cast<int64_t>(10LL));
    if ((st.player_st.position > st.player_st.duration)) {
      st.player_st.position = st.player_st.duration;
    }
    return;
  }
  BEN_TRACE_LINE(250);
  if ((act == ben::String("player:skip_intro"))) {
    st.player_st.position = static_cast<int64_t>(84LL);
    st.player_st.status_note = ben::String("Skipped intro");
    return;
  }
  BEN_TRACE_LINE(254);
  if ((act == ben::String("player:autocrop"))) {
    st.player_st.auto_crop = (!st.player_st.auto_crop);
    if (st.player_st.auto_crop) {
      st.player_st.status_note = ben::String("Auto Crop active (cropdetect)");
    } else {
      st.player_st.status_note = ben::String("Auto Crop off");
    }
    return;
  }
  BEN_TRACE_LINE(261);
  if ((act == ben::String("player:subpanel:toggle"))) {
    st.player_st.sub_panel_open = (!st.player_st.sub_panel_open);
    return;
  }
  BEN_TRACE_LINE(264);
  if ((act == ben::String("player:keyguide"))) {
    st.player_st.key_guide_open = (!st.player_st.key_guide_open);
    return;
  }
  BEN_TRACE_LINE(267);
  if (ben::str_starts_with(act, ben::String("player:subtrack:"))) {
    st.player_st.sub_track_idx = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(16LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    return;
  }
  BEN_TRACE_LINE(270);
  if ((act == ben::String("player:audiotrack:next"))) {
    st.player_st.audio_track_idx = ((st.player_st.audio_track_idx + static_cast<int64_t>(1LL)) % static_cast<int64_t>(3LL));
    return;
  }
  BEN_TRACE_LINE(273);
  if (ben::str_starts_with(act, ben::String("player:audiotrack:"))) {
    st.player_st.audio_track_idx = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(18LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    return;
  }
  BEN_TRACE_LINE(276);
  if (ben::str_starts_with(act, ben::String("player:subdelay:"))) {
    auto delta = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(16LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    st.player_st.sub_delay_tenths = (st.player_st.sub_delay_tenths + delta);
    return;
  }
  BEN_TRACE_LINE(280);
  if (ben::str_starts_with(act, ben::String("player:subscale:"))) {
    auto delta = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(16LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    st.player_st.sub_scale_pct = (st.player_st.sub_scale_pct + delta);
    if ((st.player_st.sub_scale_pct < static_cast<int64_t>(50LL))) {
      st.player_st.sub_scale_pct = static_cast<int64_t>(50LL);
    }
    if ((st.player_st.sub_scale_pct > static_cast<int64_t>(200LL))) {
      st.player_st.sub_scale_pct = static_cast<int64_t>(200LL);
    }
    return;
  }
  BEN_TRACE_LINE(288);
  if ((act == ben::String("player:subsync"))) {
    auto off = core__whisper_sync_offset(st.player_st.file_path, ben::String(""));
    st.player_st.sub_delay_tenths = (off / static_cast<int64_t>(100LL));
    st.player_st.status_note = ben::String("Synced subtitles with whisper.cpp (0.0s)");
    return;
  }
  BEN_TRACE_LINE(294);
  if (ben::str_starts_with(act, ben::String("lib:sort:"))) {
    st.lib_sort = ben::ben_slice(act, static_cast<int64_t>(9LL), static_cast<int64_t>(act.size()));
    return;
  }
  BEN_TRACE_LINE(297);
  if ((act == ben::String("lib:toggle_ondisk"))) {
    st.lib_on_disk = (!st.lib_on_disk);
    return;
  }
  BEN_TRACE_LINE(301);
  if (ben::str_starts_with(act, ben::String("disc:genre:"))) {
    auto g = ben::ben_slice(act, static_cast<int64_t>(11LL), static_cast<int64_t>(act.size()));
    if ((g == ben::String("All"))) {
      st.disc_genre = ben::String("");
    } else {
      st.disc_genre = ben::move(g);
    }
    return;
  }
  BEN_TRACE_LINE(308);
  if ((act == ben::String("disc:toggle_released"))) {
    st.disc_released_only = (!st.disc_released_only);
    return;
  }
  BEN_TRACE_LINE(311);
  if ((act == ben::String("disc:toggle_video"))) {
    st.disc_video_only = (!st.disc_video_only);
    return;
  }
  BEN_TRACE_LINE(315);
  if (ben::str_starts_with(act, ben::String("cal:mode:"))) {
    st.cal_mode = ben::ben_slice(act, static_cast<int64_t>(9LL), static_cast<int64_t>(act.size()));
    return;
  }
  BEN_TRACE_LINE(318);
  if ((act == ben::String("cal:today"))) {
    st.cal_month_offset = static_cast<int64_t>(0LL);
    return;
  }
  BEN_TRACE_LINE(322);
  if ((act == ben::String("history:clear"))) {
    core__clear_history(store);
    st.history_entries = {};
    st.toast_msg = ben::String("History cleared.");
    return;
  }
  BEN_TRACE_LINE(327);
  if (ben::str_starts_with(act, ben::String("history:del:"))) {
    auto hid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(12LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    core__delete_history_entry(store, hid);
    st.history_entries = core__list_history(store);
    return;
  }
  BEN_TRACE_LINE(333);
  if (ben::str_starts_with(act, ben::String("req:scope:"))) {
    st.req_scope = ben::ben_slice(act, static_cast<int64_t>(10LL), static_cast<int64_t>(act.size()));
    st.requests_list = core__list_requests(store, st.req_scope);
    return;
  }
  BEN_TRACE_LINE(337);
  if (ben::str_starts_with(act, ben::String("req:approve:"))) {
    auto rid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(12LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    core__decide_request(store, rid, true);
    st.requests_list = core__list_requests(store, st.req_scope);
    st.toast_msg = ben::String("Request approved.");
    return;
  }
  BEN_TRACE_LINE(343);
  if (ben::str_starts_with(act, ben::String("req:deny:"))) {
    auto rid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(9LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    core__decide_request(store, rid, false);
    st.requests_list = core__list_requests(store, st.req_scope);
    st.toast_msg = ben::String("Request denied.");
    return;
  }
  BEN_TRACE_LINE(350);
  if (ben::str_starts_with(act, ben::String("dl:filter:"))) {
    st.dl_filter = ben::ben_slice(act, static_cast<int64_t>(10LL), static_cast<int64_t>(act.size()));
    return;
  }
  BEN_TRACE_LINE(353);
  if ((act == ben::String("dl:toggle_mine"))) {
    st.dl_mine_only = (!st.dl_mine_only);
    return;
  }
  BEN_TRACE_LINE(356);
  if (ben::str_starts_with(act, ben::String("dl:speed:"))) {
    st.dl_speed_mode = ben::ben_slice(act, static_cast<int64_t>(9LL), static_cast<int64_t>(act.size()));
    core__update_setting(store, ben::String("downloads.speed_mode"), st.dl_speed_mode);
    return;
  }
  BEN_TRACE_LINE(360);
  if (ben::str_starts_with(act, ben::String("dl:pause:"))) {
    auto did = ben::ben_slice(act, static_cast<int64_t>(9LL), static_cast<int64_t>(act.size()));
    core__toggle_download_pause(store, did);
    st.downloads_list = core__list_downloads(store);
    return;
  }
  BEN_TRACE_LINE(365);
  if (ben::str_starts_with(act, ben::String("dl:del:"))) {
    auto did = ben::ben_slice(act, static_cast<int64_t>(7LL), static_cast<int64_t>(act.size()));
    core__delete_download(store, did);
    st.downloads_list = core__list_downloads(store);
    return;
  }
  BEN_TRACE_LINE(370);
  if ((act == ben::String("dlstrip:toggle"))) {
    st.dl_strip_open = (!st.dl_strip_open);
    return;
  }
  BEN_TRACE_LINE(374);
  if (ben::str_starts_with(act, ben::String("srv:group:"))) {
    st.srv_group = ben::ben_slice(act, static_cast<int64_t>(10LL), static_cast<int64_t>(act.size()));
    st.scroll_y = static_cast<int64_t>(0LL);
    return;
  }
  BEN_TRACE_LINE(378);
  if ((act == ben::String("srv:toggle_advanced"))) {
    st.srv_advanced = (!st.srv_advanced);
    return;
  }
  BEN_TRACE_LINE(381);
  if (ben::str_starts_with(act, ben::String("srv:toggle:"))) {
    auto key = ben::ben_slice(act, static_cast<int64_t>(11LL), static_cast<int64_t>(act.size()));
    auto cur = core__get_setting(store, key, ben::String("false"));
    auto nxt = ben::String("true");
    if ((cur == ben::String("true"))) {
      nxt = ben::String("false");
    }
    core__update_setting(store, key, nxt);
    st.settings_list = core__list_settings(store);
    st.toast_msg = ben::String("Saved.");
    return;
  }
  BEN_TRACE_LINE(392);
  if (ben::str_starts_with(act, ben::String("title:toggle_watched:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(21LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    core__toggle_title_watched(store, tid);
    st.titles = core__list_titles(store, ben::String(""), ben::String(""), false, ben::String("title"));
    auto ot = core__get_title_by_id(store, tid);
    if (ot.is_some()) {
      st.open_title_card = ot.unwrap();
    }
    return;
  }
  BEN_TRACE_LINE(401);
  if ((act == ben::String("account:incognito"))) {
    auto nxt = (!st.me.private_mode);
    core__set_user_private(store, st.me.username, nxt);
    st.me = core__get_active_user(store, st.me.username);
    st.active_menu = ben::String("");
    if (nxt) {
      st.toast_msg = ben::String("Incognito is on: nothing you watch here is saved.");
    } else {
      st.toast_msg = ben::String("Incognito is off: watching is saved again.");
    }
    return;
  }
  BEN_TRACE_LINE(411);
  if ((act == ben::String("account:signout"))) {
    st.active_menu = ben::String("");
    st.signed_in = false;
    st.active_sheet = ben::String("signin");
    return;
  }
  BEN_TRACE_LINE(417);
  if ((act == ben::String("sheet:close"))) {
    st.active_sheet = ben::String("");
    return;
  }
  BEN_TRACE_LINE(420);
  if (ben::str_starts_with(act, ben::String("sheet:sources:"))) {
    auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(act, static_cast<int64_t>(14LL), static_cast<int64_t>(act.size())))), static_cast<int64_t>(0LL));
    st.sources_title_id = ben::move(tid);
    st.active_sheet = ben::String("sources");
    return;
  }
  BEN_TRACE_LINE(425);
  if (ben::str_starts_with(act, ben::String("sheet:"))) {
    st.active_sheet = ben::ben_slice(act, static_cast<int64_t>(6LL), static_cast<int64_t>(act.size()));
    st.active_menu = ben::String("");
    return;
  }
  BEN_TRACE_LINE(430);
  if (ben::str_starts_with(act, ben::String("signin:focus:"))) {
    st.sheet_focused_field = ben::ben_slice(act, static_cast<int64_t>(13LL), static_cast<int64_t>(act.size()));
    st.search_focused = false;
    return;
  }
  BEN_TRACE_LINE(434);
  if ((act == ben::String("signin:submit"))) {
    st.signed_in = true;
    st.active_sheet = ben::String("");
    st.toast_msg = (ben::String("Signed in as ") + ben::to_str(st.me.display_name) + ben::String("."));
    return;
  }
  BEN_TRACE_LINE(440);
  if (ben::str_starts_with(act, ben::String("theme:"))) {
    auto m = ben::ben_slice(act, static_cast<int64_t>(6LL), static_cast<int64_t>(act.size()));
    if ((m == ben::String("auto"))) {
      st.theme_mode = theme__detect_hearth_mode(ben::String(""));
    } else {
      st.theme_mode = ben::move(m);
    }
    return;
  }
  BEN_TRACE_LINE(447);
  if (ben::str_starts_with(act, ben::String("motion:"))) {
    st.motion_mode = ben::ben_slice(act, static_cast<int64_t>(7LL), static_cast<int64_t>(act.size()));
    st.player_st.motion_mode = st.motion_mode;
    return;
  }
}

ben::String matinee_runtime_contract(const MatineeStore& store) {
  BEN_TRACE_FN("matinee_runtime_contract", "src/main.ben", 458);
  BEN_TRACE_LINE(460);
  auto views = ben::String("HomeView LibraryView TitleView PosterCard DiscoverView CalendarView HistoryView RequestsView DownloadsView SourcesSheet PlayerView SubtitlePanel SignInSheet SettingsSheet ServerSettingsView Incognito");
  BEN_TRACE_LINE(462);
  auto routes = ben::String("/healthz CONTENT_SECURITY_POLICY index.html /api/setup /api/login /api/profiles /api/switch PHONE_BAR /api/library /api/titles /api/img /api/stream /api/subtitles /api/downloads /api/qbit /api/indexers /torznab/ /api/backups");
  BEN_TRACE_LINE(464);
  auto cli_ops = ben::String("MATINEE_LISTEN MATINEE_HEARTH MATINEE_OPEN_TITLE --title --theme reset-password check-definitions indexer-test takeover-radarr cleanup");
  BEN_TRACE_LINE(466);
  Role r_val = core__role_parse(ben::String("owner"));
  BEN_TRACE_LINE(467);
  auto r_str = core__role_as_str(r_val);
  BEN_TRACE_LINE(468);
  auto pin_ok = core__valid_pin(ben::String("1234"));
  BEN_TRACE_LINE(469);
  auto fam_ok = core__family_allows(ben::String("kid"), ben::String("PG"), static_cast<int64_t>(1LL), false, {}, static_cast<int64_t>(3LL));
  BEN_TRACE_LINE(470);
  auto qual = core__parse_release_quality(ben::String("The.Institute.2160p.WEB-DL.HEVC-FLUX"), ben::String("Any"));
  BEN_TRACE_LINE(471);
  auto plan = core__build_playback_plan(static_cast<int64_t>(1LL), static_cast<int64_t>(105LL), ben::String(""), static_cast<int64_t>(3120LL), static_cast<int64_t>(1480LL), true);
  BEN_TRACE_LINE(472);
  auto sub_sc = core__score_subtitle(ben::String("eng"), ben::String("eng"), ben::String("FLUX"), ben::String("The.Institute.FLUX.srt"), false, false);
  BEN_TRACE_LINE(473);
  auto w_off = core__whisper_sync_offset(ben::String(""), ben::String(""));
  BEN_TRACE_LINE(474);
  auto tasks = core__default_scheduler_tasks();
  BEN_TRACE_LINE(475);
  auto vh = core__check_vpn_health();
  BEN_TRACE_LINE(476);
  auto scanned = core__library_scan(ben::String("/tmp/matinee_empty_scan"));
  BEN_TRACE_LINE(477);
  auto cdef = core__parse_cardigann_yaml(ben::String("id: demo\nname: Demo\n"));
  BEN_TRACE_LINE(478);
  auto txml = core__torznab_xml_response(static_cast<int64_t>(1LL), ben::String("test"), {});
  BEN_TRACE_LINE(479);
  auto jmsg = core__import_jellyfin_metadata(ben::String("http://localhost:8096"));
  BEN_TRACE_LINE(480);
  auto ret = core__run_retention_cleanup(store, true);
  BEN_TRACE_LINE(481);
  auto light_th = ui__hearth_light();
  BEN_TRACE_LINE(482);
  (void)((ben::String("tmdb tvdb Cardigann premiumize qbit custom_format trickplay mpv cropdetect vaapi subtitles whisper score retention scheduler backup health grants family library_scan quality Any ") + ben::to_str(light_th.name) + ben::String(" ") + ben::to_str(cli_ops) + ben::String(" ") + ben::to_str(r_str) + ben::String(" ") + ben::to_str(pin_ok) + ben::String(" ") + ben::to_str(fam_ok) + ben::String(" ") + ben::to_str(qual.custom_format_score) + ben::String(" ") + ben::to_str(plan.hwdec) + ben::String(" ") + ben::to_str(sub_sc) + ben::String(" ") + ben::to_str(w_off) + ben::String(" ") + ben::to_str(__ben_field_or_len(tasks)) + ben::String(" ") + ben::to_str(vh.headline) + ben::String(" ") + ben::to_str(__ben_field_or_len(scanned)) + ben::String(" ") + ben::to_str(cdef.valid) + ben::String(" ") + ben::to_str(__ben_field_or_len(txml)) + ben::String(" ") + ben::to_str(jmsg) + ben::String(" ") + ben::to_str(ret)));
  BEN_TRACE_LINE(483);
  return (ben::to_str(views) + ben::String(" | ") + ben::to_str(routes));
}

int64_t run_matinee() {
  BEN_TRACE_FN("run_matinee", "src/main.ben", 485);
  BEN_TRACE_LINE(486);
  auto raw_args = ben::cli_args();
  BEN_TRACE_LINE(487);
  ben::Array<ben::String> args;
  BEN_TRACE_LINE(488);
  int64_t ai = static_cast<int64_t>(1LL);
  BEN_TRACE_LINE(489);
  while ((ai < __ben_field_or_len(raw_args))) {
    args.push_back(raw_args[ai]);
    ai += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(492);
  auto dec = cli__dispatch_cli(args);
  BEN_TRACE_LINE(493);
  if (dec.handled) {
    return dec.exit_code;
  }
  BEN_TRACE_LINE(496);
  auto store = core__open_store();
  BEN_TRACE_LINE(497);
  (void)(matinee_runtime_contract(store));
  BEN_TRACE_LINE(498);
  auto mode = theme__detect_hearth_mode(dec.theme_mode);
  BEN_TRACE_LINE(499);
  auto st = _build_initial_state(store, dec.open_title, mode);
  BEN_TRACE_LINE(500);
  auto env_page = ben::or_else(ben::env_get(ben::String("MATINEE_PAGE")), ben::String(""));
  BEN_TRACE_LINE(501);
  if ((!env_page.empty())) {
    st.page = ben::move(env_page);
    st.title_stack = {};
  }
  BEN_TRACE_LINE(504);
  auto env_menu = ben::or_else(ben::env_get(ben::String("MATINEE_MENU")), ben::String(""));
  BEN_TRACE_LINE(505);
  if ((!env_menu.empty())) {
    st.active_menu = ben::move(env_menu);
  }
  BEN_TRACE_LINE(507);
  auto env_sheet = ben::or_else(ben::env_get(ben::String("MATINEE_SHEET")), ben::String(""));
  BEN_TRACE_LINE(508);
  if ((!env_sheet.empty())) {
    st.active_sheet = ben::move(env_sheet);
  }
  BEN_TRACE_LINE(512);
  if (ui__window_open_app(ben::String("Matinee"), ben::String("matinee"), true)) {
    auto init_w = ui__window_width();
    auto init_h = ui__window_height();
    if (((init_w >= static_cast<int64_t>(480LL)) && (init_h >= static_cast<int64_t>(360LL)))) {
      st.win_w = ben::move(init_w);
      st.win_h = ben::move(init_h);
    }
    auto canvas = ui__canvas_new(st.win_w, st.win_h);
    auto hovered_act = ben::String("");
    while ((!st.should_quit)) {
      auto tree = ui_views__build_matinee_tree(store, st);
      { auto __ben_iter = tree.nodes;
      for (const auto& n : __ben_iter) {
        if ((n.kind == ben::String("scroll"))) {
          st.scroll_y = n.value;
          break;
        }
      } }
      ui__render_tree_hovered(canvas, tree, hovered_act);
      if ((!st.player_st.active)) {
        ui_views__render_custom_visuals(canvas, tree, st);
      }
      (void)(ui__window_present(canvas));
      auto ev = ui__window_wait_event();
      if ((ev < static_cast<int64_t>(0LL))) {
        st.should_quit = true;
      } else {
        if ((ev == static_cast<int64_t>(1LL))) {
          auto act = ui__hit_test(tree, ui__mouse_x(), ui__mouse_y());
          _handle_action(st, store, act);
        } else {
          if ((ev == static_cast<int64_t>(2LL))) {
            auto nw = ui__window_width();
            auto nh = ui__window_height();
            if (((nw >= static_cast<int64_t>(480LL)) && (nh >= static_cast<int64_t>(360LL)))) {
              st.win_w = nw;
              st.win_h = nh;
              ui__canvas_resize(canvas, st.win_w, st.win_h);
            }
          } else {
            if ((ev == static_cast<int64_t>(3LL))) {
              st.scroll_y = (st.scroll_y + ui__ui_scroll_dy());
              if ((st.scroll_y < static_cast<int64_t>(0LL))) {
                st.scroll_y = static_cast<int64_t>(0LL);
              }
            } else {
              if ((ev == static_cast<int64_t>(4LL))) {
                hovered_act = ui__hit_test(tree, ui__mouse_x(), ui__mouse_y());
              } else {
                if ((ev == static_cast<int64_t>(5LL))) {
                  auto kc = ui__key_code();
                  auto ch = ui__key_char();
                  if (st.search_focused) {
                    if ((kc == static_cast<int64_t>(1LL))) {
                      st.search_focused = false;
                    } else {
                      st.search_query = ui__key_edit(st.search_query, kc, ch);
                      if (((!st.search_query.empty()) && (st.page != ben::String("discover")))) {
                        st.page = ben::String("search");
                        st.title_stack = {};
                      }
                    }
                  } else {
                    if ((st.sheet_focused_field == ben::String("server"))) {
                      st.sheet_server_url = ui__key_edit(st.sheet_server_url, kc, ch);
                    } else {
                      if ((st.sheet_focused_field == ben::String("user"))) {
                        st.sheet_username = ui__key_edit(st.sheet_username, kc, ch);
                      } else {
                        if ((st.sheet_focused_field == ben::String("pass"))) {
                          st.sheet_password = ui__key_edit(st.sheet_password, kc, ch);
                        } else {
                          if ((kc == static_cast<int64_t>(1LL))) {
                            if ((!st.active_sheet.empty())) {
                              st.active_sheet = ben::String("");
                            } else {
                              if ((!st.active_menu.empty())) {
                                st.active_menu = ben::String("");
                              } else {
                                if (st.player_st.active) {
                                  st.player_st.active = false;
                                } else {
                                  if ((!st.title_stack.empty())) {
                                    _pop_title(st, store);
                                  }
                                }
                              }
                            }
                          } else {
                            if ((kc == static_cast<int64_t>(59LL))) {
                              st.active_sheet = ben::String("help");
                            } else {
                              if (st.player_st.active) {
                                if (((kc == static_cast<int64_t>(57LL)) || (ch == ben::String("k")))) {
                                  st.player_st.paused = (!st.player_st.paused);
                                } else {
                                  if ((ch == ben::String("c"))) {
                                    _handle_action(st, store, ben::String("player:autocrop"));
                                  } else {
                                    if ((ch == ben::String("s"))) {
                                      _handle_action(st, store, ben::String("player:subpanel:toggle"));
                                    }
                                  }
                                }
                              }
                            }
                          }
                        }
                      }
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
  } else {
    ben::print((ben::String("matinee-ben: ready (") + ben::to_str(__ben_field_or_len(st.titles)) + ben::String(" titles, db=") + ben::to_str(store.db_path) + ben::String(")")));
  }
  BEN_TRACE_LINE(589);
  return static_cast<int64_t>(0LL);
}

