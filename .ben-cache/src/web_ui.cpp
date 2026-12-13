#include "ben_common.hpp"

ben::Array<ben::String> web_ui__phone_bar_pages() {
  BEN_TRACE_FN("web_ui__phone_bar_pages", "src/web_ui.ben", 8);
  BEN_TRACE_LINE(9);
  return ben::make_arr_or_tup(ben::String("home"), ben::String("search"), ben::String("discover"), ben::String("requests"), ben::String("calendar"));
}

ben::String web_ui__render_spa_index(const MatineeStore& store) {
  BEN_TRACE_FN("web_ui__render_spa_index", "src/web_ui.ben", 11);
  BEN_TRACE_LINE(12);
  auto app = web__web_app_new();
  BEN_TRACE_LINE(13);
  auto sig_page = web__web_signal(app, ben::String("home"));
  BEN_TRACE_LINE(14);
  auto root = web__web_el(app, ben::String("div"), ben::String(""));
  BEN_TRACE_LINE(15);
  web__web_attr(app, root, ben::String("id"), ben::String("matinee-app"));
  BEN_TRACE_LINE(16);
  web__web_attr(app, root, ben::String("class"), ben::String("matinee-shell"));
  BEN_TRACE_LINE(19);
  auto sidebar = web__web_el(app, ben::String("aside"), ben::String(""));
  BEN_TRACE_LINE(20);
  web__web_attr(app, sidebar, ben::String("class"), ben::String("sidebar"));
  BEN_TRACE_LINE(21);
  auto brand = web__web_el(app, ben::String("div"), ben::String("Matinee"));
  BEN_TRACE_LINE(22);
  web__web_attr(app, brand, ben::String("class"), ben::String("brand"));
  BEN_TRACE_LINE(23);
  web__web_append(app, sidebar, brand);
  BEN_TRACE_LINE(25);
  auto nav_pages = ben::make_arr_or_tup(ben::String("home"), ben::String("search"), ben::String("discover"), ben::String("calendar"), ben::String("requests"), ben::String("downloads"), ben::String("system"));
  BEN_TRACE_LINE(26);
  auto nav_labels = ben::make_arr_or_tup(ben::String("Home"), ben::String("Library"), ben::String("Discover"), ben::String("Calendar"), ben::String("Requests"), ben::String("Downloads"), ben::String("System"));
  BEN_TRACE_LINE(27);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(28);
  while ((i < __ben_field_or_len(nav_pages))) {
    auto p = nav_pages[i];
    auto lbl = nav_labels[i];
    auto btn = web__web_el(app, ben::String("button"), lbl);
    web__web_attr(app, btn, ben::String("class"), ben::String("nav-btn"));
    web__web_on_click(app, btn, (ben::String("nav:") + ben::to_str(p)));
    web__web_append(app, sidebar, btn);
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(36);
  web__web_append(app, root, sidebar);
  BEN_TRACE_LINE(39);
  auto main = web__web_el(app, ben::String("main"), ben::String(""));
  BEN_TRACE_LINE(40);
  web__web_attr(app, main, ben::String("class"), ben::String("content"));
  BEN_TRACE_LINE(41);
  auto hdr = web__web_text_bound(app, ben::String("h1"), sig_page);
  BEN_TRACE_LINE(42);
  web__web_append(app, main, hdr);
  BEN_TRACE_LINE(44);
  auto titles = core__list_titles(store, ben::String(""), ben::String(""), false, ben::String("title"));
  BEN_TRACE_LINE(45);
  auto grid = web__web_el(app, ben::String("div"), ben::String(""));
  BEN_TRACE_LINE(46);
  web__web_attr(app, grid, ben::String("class"), ben::String("poster-grid"));
  BEN_TRACE_LINE(47);
  { auto __ben_iter = titles;
  for (const auto& t : __ben_iter) {
    auto card = web__web_el(app, ben::String("article"), (ben::to_str(t.title) + ben::String(" (") + ben::to_str(t.year) + ben::String(")")));
    web__web_attr(app, card, ben::String("class"), ben::String("poster-card"));
    web__web_on_click(app, card, (ben::String("open:") + ben::to_str(t.id)));
    web__web_append(app, grid, card);
  } }
  BEN_TRACE_LINE(52);
  web__web_append(app, main, grid);
  BEN_TRACE_LINE(53);
  web__web_append(app, root, main);
  BEN_TRACE_LINE(56);
  auto pbar = web__web_el(app, ben::String("nav"), ben::String(""));
  BEN_TRACE_LINE(57);
  web__web_attr(app, pbar, ben::String("class"), ben::String("phone-bar"));
  BEN_TRACE_LINE(58);
  { auto __ben_iter = web_ui__phone_bar_pages();
  for (const auto& pb : __ben_iter) {
    auto b = web__web_el(app, ben::String("button"), pb);
    web__web_on_click(app, b, (ben::String("nav:") + ben::to_str(pb)));
    web__web_append(app, pbar, b);
  } }
  BEN_TRACE_LINE(62);
  web__web_append(app, root, pbar);
  BEN_TRACE_LINE(64);
  auto raw = web__web_render_page(app, root, ben::String("Matinee"), ben::String(""));
  BEN_TRACE_LINE(65);
  auto css = ben::String("<style>:root{color-scheme:dark;background:#0b0b0f;color:#f3f3f6;font-family:system-ui,sans-serif}body{margin:0}.matinee-shell{display:flex;min-height:100vh}.sidebar{width:220px;background:#101016;padding:16px;display:flex;flex-direction:column;gap:6px;border-right:1px solid rgba(255,255,255,.07)}.brand{font-weight:700;font-size:18px;color:#c0172f;margin-bottom:12px}.nav-btn{background:transparent;border:0;color:#f3f3f6;text-align:left;padding:8px 12px;border-radius:8px;cursor:pointer}.nav-btn:hover{background:rgba(255,255,255,.06)}.content{flex:1;padding:24px}.poster-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:16px}.poster-card{background:#15151c;border:1px solid rgba(255,255,255,.07);border-radius:10px;padding:14px;min-height:180px;cursor:pointer}.phone-bar{display:none}@media(max-width:760px){.sidebar{display:none}.phone-bar{display:flex;position:fixed;bottom:0;left:0;right:0;background:#101016;border-top:1px solid rgba(255,255,255,.08);justify-content:space-around;padding:8px}}</style>");
  BEN_TRACE_LINE(66);
  return string__replace(raw, ben::make_arr_or_tup(ben::String("</head>"), (ben::to_str(css) + ben::String("</head>"))));
}

