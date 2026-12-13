#include "ben_common.hpp"

ben::String ui_views___page_title(const ben::String& page) {
  BEN_TRACE_FN("ui_views___page_title", "src/ui_views.ben", 74);
  BEN_TRACE_LINE(75);
  if ((page == ben::String("home"))) {
    return ben::String("Home");
  }
  BEN_TRACE_LINE(77);
  if ((page == ben::String("discover"))) {
    return ben::String("Discover");
  }
  BEN_TRACE_LINE(79);
  if ((page == ben::String("movies"))) {
    return ben::String("Movies");
  }
  BEN_TRACE_LINE(81);
  if ((page == ben::String("shows"))) {
    return ben::String("Shows");
  }
  BEN_TRACE_LINE(83);
  if ((page == ben::String("sports"))) {
    return ben::String("Sports");
  }
  BEN_TRACE_LINE(85);
  if ((page == ben::String("search"))) {
    return ben::String("Search");
  }
  BEN_TRACE_LINE(87);
  if ((page == ben::String("calendar"))) {
    return ben::String("Calendar");
  }
  BEN_TRACE_LINE(89);
  if ((page == ben::String("history"))) {
    return ben::String("History");
  }
  BEN_TRACE_LINE(91);
  if ((page == ben::String("requests"))) {
    return ben::String("Requests");
  }
  BEN_TRACE_LINE(93);
  if ((page == ben::String("downloads"))) {
    return ben::String("Downloads");
  }
  BEN_TRACE_LINE(95);
  if ((page == ben::String("server"))) {
    return ben::String("Server Settings");
  }
  BEN_TRACE_LINE(97);
  return ben::String("Matinee");
}

El ui_views___segmented(const ben::Array<ben::String>& labels, const ben::Array<ben::String>& actions, int64_t current_idx, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___segmented", "src/ui_views.ben", 99);
  BEN_TRACE_LINE(100);
  ben::Array<El> btns;
  BEN_TRACE_LINE(101);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(102);
  while ((i < __ben_field_or_len(labels))) {
    auto is_cur = (i == current_idx);
    auto bg = th.transparent;
    auto fg = th.fg_secondary;
    if (is_cur) {
      if (th.dark) {
        bg = ui__rgba(static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(46LL));
      } else {
        bg = ui__rgb(static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL));
      }
      fg = th.fg;
    }
    btns.push_back(ui__Button(labels[i], static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(14LL), static_cast<int64_t>(14LL), static_cast<int64_t>(12LL), is_cur, false, true, true, bg, true, fg, actions[i]));
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(114);
  return ui__Row(static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), true, th.field, ben::String(""), btns);
}

El ui_views___pill_btn(const ben::String& label, const ben::String& action, bool primary, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___pill_btn", "src/ui_views.ben", 116);
  BEN_TRACE_LINE(117);
  auto bg = ui__rgb(static_cast<int64_t>(48LL), static_cast<int64_t>(50LL), static_cast<int64_t>(58LL));
  BEN_TRACE_LINE(118);
  auto fg = th.fg;
  BEN_TRACE_LINE(119);
  if ((!th.dark)) {
    bg = ui__rgb(static_cast<int64_t>(224LL), static_cast<int64_t>(226LL), static_cast<int64_t>(234LL));
  }
  BEN_TRACE_LINE(121);
  if (primary) {
    bg = th.accent;
    fg = th.accent_text;
  }
  BEN_TRACE_LINE(124);
  return ui__Button(label, static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(16LL), static_cast<int64_t>(15LL), static_cast<int64_t>(12LL), true, primary, true, true, bg, true, fg, action);
}

El ui_views___sidebar_item(const ben::String& label, const ben::String& icon_name, const ben::String& action, bool selected, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___sidebar_item", "src/ui_views.ben", 126);
  BEN_TRACE_LINE(127);
  auto bg = th.transparent;
  BEN_TRACE_LINE(128);
  auto fg = th.fg;
  BEN_TRACE_LINE(129);
  if (selected) {
    bg = th.selected_row;
  }
  BEN_TRACE_LINE(131);
  return ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(6LL), static_cast<int64_t>(29LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(7LL), true, bg, action, ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, (ben::String("ico:") + ben::to_str(icon_name) + ben::String(":s:") + ben::to_str(action)), {}), ui__Label(label, static_cast<int64_t>(13LL), selected, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), fg, ben::String(""))));
}

El ui_views___sidebar(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___sidebar", "src/ui_views.ben", 136);
  BEN_TRACE_LINE(137);
  ben::Array<El> lib_items = ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}), ui__Label(ben::String("Library"), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(29LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui_views___sidebar_item(ben::String("Home"), ben::String("go-home"), ben::String("nav:home"), ((st.page == ben::String("home")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("Discover"), ben::String("discover"), ben::String("nav:discover"), ((st.page == ben::String("discover")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("Movies"), ben::String("movies"), ben::String("nav:movies"), ((st.page == ben::String("movies")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("Shows"), ben::String("shows"), ben::String("nav:shows"), ((st.page == ben::String("shows")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("Sports"), ben::String("sports"), ben::String("nav:sports"), ((st.page == ben::String("sports")) && st.title_stack.empty()), th), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}), ui__Label(ben::String("Activity"), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(29LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui_views___sidebar_item(ben::String("Calendar"), ben::String("calendar"), ben::String("nav:calendar"), ((st.page == ben::String("calendar")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("History"), ben::String("history"), ben::String("nav:history"), ((st.page == ben::String("history")) && st.title_stack.empty()), th), ui_views___sidebar_item(ben::String("Requests"), ben::String("requests"), ben::String("nav:requests"), ((st.page == ben::String("requests")) && st.title_stack.empty()), th));
  BEN_TRACE_LINE(151);
  if ((st.me.role == ben::String("owner"))) {
    lib_items.push_back(ui_views___sidebar_item(ben::String("Downloads"), ben::String("downloads"), ben::String("nav:downloads"), ((st.page == ben::String("downloads")) && st.title_stack.empty()), th));
    lib_items.push_back(ui_views___sidebar_item(ben::String("Server Settings"), ben::String("settings"), ben::String("nav:server"), ((st.page == ben::String("server")) && st.title_stack.empty()), th));
  }
  BEN_TRACE_LINE(155);
  auto role_lbl = ben::String("Adult");
  BEN_TRACE_LINE(156);
  auto role_fg = th.fg_tertiary;
  BEN_TRACE_LINE(157);
  if (st.me.private_mode) {
    role_lbl = ben::String("Incognito");
    role_fg = ui__rgb(static_cast<int64_t>(255LL), static_cast<int64_t>(179LL), static_cast<int64_t>(189LL));
  } else {
    if ((st.me.role == ben::String("owner"))) {
      role_lbl = ben::String("Owner");
    } else {
      if ((st.me.role == ben::String("kid"))) {
        role_lbl = ben::String("Kid");
      } else {
        if ((st.me.role == ben::String("guest"))) {
          role_lbl = ben::String("Guest");
        }
      }
    }
  }
  BEN_TRACE_LINE(167);
  auto initial = ben::String("D");
  BEN_TRACE_LINE(168);
  if ((!st.me.display_name.empty())) {
    initial = ben::ben_slice(st.me.display_name, static_cast<int64_t>(0LL), static_cast<int64_t>(1LL)).to_upper();
  }
  BEN_TRACE_LINE(171);
  auto acct_bg = th.transparent;
  BEN_TRACE_LINE(172);
  if ((st.active_menu == ben::String("account"))) {
    acct_bg = th.pressed;
  }
  BEN_TRACE_LINE(175);
  auto account_btn = ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(8LL), static_cast<int64_t>(46LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(8LL), true, acct_bg, ben::String("menu:account"), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), true, th.accent, (ben::String("avatar:") + ben::to_str(initial)), [&]() { auto _v0 = ui__Label(initial, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(28LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.accent_text, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()), ui__Column(static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(st.me.display_name, static_cast<int64_t>(13LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(role_lbl, static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(15LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), role_fg, ben::String(""))))));
  BEN_TRACE_LINE(185);
  auto col_kids = ben::move(lib_items);
  BEN_TRACE_LINE(186);
  col_kids.push_back(ui__Spacer(static_cast<int64_t>(1LL)));
  BEN_TRACE_LINE(187);
  col_kids.push_back(ben::move(account_btn));
  BEN_TRACE_LINE(189);
  return ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(214LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), true, th.sidebar, col_kids), ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), true, th.separator, {})));
}

El ui_views___toolbar(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___toolbar", "src/ui_views.ben", 194);
  BEN_TRACE_LINE(195);
  auto has_back = (!st.title_stack.empty());
  BEN_TRACE_LINE(196);
  auto back_fg = th.fg_disabled;
  BEN_TRACE_LINE(197);
  if (has_back) {
    back_fg = th.fg;
  }
  BEN_TRACE_LINE(199);
  auto search_ph = ben::String("Search the library");
  BEN_TRACE_LINE(200);
  if ((st.page == ben::String("discover"))) {
    search_ph = ben::String("Search every movie and show");
  }
  BEN_TRACE_LINE(202);
  auto hdr_title = ui_views___page_title(st.page);
  BEN_TRACE_LINE(203);
  if ((has_back && (st.open_title_card.id > static_cast<int64_t>(0LL)))) {
    hdr_title = st.open_title_card.title;
  }
  BEN_TRACE_LINE(206);
  ben::Array<El> right_kids;
  BEN_TRACE_LINE(207);
  if (st.me.private_mode) {
    right_kids.push_back(ui__Button(ben::String("Incognito"), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(10LL), static_cast<int64_t>(14LL), static_cast<int64_t>(11LL), true, false, true, true, ui__rgb(static_cast<int64_t>(91LL), static_cast<int64_t>(18LL), static_cast<int64_t>(34LL)), true, ui__rgb(static_cast<int64_t>(255LL), static_cast<int64_t>(170LL), static_cast<int64_t>(182LL)), ben::String("account:incognito")));
  }
  BEN_TRACE_LINE(209);
  right_kids.push_back(ui__TextField(st.search_query, search_ph, st.search_focused, static_cast<int64_t>(248LL), ben::String("focus:search"), ben::String(""), static_cast<int64_t>(0LL)));
  BEN_TRACE_LINE(210);
  right_kids.push_back(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(32LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), true, th.transparent, ben::String("ico:menu:menu:app"), {}));
  BEN_TRACE_LINE(211);
  right_kids.push_back(ui__ChromeButtons());
  BEN_TRACE_LINE(213);
  auto sb_bg = th.transparent;
  BEN_TRACE_LINE(214);
  if (st.sidebar_shown) {
    sb_bg = th.field;
  }
  BEN_TRACE_LINE(217);
  return ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(58LL), static_cast<int64_t>(0LL), true, th.toolbar, ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(10LL), static_cast<int64_t>(57LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String("window:drag"), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(32LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(8LL), true, sb_bg, ben::String("ico:sidebar:toggle:sidebar"), {}), ui__Button(ben::String("‹"), static_cast<int64_t>(28LL), static_cast<int64_t>(30LL), static_cast<int64_t>(0LL), static_cast<int64_t>(8LL), static_cast<int64_t>(18LL), true, false, has_back, true, th.transparent, true, back_fg, ben::String("nav:back")), ui__Label(hdr_title, static_cast<int64_t>(16LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), right_kids))), ui__Divider()));
}

El ui_views___poster_card(const TitleCard& t, int64_t card_w, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___poster_card", "src/ui_views.ben", 228);
  BEN_TRACE_LINE(229);
  auto poster_h = ((card_w * static_cast<int64_t>(3LL)) / static_cast<int64_t>(2LL));
  BEN_TRACE_LINE(230);
  auto sub = ben::to_str(t.year);
  BEN_TRACE_LINE(231);
  if ((!t.subtitle.empty())) {
    sub = t.subtitle;
  }
  BEN_TRACE_LINE(233);
  return ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), card_w, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Card(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), card_w, poster_h, static_cast<int64_t>(0LL), static_cast<int64_t>(9LL), th.card, th.separator, (ben::String("open:poster:") + ben::to_str(t.id)), {}), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}), ui__Label(t.title, static_cast<int64_t>(12LL), true, false, card_w, static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(sub, static_cast<int64_t>(11LL), false, false, card_w, static_cast<int64_t>(15LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String(""))));
}

El ui_views___poster_row(const ben::String& title_txt, const ben::Array<TitleCard>& items, bool show_arrow, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___poster_row", "src/ui_views.ben", 240);
  BEN_TRACE_LINE(241);
  ben::Array<El> cards;
  BEN_TRACE_LINE(242);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(243);
  while (((i < __ben_field_or_len(items)) && (i < static_cast<int64_t>(7LL)))) {
    cards.push_back(ui_views___poster_card(items[i], static_cast<int64_t>(149LL), th));
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(246);
  ben::Array<El> hdr_kids = [&]() { auto _v0 = ui__Label(title_txt, static_cast<int64_t>(16LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(21LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(249);
  if (show_arrow) {
    hdr_kids.push_back(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String("rowarrow:movies"), {}));
  }
  BEN_TRACE_LINE(251);
  return ui__Column(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(21LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), hdr_kids), ui__Row(static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), cards)));
}

El ui_views___build_home_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_home_view", "src/ui_views.ben", 258);
  BEN_TRACE_LINE(259);
  auto featured = TitleCard{static_cast<int64_t>(1LL), ben::String("series"), ben::String("The Institute"), ben::String("S02E05 · The Scraper"), static_cast<int64_t>(2025LL), ben::String("TV-MA"), ben::String("6.7"), ben::String(""), ben::String(""), static_cast<int64_t>(3120LL), static_cast<int64_t>(1480LL), static_cast<int64_t>(0LL), true, true, false, ben::String(""), ben::String(""), static_cast<int64_t>(241259LL), static_cast<int64_t>(442100LL), ben::String(""), static_cast<int64_t>(24LL), static_cast<int64_t>(58LL), static_cast<int64_t>(52LL)};
  BEN_TRACE_LINE(266);
  ben::Array<TitleCard> cont;
  BEN_TRACE_LINE(267);
  ben::Array<TitleCard> recent;
  BEN_TRACE_LINE(268);
  { auto __ben_iter = st.titles;
  for (const auto& t : __ben_iter) {
    if ((t.position > static_cast<int64_t>(0LL))) {
      cont.push_back(t);
    }
    recent.push_back(t);
  } }
  BEN_TRACE_LINE(272);
  if ((__ben_field_or_len(cont) > static_cast<int64_t>(0LL))) {
    featured = ben::get_idx<0>(cont);
  } else {
    if ((__ben_field_or_len(recent) > static_cast<int64_t>(0LL))) {
      featured = ben::get_idx<0>(recent);
    }
  }
  BEN_TRACE_LINE(277);
  auto meta_line = (ben::to_str(featured.subtitle) + ben::String("  ·  ") + ben::to_str(featured.year) + ben::String("  ·  ") + ben::to_str(featured.certification) + ben::String("  ·  ★ ") + ben::to_str(featured.rating));
  BEN_TRACE_LINE(278);
  auto play_lbl = ben::String("▶  Play");
  BEN_TRACE_LINE(279);
  if ((featured.position > static_cast<int64_t>(0LL))) {
    play_lbl = ben::String("▶  Resume");
  }
  BEN_TRACE_LINE(282);
  auto hero_bg = th.card;
  BEN_TRACE_LINE(283);
  if (th.dark) {
    hero_bg = ui__rgb(static_cast<int64_t>(10LL), static_cast<int64_t>(10LL), static_cast<int64_t>(15LL));
  }
  BEN_TRACE_LINE(286);
  auto hero = ui__Card(static_cast<int64_t>(36LL), static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(444LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), hero_bg, th.separator, (ben::String("hero:banner:") + ben::to_str(featured.id)), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui__Label(ben::String("CONTINUE WATCHING"), static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.blue, ben::String("")), ui__Label(featured.title, static_cast<int64_t>(36LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(46LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(meta_line, static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui_views___pill_btn(play_lbl, (ben::String("play:title:") + ben::to_str(featured.id)), true, th), ui_views___pill_btn(ben::String("More Info"), (ben::String("open:title:") + ben::to_str(featured.id)), false, th))), ui__Spacer(static_cast<int64_t>(1LL))));
  BEN_TRACE_LINE(298);
  auto cw_items = ben::move(cont);
  BEN_TRACE_LINE(299);
  if ((__ben_field_or_len(cw_items) < static_cast<int64_t>(7LL))) {
    { auto __ben_iter = recent;
    for (const auto& t : __ben_iter) {
      if (((t.position == static_cast<int64_t>(0LL)) && (__ben_field_or_len(cw_items) < static_cast<int64_t>(7LL)))) {
        cw_items.push_back(t);
      }
    } }
  }
  BEN_TRACE_LINE(304);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, {}), ui__Column(static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ben::move(hero), ui_views___poster_row(ben::String("Continue watching"), cw_items, true, th), ui_views___poster_row(ben::String("Recently added"), recent, false, th))), ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, {})))));
}

El ui_views___build_library_view(const MatineeStore& store, const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_library_view", "src/ui_views.ben", 319);
  BEN_TRACE_LINE(320);
  auto kind_f = ben::String("");
  BEN_TRACE_LINE(321);
  if ((st.page == ben::String("movies"))) {
    kind_f = ben::String("movie");
  } else {
    if ((st.page == ben::String("shows"))) {
      kind_f = ben::String("series");
    } else {
      if ((st.page == ben::String("sports"))) {
        kind_f = ben::String("sports");
      }
    }
  }
  BEN_TRACE_LINE(328);
  auto items = core__list_titles(store, kind_f, st.search_query, st.lib_on_disk, st.lib_sort);
  BEN_TRACE_LINE(329);
  auto sort_lbls = ben::make_arr_or_tup(ben::String("A–Z"), ben::String("Added"), ben::String("Year"), ben::String("Rating"));
  BEN_TRACE_LINE(330);
  auto sort_acts = ben::make_arr_or_tup(ben::String("lib:sort:title"), ben::String("lib:sort:added"), ben::String("lib:sort:year"), ben::String("lib:sort:rating"));
  BEN_TRACE_LINE(331);
  auto sort_vals = ben::make_arr_or_tup(ben::String("title"), ben::String("added"), ben::String("year"), ben::String("rating"));
  BEN_TRACE_LINE(332);
  if ((kind_f != ben::String("movie"))) {
    sort_lbls = ben::make_arr_or_tup(ben::String("A–Z"), ben::String("Added"), ben::String("New Episode"), ben::String("Year"), ben::String("Rating"));
    sort_acts = ben::make_arr_or_tup(ben::String("lib:sort:title"), ben::String("lib:sort:added"), ben::String("lib:sort:episode"), ben::String("lib:sort:year"), ben::String("lib:sort:rating"));
    sort_vals = ben::make_arr_or_tup(ben::String("title"), ben::String("added"), ben::String("episode"), ben::String("year"), ben::String("rating"));
  }
  BEN_TRACE_LINE(337);
  int64_t cur_idx = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(338);
  int64_t si = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(339);
  while ((si < __ben_field_or_len(sort_vals))) {
    if ((sort_vals[si] == st.lib_sort)) {
      cur_idx = si;
    }
    si += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(344);
  auto cnt_str = (ben::to_str(__ben_field_or_len(items)) + ben::String(" titles"));
  BEN_TRACE_LINE(345);
  if ((__ben_field_or_len(items) == static_cast<int64_t>(1LL))) {
    cnt_str = ben::String("1 title");
  }
  BEN_TRACE_LINE(348);
  auto bar = ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(cnt_str, static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(84LL), static_cast<int64_t>(22LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui_views___segmented(sort_lbls, sort_acts, cur_idx, th), ui__Switch(ben::String("On the drive only"), st.lib_on_disk, static_cast<int64_t>(180LL), ben::String("lib:toggle_ondisk")), ui__Spacer(static_cast<int64_t>(1LL))));
  BEN_TRACE_LINE(355);
  ben::Array<El> grid_cards;
  BEN_TRACE_LINE(356);
  { auto __ben_iter = items;
  for (const auto& t : __ben_iter) {
    grid_cards.push_back(ui_views___poster_card(t, static_cast<int64_t>(156LL), th));
  } }
  BEN_TRACE_LINE(359);
  ben::Array<El> body = [&]() { auto _v0 = ben::move(bar); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(360);
  if (grid_cards.empty()) {
    body.push_back(ui__Label(ben::String("No titles match this view."), static_cast<int64_t>(15LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(40LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")));
  } else {
    body.push_back(ui__Flow(static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), grid_cards));
  }
  BEN_TRACE_LINE(365);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(18LL), static_cast<int64_t>(1LL), body);
}

El ui_views___build_title_view(const MatineeStore& store, const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_title_view", "src/ui_views.ben", 369);
  BEN_TRACE_LINE(370);
  auto t = st.open_title_card;
  BEN_TRACE_LINE(371);
  auto eps = st.open_episodes;
  BEN_TRACE_LINE(372);
  auto sources = st.sources_list;
  BEN_TRACE_LINE(374);
  auto play_lbl = ben::String("▶  Play");
  BEN_TRACE_LINE(375);
  if ((t.position > static_cast<int64_t>(0LL))) {
    play_lbl = ben::String("▶  Resume");
  }
  BEN_TRACE_LINE(377);
  auto watch_lbl = ben::String("Mark Watched");
  BEN_TRACE_LINE(378);
  if ((t.watched > static_cast<int64_t>(0LL))) {
    watch_lbl = ben::String("Watched ✓");
  }
  BEN_TRACE_LINE(381);
  auto hdr_card = ui__Card(static_cast<int64_t>(28LL), static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), th.card, th.separator, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(t.year) + ben::String("  ·  ") + ben::to_str(t.certification) + ben::String("  ·  ★ ") + ben::to_str(t.rating) + ben::String("  ·  ") + ben::to_str(t.genres)), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.blue, ben::String("")), ui__Label(t.title, static_cast<int64_t>(28LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__WrapLabel(t.overview, static_cast<int64_t>(13LL), false, th.fg_secondary), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(38LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui_views___pill_btn(play_lbl, (ben::String("play:title:") + ben::to_str(t.id)), true, th), ui_views___pill_btn(ben::String("Sources"), (ben::String("sheet:sources:") + ben::to_str(t.id)), false, th), ui_views___pill_btn(watch_lbl, (ben::String("title:toggle_watched:") + ben::to_str(t.id)), false, th)))));
  BEN_TRACE_LINE(392);
  ben::Array<El> ep_cards;
  BEN_TRACE_LINE(393);
  if ((!eps.empty())) {
    { auto __ben_iter = eps;
    for (const auto& ep : __ben_iter) {
      auto code = theme__episode_code(ep.season, ep.number);
      auto st_txt = ben::String("On the drive");
      auto st_fg = th.good;
      if ((!ep.present)) {
        st_txt = ben::String("Upcoming");
        st_fg = th.fg_tertiary;
      } else {
        if (ep.played) {
          st_txt = ben::String("Watched");
          st_fg = th.fg_secondary;
        }
      }
      ep_cards.push_back(ui__Card(static_cast<int64_t>(12LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), th.card, th.separator, (ben::String("play:ep:") + ben::to_str(ep.id)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(22LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(code) + ben::String("  ·  ") + ben::to_str(ep.name)), static_cast<int64_t>(13LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(st_txt, static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(90LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), st_fg, ben::String("")))), ui__WrapLabel(ep.overview, static_cast<int64_t>(12LL), false, th.fg_secondary))));
    } }
  }
  BEN_TRACE_LINE(412);
  ben::Array<El> stream_cards = ben::make_arr_or_tup(ui__Label(ben::String("StreamsPanel"), static_cast<int64_t>(15LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(22LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ben::String("Instant debrid & torrent releases"), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")));
  BEN_TRACE_LINE(416);
  { auto __ben_iter = sources;
  for (const auto& s : __ben_iter) {
    auto badge = (ben::String("Torrent · S") + ben::to_str(s.seeders));
    auto b_fg = th.fg_secondary;
    if (s.cached) {
      badge = ben::String("⚡ Instant · Premiumize");
      b_fg = th.good;
    }
    auto res_str = ((s.resolution >= static_cast<int64_t>(2160LL)) ? (ben::String("4K")) : ((ben::to_str(s.resolution) + ben::String("p"))));
    auto sz_str = theme__fmt_size(s.size_bytes);
    stream_cards.push_back(ui__Card(static_cast<int64_t>(12LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), th.card, th.separator, (ben::String("play:source:") + ben::to_str(s.id)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(res_str) + ben::String(" · ") + ben::to_str(s.source) + ben::String(" · ") + ben::to_str(s.codec) + ben::String(" · ") + ben::to_str(s.audio)), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(sz_str, static_cast<int64_t>(11LL), false, true, static_cast<int64_t>(70LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")))), ui__Label(badge, static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), b_fg, ben::String("")), ui__Label(s.title, static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_tertiary, ben::String("")))));
  } }
  BEN_TRACE_LINE(433);
  ben::Array<El> left_items = ben::move(ep_cards);
  BEN_TRACE_LINE(434);
  if (left_items.empty()) {
    left_items = [&]() { auto _v0 = ui__Label((ben::String("Direct Play ready (") + ben::to_str(theme__fmt_clock(t.runtime)) + ben::String(")")), static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  }
  BEN_TRACE_LINE(436);
  auto left_col = ui__Column(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, left_items);
  BEN_TRACE_LINE(437);
  auto right_col = ui__Column(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(360LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, stream_cards);
  BEN_TRACE_LINE(439);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), ben::make_arr_or_tup(ben::move(hdr_card), ui__Row(static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ben::move(left_col), ben::move(right_col)))));
}

El ui_views___build_discover_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_discover_view", "src/ui_views.ben", 446);
  BEN_TRACE_LINE(447);
  auto genres = ben::make_arr_or_tup(ben::String("All"), ben::String("Sci-Fi"), ben::String("Thriller"), ben::String("Crime"), ben::String("Documentary"), ben::String("Comedy"), ben::String("Action"), ben::String("Horror"), ben::String("Animation"));
  BEN_TRACE_LINE(448);
  ben::Array<El> g_pills;
  BEN_TRACE_LINE(449);
  { auto __ben_iter = genres;
  for (const auto& g : __ben_iter) {
    auto is_on = (((g == ben::String("All")) && st.disc_genre.empty()) || (g == st.disc_genre));
    auto bg = th.field;
    auto fg = th.fg_secondary;
    if (is_on) {
      bg = th.accent;
      fg = th.accent_text;
    }
    g_pills.push_back(ui__Button(g, static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(12LL), static_cast<int64_t>(14LL), static_cast<int64_t>(12LL), is_on, false, true, true, bg, true, fg, (ben::String("disc:genre:") + ben::to_str(g))));
  } }
  BEN_TRACE_LINE(458);
  auto filters = ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(32LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Switch(ben::String("Released only"), st.disc_released_only, static_cast<int64_t>(140LL), ben::String("disc:toggle_released")), ui__Switch(ben::String("On video only"), st.disc_video_only, static_cast<int64_t>(145LL), ben::String("disc:toggle_video")), ui__Spacer(static_cast<int64_t>(1LL))));
  BEN_TRACE_LINE(464);
  ben::Array<TitleCard> filtered;
  BEN_TRACE_LINE(465);
  { auto __ben_iter = st.titles;
  for (const auto& t : __ben_iter) {
    if ((st.disc_genre.empty() || ben::contains_any(t.genres.to_lower(), st.disc_genre.to_lower()))) {
      filtered.push_back(t);
    }
  } }
  BEN_TRACE_LINE(469);
  ben::Array<El> cards;
  BEN_TRACE_LINE(470);
  { auto __ben_iter = filtered;
  for (const auto& t : __ben_iter) {
    cards.push_back(ui_views___poster_card(t, static_cast<int64_t>(152LL), th));
  } }
  BEN_TRACE_LINE(473);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(18LL), static_cast<int64_t>(1LL), ben::make_arr_or_tup(ben::move(filters), ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), g_pills), ui__Label(ben::String("Trending & Popular"), static_cast<int64_t>(16LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Flow(static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), cards)));
}

Color ui_views___cal_status_color(const ben::String& status, bool live, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___cal_status_color", "src/ui_views.ben", 482);
  BEN_TRACE_LINE(483);
  if (live) {
    return th.accent_bright;
  }
  BEN_TRACE_LINE(485);
  if ((status == ben::String("downloaded"))) {
    return th.good;
  }
  BEN_TRACE_LINE(487);
  if ((status == ben::String("missing"))) {
    return th.danger;
  }
  BEN_TRACE_LINE(489);
  if ((status == ben::String("airing"))) {
    return th.blue;
  }
  BEN_TRACE_LINE(491);
  return th.fg_tertiary;
}

El ui_views___build_calendar_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_calendar_view", "src/ui_views.ben", 493);
  BEN_TRACE_LINE(494);
  auto modes = ben::make_arr_or_tup(ben::String("day"), ben::String("week"), ben::String("month"), ben::String("agenda"));
  BEN_TRACE_LINE(495);
  int64_t m_idx = static_cast<int64_t>(2LL);
  BEN_TRACE_LINE(496);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(497);
  while ((i < __ben_field_or_len(modes))) {
    if ((modes[i] == st.cal_mode)) {
      m_idx = i;
    }
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(502);
  auto bar = ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui_views___segmented(ben::make_arr_or_tup(ben::String("Day"), ben::String("Week"), ben::String("Month"), ben::String("Agenda")), ben::make_arr_or_tup(ben::String("cal:mode:day"), ben::String("cal:mode:week"), ben::String("cal:mode:month"), ben::String("cal:mode:agenda")), m_idx, th), ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Button(ben::String("‹"), static_cast<int64_t>(30LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), static_cast<int64_t>(14LL), true, false, true, true, th.field, true, th.fg, ben::String("cal:step:-1")), ui__Button(ben::String("Today"), static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(12LL), static_cast<int64_t>(14LL), static_cast<int64_t>(12LL), true, false, true, true, th.field, true, th.fg, ben::String("cal:today")), ui__Button(ben::String("›"), static_cast<int64_t>(30LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), static_cast<int64_t>(14LL), true, false, true, true, th.field, true, th.fg, ben::String("cal:step:1")))), ui__Label(ben::String("December 2026"), static_cast<int64_t>(16LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("● On the drive"), static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.good, ben::String("")), ui__Label(ben::String("● Missing"), static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.danger, ben::String("")), ui__Label(ben::String("● Coming"), static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_tertiary, ben::String("")), ui__Label(ben::String("● On air"), static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.blue, ben::String(""))))));
  BEN_TRACE_LINE(518);
  ben::Array<El> body_nodes = [&]() { auto _v0 = ben::move(bar); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(520);
  if ((st.cal_mode == ben::String("month"))) {
    auto dows = ben::make_arr_or_tup(ben::String("Mon"), ben::String("Tue"), ben::String("Wed"), ben::String("Thu"), ben::String("Fri"), ben::String("Sat"), ben::String("Sun"));
    ben::Array<El> dow_hdrs;
    { auto __ben_iter = dows;
    for (const auto& dw : __ben_iter) {
      dow_hdrs.push_back(ui__Label(dw, static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(1LL), static_cast<int64_t>(1LL), th.fg_secondary, ben::String("")));
    } }
    body_nodes.push_back(ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), dow_hdrs));
    auto week_starts = ben::make_arr_or_tup(static_cast<int64_t>(30LL), static_cast<int64_t>(7LL), static_cast<int64_t>(14LL), static_cast<int64_t>(21LL), static_cast<int64_t>(28LL));
    int64_t wi = static_cast<int64_t>(0LL);
    while ((wi < __ben_field_or_len(week_starts))) {
      ben::Array<El> row_cells;
      int64_t di = static_cast<int64_t>(0LL);
      while ((di < static_cast<int64_t>(7LL))) {
        auto day_num = (week_starts[wi] + di);
        auto iso_day = ben::String("2026-12-01");
        if (((wi == static_cast<int64_t>(0LL)) && (di == static_cast<int64_t>(0LL)))) {
          day_num = static_cast<int64_t>(30LL);
          iso_day = ben::String("2026-11-30");
        } else {
          if (((wi == static_cast<int64_t>(4LL)) && (di >= static_cast<int64_t>(4LL)))) {
            day_num = (di - static_cast<int64_t>(3LL));
            iso_day = (ben::String("2027-01-0") + ben::to_str(day_num));
          } else {
            if (((wi == static_cast<int64_t>(0LL)) && (di > static_cast<int64_t>(0LL)))) {
              day_num = di;
            }
            if ((day_num < static_cast<int64_t>(10LL))) {
              iso_day = (ben::String("2026-12-0") + ben::to_str(day_num));
            } else {
              iso_day = (ben::String("2026-12-") + ben::to_str(day_num));
            }
          }
        }
        auto is_today = (iso_day == ben::String("2026-12-12"));
        auto cell_bg = th.card;
        auto cell_bd = th.separator;
        auto num_fg = th.fg_secondary;
        if (is_today) {
          cell_bg = ui__rgb(static_cast<int64_t>(36LL), static_cast<int64_t>(14LL), static_cast<int64_t>(20LL));
          cell_bd = th.accent;
          num_fg = th.accent_bright;
        }
        ben::Array<El> chips = [&]() { auto _v0 = ui__Label(ben::to_str(day_num), static_cast<int64_t>(11LL), is_today, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), num_fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
        { auto __ben_iter = st.calendar_events;
        for (const auto& ev : __ben_iter) {
          if ((ev.day == iso_day)) {
            auto sc = ui_views___cal_status_color(ben::RsValue::field_or_status(ev), ev.live, th);
            chips.push_back(ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(4LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(6LL), true, th.field, (ben::String("open:title:") + ben::to_str(ev.title_id)), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(3LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), true, sc, {}), ui__Column(static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(ev.title, static_cast<int64_t>(11LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ev.time_str, static_cast<int64_t>(10LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(13LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))))));
          }
        } }
        row_cells.push_back(ui__Card(static_cast<int64_t>(6LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(122LL), static_cast<int64_t>(1LL), static_cast<int64_t>(8LL), cell_bg, cell_bd, ben::String(""), chips));
        di += static_cast<int64_t>(1LL);
      }
      body_nodes.push_back(ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), static_cast<int64_t>(126LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), row_cells));
      wi += static_cast<int64_t>(1LL);
    }
  } else {
    { auto __ben_iter = st.calendar_events;
    for (const auto& ev : __ben_iter) {
      auto sc = ui_views___cal_status_color(ben::RsValue::field_or_status(ev), ev.live, th);
      body_nodes.push_back(ui__Card(static_cast<int64_t>(12LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), th.card, th.separator, (ben::String("open:title:") + ben::to_str(ev.title_id)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(4LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), true, sc, {}), ui__Label(ev.title, static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label((ben::to_str(ev.day) + ben::String("  ·  ") + ben::to_str(ev.time_str)), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(180LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")))), ui__Label(ev.subtitle, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))));
    } }
  }
  BEN_TRACE_LINE(590);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), body_nodes);
}

El ui_views___build_history_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_history_view", "src/ui_views.ben", 594);
  BEN_TRACE_LINE(595);
  auto sub_note = ben::String("What you watched, newest first.");
  BEN_TRACE_LINE(596);
  auto sub_fg = th.fg_secondary;
  BEN_TRACE_LINE(597);
  if (st.me.private_mode) {
    sub_note = ben::String("Incognito is on: nothing you watch now is added.");
    sub_fg = ui__rgb(static_cast<int64_t>(255LL), static_cast<int64_t>(179LL), static_cast<int64_t>(189LL));
  }
  BEN_TRACE_LINE(601);
  auto bar = ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("History"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(sub_note, static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), sub_fg, ben::String("")), ui__Button(ben::String("Clear History…"), static_cast<int64_t>(0LL), static_cast<int64_t>(30LL), static_cast<int64_t>(14LL), static_cast<int64_t>(15LL), static_cast<int64_t>(12LL), true, false, true, true, ui__rgb(static_cast<int64_t>(72LL), static_cast<int64_t>(22LL), static_cast<int64_t>(30LL)), true, th.danger, ben::String("history:clear"))));
  BEN_TRACE_LINE(607);
  ben::Array<El> rows = [&]() { auto _v0 = ben::move(bar); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(608);
  auto last_day = ben::String("");
  BEN_TRACE_LINE(609);
  { auto __ben_iter = st.history_entries;
  for (const auto& h : __ben_iter) {
    if ((h.day_group != last_day)) {
      last_day = h.day_group;
      rows.push_back(ui__Label(last_day, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(22LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")));
    }
    auto pos_txt = theme__fmt_clock(h.position);
    rows.push_back(ui__Card(static_cast<int64_t>(12LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), th.card, th.separator, (ben::String("open:title:") + ben::to_str(h.title_id)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(h.title, static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label((ben::to_str(h.last_seen) + ben::String("  ·  ") + ben::to_str(h.device) + ben::String("  ·  up to ") + ben::to_str(pos_txt)), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(280LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_tertiary, ben::String("")), ui__Button(ben::String("Remove"), static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(10LL), static_cast<int64_t>(13LL), static_cast<int64_t>(11LL), true, false, true, true, th.field, true, th.fg_secondary, (ben::String("history:del:") + ben::to_str(h.id))))), ui__Label(h.episode, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))));
  } }
  BEN_TRACE_LINE(623);
  if (st.history_entries.empty()) {
    rows.push_back(ui__Label(ben::String("Nothing in your history."), static_cast<int64_t>(15LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(40LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")));
  }
  BEN_TRACE_LINE(626);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), rows);
}

El ui_views___build_requests_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_requests_view", "src/ui_views.ben", 630);
  BEN_TRACE_LINE(631);
  int64_t sc_idx = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(632);
  if ((st.req_scope == ben::String("pending"))) {
    sc_idx = static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(635);
  ben::Array<El> rows = [&]() { auto _v0 = ui_views___segmented(ben::make_arr_or_tup(ben::String("Everyone's"), ben::String("Waiting")), ben::make_arr_or_tup(ben::String("req:scope:all"), ben::String("req:scope:pending")), sc_idx, th); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(639);
  { auto __ben_iter = st.requests_list;
  for (const auto& r : __ben_iter) {
    if (((st.req_scope == ben::String("pending")) && (ben::RsValue::field_or_status(r) != ben::String("pending")))) {
      continue;
    }
    auto st_fg = th.fg_secondary;
    auto st_lbl = ben::RsValue::field_or_status(r);
    if ((ben::RsValue::field_or_status(r) == ben::String("pending"))) {
      st_fg = th.blue;
      st_lbl = ben::String("Waiting");
    } else {
      if ((ben::RsValue::field_or_status(r) == ben::String("available"))) {
        st_fg = th.good;
        st_lbl = ben::String("Available");
      } else {
        if ((ben::RsValue::field_or_status(r) == ben::String("approved"))) {
          st_fg = th.good;
          st_lbl = ben::String("Approved");
        } else {
          if ((ben::RsValue::field_or_status(r) == ben::String("denied"))) {
            st_fg = th.danger;
            st_lbl = ben::String("Denied");
          }
        }
      }
    }
    ben::Array<El> act_btns;
    if (((st.me.role == ben::String("owner")) && (ben::RsValue::field_or_status(r) == ben::String("pending")))) {
      act_btns.push_back(ui_views___pill_btn(ben::String("Approve"), (ben::String("req:approve:") + ben::to_str(r.id)), true, th));
      act_btns.push_back(ui_views___pill_btn(ben::String("Deny"), (ben::String("req:deny:") + ben::to_str(r.id)), false, th));
    }
    rows.push_back(ui__Card(static_cast<int64_t>(14LL), static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), th.card, th.separator, ben::String(""), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label((ben::to_str(r.name) + ben::String(" (") + ben::to_str(r.year) + ben::String(")")), static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label((ben::to_str(r.user_name) + ben::String("  ·  ") + ben::to_str(r.kind) + ben::String("  ·  ") + ben::to_str(r.created_at)), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))), ui__Label(st_lbl, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(90LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), st_fg, ben::String("")), ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), act_btns))), ui__Label(r.note, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_tertiary, ben::String("")))));
  } }
  BEN_TRACE_LINE(674);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), rows);
}

El ui_views___build_downloads_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_downloads_view", "src/ui_views.ben", 678);
  BEN_TRACE_LINE(679);
  auto f_vals = ben::make_arr_or_tup(ben::String("all"), ben::String("active"), ben::String("done"), ben::String("problems"));
  BEN_TRACE_LINE(680);
  int64_t f_idx = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(681);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(682);
  while ((i < __ben_field_or_len(f_vals))) {
    if ((f_vals[i] == st.dl_filter)) {
      f_idx = i;
    }
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(687);
  auto sp_vals = ben::make_arr_or_tup(ben::String("auto"), ben::String("full"), ben::String("slow"));
  BEN_TRACE_LINE(688);
  int64_t sp_idx = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(689);
  int64_t j = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(690);
  while ((j < __ben_field_or_len(sp_vals))) {
    if ((sp_vals[j] == st.dl_speed_mode)) {
      sp_idx = j;
    }
    j += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(695);
  auto vh = core__check_vpn_health();
  BEN_TRACE_LINE(696);
  auto vpn_pill = ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(10LL), static_cast<int64_t>(30LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(15LL), true, ui__rgb(static_cast<int64_t>(18LL), static_cast<int64_t>(46LL), static_cast<int64_t>(32LL)), ben::String(""), [&]() { auto _v0 = ui__Label((ben::String("● ") + ben::to_str(vh.headline)), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.good, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
  BEN_TRACE_LINE(700);
  auto bar = ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(34LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui_views___segmented(ben::make_arr_or_tup(ben::String("All"), ben::String("Active"), ben::String("Done"), ben::String("Problems")), ben::make_arr_or_tup(ben::String("dl:filter:all"), ben::String("dl:filter:active"), ben::String("dl:filter:done"), ben::String("dl:filter:problems")), f_idx, th), ben::move(vpn_pill), ui__Switch(ben::String("Matinee's only"), st.dl_mine_only, static_cast<int64_t>(148LL), ben::String("dl:toggle_mine")), ui__Spacer(static_cast<int64_t>(1LL)), ui_views___segmented(ben::make_arr_or_tup(ben::String("Auto"), ben::String("Full"), ben::String("Slow")), ben::make_arr_or_tup(ben::String("dl:speed:auto"), ben::String("dl:speed:full"), ben::String("dl:speed:slow")), sp_idx, th)));
  BEN_TRACE_LINE(708);
  ben::Array<El> rows = [&]() { auto _v0 = ben::move(bar); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(709);
  { auto __ben_iter = st.downloads_list;
  for (const auto& d : __ben_iter) {
    if (((((st.dl_filter == ben::String("active")) && (d.cls != ben::String("dl"))) && (d.cls != ben::String("cloud"))) && (d.cls != ben::String("stalled")))) {
      continue;
    }
    if (((st.dl_filter == ben::String("done")) && (d.cls != ben::String("done")))) {
      continue;
    }
    if ((((st.dl_filter == ben::String("problems")) && (d.cls != ben::String("error"))) && (d.cls != ben::String("stalled")))) {
      continue;
    }
    auto spd = ((d.dl_speed > static_cast<int64_t>(0LL)) ? ((ben::to_str(theme__fmt_size(d.dl_speed)) + ben::String("/s"))) : (d.state));
    auto pause_lbl = ben::String("Pause");
    if ((d.cls == ben::String("stalled"))) {
      pause_lbl = ben::String("Resume");
    }
    rows.push_back(ui__Card(static_cast<int64_t>(14LL), static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), th.card, th.separator, ben::String(""), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(d.title) + ben::String(" ") + ben::to_str(d.what)), static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label((ben::to_str(d.source) + ben::String("  ·  ") + ben::to_str(spd) + ben::String("  ·  ") + ben::to_str(d.progress_pct) + ben::String("%")), static_cast<int64_t>(12LL), false, true, static_cast<int64_t>(240LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")), ui__Button(pause_lbl, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(12LL), static_cast<int64_t>(13LL), static_cast<int64_t>(11LL), true, false, true, true, th.field, true, th.fg, (ben::String("dl:pause:") + ben::to_str(d.id))), ui__Button(ben::String("Remove"), static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(12LL), static_cast<int64_t>(13LL), static_cast<int64_t>(11LL), true, false, true, true, th.field, true, th.danger, (ben::String("dl:del:") + ben::to_str(d.id))))), ui__Progress(d.progress_pct, static_cast<int64_t>(6LL)), ui__Label(d.save_path, static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_tertiary, ben::String("")))));
  } }
  BEN_TRACE_LINE(731);
  return ui__Scroll(st.scroll_y, static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), rows);
}

El ui_views___build_downloads_strip(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_downloads_strip", "src/ui_views.ben", 733);
  BEN_TRACE_LINE(734);
  ben::Array<DownloadItem> active;
  BEN_TRACE_LINE(735);
  { auto __ben_iter = st.downloads_list;
  for (const auto& d : __ben_iter) {
    if (((d.state == ben::String("downloading")) || (d.state == ben::String("importing")))) {
      active.push_back(d);
    }
  } }
  BEN_TRACE_LINE(738);
  if (((active.empty() || st.dl_strip_hidden) || (st.page == ben::String("downloads")))) {
    return ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {});
  }
  BEN_TRACE_LINE(741);
  auto first = ben::get_idx<0>(active);
  BEN_TRACE_LINE(742);
  auto summary = (ben::String("↓  ") + ben::to_str(__ben_field_or_len(active)) + ben::String(" downloading   ·   ") + ben::to_str(first.title) + ben::String(" ") + ben::to_str(first.what) + ben::String("  ") + ben::to_str(first.progress_pct) + ben::String("%"));
  BEN_TRACE_LINE(743);
  auto chev = ben::String("▴");
  BEN_TRACE_LINE(744);
  if (st.dl_strip_open) {
    chev = ben::String("▾");
  }
  BEN_TRACE_LINE(746);
  ben::Array<El> kids = [&]() { auto _v0 = ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(23LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String("dlstrip:toggle"), ben::make_arr_or_tup(ui__Label(summary, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(chev, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(18LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")), ui__Label(ben::String("×"), static_cast<int64_t>(14LL), false, false, static_cast<int64_t>(18LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.fg_secondary, ben::String("")))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(753);
  auto y_pos = (st.win_h - static_cast<int64_t>(60LL));
  BEN_TRACE_LINE(754);
  if (st.dl_strip_open) {
    y_pos = (st.win_h - static_cast<int64_t>(170LL));
    { auto __ben_iter = active;
    for (const auto& d : __ben_iter) {
      kids.push_back(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(d.title) + ben::String(" ") + ben::to_str(d.what)), static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Label((ben::to_str(d.progress_pct) + ben::String("%")), static_cast<int64_t>(11LL), false, true, static_cast<int64_t>(40LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.blue, ben::String("")))));
      kids.push_back(ui__Progress(d.progress_pct, static_cast<int64_t>(4LL)));
    } }
    kids.push_back(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui__Button(ben::String("Open Downloads →"), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(10LL), static_cast<int64_t>(12LL), static_cast<int64_t>(11LL), true, false, true, true, th.field, true, th.fg, ben::String("nav:downloads")))));
  }
  BEN_TRACE_LINE(767);
  return ui__Popup((st.win_w - static_cast<int64_t>(516LL)), y_pos, static_cast<int64_t>(500LL), ben::String(""), [&]() { auto _v0 = ui__Card(static_cast<int64_t>(10LL), static_cast<int64_t>(6LL), static_cast<int64_t>(500LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), th.glass, th.glass_rim, ben::String(""), kids); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
}

El ui_views___build_server_settings_view(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_server_settings_view", "src/ui_views.ben", 773);
  BEN_TRACE_LINE(774);
  auto groups = ben::make_arr_or_tup(ben::String("general:General"), ben::String("getting:Getting new things"), ben::String("downloads:Downloads"), ben::String("streams:Streaming"), ben::String("naming:File names"), ben::String("subtitles:Subtitles"), ben::String("cleanup:Clean-up"), ben::String("requests:Requests & Discover"), ben::String("library:Library"), ben::String("maintenance:Maintenance"));
  BEN_TRACE_LINE(787);
  ben::Array<El> nav_items = ben::make_arr_or_tup(ui__TextField(st.srv_query, ben::String("Find a setting"), false, static_cast<int64_t>(210LL), ben::String("srv:search"), ben::String(""), static_cast<int64_t>(0LL)), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}));
  BEN_TRACE_LINE(791);
  { auto __ben_iter = groups;
  for (const auto& g : __ben_iter) {
    auto parts = ben::str_split(g, ben::String(":"));
    auto gid = ben::get_idx<0>(parts);
    auto gtitle = ben::get_idx<1>(parts);
    auto is_on = ((st.srv_group == gid) && st.srv_query.trim().empty());
    auto bg = th.transparent;
    auto fg = th.fg;
    if (is_on) {
      bg = th.selected_row;
      fg = th.accent_bright;
    }
    nav_items.push_back(ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(8LL), static_cast<int64_t>(30LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(7LL), true, bg, (ben::String("srv:group:") + ben::to_str(gid)), [&]() { auto _v0 = ui__Label(gtitle, static_cast<int64_t>(13LL), is_on, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()));
  } }
  BEN_TRACE_LINE(804);
  nav_items.push_back(ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {}));
  BEN_TRACE_LINE(805);
  nav_items.push_back(ui__Switch(ben::String("Show advanced"), st.srv_advanced, static_cast<int64_t>(210LL), ben::String("srv:toggle_advanced")));
  BEN_TRACE_LINE(807);
  ben::Array<El> setting_cards = [&]() { auto _v0 = ui__Label(ben::String("Server Settings"), static_cast<int64_t>(20LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
  BEN_TRACE_LINE(810);
  { auto __ben_iter = st.settings_list;
  for (const auto& s : __ben_iter) {
    if (((!st.srv_advanced) && s.advanced)) {
      continue;
    }
    if ((!st.srv_query.trim().empty())) {
      auto qlow = st.srv_query.trim().to_lower();
      auto hay = (ben::to_str(s.label) + ben::String(" ") + ben::to_str(s.help) + ben::String(" ") + ben::to_str(s.section) + ben::String(" ") + ben::to_str(s.key)).to_lower();
      if ((!ben::contains_any(hay, qlow))) {
        continue;
      }
    } else {
      auto match_g = false;
      if (((st.srv_group == ben::String("general")) && ((s.section == ben::String("General")) || (s.section == ben::String("Notifications"))))) {
        match_g = true;
      } else {
        if (((st.srv_group == ben::String("getting")) && (((s.section == ben::String("Acquisition")) || (s.section == ben::String("Indexers"))) || (s.section == ben::String("Metadata"))))) {
          match_g = true;
        } else {
          if (((st.srv_group == ben::String("downloads")) && (((s.section == ben::String("Downloads")) || (s.section == ben::String("Premiumize"))) || (s.section == ben::String("qBittorrent"))))) {
            match_g = true;
          } else {
            if (((st.srv_group == ben::String("streams")) && (s.section == ben::String("Streams")))) {
              match_g = true;
            } else {
              if (((st.srv_group == ben::String("naming")) && (s.section == ben::String("Naming")))) {
                match_g = true;
              } else {
                if (((st.srv_group == ben::String("subtitles")) && (s.section == ben::String("Subtitles")))) {
                  match_g = true;
                } else {
                  if (((st.srv_group == ben::String("cleanup")) && (s.section == ben::String("Clean-up")))) {
                    match_g = true;
                  } else {
                    if (((st.srv_group == ben::String("requests")) && (s.section == ben::String("Requests & Discover")))) {
                      match_g = true;
                    } else {
                      if (((st.srv_group == ben::String("library")) && (s.section == ben::String("Library")))) {
                        match_g = true;
                      } else {
                        if (((st.srv_group == ben::String("maintenance")) && (((s.section == ben::String("VPN")) || (s.section == ben::String("Backups"))) || (s.section == ben::String("Health"))))) {
                          match_g = true;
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
      if ((!match_g)) {
        continue;
      }
    }
    auto ctrl = ui__Label(s.value, static_cast<int64_t>(12LL), false, true, static_cast<int64_t>(220LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg, ben::String(""));
    if ((s.kind == ben::String("bool"))) {
      auto is_chk = (s.value == ben::String("true"));
      ctrl = ui__Switch(ben::String(""), is_chk, static_cast<int64_t>(44LL), (ben::String("srv:toggle:") + ben::to_str(s.key)));
    }
    setting_cards.push_back(ui__Card(static_cast<int64_t>(14LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), th.card, th.separator, ben::String(""), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label(s.label, static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ctrl)), ui__WrapLabel(s.help, static_cast<int64_t>(12LL), false, th.fg_secondary))));
  } }
  BEN_TRACE_LINE(855);
  return ui__Row(static_cast<int64_t>(20LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(220LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, nav_items), ui__Scroll(st.scroll_y, static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), setting_cards)));
}

El ui_views___glass_menu_item(const ben::String& label, const ben::String& action, bool checked, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___glass_menu_item", "src/ui_views.ben", 862);
  BEN_TRACE_LINE(863);
  auto mark = ben::String("");
  BEN_TRACE_LINE(864);
  if (checked) {
    mark = ben::String("✓");
  }
  BEN_TRACE_LINE(866);
  return ui__Row(static_cast<int64_t>(6LL), static_cast<int64_t>(8LL), static_cast<int64_t>(28LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(7LL), true, th.transparent, action, ben::make_arr_or_tup(ui__Label(mark, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(14LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.accent, ben::String("")), ui__Label(label, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String(""))));
}

El ui_views___centered_sheet(const AppState& st, int64_t card_w, int64_t card_h, const El& card_el) {
  BEN_TRACE_FN("ui_views___centered_sheet", "src/ui_views.ben", 871);
  BEN_TRACE_LINE(872);
  return ui__Popup(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), st.win_w, ben::String("sheet:close"), [&]() { auto _v0 = ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), st.win_w, st.win_h, static_cast<int64_t>(0LL), true, ui__rgba(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(155LL)), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), card_h, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), card_el, ui__Spacer(static_cast<int64_t>(1LL)))), ui__Spacer(static_cast<int64_t>(1LL)))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
}

El ui_views___build_overlay(const AppState& st, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___build_overlay", "src/ui_views.ben", 884);
  BEN_TRACE_LINE(885);
  auto glass_bg = ui__rgba(static_cast<int64_t>(24LL), static_cast<int64_t>(26LL), static_cast<int64_t>(32LL), static_cast<int64_t>(232LL));
  BEN_TRACE_LINE(886);
  auto glass_rim = ui__rgba(static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(46LL));
  BEN_TRACE_LINE(888);
  if ((st.active_menu == ben::String("app"))) {
    return ui__Popup((st.win_w - static_cast<int64_t>(250LL)), static_cast<int64_t>(54LL), static_cast<int64_t>(230LL), ben::String("menu:close"), [&]() { auto _v0 = ui__Card(static_cast<int64_t>(6LL), static_cast<int64_t>(2LL), static_cast<int64_t>(230LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui_views___glass_menu_item(ben::String("Home"), ben::String("nav:home"), (st.page == ben::String("home")), th), ui_views___glass_menu_item(ben::String("Discover"), ben::String("nav:discover"), (st.page == ben::String("discover")), th), ui_views___glass_menu_item(ben::String("Calendar"), ben::String("nav:calendar"), (st.page == ben::String("calendar")), th), ui_views___glass_menu_item(ben::String("History"), ben::String("nav:history"), (st.page == ben::String("history")), th), ui_views___glass_menu_item(ben::String("Requests"), ben::String("nav:requests"), (st.page == ben::String("requests")), th), ui__Divider(), ui_views___glass_menu_item(ben::String("Toggle Sidebar"), ben::String("toggle:sidebar"), st.sidebar_shown, th), ui_views___glass_menu_item(ben::String("Settings…"), ben::String("sheet:settings"), false, th), ui_views___glass_menu_item(ben::String("Help & Shortcuts"), ben::String("sheet:help"), false, th), ui_views___glass_menu_item(ben::String("Welcome Tour"), ben::String("sheet:welcome"), false, th), ui_views___glass_menu_item(ben::String("About Matinee"), ben::String("sheet:about"), false, th), ui__Divider(), ui_views___glass_menu_item(ben::String("Sign Out"), ben::String("account:signout"), false, th), ui_views___glass_menu_item(ben::String("Quit Matinee"), ben::String("window:close"), false, th))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
  }
  BEN_TRACE_LINE(908);
  if ((st.active_menu == ben::String("account"))) {
    return ui__Popup(static_cast<int64_t>(12LL), (st.win_h - static_cast<int64_t>(245LL)), static_cast<int64_t>(230LL), ben::String("menu:close"), [&]() { auto _v0 = ui__Card(static_cast<int64_t>(6LL), static_cast<int64_t>(2LL), static_cast<int64_t>(230LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(12LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui_views___glass_menu_item(ben::String("Incognito"), ben::String("account:incognito"), st.me.private_mode, th), ui__Divider(), ui_views___glass_menu_item(ben::String("Server Settings…"), ben::String("nav:server"), false, th), ui_views___glass_menu_item(ben::String("App Settings…"), ben::String("sheet:settings"), false, th), ui__Divider(), ui_views___glass_menu_item(ben::String("Switch Server or Account…"), ben::String("sheet:signin"), false, th), ui_views___glass_menu_item(ben::String("Sign Out"), ben::String("account:signout"), false, th))); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }());
  }
  BEN_TRACE_LINE(921);
  if ((st.active_sheet == ben::String("signin"))) {
    auto c = ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(420LL), static_cast<int64_t>(360LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Sign in to Matinee"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__WrapLabel(ben::String("Use the same user name and password as on the Matinee web page."), static_cast<int64_t>(12LL), false, th.fg_secondary), ui__Label(ben::String("Server"), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__TextField(st.sheet_server_url, ben::String("http://localhost:8797"), (st.sheet_focused_field == ben::String("server")), static_cast<int64_t>(372LL), ben::String("signin:focus:server"), ben::String(""), static_cast<int64_t>(0LL)), ui__Label(ben::String("User name"), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__TextField(st.sheet_username, ben::String("demo"), (st.sheet_focused_field == ben::String("user")), static_cast<int64_t>(372LL), ben::String("signin:focus:user"), ben::String(""), static_cast<int64_t>(0LL)), ui__Label(ben::String("Password"), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__TextField(st.sheet_password, ben::String("••••••••"), (st.sheet_focused_field == ben::String("pass")), static_cast<int64_t>(372LL), ben::String("signin:focus:pass"), ben::String(""), static_cast<int64_t>(0LL)), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("Cancel"), ben::String("sheet:close"), false, th), ui_views___pill_btn(ben::String("Sign In"), ben::String("signin:submit"), true, th)))));
    return ui_views___centered_sheet(st, static_cast<int64_t>(420LL), static_cast<int64_t>(360LL), c);
  }
  BEN_TRACE_LINE(940);
  if ((st.active_sheet == ben::String("settings"))) {
    int64_t app_idx = static_cast<int64_t>(0LL);
    if ((st.theme_mode == ben::String("light"))) {
      app_idx = static_cast<int64_t>(1LL);
    } else {
      if ((st.theme_mode == ben::String("dark"))) {
        app_idx = static_cast<int64_t>(2LL);
      }
    }
    int64_t mot_idx = static_cast<int64_t>(0LL);
    if ((st.motion_mode == ben::String("smooth"))) {
      mot_idx = static_cast<int64_t>(1LL);
    }
    auto c = ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(14LL), static_cast<int64_t>(520LL), static_cast<int64_t>(290LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Settings"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(40LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(ben::String("Appearance"), static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ben::String("Automatic follows Hearth's light or dark mode."), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))), ui_views___segmented(ben::make_arr_or_tup(ben::String("Automatic"), ben::String("Light"), ben::String("Dark")), ben::make_arr_or_tup(ben::String("theme:auto"), ben::String("theme:light"), ben::String("theme:dark")), app_idx, th))), ui__Divider(), ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(40LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(ben::String("Motion"), static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ben::String("Smooth removes 24 fps judder on GPU."), static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))), ui_views___segmented(ben::make_arr_or_tup(ben::String("Off"), ben::String("Smooth")), ben::make_arr_or_tup(ben::String("motion:off"), ben::String("motion:smooth")), mot_idx, th))), ui__Divider(), ui__Row(static_cast<int64_t>(12LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Column(static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::make_arr_or_tup(ui__Label(ben::String("Server"), static_cast<int64_t>(14LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(st.sheet_server_url, static_cast<int64_t>(12LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")))), ui_views___pill_btn(ben::String("Sign Out"), ben::String("account:signout"), false, th))), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("Done"), ben::String("sheet:close"), true, th)))));
    return ui_views___centered_sheet(st, static_cast<int64_t>(520LL), static_cast<int64_t>(290LL), c);
  }
  BEN_TRACE_LINE(982);
  if ((st.active_sheet == ben::String("sources"))) {
    ben::Array<El> src_rows = [&]() { auto _v0 = ui__Label(ben::String("SourcesSheet — Select a release"), static_cast<int64_t>(17LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(24LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }();
    { auto __ben_iter = st.sources_list;
    for (const auto& s : __ben_iter) {
      auto res_s = ((s.resolution >= static_cast<int64_t>(2160LL)) ? (ben::String("4K")) : ((ben::to_str(s.resolution) + ben::String("p"))));
      auto sz_s = theme__fmt_size(s.size_bytes);
      src_rows.push_back(ui__Card(static_cast<int64_t>(10LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(10LL), th.card, th.separator, (ben::String("play:source:") + ben::to_str(s.id)), ben::make_arr_or_tup(ui__Row(static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Label((ben::to_str(res_s) + ben::String(" · ") + ben::to_str(s.source) + ben::String(" · ") + ben::to_str(s.codec) + ben::String(" · ") + ben::to_str(s.audio)), static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(sz_s, static_cast<int64_t>(11LL), false, true, static_cast<int64_t>(70LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(2LL), th.fg_secondary, ben::String("")))), ui__Label(s.title, static_cast<int64_t>(11LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(16LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_tertiary, ben::String("")))));
    } }
    src_rows.push_back(ui__Spacer(static_cast<int64_t>(1LL)));
    src_rows.push_back(ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("Close"), ben::String("sheet:close"), true, th))));
    auto c = ui__Card(static_cast<int64_t>(22LL), static_cast<int64_t>(10LL), static_cast<int64_t>(540LL), static_cast<int64_t>(340LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), src_rows);
    return ui_views___centered_sheet(st, static_cast<int64_t>(540LL), static_cast<int64_t>(340LL), c);
  }
  BEN_TRACE_LINE(1001);
  if ((st.active_sheet == ben::String("help"))) {
    auto c = ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(520LL), static_cast<int64_t>(230LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Matinee Help & Keyboard Shortcuts"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__Label(ben::String("Space / K: Play or Pause   ·   ← / →: Seek ±10s"), static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Label(ben::String("C: Auto Crop (cropdetect)   ·   S: SubtitlePanel   ·   A: Audio Track"), static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Label(ben::String("Esc / Backspace: Back   ·   F1: Help   ·   Ctrl+F: Search"), static_cast<int64_t>(13LL), false, false, static_cast<int64_t>(0LL), static_cast<int64_t>(20LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg_secondary, ben::String("")), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("Close"), ben::String("sheet:close"), true, th)))));
    return ui_views___centered_sheet(st, static_cast<int64_t>(520LL), static_cast<int64_t>(230LL), c);
  }
  BEN_TRACE_LINE(1012);
  if ((st.active_sheet == ben::String("welcome"))) {
    auto c = ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(460LL), static_cast<int64_t>(210LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Welcome to Matinee"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__WrapLabel(ben::String("Browse your movies, shows, and sports, check upcoming episodes on the Calendar, request new titles, and stream or direct-play via libmpv."), static_cast<int64_t>(13LL), false, th.fg_secondary), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("Get Started"), ben::String("sheet:close"), true, th)))));
    return ui_views___centered_sheet(st, static_cast<int64_t>(460LL), static_cast<int64_t>(210LL), c);
  }
  BEN_TRACE_LINE(1021);
  if ((st.active_sheet == ben::String("about"))) {
    auto c = ui__Card(static_cast<int64_t>(24LL), static_cast<int64_t>(12LL), static_cast<int64_t>(440LL), static_cast<int64_t>(190LL), static_cast<int64_t>(0LL), static_cast<int64_t>(14LL), glass_bg, glass_rim, ben::String(""), ben::make_arr_or_tup(ui__Label(ben::String("Matinee 0.1.0"), static_cast<int64_t>(18LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(26LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), th.fg, ben::String("")), ui__WrapLabel(ben::String("Home Cinema & Media Library — 100% pure BenLang + BenUI."), static_cast<int64_t>(13LL), false, th.fg_secondary), ui__Spacer(static_cast<int64_t>(1LL)), ui__Row(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(36LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), ben::make_arr_or_tup(ui__Spacer(static_cast<int64_t>(1LL)), ui_views___pill_btn(ben::String("OK"), ben::String("sheet:close"), true, th)))));
    return ui_views___centered_sheet(st, static_cast<int64_t>(440LL), static_cast<int64_t>(190LL), c);
  }
  BEN_TRACE_LINE(1030);
  return ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), {});
}

UiTree ui_views__build_matinee_tree(const MatineeStore& store, const AppState& st) {
  BEN_TRACE_FN("ui_views__build_matinee_tree", "src/ui_views.ben", 1034);
  BEN_TRACE_LINE(1035);
  auto th = theme__resolve_theme(st.theme_mode);
  BEN_TRACE_LINE(1036);
  auto ui_th = theme__resolve_ui_theme(st.theme_mode);
  BEN_TRACE_LINE(1038);
  if (st.player_st.active) {
    auto pel = player__build_player_view(st.player_st, st.win_w, st.win_h, th);
    return ui__build_themed(pel, ui_th, st.win_w, st.win_h);
  }
  BEN_TRACE_LINE(1042);
  auto content_el = ui_views___build_home_view(st, th);
  BEN_TRACE_LINE(1043);
  if ((!st.title_stack.empty())) {
    content_el = ui_views___build_title_view(store, st, th);
  } else {
    if (((((st.page == ben::String("movies")) || (st.page == ben::String("shows"))) || (st.page == ben::String("sports"))) || (st.page == ben::String("search")))) {
      content_el = ui_views___build_library_view(store, st, th);
    } else {
      if ((st.page == ben::String("discover"))) {
        content_el = ui_views___build_discover_view(st, th);
      } else {
        if ((st.page == ben::String("calendar"))) {
          content_el = ui_views___build_calendar_view(st, th);
        } else {
          if ((st.page == ben::String("history"))) {
            content_el = ui_views___build_history_view(st, th);
          } else {
            if ((st.page == ben::String("requests"))) {
              content_el = ui_views___build_requests_view(st, th);
            } else {
              if ((st.page == ben::String("downloads"))) {
                content_el = ui_views___build_downloads_view(st, th);
              } else {
                if ((st.page == ben::String("server"))) {
                  content_el = ui_views___build_server_settings_view(st, th);
                }
              }
            }
          }
        }
      }
    }
  }
  BEN_TRACE_LINE(1060);
  ben::Array<El> mid_kids;
  BEN_TRACE_LINE(1061);
  if (st.sidebar_shown) {
    mid_kids.push_back(ui_views___sidebar(st, th));
  }
  BEN_TRACE_LINE(1063);
  mid_kids.push_back(ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), true, th.content, [&]() { auto _v0 = ben::move(content_el); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()));
  BEN_TRACE_LINE(1065);
  ben::Array<El> root_kids = ben::make_arr_or_tup(ui_views___toolbar(st, th), ui__Row(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), false, Color{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL)}, ben::String(""), mid_kids));
  BEN_TRACE_LINE(1070);
  auto dl_strip = ui_views___build_downloads_strip(st, th);
  BEN_TRACE_LINE(1071);
  if ((dl_strip.kind == ben::String("popup"))) {
    root_kids.push_back(ben::move(dl_strip));
  }
  BEN_TRACE_LINE(1074);
  auto overlay = ui_views___build_overlay(st, th);
  BEN_TRACE_LINE(1075);
  if (((overlay.kind == ben::String("popup")) || (overlay.kind == ben::String("sheet")))) {
    root_kids.push_back(ben::move(overlay));
  }
  BEN_TRACE_LINE(1078);
  if ((!st.toast_msg.empty())) {
    root_kids.push_back(ui__Popup(((st.win_w / static_cast<int64_t>(2LL)) - static_cast<int64_t>(180LL)), (st.win_h - static_cast<int64_t>(62LL)), static_cast<int64_t>(360LL), ben::String(""), [&]() { auto _v0 = ui__Card(static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), static_cast<int64_t>(360LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), th.glass, th.glass_rim, ben::String(""), [&]() { auto _v0 = ui__Label(st.toast_msg, static_cast<int64_t>(12LL), true, false, static_cast<int64_t>(0LL), static_cast<int64_t>(18LL), static_cast<int64_t>(0LL), static_cast<int64_t>(1LL), th.fg, ben::String("")); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()); ben::Array<ben::decay_t<decltype(_v0)>> _a; _a.push_back(_v0); return _a; }()));
  }
  BEN_TRACE_LINE(1085);
  auto root = ui__Column(static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), st.win_w, st.win_h, static_cast<int64_t>(0LL), true, th.window, root_kids);
  BEN_TRACE_LINE(1086);
  return ui__build_themed(root, ui_th, st.win_w, st.win_h);
}

void ui_views___draw_icon_glyph(int64_t c, const ben::String& name, int64_t cx, int64_t cy, const Color& col) {
  BEN_TRACE_FN("ui_views___draw_icon_glyph", "src/ui_views.ben", 1090);
  BEN_TRACE_LINE(1091);
  auto r = col.r;
  BEN_TRACE_LINE(1092);
  auto g = col.g;
  BEN_TRACE_LINE(1093);
  auto b = col.b;
  BEN_TRACE_LINE(1094);
  if ((name == ben::String("sidebar"))) {
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(220LL));
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(220LL));
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(220LL));
    ui__ui_fill_rect(c, (cx + static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(220LL));
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(220LL));
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(3LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(200LL));
    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), cy, static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(200LL));
  } else {
    if ((name == ben::String("menu"))) {
      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(1LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(3LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), (cy - static_cast<int64_t>(1LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(3LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
      ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(1LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(3LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
    } else {
      if ((name == ben::String("go-home"))) {
        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(250LL));
        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(3LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(6LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(250LL));
        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(250LL));
        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), cy, static_cast<int64_t>(3LL), static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(245LL));
        ui__ui_fill_rect(c, (cx + static_cast<int64_t>(2LL)), cy, static_cast<int64_t>(3LL), static_cast<int64_t>(6LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(245LL));
        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(2LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(4LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(245LL));
      } else {
        if ((name == ben::String("discover"))) {
          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
          ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(235LL));
          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(2LL)), cy, static_cast<int64_t>(4LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(250LL));
          ui__ui_fill_rect(c, cx, (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(3LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(250LL));
        } else {
          if ((name == ben::String("movies"))) {
            ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
            ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy + static_cast<int64_t>(3LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
            ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
            ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
            ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(210LL));
            ui__ui_fill_rect(c, (cx - static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(210LL));
            ui__ui_fill_rect(c, (cx + static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(210LL));
          } else {
            if ((name == ben::String("shows"))) {
              ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
              ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy + static_cast<int64_t>(2LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
              ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(9LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
              ui__ui_fill_rect(c, (cx + static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(9LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
              ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(240LL));
              ui__ui_fill_rect(c, (cx - static_cast<int64_t>(4LL)), (cy + static_cast<int64_t>(5LL)), static_cast<int64_t>(8LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
            } else {
              if ((name == ben::String("sports"))) {
                ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy + static_cast<int64_t>(2LL)), static_cast<int64_t>(14LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                ui__ui_fill_rect(c, (cx - static_cast<int64_t>(7LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(8LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                ui__ui_fill_rect(c, (cx + static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(4LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(8LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                ui__ui_fill_rect(c, (cx - static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(1LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(240LL));
                ui__ui_fill_rect(c, (cx + static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
              } else {
                if ((name == ben::String("calendar"))) {
                  ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                  ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                  ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(11LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                  ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(11LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                  ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(220LL));
                  ui__ui_fill_rect(c, (cx - static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(7LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(240LL));
                  ui__ui_fill_rect(c, (cx + static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(7LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(240LL));
                } else {
                  if ((name == ben::String("history"))) {
                    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                    ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(12LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                    ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), (cy - static_cast<int64_t>(3LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(4LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(250LL));
                    ui__ui_fill_rect(c, cx, cy, static_cast<int64_t>(3LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(250LL));
                  } else {
                    if ((name == ben::String("requests"))) {
                      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy + static_cast<int64_t>(3LL)), static_cast<int64_t>(12LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(6LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                      ui__ui_fill_rect(c, (cx + static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(240LL));
                      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(4LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(220LL));
                      ui__ui_fill_rect(c, (cx + static_cast<int64_t>(1LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(3LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(220LL));
                      ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), cy, static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(220LL));
                    } else {
                      if ((name == ben::String("downloads"))) {
                        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(1LL)), (cy - static_cast<int64_t>(6LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(8LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(245LL));
                        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(3LL)), cy, static_cast<int64_t>(6LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), r, g, b, static_cast<int64_t>(245LL));
                        ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy + static_cast<int64_t>(4LL)), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), static_cast<int64_t>(1LL), r, g, b, static_cast<int64_t>(245LL));
                      } else {
                        if ((name == ben::String("settings"))) {
                          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), r, g, b, static_cast<int64_t>(240LL));
                          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy + static_cast<int64_t>(3LL)), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), static_cast<int64_t>(2LL), r, g, b, static_cast<int64_t>(240LL));
                          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), r, g, b, static_cast<int64_t>(240LL));
                          ui__ui_fill_rect(c, (cx + static_cast<int64_t>(3LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(2LL), static_cast<int64_t>(10LL), static_cast<int64_t>(2LL), r, g, b, static_cast<int64_t>(240LL));
                          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(2LL)), (cy - static_cast<int64_t>(2LL)), static_cast<int64_t>(4LL), static_cast<int64_t>(4LL), static_cast<int64_t>(2LL), r, g, b, static_cast<int64_t>(240LL));
                        } else {
                          ui__ui_fill_rect(c, (cx - static_cast<int64_t>(5LL)), (cy - static_cast<int64_t>(5LL)), static_cast<int64_t>(10LL), static_cast<int64_t>(10LL), static_cast<int64_t>(3LL), r, g, b, static_cast<int64_t>(220LL));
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

void ui_views___draw_poster_art(int64_t c, const TitleCard& t, int64_t x, int64_t y, int64_t w, int64_t h, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___draw_poster_art", "src/ui_views.ben", 1178);
  BEN_TRACE_LINE(1179);
  if (((w < static_cast<int64_t>(20LL)) || (h < static_cast<int64_t>(20LL)))) {
    return;
  }
  BEN_TRACE_LINE(1182);
  ui__ui_fill_rect(c, x, y, w, h, static_cast<int64_t>(9LL), static_cast<int64_t>(12LL), static_cast<int64_t>(13LL), static_cast<int64_t>(18LL), static_cast<int64_t>(255LL));
  BEN_TRACE_LINE(1183);
  ui__ui_clip_set(c, (x + static_cast<int64_t>(1LL)), (y + static_cast<int64_t>(1LL)), (w - static_cast<int64_t>(2LL)), (h - static_cast<int64_t>(2LL)));
  BEN_TRACE_LINE(1184);
  int64_t row = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(1185);
  int64_t steps = static_cast<int64_t>(32LL);
  BEN_TRACE_LINE(1186);
  while ((row < steps)) {
    auto by = (y + ((row * h) / steps));
    auto ny = (y + (((row + static_cast<int64_t>(1LL)) * h) / steps));
    auto bh = (ny - by);
    if ((bh > static_cast<int64_t>(0LL))) {
      int64_t weight = (static_cast<int64_t>(38LL) + ((row * static_cast<int64_t>(62LL)) / static_cast<int64_t>(14LL)));
      if ((row > static_cast<int64_t>(14LL))) {
        weight = (static_cast<int64_t>(100LL) - (((row - static_cast<int64_t>(14LL)) * static_cast<int64_t>(72LL)) / static_cast<int64_t>(18LL)));
      }
      auto rr = (static_cast<int64_t>(14LL) + ((t.accent_r * weight) / static_cast<int64_t>(145LL)));
      auto gg = (static_cast<int64_t>(15LL) + ((t.accent_g * weight) / static_cast<int64_t>(145LL)));
      auto bb = (static_cast<int64_t>(20LL) + ((t.accent_b * weight) / static_cast<int64_t>(145LL)));
      ui__ui_fill_rect(c, x, by, w, bh, static_cast<int64_t>(0LL), rr, gg, bb, static_cast<int64_t>(255LL));
    }
    row += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(1200);
  auto gx = (x + ((w * static_cast<int64_t>(20LL)) / static_cast<int64_t>(100LL)));
  BEN_TRACE_LINE(1201);
  auto gw = ((w * static_cast<int64_t>(60LL)) / static_cast<int64_t>(100LL));
  BEN_TRACE_LINE(1202);
  auto gy = (y + ((h * static_cast<int64_t>(22LL)) / static_cast<int64_t>(100LL)));
  BEN_TRACE_LINE(1203);
  auto gh = ((h * static_cast<int64_t>(34LL)) / static_cast<int64_t>(100LL));
  BEN_TRACE_LINE(1204);
  ui__ui_fill_rect(c, gx, gy, gw, gh, static_cast<int64_t>(24LL), (static_cast<int64_t>(24LL) + (t.accent_r / static_cast<int64_t>(2LL))), (static_cast<int64_t>(24LL) + (t.accent_g / static_cast<int64_t>(2LL))), (static_cast<int64_t>(28LL) + (t.accent_b / static_cast<int64_t>(2LL))), static_cast<int64_t>(55LL));
  BEN_TRACE_LINE(1205);
  ui__ui_clip_clear(c);
  BEN_TRACE_LINE(1207);
  ui__ui_stroke_rect(c, x, y, w, h, static_cast<int64_t>(9LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(18LL));
  BEN_TRACE_LINE(1209);
  if ((t.watched > static_cast<int64_t>(0LL))) {
    ui__ui_fill_rect(c, ((x + w) - static_cast<int64_t>(26LL)), (y + static_cast<int64_t>(6LL)), static_cast<int64_t>(20LL), static_cast<int64_t>(20LL), static_cast<int64_t>(10LL), th.accent.r, th.accent.g, th.accent.b, static_cast<int64_t>(255LL));
    ui__ui_draw_text(c, ((x + w) - static_cast<int64_t>(21LL)), (y + static_cast<int64_t>(9LL)), ben::String("✓"), static_cast<int64_t>(11LL), true, static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL));
  }
  BEN_TRACE_LINE(1213);
  if (((t.position > static_cast<int64_t>(0LL)) && (t.runtime > static_cast<int64_t>(0LL)))) {
    auto frac = ((t.position * w) / t.runtime);
    if ((frac < static_cast<int64_t>(4LL))) {
      frac = static_cast<int64_t>(4LL);
    }
    if ((frac > w)) {
      frac = w;
    }
    ui__ui_fill_rect(c, x, ((y + h) - static_cast<int64_t>(4LL)), w, static_cast<int64_t>(4LL), static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(150LL));
    ui__ui_fill_rect(c, x, ((y + h) - static_cast<int64_t>(4LL)), frac, static_cast<int64_t>(4LL), static_cast<int64_t>(2LL), th.blue.r, th.blue.g, th.blue.b, static_cast<int64_t>(255LL));
  }
}

void ui_views___draw_hero_backdrop(int64_t c, const TitleCard& t, int64_t x, int64_t y, int64_t w, int64_t h, const MatineeTheme& th) {
  BEN_TRACE_FN("ui_views___draw_hero_backdrop", "src/ui_views.ben", 1222);
  BEN_TRACE_LINE(1223);
  if (((w < static_cast<int64_t>(100LL)) || (h < static_cast<int64_t>(100LL)))) {
    return;
  }
  BEN_TRACE_LINE(1225);
  if ((!th.dark)) {
    auto start_x = (x + ((w * static_cast<int64_t>(52LL)) / static_cast<int64_t>(100LL)));
    auto span_w = (((x + w) - static_cast<int64_t>(2LL)) - start_x);
    int64_t steps = static_cast<int64_t>(16LL);
    int64_t s = static_cast<int64_t>(0LL);
    while ((s < steps)) {
      auto sx = (start_x + ((s * span_w) / steps));
      auto nsx = (start_x + (((s + static_cast<int64_t>(1LL)) * span_w) / steps));
      auto sw = (nsx - sx);
      auto va = ((s * static_cast<int64_t>(42LL)) / steps);
      if ((sw > static_cast<int64_t>(0LL))) {
        ui__ui_fill_rect(c, sx, (y + static_cast<int64_t>(2LL)), sw, (h - static_cast<int64_t>(4LL)), static_cast<int64_t>(0LL), t.accent_r, t.accent_g, t.accent_b, va);
      }
      s += static_cast<int64_t>(1LL);
    }
    ui__ui_stroke_rect(c, x, y, w, h, static_cast<int64_t>(14LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), static_cast<int64_t>(24LL));
    return;
  }
  BEN_TRACE_LINE(1242);
  auto start_x = (x + ((w * static_cast<int64_t>(44LL)) / static_cast<int64_t>(100LL)));
  BEN_TRACE_LINE(1243);
  auto span_w = (((x + w) - static_cast<int64_t>(2LL)) - start_x);
  BEN_TRACE_LINE(1244);
  int64_t steps = static_cast<int64_t>(40LL);
  BEN_TRACE_LINE(1245);
  int64_t s = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(1246);
  while ((s < steps)) {
    auto sx = (start_x + ((s * span_w) / steps));
    auto nsx = (start_x + (((s + static_cast<int64_t>(1LL)) * span_w) / steps));
    auto sw = (nsx - sx);
    if ((sw > static_cast<int64_t>(0LL))) {
      int64_t intensity = ((s * static_cast<int64_t>(100LL)) / static_cast<int64_t>(22LL));
      if ((s > static_cast<int64_t>(22LL))) {
        intensity = (static_cast<int64_t>(100LL) - (((s - static_cast<int64_t>(22LL)) * static_cast<int64_t>(82LL)) / static_cast<int64_t>(18LL)));
      }
      auto rr = (static_cast<int64_t>(10LL) + (((t.accent_r / static_cast<int64_t>(2LL)) * intensity) / static_cast<int64_t>(100LL)));
      auto gg = (static_cast<int64_t>(10LL) + (((t.accent_g / static_cast<int64_t>(2LL)) * intensity) / static_cast<int64_t>(100LL)));
      auto bb = (static_cast<int64_t>(15LL) + (((t.accent_b / static_cast<int64_t>(2LL)) * intensity) / static_cast<int64_t>(100LL)));
      ui__ui_fill_rect(c, sx, (y + static_cast<int64_t>(2LL)), sw, (h - static_cast<int64_t>(4LL)), static_cast<int64_t>(0LL), rr, gg, bb, static_cast<int64_t>(220LL));
    }
    s += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(1260);
  int64_t vb = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(1261);
  int64_t v_bands = static_cast<int64_t>(16LL);
  BEN_TRACE_LINE(1262);
  int64_t vh_tot = static_cast<int64_t>(135LL);
  BEN_TRACE_LINE(1263);
  while ((vb < v_bands)) {
    auto vy = (((y + h) - vh_tot) + ((vb * vh_tot) / v_bands));
    auto nvy = (((y + h) - vh_tot) + (((vb + static_cast<int64_t>(1LL)) * vh_tot) / v_bands));
    auto vh = (nvy - vy);
    auto va = (((vb + static_cast<int64_t>(1LL)) * static_cast<int64_t>(235LL)) / v_bands);
    int64_t vrad = static_cast<int64_t>(0LL);
    if ((vb == (v_bands - static_cast<int64_t>(1LL)))) {
      vrad = static_cast<int64_t>(10LL);
    }
    if ((vh > static_cast<int64_t>(0LL))) {
      ui__ui_fill_rect(c, start_x, vy, span_w, vh, vrad, static_cast<int64_t>(10LL), static_cast<int64_t>(10LL), static_cast<int64_t>(15LL), va);
    }
    vb += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(1275);
  ui__ui_stroke_rect(c, x, y, w, h, static_cast<int64_t>(14LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(18LL));
}

ben::Option<TitleCard> ui_views___find_title(const ben::Array<TitleCard>& titles, int64_t tid) {
  BEN_TRACE_FN("ui_views___find_title", "src/ui_views.ben", 1277);
  BEN_TRACE_LINE(1278);
  { auto __ben_iter = titles;
  for (const auto& t : __ben_iter) {
    if ((t.id == tid)) {
      return ben::some(t);
    }
  } }
  BEN_TRACE_LINE(1281);
  return ben::None;
}

void ui_views__render_custom_visuals(int64_t c, const UiTree& tree, const AppState& st) {
  BEN_TRACE_FN("ui_views__render_custom_visuals", "src/ui_views.ben", 1283);
  BEN_TRACE_LINE(1284);
  auto th = theme__resolve_theme(st.theme_mode);
  BEN_TRACE_LINE(1285);
  auto scroll_rect = Rect{static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), st.win_w, st.win_h};
  BEN_TRACE_LINE(1286);
  auto has_scroll = false;
  BEN_TRACE_LINE(1287);
  { auto __ben_iter = tree.nodes;
  for (const auto& n : __ben_iter) {
    if ((n.kind == ben::String("scroll"))) {
      scroll_rect = n.rect;
      has_scroll = true;
      break;
    }
  } }
  BEN_TRACE_LINE(1293);
  if (has_scroll) {
    ui__ui_clip_set(c, scroll_rect.x, scroll_rect.y, scroll_rect.w, scroll_rect.h);
  }
  BEN_TRACE_LINE(1296);
  { auto __ben_iter = tree.nodes;
  for (const auto& n : __ben_iter) {
    auto r = n.rect;
    if (((r.w <= static_cast<int64_t>(0LL)) || (r.h <= static_cast<int64_t>(0LL)))) {
      continue;
    }
    if (ben::str_starts_with(n.action, ben::String("hero:banner:"))) {
      auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(n.action, static_cast<int64_t>(12LL), static_cast<int64_t>(n.action.size())))), static_cast<int64_t>(1LL));
      auto ot = ui_views___find_title(st.titles, tid);
      if (ot.is_some()) {
        ui_views___draw_hero_backdrop(c, ot.unwrap(), r.x, r.y, r.w, r.h, th);
      }
    } else {
      if (ben::str_starts_with(n.action, ben::String("open:poster:"))) {
        auto tid = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(n.action, static_cast<int64_t>(12LL), static_cast<int64_t>(n.action.size())))), static_cast<int64_t>(0LL));
        auto ot = ui_views___find_title(st.titles, tid);
        if (ot.is_some()) {
          ui_views___draw_poster_art(c, ot.unwrap(), r.x, r.y, r.w, r.h, th);
        }
      } else {
        if (ben::str_starts_with(n.action, ben::String("rowarrow:"))) {
          ui__ui_fill_rect(c, (st.win_w - static_cast<int64_t>(50LL)), (r.y + static_cast<int64_t>(123LL)), static_cast<int64_t>(36LL), static_cast<int64_t>(36LL), static_cast<int64_t>(18LL), static_cast<int64_t>(28LL), static_cast<int64_t>(28LL), static_cast<int64_t>(34LL), static_cast<int64_t>(235LL));
          ui__ui_stroke_rect(c, (st.win_w - static_cast<int64_t>(50LL)), (r.y + static_cast<int64_t>(123LL)), static_cast<int64_t>(36LL), static_cast<int64_t>(36LL), static_cast<int64_t>(18LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(255LL), static_cast<int64_t>(36LL));
          ui__ui_draw_text(c, (st.win_w - static_cast<int64_t>(36LL)), (r.y + static_cast<int64_t>(131LL)), ben::String("›"), static_cast<int64_t>(18LL), true, static_cast<int64_t>(243LL), static_cast<int64_t>(243LL), static_cast<int64_t>(246LL), static_cast<int64_t>(255LL));
        }
      }
    }
  } }
  BEN_TRACE_LINE(1315);
  if (has_scroll) {
    ui__ui_clip_clear(c);
  }
  BEN_TRACE_LINE(1319);
  { auto __ben_iter = tree.nodes;
  for (const auto& n : __ben_iter) {
    auto r = n.rect;
    if (((r.w <= static_cast<int64_t>(0LL)) || (r.h <= static_cast<int64_t>(0LL)))) {
      continue;
    }
    if (ben::str_starts_with(n.action, ben::String("ico:"))) {
      auto parts = ben::str_split(n.action, ben::String(":"));
      auto ico_name = ben::String("");
      auto is_side = false;
      if ((__ben_field_or_len(parts) >= static_cast<int64_t>(2LL))) {
        ico_name = ben::get_idx<1>(parts);
      }
      if (((__ben_field_or_len(parts) >= static_cast<int64_t>(3LL)) && (ben::get_idx<2>(parts) == ben::String("s")))) {
        is_side = true;
      }
      auto tint = th.fg_secondary;
      if (is_side) {
        tint = th.accent;
      }
      ui_views___draw_icon_glyph(c, ico_name, (r.x + (r.w / static_cast<int64_t>(2LL))), (r.y + (r.h / static_cast<int64_t>(2LL))), tint);
    }
  } }
  BEN_TRACE_LINE(1337);
  { auto __ben_iter = tree.nodes;
  for (const auto& n : __ben_iter) {
    if (((n.kind == ben::String("popup")) || (n.kind == ben::String("sheet")))) {
      ui__ui_render_node(c, tree, n.id);
    }
  } }
}

