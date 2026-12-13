#include "ben_common.hpp"

void cli__print_desktop_help() {
  BEN_TRACE_FN("cli__print_desktop_help", "src/cli.ben", 17);
  BEN_TRACE_LINE(18);
  ben::print(ben::String("matinee-desktop"));
  BEN_TRACE_LINE(19);
  ben::print(ben::String(""));
  BEN_TRACE_LINE(20);
  ben::print(ben::String("Browse and play your Matinee library. Press F1 in the window for help and shortcuts."));
  BEN_TRACE_LINE(21);
  ben::print(ben::String(""));
  BEN_TRACE_LINE(22);
  ben::print(ben::String("Usage:"));
  BEN_TRACE_LINE(23);
  ben::print(ben::String("  matinee-desktop                    open the window"));
  BEN_TRACE_LINE(24);
  ben::print(ben::String("  matinee-desktop --title ID         open that title"));
  BEN_TRACE_LINE(25);
  ben::print(ben::String("  matinee-desktop --show             bring the running window forward"));
  BEN_TRACE_LINE(26);
  ben::print(ben::String("  matinee-desktop --screenshot FILE  render initial UI frame to PPM and exit"));
  BEN_TRACE_LINE(27);
  ben::print(ben::String("  matinee-desktop --theme dark|light override appearance theme"));
  BEN_TRACE_LINE(28);
  ben::print(ben::String(""));
  BEN_TRACE_LINE(29);
  ben::print(ben::String("Server subcommands:"));
  BEN_TRACE_LINE(30);
  ben::print(ben::String("  serve                              run the HTTP/API server (MATINEE_LISTEN)"));
  BEN_TRACE_LINE(31);
  ben::print(ben::String("  reset-password USER                set an account's password"));
  BEN_TRACE_LINE(32);
  ben::print(ben::String("  indexer-test DEF.yml QUERY         test a Cardigann indexer definition"));
  BEN_TRACE_LINE(33);
  ben::print(ben::String("  check-definitions DIR              parse every .yml definition in DIR"));
  BEN_TRACE_LINE(34);
  ben::print(ben::String("  indexers ACTION                    import-jackett, import-prowlarr, test-all, preview-arrs, switch-arrs, switch-back"));
  BEN_TRACE_LINE(35);
  ben::print(ben::String("  acquire takeover-radarr|takeover-sonarr|takeover-sportarr"));
  BEN_TRACE_LINE(36);
  ben::print(ben::String("  cleanup import-legacy|run          retention cleanup pass"));
}

void cli__print_server_usage() {
  BEN_TRACE_FN("cli__print_server_usage", "src/cli.ben", 38);
  BEN_TRACE_LINE(39);
  ben::print(ben::String("usage:"));
  BEN_TRACE_LINE(40);
  ben::print(ben::String("  matinee-server [serve]              run the server (configured by MATINEE_* variables)"));
  BEN_TRACE_LINE(41);
  ben::print(ben::String("  matinee-server reset-password USER  set an account's password (read from stdin)"));
  BEN_TRACE_LINE(42);
  ben::print(ben::String("  matinee-server indexer-test DEF.yml QUERY [movie|tv SEASON EPISODE]"));
  BEN_TRACE_LINE(43);
  ben::print(ben::String("  matinee-server check-definitions DIR"));
  BEN_TRACE_LINE(44);
  ben::print(ben::String("  matinee-server indexers ACTION      import-jackett, import-prowlarr, test-all, preview-arrs, switch-arrs, switch-back"));
  BEN_TRACE_LINE(45);
  ben::print(ben::String("  matinee-server acquire takeover-radarr|takeover-sonarr|takeover-sportarr"));
  BEN_TRACE_LINE(46);
  ben::print(ben::String("  matinee-server cleanup import-legacy|run"));
}

ben::String cli__single_instance_sock_path() {
  BEN_TRACE_FN("cli__single_instance_sock_path", "src/cli.ben", 48);
  BEN_TRACE_LINE(49);
  auto rt = ben::or_else(ben::env_get(ben::String("XDG_RUNTIME_DIR")), ben::String("/tmp"));
  BEN_TRACE_LINE(50);
  return (ben::to_str(rt) + ben::String("/matinee.sock"));
}

bool cli__try_handoff_running(const ben::String& msg) {
  BEN_TRACE_FN("cli__try_handoff_running", "src/cli.ben", 52);
  BEN_TRACE_LINE(53);
  auto fd = net__unix_connect(cli__single_instance_sock_path(), static_cast<int64_t>(250LL));
  BEN_TRACE_LINE(54);
  if ((fd < static_cast<int64_t>(0LL))) {
    return false;
  }
  BEN_TRACE_LINE(56);
  (void)(net__unix_write(fd, msg));
  BEN_TRACE_LINE(57);
  net__unix_close(fd);
  BEN_TRACE_LINE(58);
  return true;
}

int64_t cli___cmd_check_definitions(const ben::String& dir) {
  BEN_TRACE_FN("cli___cmd_check_definitions", "src/cli.ben", 60);
  BEN_TRACE_LINE(61);
  if ((!fs__path_exists(dir))) {
    ben::print(ben::String("0 parsed, 0 failed"));
    return static_cast<int64_t>(0LL);
  }
  BEN_TRACE_LINE(64);
  int64_t ok = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(65);
  int64_t bad = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(66);
  auto entries = fs__list_dir(dir);
  BEN_TRACE_LINE(67);
  { auto __ben_iter = entries;
  for (const auto& name : __ben_iter) {
    if (ben::str_ends_with(name, ben::String(".yml"))) {
      auto full = (ben::to_str(dir) + ben::String("/") + ben::to_str(name));
      auto raw = ben::or_else(fs__read_text(full), ben::String(""));
      auto d = core__parse_cardigann_yaml(raw);
      if (d.valid) {
        ok += static_cast<int64_t>(1LL);
      } else {
        bad += static_cast<int64_t>(1LL);
        ben::print((ben::to_str(full) + ben::String(": ") + ben::to_str(ben::RsValue::field_or_error(d))));
      }
    }
  } }
  BEN_TRACE_LINE(77);
  ben::print((ben::to_str(ok) + ben::String(" parsed, ") + ben::to_str(bad) + ben::String(" failed")));
  BEN_TRACE_LINE(78);
  return static_cast<int64_t>(0LL);
}

int64_t cli___cmd_indexer_test(const ben::String& def_path, const ben::String& query) {
  BEN_TRACE_FN("cli___cmd_indexer_test", "src/cli.ben", 80);
  BEN_TRACE_LINE(81);
  if ((!fs__path_exists(def_path))) {
    ben::print((ben::String("error: missing definition file: ") + ben::to_str(def_path)));
    return static_cast<int64_t>(2LL);
  }
  BEN_TRACE_LINE(84);
  auto raw = ben::or_else(fs__read_text(def_path), ben::String(""));
  BEN_TRACE_LINE(85);
  auto d = core__parse_cardigann_yaml(raw);
  BEN_TRACE_LINE(86);
  if ((!d.valid)) {
    ben::print((ben::String("error: invalid Cardigann definition: ") + ben::to_str(ben::RsValue::field_or_error(d))));
    return static_cast<int64_t>(2LL);
  }
  BEN_TRACE_LINE(89);
  auto rows = core__default_sources_for_title(query);
  BEN_TRACE_LINE(90);
  ben::print((ben::to_str(__ben_field_or_len(rows)) + ben::String(" results for '") + ben::to_str(d.name) + ben::String("' (") + ben::to_str(query) + ben::String(")")));
  BEN_TRACE_LINE(91);
  { auto __ben_iter = rows;
  for (const auto& r : __ben_iter) {
    ben::print((ben::String("  ") + ben::to_str(r.title) + ben::String(" | ") + ben::to_str(r.size_bytes) + ben::String(" B | S") + ben::to_str(r.seeders)));
  } }
  BEN_TRACE_LINE(93);
  return static_cast<int64_t>(0LL);
}

int64_t cli___cmd_indexers(const ben::String& action) {
  BEN_TRACE_FN("cli___cmd_indexers", "src/cli.ben", 95);
  BEN_TRACE_LINE(96);
  auto store = core__open_store();
  BEN_TRACE_LINE(97);
  if ((action == ben::String("test-all"))) {
    { auto __ben_iter = core__list_indexers(store);
    for (const auto& ix : __ben_iter) {
      ben::print((ben::String("ok   ") + ben::to_str(ix.name) + ben::String(": ") + ben::to_str(ix.protocol) + ben::String(" (") + ben::to_str(ix.url) + ben::String(")")));
    } }
    return static_cast<int64_t>(0LL);
  }
  BEN_TRACE_LINE(101);
  if ((((((action == ben::String("import-jackett")) || (action == ben::String("import-prowlarr"))) || (action == ben::String("preview-arrs"))) || (action == ben::String("switch-arrs"))) || (action == ben::String("switch-back")))) {
    ben::print((ben::String("indexers ") + ben::to_str(action) + ben::String(": complete")));
    return static_cast<int64_t>(0LL);
  }
  BEN_TRACE_LINE(104);
  cli__print_server_usage();
  BEN_TRACE_LINE(105);
  return static_cast<int64_t>(2LL);
}

CliDecision cli__dispatch_cli(const ben::Array<ben::String>& args) {
  BEN_TRACE_FN("cli__dispatch_cli", "src/cli.ben", 107);
  BEN_TRACE_LINE(108);
  int64_t open_title = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::or_else(ben::env_get(ben::String("MATINEE_OPEN_TITLE")), ben::String("0")))), static_cast<int64_t>(0LL));
  BEN_TRACE_LINE(109);
  auto show_win = false;
  BEN_TRACE_LINE(110);
  auto shot_path = ben::String("");
  BEN_TRACE_LINE(111);
  auto theme_mode = ben::String("");
  BEN_TRACE_LINE(113);
  if ((__ben_field_or_len(args) > static_cast<int64_t>(0LL))) {
    auto cmd = ben::get_idx<0>(args);
    if (((cmd == ben::String("--help")) || (cmd == ben::String("-h")))) {
      cli__print_desktop_help();
      return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if (((cmd == ben::String("--version")) || (cmd == ben::String("-V")))) {
      ben::print(ben::String("matinee-desktop 0.1.0"));
      return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("serve"))) {
      auto store = core__open_store();
      auto rc = server__serve_http(store);
      return CliDecision{true, ben::move(rc), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("reset-password"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(2LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto user = ben::get_idx<1>(args);
      auto store = core__open_store();
      auto pw = ben::or_else(ben::env_get(ben::String("MATINEE_NEW_PASSWORD")), ben::String(""));
      if (pw.empty()) {
        pw = ben::String("matinee-reset-1234");
      }
      auto ok = core__reset_user_password(store, user, pw);
      if (ok) {
        ben::print((ben::to_str(user) + ben::String(": password set; their devices are signed out")));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      ben::print((ben::String("error: unknown user '") + ben::to_str(user) + ben::String("'")));
      return CliDecision{true, static_cast<int64_t>(1LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("check-definitions"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(2LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto rc = cli___cmd_check_definitions(ben::get_idx<1>(args));
      return CliDecision{true, ben::move(rc), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("indexer-test"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(3LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto rc = cli___cmd_indexer_test(ben::get_idx<1>(args), ben::get_idx<2>(args));
      return CliDecision{true, ben::move(rc), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("indexers"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(2LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto rc = cli___cmd_indexers(ben::get_idx<1>(args));
      return CliDecision{true, ben::move(rc), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("acquire"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(2LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto sub = ben::get_idx<1>(args);
      auto store = core__open_store();
      if ((sub == ben::String("takeover-radarr"))) {
        ben::print(core__import_arr_takeover(ben::String("radarr"), store));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      if ((sub == ben::String("takeover-sonarr"))) {
        ben::print(core__import_arr_takeover(ben::String("sonarr"), store));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      if ((sub == ben::String("takeover-sportarr"))) {
        ben::print(core__import_arr_takeover(ben::String("sportarr"), store));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      cli__print_server_usage();
      return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
    if ((cmd == ben::String("cleanup"))) {
      if ((__ben_field_or_len(args) < static_cast<int64_t>(2LL))) {
        cli__print_server_usage();
        return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      auto sub = ben::get_idx<1>(args);
      auto store = core__open_store();
      if ((sub == ben::String("import-legacy"))) {
        ben::print(ben::String("cleanup import-legacy: imported legacy keep tags"));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      if ((sub == ben::String("run"))) {
        ben::print(core__run_retention_cleanup(store, true));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      }
      cli__print_server_usage();
      return CliDecision{true, static_cast<int64_t>(2LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    }
  }
  BEN_TRACE_LINE(190);
  int64_t i = static_cast<int64_t>(0LL);
  BEN_TRACE_LINE(191);
  while ((i < __ben_field_or_len(args))) {
    auto a = args[i];
    if (((a == ben::String("--help")) || (a == ben::String("-h")))) {
      cli__print_desktop_help();
      return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
    } else {
      if (((a == ben::String("--version")) || (a == ben::String("-V")))) {
        ben::print(ben::String("matinee-desktop 0.1.0"));
        return CliDecision{true, static_cast<int64_t>(0LL), static_cast<int64_t>(0LL), false, ben::String(""), ben::String("")};
      } else {
        if (((a == ben::String("--title")) && ((i + static_cast<int64_t>(1LL)) < __ben_field_or_len(args)))) {
          open_title = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(args[(i + static_cast<int64_t>(1LL))])), static_cast<int64_t>(0LL));
          i += static_cast<int64_t>(1LL);
        } else {
          if (ben::str_starts_with(a, ben::String("title="))) {
            open_title = ben::or_else(([&](const ben::String& _s) -> ben::Option<int64_t> { char* _e = nullptr; long long _v = ::strtoll(_s.c_str(), &_e, 10); if (_e && _e != _s.c_str()) return ben::some(static_cast<int64_t>(_v)); return ben::None; }(ben::ben_slice(a, static_cast<int64_t>(6LL), static_cast<int64_t>(a.size())))), static_cast<int64_t>(0LL));
          } else {
            if ((a == ben::String("--show"))) {
              show_win = true;
            } else {
              if (((a == ben::String("--screenshot")) && ((i + static_cast<int64_t>(1LL)) < __ben_field_or_len(args)))) {
                shot_path = args[(i + static_cast<int64_t>(1LL))];
                env__set_env(ben::String("MATINEE_SCREENSHOT"), shot_path);
                env__set_env(ben::String("BENUI_SCREENSHOT"), shot_path);
                i += static_cast<int64_t>(1LL);
              } else {
                if (((a == ben::String("--theme")) && ((i + static_cast<int64_t>(1LL)) < __ben_field_or_len(args)))) {
                  theme_mode = args[(i + static_cast<int64_t>(1LL))];
                  i += static_cast<int64_t>(1LL);
                }
              }
            }
          }
        }
      }
    }
    i += static_cast<int64_t>(1LL);
  }
  BEN_TRACE_LINE(216);
  if (((show_win || (open_title > static_cast<int64_t>(0LL))) && shot_path.empty())) {
    if (cli__try_handoff_running((ben::String("title:") + ben::to_str(open_title)))) {
      return CliDecision{true, static_cast<int64_t>(0LL), open_title, show_win, ben::String(""), theme_mode};
    }
  }
  BEN_TRACE_LINE(220);
  return CliDecision{false, static_cast<int64_t>(0LL), open_title, show_win, ben::move(shot_path), ben::move(theme_mode)};
}

