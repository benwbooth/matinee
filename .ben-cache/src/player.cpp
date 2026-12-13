#include "ben_common.hpp"

PlayerState player__player_state_new() {
  BEN_TRACE_FN("player__player_state_new", "src/player.ben", 35);
  BEN_TRACE_LINE(36);
  return PlayerState{false, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), ben::String(""), ben::String(""), ben::String(""), false, static_cast<int64_t>(0LL), static_cast<int64_t>(3120LL), static_cast<int64_t>(85LL), false, false, false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(100LL), static_cast<int64_t>(100LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), ben::String("off"), fs__path_exists(ben::String("/dev/dri/renderD128")), ben::String("")};
}

ben::String player__launch_mpv_if_present(const ben::String& file_path, int64_t start_pos, bool auto_crop) {
  BEN_TRACE_FN("player__launch_mpv_if_present", "src/player.ben", 60);
  BEN_TRACE_LINE(61);
  if ((file_path.empty() || (!fs__path_exists(file_path)))) {
    return ben::String("In-app BenUI Player (stream ready)");
  }
  BEN_TRACE_LINE(63);
  auto r = process__run_cmd(ben::String("which"), [&]() { auto _v0 = ben::String("mpv"); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
  BEN_TRACE_LINE(64);
  if (((!static_cast<bool>(r)) || r.value_or(ben::String("")).trim().empty())) {
    return ben::String("In-app BenUI Player (mpv not installed)");
  }
  BEN_TRACE_LINE(66);
  ben::Array<ben::String> args = ben::make_arr_or_tup(ben::String("--hwdec=auto-safe"), (ben::String("--start=") + ben::to_str(start_pos)));
  BEN_TRACE_LINE(67);
  if (auto_crop) {
    args.push_back(ben::String("--vf=lavfi=[cropdetect=24:16:0]"));
  }
  BEN_TRACE_LINE(69);
  args.push_back(file_path);
  BEN_TRACE_LINE(70);
  (void)(ben::spawn_task([=]() mutable { (void)(ben::proc_exec(ben::String("mpv"), args));
return ben::Unit{};
}));
  BEN_TRACE_LINE(73);
  return (ben::String("Launched libmpv/mpv (") + ben::to_str(file_path) + ben::String(")"));
}

El player___sub_pill(const ben::String& lbl, bool active, const ben::String& action, const MatineeTheme& th) {
  BEN_TRACE_FN("player___sub_pill", "src/player.ben", 75);
  BEN_TRACE_LINE(76);
  auto bg = th.field;
  BEN_TRACE_LINE(77);
  auto fg = th.fg;
  BEN_TRACE_LINE(78);
  if (active) {
    bg = th.accent;
    fg = th.accent_text;
  }
  BEN_TRACE_LINE(81);
  return ui__Button(lbl, static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(12LL), static_cast<int64_t>(14LL), static_cast<int64_t>(12LL), active, active, true, true, bg, true, fg, action);
}

El player__build_subtitle_panel(const PlayerState& ps, const MatineeTheme& th) {
  BEN_TRACE_FN("player__build_subtitle_panel", "src/player.ben", 83);
  BEN_TRACE_LINE(84);
  auto sub_tracks = ben::make_arr_or_tup(ben::String("English · SRT"), ben::String("English (SDH/HI) · SRT"), ben::String("Spanish · SRT"), ben::String("Off"));
  BEN_TRACE_LINE(85);
  auto audio_tracks = ben::make_arr_or_tup(ben::String("English · EAC3 5.1"), ben::String("English · TrueHD Atmos"), ben::String("Commentary · AAC"));
  BEN_TRACE_LINE(87);
  ben::Array<El> sub_rows;
  BEN_TRACE_LINE(88);
  int64_t si = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(89);
  while ((si < __ben_field_or_len(sub_tracks))) {
    auto is_sel = (ps.sub_track_idx == si);
    auto row_bg = th.transparent;
    auto row_fg = th.fg_secondary;
    if (is_sel) {
      row_bg = th.selected_row;
      row_fg = th.fg;
    }
    sub_rows.push_back(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(8LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(8LL), true, row_bg, (ben::String("player:subtrack:") + ben::to_str(si)), [&]() { auto _v0 = ui__Label(sub_tracks[si], static_cast<int64_t>(12LL), is_sel, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), row_fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()));
    si += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(101);
  ben::Array<El> aud_rows;
  BEN_TRACE_LINE(102);
  int64_t ai = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(103);
  while ((ai < __ben_field_or_len(audio_tracks))) {
    auto is_sel = (ps.audio_track_idx == ai);
    auto row_bg = th.transparent;
    auto row_fg = th.fg_secondary;
    if (is_sel) {
      row_bg = th.selected_row;
      row_fg = th.fg;
    }
    aud_rows.push_back(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(8LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(8LL), true, row_bg, (ben::String("player:audiotrack:") + ben::to_str(ai)), [&]() { auto _v0 = ui__Label(audio_tracks[ai], static_cast<int64_t>(12LL), is_sel, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), row_fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()));
    ai += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(115);
  auto sign = ben::String("+");
  BEN_TRACE_LINE(116);
  if ((ps.sub_delay_tenths < static_cast<int64_t>(0LL))) {
    sign = ben::String("-");
  }
  BEN_TRACE_LINE(118);
  auto abs_d = ps.sub_delay_tenths;
  BEN_TRACE_LINE(119);
  if ((abs_d < static_cast<int64_t>(0LL))) {
    abs_d = (static_cast<int64_t>(0LL) - abs_d);
  }
  BEN_TRACE_LINE(121);
  auto delay_str = (ben::to_str(sign) + ben::to_str((abs_d / static_cast<int64_t>(10LL))) + ben::String(".") + ben::to_str((abs_d % static_cast<int64_t>(10LL))) + ben::String(" s"));
  BEN_TRACE_LINE(123);
  return ui__Card(static_cast<int64_t>(16LL), static_cast<int64_t>(10LL), static_cast<int64_t>(360LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), th.glass, th.glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Audio & Subtitles"), static_cast<int64_t>(15LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Button(ben::String("✕"), static_cast<int64_t>(26LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(13LL), static_cast<int64_t>(12LL), true, false, true, true, th.field, true, th.fg, ben::String("player:subpanel:toggle")))), ui__Label(ben::String("SUBTITLES"), static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, sub_rows), ui__Divider(), ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::String("Timing (") + ben::to_str(delay_str) + ben::String(")")), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), player___sub_pill(ben::String("-0.5s"), false, ben::String("player:subdelay:-5"), th), player___sub_pill(ben::String("+0.5s"), false, ben::String("player:subdelay:5"), th), player___sub_pill(ben::String("Whisper Sync"), true, ben::String("player:subsync"), th))), ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::String("Size (") + ben::to_str(ps.sub_scale_pct) + ben::String("%)")), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), player___sub_pill(ben::String("Smaller"), false, ben::String("player:subscale:-10"), th), player___sub_pill(ben::String("Larger"), false, ben::String("player:subscale:10"), th))), ui__Divider(), ui__Label(ben::String("AUDIO"), static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, aud_rows)));
}

El player__build_player_view(const PlayerState& ps, int64_t win_w, int64_t win_h, const MatineeTheme& th) {
  BEN_TRACE_FN("player__build_player_view", "src/player.ben", 147);
  BEN_TRACE_LINE(148);
  int64_t pct = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(149);
  if ((ps.duration > static_cast<int64_t>(0LL))) {
    pct = ((ps.position * static_cast<int64_t>(100LL)) / ps.duration);
  }
  BEN_TRACE_LINE(151);
  auto pos_str = theme__fmt_clock(ps.position);
  BEN_TRACE_LINE(152);
  auto dur_str = theme__fmt_clock(ps.duration);
  BEN_TRACE_LINE(153);
  auto play_lbl = ben::String("⏸ Pause");
  BEN_TRACE_LINE(154);
  if (ps.paused) {
    play_lbl = ben::String("▶ Play");
  }
  BEN_TRACE_LINE(156);
  auto crop_lbl = ben::String("Auto Crop: Off");
  BEN_TRACE_LINE(157);
  if (ps.auto_crop) {
    crop_lbl = ben::String("Auto Crop: On");
  }
  BEN_TRACE_LINE(159);
  auto hw_badge = ben::String("Software");
  BEN_TRACE_LINE(160);
  if (ps.vaapi_active) {
    hw_badge = ben::String("VAAPI · libmpv");
  }
  BEN_TRACE_LINE(163);
  ben::Array<El> mid_kids = [&]() { auto _v0 = ui__Column(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(10LL), static_cast<int64_t>(520LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), ui__rgba(static_cast<int64_t>(18LL), static_cast<int64_t>(18LL), static_cast<int64_t>(24LL), static_cast<int64_t>(235LL)), th.glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::String("NOW PLAYING  ·  ") + ben::to_str(hw_badge)), static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.blue, ben::String("")), ui__Label(ps.title_name, static_cast<int64_t>(22LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.fg, ben::String("")), ui__Label(ps.subtitle_line, static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.fg_secondary, ben::String("")), ui__Label(ps.status_note, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.good, ben::String("")))), ui__Spacer(static_cast<int64_t>(1LL)))), ui__Spacer(static_cast<int64_t>(1LL)))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(179);
  if (ps.sub_panel_open) {
    mid_kids.push_back(player__build_subtitle_panel(ps, th));
  }
  BEN_TRACE_LINE(182);
  ben::Array<El> root_kids = ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(14LL), static_cast<int64_t>(56LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), true, ui__rgba(static_cast<int64_t>(10LL), static_cast<int64_t>(10LL), static_cast<int64_t>(14LL), static_cast<int64_t>(230LL)), ben::String(""), ben::make_arr_or_tup(ui__Button(ben::String("← Back"), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(14LL), static_cast<int64_t>(15LL), static_cast<int64_t>(13LL), true, false, true, true, th.field, true, th.fg, ben::String("player:close")), ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(ps.title_name, static_cast<int64_t>(15LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ps.subtitle_line, static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))), ui__Button(ben::String("Skip Intro"), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(12LL), static_cast<int64_t>(14LL), static_cast<int64_t>(12LL), true, false, true, true, th.field, true, th.fg, ben::String("player:skip_intro")), ui__ChromeButtons())), ui__Row(static_cast<int64_t>(16LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), mid_kids), ui__Column(static_cast<int64_t>(8LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), true, ui__rgba(static_cast<int64_t>(12LL), static_cast<int64_t>(12LL), static_cast<int64_t>(16LL), static_cast<int64_t>(240LL)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(pos_str, static_cast<int64_t>(12LL), false, true, static_cast<int64_t>(56LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, [&]() { auto _v0 = ui__Progress(pct, static_cast<int64_t>(8LL)); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ui__Label(dur_str, static_cast<int64_t>(12LL), false, true, static_cast<int64_t>(56LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")))), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Button(ben::String("-10s"), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(12LL), static_cast<int64_t>(15LL), static_cast<int64_t>(12LL), true, false, true, true, th.field, true, th.fg, ben::String("player:seek:-10")), ui__Button(play_lbl, static_cast<int64_t>(0LL), static_cast<int64_t>(32LL), static_cast<int64_t>(18LL), static_cast<int64_t>(16LL), static_cast<int64_t>(13LL), true, true, true, true, th.accent, true, th.accent_text, ben::String("player:toggle_pause")), ui__Button(ben::String("+10s"), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(12LL), static_cast<int64_t>(15LL), static_cast<int64_t>(12LL), true, false, true, true, th.field, true, th.fg, ben::String("player:seek:10")), ui__Spacer(static_cast<int64_t>(1LL)), player___sub_pill(crop_lbl, ps.auto_crop, ben::String("player:autocrop"), th), player___sub_pill(ben::String("Subtitles"), ps.sub_panel_open, ben::String("player:subpanel:toggle"), th), player___sub_pill(ben::String("Audio"), false, ben::String("player:audiotrack:next"), th), player___sub_pill(ben::String("Keys"), ps.key_guide_open, ben::String("player:keyguide"), th))))));
  BEN_TRACE_LINE(215);
  return ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), win_w, win_h, static_cast<int64_t>(0LL), true, ui__rgb(static_cast<int64_t>(6LL), static_cast<int64_t>(6LL), static_cast<int64_t>(9LL)), root_kids);
}

